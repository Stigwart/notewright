import { expect, test } from 'bun:test';
import {
  FORK_MAILTO_LIMIT,
  FORK_PANEL_CLOSED,
  forkBuildMailto,
  forkCopyName,
  forkIsCancelled,
  forkMailRecipients,
  forkMarkdownToPlainText,
  forkOutputWithName,
  forkPanelStep,
  forkParseEmail,
  forkPlausibleEmail,
  forkQuickActionErrorField,
  type ForkMeetingOutput,
  type ForkPanelEvent,
  type ForkPanelModel,
  type ForkQuickAction,
  type ForkQuickResult,
} from '../../src/lib/forkQuickActions';

// The query part of a mailto URL, decoded.
function decoded(url: string) {
  const [address, query] = url.slice('mailto:'.length).split('?');
  const params = new Map<string, string>();
  for (const pair of query.split('&')) {
    const [key, value] = pair.split('=');
    params.set(key, decodeURIComponent(value));
  }
  return { to: decodeURIComponent(address), subject: params.get('subject'), body: params.get('body') };
}

test('the subject comes from the first line and the body is the rest', () => {
  expect(forkParseEmail('Subject: Next steps on pricing\n\nHi Ed,\n\nThanks.', 'Pricing review')).toEqual({
    subject: 'Next steps on pricing',
    body: 'Hi Ed,\n\nThanks.',
  });
});

test('extra spaces, bold and a heading marker around the subject line are tolerated', () => {
  expect(forkParseEmail('\n\n   subject:    Next    steps   \n\n\nHi', 'X').subject).toBe('Next steps');
  expect(forkParseEmail('**Subject:** Next steps\n\nHi', 'X')).toEqual({ subject: 'Next steps', body: 'Hi' });
  expect(forkParseEmail('## Subject: Next steps\nHi', 'X')).toEqual({ subject: 'Next steps', body: 'Hi' });
});

test('without a subject line the subject falls back to the meeting title and nothing is dropped', () => {
  expect(forkParseEmail('Hi Ed,\n\nThanks.', 'Pricing review')).toEqual({
    subject: 'Follow-up: Pricing review',
    body: 'Hi Ed,\n\nThanks.',
  });
  expect(forkParseEmail('Subject:   \n\nHi', 'Pricing review').subject).toBe('Follow-up: Pricing review');
});

test('the body is turned into plain text', () => {
  expect(
    forkMarkdownToPlainText('## Actions\n* **Ed**: send the [deck](https://x.test/d)\n- Run `npm test`\n> quoted'),
  ).toBe('Actions\n- Ed: send the deck (https://x.test/d)\n- Run npm test\nquoted');
});

test('recipients are the attendees except me, without duplicates or blanks', () => {
  const attendees = [
    { name: 'Ed', email: 'ed@example.com' },
    { name: 'Me', email: 'Stuart@Example.com' },
    { name: 'No email', email: null },
    { name: 'Ed again', email: 'ED@example.com' },
    { name: 'Sam', email: 'sam@example.com' },
  ];
  expect(forkMailRecipients(attendees, ['stuart@example.com'])).toEqual(['ed@example.com', 'sam@example.com']);
  expect(forkMailRecipients([], ['stuart@example.com'])).toEqual([]);
  expect(forkMailRecipients([{ name: 'Me', email: 'stuart@example.com' }], ['stuart@example.com'])).toEqual([]);
});

test('every part of the mailto URL is percent-encoded', () => {
  const { url, truncated } = forkBuildMailto({
    to: ['ed@example.com', 'sam+news@example.com'],
    subject: 'Q&A? Café – 50% done',
    body: 'Line one & two?\nLine 2 = über\n\nBye #1',
  });
  expect(truncated).toBe(false);
  expect(url.startsWith('mailto:ed%40example.com,sam%2Bnews%40example.com?subject=')).toBe(true);
  expect(url).toContain('subject=Q%26A%3F%20Caf%C3%A9%20%E2%80%93%2050%25%20done&body=');
  expect(url).toContain('Line%20one%20%26%20two%3F%0D%0ALine%202%20%3D%20%C3%BCber%0D%0A%0D%0ABye%20%231');
  expect(url).not.toMatch(/\s/);
  expect(url.split('?').length).toBe(2);
  expect(url.split('&').length).toBe(2);
  const parts = decoded(url);
  expect(parts.to).toBe('ed@example.com,sam+news@example.com');
  expect(parts.subject).toBe('Q&A? Café – 50% done');
  expect(parts.body).toBe('Line one & two?\r\nLine 2 = über\r\n\r\nBye #1');
});

test('with no attendees the draft has no recipients', () => {
  const { url } = forkBuildMailto({ to: [], subject: 'Hi', body: 'Text' });
  expect(url).toBe('mailto:?subject=Hi&body=Text');
});

