// FORK: F11 - quick actions: types mirroring src-tauri/src/fork/quick_actions
// (keep the field names identical, snake_case), thin invoke wrappers, and the
// pure helpers for "Open in Mail" and the settings form.
import { invoke } from '@tauri-apps/api/core';

export type ForkQuickActionInput = 'summary' | 'transcript' | 'notes' | 'all';
export type ForkQuickActionOutput = 'document' | 'replace_summary';

export interface ForkQuickAction {
  /** `builtin-...` or `prompt-<uuid>`; empty for a prompt not saved yet. */
  id: string;
  name: string;
  prompt: string;
  input: ForkQuickActionInput;
  output: ForkQuickActionOutput;
  builtin: boolean;
}

export interface ForkMeetingOutput {
  id: string;
  meeting_id: string;
  action_id: string;
  name: string;
  markdown: string;
  /** `provider:model`, or null. */
  model: string | null;
  created_at: string;
  updated_at: string;
}

export interface ForkQuickResult {
  action_id: string;
  name: string;
  markdown: string;
  /** `provider:model` */
  model: string;
  output: ForkQuickActionOutput;
  /** Shown above the text, e.g. "Transcript left out: too long for this model." */
  notice: string | null;
}

export interface ForkQuickImportReport {
  imported: number;
  skipped: number;
  message: string;
}

/** Rust event `{ meeting_id }`: a meeting's saved outputs changed. */
export const FORK_QUICK_OUTPUTS_EVENT = 'fork-quick-outputs';
export const FORK_FOLLOW_UP_EMAIL_ID = 'builtin-follow-up-email';
/** Longest `mailto:` URL handed to the mail app. */
export const FORK_MAILTO_LIMIT = 8000;
/** What a cancelled run returns (`fork::llm::LlmError::Cancelled`). */
export const FORK_QUICK_CANCELLED = 'Cancelled.';
export const FORK_QUICK_NAME_MAX = 60;
export const FORK_QUICK_PROMPT_MAX = 8000;

export const FORK_QUICK_INPUT_LABELS: Record<ForkQuickActionInput, string> = {
  summary: 'Summary',
  transcript: 'Transcript',
  notes: 'My notes',
  all: 'Everything',
};

export const FORK_QUICK_OUTPUT_LABELS: Record<ForkQuickActionOutput, string> = {
  document: 'New document',
  replace_summary: 'Replace summary',
};

/** What a quick action reads, in words. Two built-ins read more than their input. */
export function forkQuickActionReads(action: ForkQuickAction): string {
  if (action.builtin && action.id === FORK_FOLLOW_UP_EMAIL_ID) return 'Summary, my notes and actions';
  if (action.builtin && action.id === 'builtin-slack-update') return 'Summary and actions';
  return FORK_QUICK_INPUT_LABELS[action.input] ?? action.input;
}

// ---- Commands -------------------------------------------------------------

export const forkQuickActionsList = () => invoke<ForkQuickAction[]>('fork_quick_actions_list');

export const forkQuickActionsSavePrompt = (prompt: ForkQuickAction) =>
  invoke<ForkQuickAction[]>('fork_quick_actions_save_prompt', { prompt });

export const forkQuickActionsDeletePrompt = (id: string) =>
  invoke<ForkQuickAction[]>('fork_quick_actions_delete_prompt', { id });

/** Null when the file picker was cancelled. */
export const forkQuickActionsImport = () =>
  invoke<ForkQuickImportReport | null>('fork_quick_actions_import');

/** The path written, or null when the save dialog was cancelled. */
export const forkQuickActionsExport = () => invoke<string | null>('fork_quick_actions_export');

export const forkQuickActionsRun = (meetingId: string, actionId: string) =>
  invoke<ForkQuickResult>('fork_quick_actions_run', { meetingId, actionId });

export const forkQuickActionsCancel = (meetingId: string) =>
  invoke<void>('fork_quick_actions_cancel', { meetingId });

export const forkQuickActionsOutputs = (meetingId: string) =>
  invoke<ForkMeetingOutput[]>('fork_quick_actions_outputs', { meetingId });

export const forkQuickActionsSaveOutput = (
  meetingId: string,
  actionId: string,
  name: string,
  markdown: string,
  model: string | null,
) =>
  invoke<ForkMeetingOutput[]>('fork_quick_actions_save_output', {
    meetingId,
    actionId,
    name,
    markdown,
    model,
  });

