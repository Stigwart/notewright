// FORK: F10 - action items and decisions as data. These interfaces mirror
// the Rust types in src-tauri/src/fork/actions/model.rs by hand: keep the
// field names identical (snake_case). Below them: the invoke wrappers, pure
// helpers for the screens, and the "jump to the transcript" signal.

import { useEffect, useSyncExternalStore } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { forkFocusLine } from '@/hooks/useForkFocusLine';

/** Where an item came from. */
export type ForkActionOrigin = 'model' | 'notes' | 'manual';

/** Status of a meeting's last extraction. */
export type ForkActionRunStatus = 'running' | 'done' | 'failed';

export interface ForkAction {
  id: string;
  meeting_id: string;
  task: string;
  /** Display name, or null when unknown. */
  owner: string | null;
  owner_is_me: boolean;
  /** `YYYY-MM-DD`, or null. */
  due: string | null;
  /** The original wording of the due date ("next Friday"), or null. */
  due_text: string | null;
  /** Seconds into the recording, or null. */
  at_seconds: number | null;
  done: boolean;
  done_at: string | null;
  origin: ForkActionOrigin;
  /** True once I changed it by hand. */
  edited: boolean;
}

export interface ForkDecision {
  id: string;
  meeting_id: string;
  decision: string;
  /** Seconds into the recording, or null. */
  at_seconds: number | null;
  origin: Exclude<ForkActionOrigin, 'notes'>;
  edited: boolean;
}

/** A meeting's last extraction. */
export interface ForkActionRun {
  status: ForkActionRunStatus;
  /** Plain-English reason when `failed`. */
  error: string | null;
  /** `provider:model`, or null. */
  model: string | null;
  started_at: string;
  finished_at: string | null;
}

/** An open action with the meeting it belongs to (the Rust struct flattens the action). */
export interface ForkOpenAction extends ForkAction {
  meeting_title: string;
  /** When the meeting started, RFC 3339. */
  meeting_started_at: string;
}

/** What `fork_actions_get` returns for one meeting. */
export interface ForkActionsView {
  actions: ForkAction[];
  decisions: ForkDecision[];
  run: ForkActionRun | null;
}

/** An action as I typed it. No `id` adds a new one. */
export interface ForkActionInput {
  id?: string | null;
  task: string;
  owner?: string | null;
  owner_is_me: boolean;
  due?: string | null;
  due_text?: string | null;
}

/** A decision as I typed it. No `id` adds a new one. */
export interface ForkDecisionInput {
  id?: string | null;
  decision: string;
}

/** `fork-actions` event payload. */
export interface ForkActionsEvent {
  meeting_id: string;
  status: ForkActionRunStatus | 'changed';
}

export const FORK_ACTIONS_EVENT = 'fork-actions';

// ------------------------------------------------------------ commands

export const forkActionsGet = (meetingId: string) =>
  invoke<ForkActionsView>('fork_actions_get', { meetingId });

export const forkActionsExtract = (meetingId: string) =>
  invoke<void>('fork_actions_extract', { meetingId });

export const forkActionsSaveAction = (meetingId: string, action: ForkActionInput) =>
  invoke<ForkAction>('fork_actions_save_action', { meetingId, action });

export const forkActionsSetDone = (id: string, done: boolean) =>
  invoke<ForkAction>('fork_actions_set_done', { id, done });

export const forkActionsDeleteAction = (id: string) =>
  invoke<void>('fork_actions_delete_action', { id });

export const forkActionsRestoreAction = (id: string) =>
  invoke<ForkAction>('fork_actions_restore_action', { id });

export const forkActionsSaveDecision = (meetingId: string, decision: ForkDecisionInput) =>
  invoke<ForkDecision>('fork_actions_save_decision', { meetingId, decision });

export const forkActionsDeleteDecision = (id: string) =>
  invoke<void>('fork_actions_delete_decision', { id });

export const forkActionsRestoreDecision = (id: string) =>
  invoke<ForkDecision>('fork_actions_restore_decision', { id });

export const forkActionsOpen = () => invoke<ForkOpenAction[]>('fork_actions_open');

/** True when I wrote notes on the meeting (F9). */
export async function forkMeetingHasNotes(meetingId: string): Promise<boolean> {
  const notes = await invoke<{ markdown: string } | null>('fork_notes_get', { meetingId });
  return Boolean(notes?.markdown.trim());
}

/** Undo for a deleted action: an extracted one is restored as it was; one I
 * added is saved again (at the end of the list). */
export async function forkUndoDeleteAction(action: ForkAction): Promise<void> {
  if (action.origin !== 'manual') {
    await forkActionsRestoreAction(action.id);
    return;
  }
  const again = await forkActionsSaveAction(action.meeting_id, {
    task: action.task,
    owner: action.owner,
    owner_is_me: action.owner_is_me,
    due: action.due,
    due_text: action.due_text,
  });
  if (action.done) await forkActionsSetDone(again.id, true);
}

/** Undo for a deleted decision, as for actions. */
export async function forkUndoDeleteDecision(decision: ForkDecision): Promise<void> {
  if (decision.origin !== 'manual') {
    await forkActionsRestoreDecision(decision.id);
    return;
  }
  await forkActionsSaveDecision(decision.meeting_id, { decision: decision.decision });
}

