import { expect, test } from 'bun:test';
import {
  FORK_MAILTO_LIMIT,
  forkBuildMailto,
  forkCopyName,
  forkIsCancelled,
  forkMailRecipients,
  forkMarkdownToPlainText,
  forkOutputWithName,
  forkParseEmail,
  forkQuickActionErrorField,
  type ForkMeetingOutput,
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