export const forkQuickActionsDeleteOutput = (id: string) =>
  invoke<ForkMeetingOutput[]>('fork_quick_actions_delete_output', { id });

export const forkQuickActionsReplaceSummary = (meetingId: string, markdown: string) =>
  invoke<void>('fork_quick_actions_replace_summary', { meetingId, markdown });

export const forkQuickActionsUndoReplace = (meetingId: string) =>
  invoke<void>('fork_quick_actions_undo_replace', { meetingId });

export const forkQuickActionsCanUndo = (meetingId: string) =>
  invoke<boolean>('fork_quick_actions_can_undo', { meetingId });

/** My addresses for a meeting (calendar accounts and the event's account), left out of the recipients. */
export const forkQuickActionsMyEmails = (meetingId: string) =>
  invoke<string[]>('fork_quick_actions_my_emails', { meetingId });

/** Opens a `mailto:` draft in the mail app. Nothing is sent. */
export const forkQuickActionsOpenMail = (url: string) =>
  invoke<void>('fork_quick_actions_open_mail', { url });

// ---- Pure helpers ---------------------------------------------------------

export function forkErrorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** True for the answer of a run I cancelled (shown as a neutral state). */
export function forkIsCancelled(error: unknown): boolean {
  return forkErrorText(error) === FORK_QUICK_CANCELLED;
}

// ---- The panel's states ---------------------------------------------------

/** What the quick-action panel shows. `run` tells one run's answer from a later run's. */
export type ForkPanelState =
  | { kind: 'running'; action: ForkQuickAction; run: number; stopping: boolean }
  | { kind: 'result'; action: ForkQuickAction; result: ForkQuickResult }
  | { kind: 'error'; action: ForkQuickAction; message: string }
  | { kind: 'cancelled'; action: ForkQuickAction }
  | { kind: 'saved'; output: ForkMeetingOutput };

export interface ForkPanelModel {
  panel: ForkPanelState | null;
  open: boolean;
  /** "Stop this quick action?" is showing (asked by Escape, the X or a click outside while running). */
  askingStop: boolean;
}

export const FORK_PANEL_CLOSED: ForkPanelModel = { panel: null, open: false, askingStop: false };

export type ForkPanelEvent =
  | { type: 'start'; action: ForkQuickAction; run: number }
  | { type: 'finished'; run: number; result: ForkQuickResult }
  /** The run ended without a result; "Cancelled." is the neutral cancelled state. */
  | { type: 'failed'; run: number; message: string }
  /** The panel's Cancel button: stop the run, keep the panel open. */
  | { type: 'cancel' }
  /** Escape, the X or a click outside: closes, or asks first while running. */
  | { type: 'close' }
  | { type: 'stop-confirmed' }
  | { type: 'stop-declined' }
  | { type: 'show-saved'; output: ForkMeetingOutput };

/**
 * The panel's next state after an event, and whether the running quick
 * action must be cancelled now. Pure, so the rules can be tested:
 * - Cancel stops the run and keeps the panel open; it then shows "Cancelled."
 *   with "Try again".
 * - Closing while running asks "Stop this quick action?"; Stop cancels and
 *   closes. Closing while a cancelled run is still stopping just closes.
 * - A run that finishes while that question is open is not thrown away: the
 *   question goes and the result is shown.
 * - Only the latest run's answer is shown.
 */
export function forkPanelStep(
  model: ForkPanelModel,
  event: ForkPanelEvent,
): { model: ForkPanelModel; cancelRun: boolean } {
  const panel = model.panel;
  const running = panel?.kind === 'running' ? panel : null;
  const same = (next: ForkPanelModel) => ({ model: next, cancelRun: false });
  switch (event.type) {
    case 'start':
      return same({
        panel: { kind: 'running', action: event.action, run: event.run, stopping: false },
        open: true,
        askingStop: false,
      });
    case 'finished':
      if (running?.run !== event.run) return same(model);
      return same({ ...model, panel: { kind: 'result', action: running.action, result: event.result }, askingStop: false });
    case 'failed':
      if (running?.run !== event.run) return same(model);
      return same({
        ...model,
        panel:
          forkIsCancelled(event.message)
            ? { kind: 'cancelled', action: running.action }
            : { kind: 'error', action: running.action, message: event.message },
        askingStop: false,
      });
    case 'cancel':
      if (!running || running.stopping) return same(model);
      return { model: { ...model, panel: { ...running, stopping: true }, askingStop: false }, cancelRun: true };
    case 'close':
      if (running && !running.stopping) return same({ ...model, askingStop: true });
      return same({ ...model, open: false, askingStop: false });
    case 'stop-confirmed':
      if (!model.askingStop) return same(model);
      if (!running) return same({ ...model, askingStop: false });
      return {
        model: { panel: { ...running, stopping: true }, open: false, askingStop: false },
        cancelRun: !running.stopping,
      };
    case 'stop-declined':
      return same({ ...model, askingStop: false });
    case 'show-saved':
      if (running) return same(model);
      return same({ panel: { kind: 'saved', output: event.output }, open: true, askingStop: false });
  }
}