test('a long body is cut at a paragraph break with an ellipsis to stay under 8,000 characters', () => {
  const paragraph = 'word '.repeat(300).trim();
  const body = Array.from({ length: 10 }, (_, i) => `Paragraph ${i + 1}: ${paragraph}`).join('\n\n');
  const { url, truncated } = forkBuildMailto({ to: ['ed@example.com'], subject: 'Hi', body });
  expect(truncated).toBe(true);
  expect(url.length).toBeLessThanOrEqual(FORK_MAILTO_LIMIT);
  const kept = decoded(url).body!;
  expect(kept.endsWith('\r\n\r\n…')).toBe(true);
  const paragraphs = kept.split('\r\n\r\n');
  expect(paragraphs[paragraphs.length - 1]).toBe('…');
  for (const p of paragraphs.slice(0, -1)) {
    expect(p).toMatch(/^Paragraph \d+: (word ?)+$/);
  }
  expect(paragraphs.length).toBeGreaterThan(1);
});

test('a single paragraph too long to fit is cut inside it, still under the limit', () => {
  const { url, truncated } = forkBuildMailto({ to: [], subject: 'Hi', body: 'é'.repeat(5000) });
  expect(truncated).toBe(true);
  expect(url.length).toBeLessThanOrEqual(FORK_MAILTO_LIMIT);
  expect(decoded(url).body!.endsWith('…')).toBe(true);
});

test('a body that fits is not cut', () => {
  const body = 'x'.repeat(1000);
  const { url, truncated } = forkBuildMailto({ to: [], subject: 'Hi', body });
  expect(truncated).toBe(false);
  expect(decoded(url).body).toBe(body);
});

// The same URLs are in `src-tauri/src/fork/quick_actions/mail.rs` (FROM_THE_FRONTEND),
// whose test checks that the mail command accepts them. Change both together.
test('drafts the mail command accepts', () => {
  expect(
    forkBuildMailto({
      to: ['ed@example.com', 'sam+news@example.com'],
      subject: 'Q&A? Café – 50% done',
      body: 'Line one & two?\nLine 2 = über\n\nBye #1',
    }).url,
  ).toBe(
    'mailto:ed%40example.com,sam%2Bnews%40example.com?subject=Q%26A%3F%20Caf%C3%A9%20%E2%80%93%2050%25%20done&body=Line%20one%20%26%20two%3F%0D%0ALine%202%20%3D%20%C3%BCber%0D%0A%0D%0ABye%20%231',
  );
  expect(forkBuildMailto({ to: [], subject: 'Hi', body: 'Text' }).url).toBe('mailto:?subject=Hi&body=Text');
  expect(
    forkBuildMailto({
      to: ["o'brien@example.co.uk"],
      subject: ' Follow-up:\tPricing\r\n(Q4)  review ',
      body: 'Tab\there\n* not a list ~ ! 🎉\u0000\u0007',
    }).url,
  ).toBe(
    "mailto:o'brien%40example.co.uk?subject=Follow-up%3A%20Pricing%20(Q4)%20review&body=Tab%09here%0D%0A*%20not%20a%20list%20~%20!%20%F0%9F%8E%89",
  );
  expect(forkBuildMailto({ to: [], subject: 'Hi', body: '' }).url).toBe('mailto:?subject=Hi&body=');
  // The longest draft: a single paragraph cut to fit (mail.rs builds the same string).
  expect(forkBuildMailto({ to: [], subject: 'Hi', body: 'é'.repeat(5000) }).url).toBe(
    `mailto:?subject=Hi&body=${'%C3%A9'.repeat(1327)}%E2%80%A6`,
  );
});

test('the subject is one line and the body has no control characters except line breaks and tabs', () => {
  const parts = decoded(
    forkBuildMailto({ to: [], subject: 'Hi\r\nBcc: eve@example.com\u0000', body: 'a\u0000b\u001bc\td\r\ne' }).url,
  );
  expect(parts.subject).toBe('Hi Bcc: eve@example.com');
  expect(parts.body).toBe('abc\td\r\ne');
});

test('addresses that do not look like email addresses are left out', () => {
  expect(forkPlausibleEmail('ed@example.com')).toBe(true);
  expect(forkPlausibleEmail("o'brien@example.co.uk")).toBe(true);
  expect(forkPlausibleEmail('jöns@example.se')).toBe(true);
  for (const bad of ['', 'ed', '@example.com', 'ed@', 'a@b@c.com', 'ed smith@example.com', 'ed@example.com\r\n', 'a,b@example.com', '"ed"@example.com', '<ed@example.com>', 'ed@exämple.com', 'ed@.example.com', 'ed@example.com.']) {
    expect(forkPlausibleEmail(bad)).toBe(false);
  }
  expect(
    forkMailRecipients(
      [
        { name: 'Ed', email: 'ed@example.com' },
        { name: 'Bad', email: 'eve@example.com\r\nBcc: x@y.z' },
        { name: 'Room', email: 'Board room' },
      ],
      [],
    ),
  ).toEqual(['ed@example.com']);
  expect(forkBuildMailto({ to: ['not an address', 'ed@example.com'], subject: 'Hi', body: '' }).url).toBe(
    'mailto:ed%40example.com?subject=Hi&body=',
  );
});