/** Calls `handler` with the payload of every `name` event for one meeting,
 * or for all when `meetingId` is null. Returns the clean-up for `useEffect`. */
function listenForMeeting<T extends { meeting_id: string }>(
  name: string,
  meetingId: string | null,
  handler: (payload: T) => void,
): () => void {
  let stopped = false;
  const unlisten: Promise<UnlistenFn> = listen<T>(name, event => {
    if (stopped) return;
    if (meetingId !== null && event.payload.meeting_id !== meetingId) return;
    handler(event.payload);
  });
  return () => {
    stopped = true;
    unlisten.then(stop => stop());
  };
}

/** Calls `handler` on every `fork-actions` event (for one meeting, or all
 * when `meetingId` is null). Returns the clean-up for `useEffect`. */
export function forkListenActions(
  meetingId: string | null,
  handler: (event: ForkActionsEvent) => void,
): () => void {
  return listenForMeeting(FORK_ACTIONS_EVENT, meetingId, handler);
}

/** Calls `handler` each time the meeting's files are written (`fork-export`):
 * after its summary completes and after an edit such as saving my notes, when
 * "Update files on edit" is on. Returns the clean-up for `useEffect`. */
export function forkListenMeetingExported(meetingId: string, handler: () => void): () => void {
  return listenForMeeting<{ meeting_id: string }>('fork-export', meetingId, () => handler());
}

// ------------------------------------------------------------- helpers

/** What the meeting page's section shows. */
export type ForkActionsSectionState = 'hidden' | 'never' | 'running' | 'failed' | 'empty' | 'items';

export function forkActionsSectionState(
  view: ForkActionsView | null,
  hasSummary: boolean,
  hasNotes: boolean,
): ForkActionsSectionState {
  const items = (view?.actions.length ?? 0) + (view?.decisions.length ?? 0);
  const run = view?.run ?? null;
  if (run?.status === 'running') return 'running';
  if (!run && items === 0 && !hasSummary && !hasNotes) return 'hidden';
  if (run?.status === 'failed') return 'failed';
  if (items > 0) return 'items';
  return run ? 'empty' : 'never';
}

function counted(n: number, one: string, many: string): string {
  return `${n} ${n === 1 ? one : many}`;
}

/** What screen readers are told as a run goes: while it runs, and how it
 * ended. Empty for the states no run leads to. */
export function forkActionsAnnouncement(
  state: ForkActionsSectionState,
  actions: number,
  decisions: number,
): string {
  switch (state) {
    case 'running':
      return 'Finding actions and decisions…';
    case 'failed':
      return "Couldn't extract actions.";
    case 'empty':
      return 'No actions or decisions found.';
    case 'items': {
      const found = [
        actions > 0 ? counted(actions, 'action', 'actions') : null,
        decisions > 0 ? counted(decisions, 'decision', 'decisions') : null,
      ].filter(Boolean);
      return found.length > 0 ? `Done: ${found.join(' and ')} listed.` : 'No actions or decisions found.';
    }
    default:
      return '';
  }
}

/** What screen readers are told when the section goes from `before` to `now`:
 * a run starting, and how it ended. `before` is null for the state the page
 * opened in, which is never announced; nor are hand edits. Null: say nothing. */
export function forkActionsAnnouncementOnChange(
  before: ForkActionsSectionState | null,
  now: ForkActionsSectionState,
  actions: number,
  decisions: number,
): string | null {
  if (before === null || before === now) return null;
  if (now === 'running' || before === 'running') return forkActionsAnnouncement(now, actions, decisions);
  return null;
}

/** Where focus goes when the item `id` is deleted from `ids` (in screen
 * order): the next item, else the previous one, else null (the caller's
 * "Add" button). */
export function forkFocusAfterDelete(ids: string[], id: string): string | null {
  const index = ids.indexOf(id);
  if (index === -1) return null;
  return ids[index + 1] ?? ids[index - 1] ?? null;
}

/** A `YYYY-MM-DD` date as a local calendar day, or null. */
export function forkParseDay(due: string): Date | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(due);
  if (!match) return null;
  const [, y, m, d] = match.map(Number);
  const day = new Date(y, m - 1, d);
  return day.getFullYear() === y && day.getMonth() === m - 1 && day.getDate() === d ? day : null;
}

function startOfDay(date: Date): Date {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate());
}

/** True when an open action's due date is before today. */
export function forkIsOverdue(action: Pick<ForkAction, 'due' | 'done'>, today: Date = new Date()): boolean {
  if (action.done || !action.due) return false;
  const day = forkParseDay(action.due);
  return day !== null && day < startOfDay(today);
}

/** How the due date is shown: "Today", "Tomorrow", "Fri 11 Dec" (with the
 * year when it is not this year), or the wording when there is no date. */