/** Which form field a validation message from Rust is about. */
export function forkQuickActionErrorField(message: string): 'name' | 'prompt' | 'input' | 'output' | null {
  if (message.startsWith('Give the quick action a name') || message.startsWith('The name')) return 'name';
  if (message.startsWith('Write a prompt') || message.startsWith('The prompt')) return 'prompt';
  if (message.startsWith('Choose what the quick action reads')) return 'input';
  if (message.startsWith('Choose what the quick action makes')) return 'output';
  return null;
}

/** The saved output a new one with this name would replace (names compare ignoring case). */
export function forkOutputWithName(outputs: ForkMeetingOutput[], name: string): ForkMeetingOutput | undefined {
  const wanted = name.trim().toLowerCase();
  return outputs.find(output => output.name.trim().toLowerCase() === wanted);
}

/** "<name> (copy)", or "(copy 2)"... when taken, kept within the name limit. */
export function forkCopyName(name: string, taken: string[]): string {
  const used = new Set(taken.map(t => t.trim().toLowerCase()));
  for (let n = 1; n < 1000; n++) {
    const suffix = n === 1 ? ' (copy)' : ` (copy ${n})`;
    const base = name.trim().slice(0, FORK_QUICK_NAME_MAX - suffix.length).trim();
    const candidate = `${base}${suffix}`;
    if (!used.has(candidate.toLowerCase())) return candidate;
  }
  return name;
}

/**
 * Splits a follow-up email into its subject (the first line, "Subject: ...")
 * and its body (the rest). Without a subject line, the subject is
 * "Follow-up: <meeting title>" and the whole text is the body.
 */