test('a draft whose recipients alone are over the limit leaves them out and says so', () => {
  const to = Array.from({ length: 600 }, (_, i) => `person${i}@example.com`);
  const { url, truncated, recipientsDropped } = forkBuildMailto({ to, subject: 'Hi', body: 'Short body' });
  expect(recipientsDropped).toBe(true);
  expect(truncated).toBe(false);
  expect(url).toBe('mailto:?subject=Hi&body=Short%20body');
});

test('a subject too long for any draft is cut, and the URL stays under the limit', () => {
  const { url, truncated, recipientsDropped } = forkBuildMailto({
    to: ['ed@example.com'],
    subject: 'S'.repeat(9000),
    body: 'Body',
  });
  expect(truncated).toBe(true);
  expect(recipientsDropped).toBe(false);
  expect(url.length).toBeLessThanOrEqual(FORK_MAILTO_LIMIT);
  const parts = decoded(url);
  expect(parts.to).toBe('ed@example.com');
  expect(parts.subject!.endsWith('…')).toBe(true);
  expect(parts.body).toBe('Body');
});

test('validation messages are shown beside the field they are about', () => {
  expect(forkQuickActionErrorField('Give the quick action a name.')).toBe('name');
  expect(forkQuickActionErrorField('The name cannot contain these characters: / :')).toBe('name');
  expect(forkQuickActionErrorField('The name “Haiku” is already used. Choose another name.')).toBe('name');
  expect(forkQuickActionErrorField('Write a prompt.')).toBe('prompt');
  expect(forkQuickActionErrorField('The prompt can be at most 8,000 characters.')).toBe('prompt');
  expect(forkQuickActionErrorField('Choose what the quick action reads: summary, transcript, my notes or everything.')).toBe('input');
  expect(forkQuickActionErrorField('Choose what the quick action makes: a new document or a replaced summary.')).toBe('output');
  expect(forkQuickActionErrorField('You can save at most 50 quick actions. Delete one first.')).toBeNull();
});

test('a saved output with the same name is found ignoring case', () => {
  const outputs = [{ id: 'output-1', name: 'Follow-up email' }] as ForkMeetingOutput[];
  expect(forkOutputWithName(outputs, 'FOLLOW-UP EMAIL')?.id).toBe('output-1');
  expect(forkOutputWithName(outputs, ' Follow-up email ')?.id).toBe('output-1');
  expect(forkOutputWithName(outputs, 'Slack update')).toBeUndefined();
});

test('a duplicate gets a free "(copy)" name within 60 characters', () => {
  expect(forkCopyName('Follow-up email', ['Follow-up email'])).toBe('Follow-up email (copy)');
  expect(forkCopyName('Follow-up email', ['Follow-up email', 'follow-up email (copy)'])).toBe('Follow-up email (copy 2)');
  const long = 'x'.repeat(60);
  const copy = forkCopyName(long, [long]);
  expect(copy.length).toBeLessThanOrEqual(60);
  expect(copy.endsWith(' (copy)')).toBe(true);
});

test('a cancelled run is recognised by its message', () => {
  expect(forkIsCancelled('Cancelled.')).toBe(true);
  expect(forkIsCancelled(new Error('Cancelled.'))).toBe(true);
  expect(forkIsCancelled('The model did not answer.')).toBe(false);
});

// ---- The panel's states (review S2) ----------------------------------------

const haiku: ForkQuickAction = {
  id: 'prompt-1',
  name: 'Haiku',
  prompt: 'Write a haiku.',
  input: 'summary',
  output: 'document',
  builtin: false,
};
const answer: ForkQuickResult = {
  action_id: 'prompt-1',
  name: 'Haiku',
  markdown: 'Soft rain',
  model: 'ollama:llama3.1',
  output: 'document',
  notice: null,
};

/** Applies events in order; returns the final model and how many times the run was cancelled. */
function play(events: ForkPanelEvent[], from: ForkPanelModel = FORK_PANEL_CLOSED) {
  let model = from;
  let cancels = 0;
  for (const event of events) {
    const step = forkPanelStep(model, event);
    model = step.model;
    if (step.cancelRun) cancels += 1;
  }
  return { model, cancels };
}

test('starting a run opens the panel in the running state', () => {
  const { model } = play([{ type: 'start', action: haiku, run: 1 }]);
  expect(model).toEqual({
    panel: { kind: 'running', action: haiku, run: 1, stopping: false },
    open: true,
    askingStop: false,
  });
});