export function forkDueLabel(
  action: Pick<ForkAction, 'due' | 'due_text' | 'done'>,
  today: Date = new Date(),
  locale?: string,
): { text: string; overdue: boolean } | null {
  const day = action.due ? forkParseDay(action.due) : null;
  if (!day) {
    const wording = action.due_text?.trim();
    return wording ? { text: wording, overdue: false } : null;
  }
  const days = Math.round((day.getTime() - startOfDay(today).getTime()) / 86_400_000);
  const text =
    days === 0
      ? 'Today'
      : days === 1
        ? 'Tomorrow'
        : day.toLocaleDateString(locale, {
            weekday: 'short',
            day: 'numeric',
            month: 'short',
            ...(day.getFullYear() === today.getFullYear() ? {} : { year: 'numeric' }),
          });
  return { text, overdue: forkIsOverdue(action, today) };
}

/** A meeting's start as shown next to its actions ("4 Dec 2026"). */
export function forkMeetingDay(startedAt: string, locale?: string): string {
  const date = new Date(startedAt);
  if (Number.isNaN(date.getTime())) return '';
  return date.toLocaleDateString(locale, { day: 'numeric', month: 'short', year: 'numeric' });
}

function startTime(action: ForkOpenAction): number {
  const time = new Date(action.meeting_started_at).getTime();
  return Number.isNaN(time) ? 0 : time;
}

/** Dated first, soonest first; then undated; within each, newest meeting
 * first. Stable, so the stored order breaks the remaining ties. */
export function forkSortOpenActions(list: ForkOpenAction[]): ForkOpenAction[] {
  return [...list].sort((a, b) => {
    if (a.due && b.due && a.due !== b.due) return a.due < b.due ? -1 : 1;
    if (a.due && !b.due) return -1;
    if (!a.due && b.due) return 1;
    return startTime(b) - startTime(a);
  });
}

/** The Open actions page's two groups, each sorted. */
export function forkGroupOpenActions(list: ForkOpenAction[]): {
  mine: ForkOpenAction[];
  others: ForkOpenAction[];
} {
  const sorted = forkSortOpenActions(list);
  return {
    mine: sorted.filter(a => a.owner_is_me),
    others: sorted.filter(a => !a.owner_is_me),
  };
}

/** `[mm:ss]` or `[h:mm:ss]` for a time in the recording. */
export function forkClock(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = String(total % 60).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${String(m).padStart(2, '0')}:${s}`;
}

// ------------------------------------------------ jump to the transcript

/** The transcript line a time points at: the last line starting before the
 * end of that second, or the first line when the time is before them all. */
export function forkLineAt(segments: { id: string; timestamp: number }[], seconds: number): string | null {
  let best: { id: string; timestamp: number } | null = null;
  let first: { id: string; timestamp: number } | null = null;
  for (const segment of segments) {
    if (!Number.isFinite(segment.timestamp)) continue;
    if (!first || segment.timestamp < first.timestamp) first = segment;
    if (segment.timestamp < seconds + 1 && (!best || segment.timestamp > best.timestamp)) best = segment;
  }
  return (best ?? first)?.id ?? null;
}

/** True when the line for `seconds` may be in a page not loaded yet. */
export function forkNeedsMoreLines(
  segments: { timestamp: number }[],
  seconds: number,
  hasMore: boolean,
): boolean {
  if (!hasMore) return false;
  const last = segments.reduce((max, s) => (Number.isFinite(s.timestamp) ? Math.max(max, s.timestamp) : max), -Infinity);
  return last < seconds + 1;
}

let wantedJump: { meetingId: string; seconds: number } | null = null;
const jumpListeners = new Set<() => void>();

/** Ask the meeting page to show the transcript at this time. Call before
 * opening the meeting, or while it is open. */
export function forkJumpToTranscript(meetingId: string, seconds: number) {
  wantedJump = { meetingId, seconds };
  jumpListeners.forEach(listener => listener());
}

function subscribeJump(listener: () => void) {
  jumpListeners.add(listener);
  return () => {
    jumpListeners.delete(listener);
  };
}

/** Turns a time from [`forkJumpToTranscript`] into a transcript line, loading
 * more of the transcript first if needed, and hands it to the transcript
 * view's focus (`useForkFocusLine`). Mounted once on the meeting page. */
export function useForkTranscriptJump({
  meetingId,
  segments,
  hasMore,
  isLoadingMore,
  onLoadMore,
  onJump,
}: {
  meetingId: string;
  segments: { id: string; timestamp: number }[];
  hasMore: boolean;
  isLoadingMore: boolean;
  onLoadMore?: () => void;
  /** Called as the jump happens (to show the transcript pane). */
  onJump?: () => void;
}) {
  const jump = useSyncExternalStore(subscribeJump, () => wantedJump, () => null);
  useEffect(() => {
    if (!jump || jump.meetingId !== meetingId || segments.length === 0) return;
    if (forkNeedsMoreLines(segments, jump.seconds, hasMore)) {
      if (!isLoadingMore) onLoadMore?.();
      return;
    }
    wantedJump = null;
    const line = forkLineAt(segments, jump.seconds);
    if (!line) return;
    onJump?.();
    forkFocusLine(line);
  }, [jump, meetingId, segments, hasMore, isLoadingMore, onLoadMore, onJump]);
}