export function forkParseEmail(markdown: string, meetingTitle: string): { subject: string; body: string } {
  const lines = markdown.replace(/\r\n/g, '\n').split('\n');
  const first = lines.findIndex(line => line.trim() !== '');
  const fallback = { subject: `Follow-up: ${meetingTitle.trim()}`, body: markdown.trim() };
  if (first < 0) return fallback;
  const plain = lines[first].trim().replace(/^[#>\s]+/, '').replace(/\*\*|__/g, '');
  const match = /^subject\s*:\s*(.*)$/i.exec(plain);
  const subject = match?.[1].replace(/\s+/g, ' ').trim();
  if (!subject) {
    return match ? { ...fallback, body: lines.slice(first + 1).join('\n').trim() } : fallback;
  }
  return { subject, body: lines.slice(first + 1).join('\n').trim() };
}

/** Markdown as plain text for an email body: no heading marks, emphasis or code ticks; links spelt out. */
export function forkMarkdownToPlainText(markdown: string): string {
  return markdown
    .replace(/\r\n/g, '\n')
    .split('\n')
    .map(line =>
      line
        .replace(/^\s{0,3}#{1,6}\s+/, '')
        .replace(/^\s{0,3}>\s?/, '')
        .replace(/^(\s*)[*+]\s+/, '$1- ')
        .replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, '$1 ($2)')
        .replace(/\*\*|__/g, '')
        .replace(/`([^`]*)`/g, '$1'),
    )
    .join('\n')
    .trim();
}

/**
 * An address that looks like an email address: one `@` with something on each
 * side, no spaces, control characters or characters that separate or quote
 * addresses, and a domain of ASCII letters, digits, hyphens and dots. The same
 * rule as `plausible_email` in `src-tauri/src/fork/quick_actions/mail.rs`,
 * which refuses a draft with any other address.
 */
export function forkPlausibleEmail(address: string): boolean {
  const at = address.indexOf('@');
  if (at <= 0 || at !== address.lastIndexOf('@') || at === address.length - 1) return false;
  // eslint-disable-next-line no-control-regex
  if (/[\s\u0000-\u001f\u007f-\u009f,;:<>()[\]\\"]/.test(address)) return false;
  const domain = address.slice(at + 1);
  return /^[A-Za-z0-9.-]+$/.test(domain) && !domain.startsWith('.') && !domain.endsWith('.');
}

/**
 * The attendees' email addresses except mine (`myEmails` from
 * `forkQuickActionsMyEmails`, the rule the prompt uses too), each once;
 * addresses that do not look like one are left out.
 */
export function forkMailRecipients(
  attendees: { name?: string | null; email?: string | null }[],
  myEmails: string[],
): string[] {
  const mine = new Set(myEmails.map(e => e.trim().toLowerCase()));
  const seen = new Set<string>();
  const out: string[] = [];
  for (const attendee of attendees) {
    const email = attendee.email?.trim();
    if (!email || !forkPlausibleEmail(email)) continue;
    const key = email.toLowerCase();
    if (mine.has(key) || seen.has(key)) continue;
    seen.add(key);
    out.push(email);
  }
  return out;
}

function mailtoUrl(to: string[], subject: string, body: string): string {
  const encode = encodeURIComponent;
  // RFC 6068: line breaks in a mailto body are CRLF.
  const lines = body.replace(/\r?\n/g, '\r\n');
  return `mailto:${to.map(encode).join(',')}?subject=${encode(subject)}&body=${encode(lines)}`;
}

/** The longest start of `text` (whole characters) for which `fits(start + "…")` holds. */
function longestStart(text: string, fits: (candidate: string) => boolean): string {
  const chars = Array.from(text);
  let low = 0;
  let high = chars.length;
  while (low < high) {
    const mid = Math.ceil((low + high) / 2);
    if (fits(`${chars.slice(0, mid).join('')}…`)) low = mid;
    else high = mid - 1;
  }
  return `${chars.slice(0, low).join('').trimEnd()}…`;
}

/**
 * A `mailto:` URL with every part percent-encoded, in the only shape the mail
 * command opens (see `mail.rs`): plausible recipients, a one-line subject and
 * a body. If it would be longer than `limit`, the body is cut at a paragraph
 * break (or, if even the first paragraph is too long, inside it) and ends with
 * "…"; `truncated` says so, so the caller can copy the full text to the
 * clipboard. A subject that leaves no room is cut too; the recipients are
 * left out only if they alone leave no room (`recipientsDropped`).
 */
export function forkBuildMailto(
  draft: { to: string[]; subject: string; body: string },
  limit: number = FORK_MAILTO_LIMIT,
): { url: string; truncated: boolean; recipientsDropped: boolean } {
  let to = draft.to.filter(forkPlausibleEmail);
  // eslint-disable-next-line no-control-regex
  let subject = draft.subject.replace(/[\s\u0000-\u001f\u007f-\u009f]+/g, ' ').trim();
  // eslint-disable-next-line no-control-regex
  const body = draft.body.replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f]/g, '');
  const whole = mailtoUrl(to, subject, body);
  if (whole.length <= limit) return { url: whole, truncated: false, recipientsDropped: false };

  // No room even for a cut body: cut the subject, and leave the recipients out
  // only if they alone leave no room.
  const recipientsDropped = to.length > 0 && mailtoUrl(to, '…', '…').length > limit;
  if (recipientsDropped) to = [];
  const subjectCut = mailtoUrl(to, subject, '…').length > limit;
  if (subjectCut) subject = longestStart(subject, candidate => mailtoUrl(to, candidate, '…').length <= limit);
  if (mailtoUrl(to, subject, body).length <= limit) {
    return { url: mailtoUrl(to, subject, body), truncated: subjectCut, recipientsDropped };
  }
  const done = (url: string) => ({ url, truncated: true, recipientsDropped });

  const paragraphs = body.replace(/\r\n/g, '\n').split(/\n{2,}/);
  for (let keep = paragraphs.length - 1; keep >= 1; keep--) {
    const url = mailtoUrl(to, subject, `${paragraphs.slice(0, keep).join('\n\n')}\n\n…`);
    if (url.length <= limit) return done(url);
  }
  // Even the first paragraph is too long: keep as much of it as fits.
  const first = longestStart(paragraphs[0] ?? '', candidate => mailtoUrl(to, subject, candidate).length <= limit);
  return done(mailtoUrl(to, subject, first));
}