test('Cancel stops the run and keeps the panel open, which then shows Cancelled', () => {
  const stopping = play([{ type: 'start', action: haiku, run: 1 }, { type: 'cancel' }]);
  expect(stopping.cancels).toBe(1);
  expect(stopping.model.open).toBe(true);
  expect(stopping.model.panel).toEqual({ kind: 'running', action: haiku, run: 1, stopping: true });
  // A second press does not cancel again.
  expect(forkPanelStep(stopping.model, { type: 'cancel' }).cancelRun).toBe(false);

  const { model } = play([{ type: 'failed', run: 1, message: 'Cancelled.' }], stopping.model);
  expect(model).toEqual({ panel: { kind: 'cancelled', action: haiku }, open: true, askingStop: false });
});

test('Try again after a cancel starts a new run in the same panel', () => {
  const { model } = play([
    { type: 'start', action: haiku, run: 1 },
    { type: 'cancel' },
    { type: 'failed', run: 1, message: 'Cancelled.' },
    { type: 'start', action: haiku, run: 2 },
  ]);
  expect(model).toEqual({
    panel: { kind: 'running', action: haiku, run: 2, stopping: false },
    open: true,
    askingStop: false,
  });
  // The old run's late answer is ignored; the new one is shown.
  const late = play([{ type: 'finished', run: 1, result: { ...answer, markdown: 'old' } }], model);
  expect(late.model).toEqual(model);
  expect(play([{ type: 'finished', run: 2, result: answer }], model).model.panel).toEqual({
    kind: 'result',
    action: haiku,
    result: answer,
  });
});

test('closing while running asks first; Stop cancels and closes, Keep running carries on', () => {
  const asked = play([{ type: 'start', action: haiku, run: 1 }, { type: 'close' }]);
  expect(asked.cancels).toBe(0);
  expect(asked.model.askingStop).toBe(true);
  expect(asked.model.open).toBe(true);

  const kept = play([{ type: 'stop-declined' }], asked.model);
  expect(kept.cancels).toBe(0);
  expect(kept.model).toEqual({ ...asked.model, askingStop: false });

  const stopped = play([{ type: 'stop-confirmed' }], asked.model);
  expect(stopped.cancels).toBe(1);
  expect(stopped.model.open).toBe(false);
  expect(stopped.model.askingStop).toBe(false);
  // The run then reports Cancelled to the closed panel.
  const after = play([{ type: 'failed', run: 1, message: 'Cancelled.' }], stopped.model);
  expect(after.model).toEqual({ panel: { kind: 'cancelled', action: haiku }, open: false, askingStop: false });
});

test('a run that finishes while "Stop this quick action?" is open keeps its result', () => {
  const { model, cancels } = play([
    { type: 'start', action: haiku, run: 1 },
    { type: 'close' },
    { type: 'finished', run: 1, result: answer },
  ]);
  expect(model).toEqual({ panel: { kind: 'result', action: haiku, result: answer }, open: true, askingStop: false });
  // A Stop click that arrives after the question went does nothing.
  const late = play([{ type: 'stop-confirmed' }], model);
  expect(late.cancels + cancels).toBe(0);
  expect(late.model).toEqual(model);
});

test('a run that fails while the question is open shows the error and closes the question', () => {
  const { model } = play([
    { type: 'start', action: haiku, run: 1 },
    { type: 'close' },
    { type: 'failed', run: 1, message: 'The model did not answer.' },
  ]);
  expect(model).toEqual({
    panel: { kind: 'error', action: haiku, message: 'The model did not answer.' },
    open: true,
    askingStop: false,
  });
});

test('closing a finished panel closes it without asking', () => {
  const { model } = play([
    { type: 'start', action: haiku, run: 1 },
    { type: 'finished', run: 1, result: answer },
    { type: 'close' },
  ]);
  expect(model.open).toBe(false);
  expect(model.askingStop).toBe(false);
});

test('closing while a cancelled run is still stopping closes without asking or cancelling again', () => {
  const { model, cancels } = play([{ type: 'start', action: haiku, run: 1 }, { type: 'cancel' }, { type: 'close' }]);
  expect(cancels).toBe(1);
  expect(model.open).toBe(false);
  expect(model.askingStop).toBe(false);
});

test('a saved output opens in the panel, but never over a running quick action', () => {
  const output = { id: 'output-1', meeting_id: 'm1', name: 'Haiku', markdown: 'x' } as ForkMeetingOutput;
  expect(play([{ type: 'show-saved', output }]).model).toEqual({
    panel: { kind: 'saved', output },
    open: true,
    askingStop: false,
  });
  const running = play([{ type: 'start', action: haiku, run: 1 }]).model;
  expect(play([{ type: 'show-saved', output }], running).model).toEqual(running);
});
