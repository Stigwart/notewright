// FORK: F10 - action items and decisions as data. AM-1: a meeting's are read
// from its summary. Redesign phase 3 (RD-1): actions are one database; the
// ones I type belong to no meeting, and each has a status, an owner, a due
// date and notes that I can change. These interfaces mirror
// the Rust types in src-tauri/src/fork/actions/model.rs by hand: keep the
// field names identical (snake_case). Below them: the invoke wrappers, pure
// helpers for the screens, and the "jump to the transcript" signal.

import { useEffect, useSyncExternalStore } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { forkFocusLine } from '@/hooks/useForkFocusLine';

/** Where an item came from. `summary` since AM-1; the others are items from
 * before it, kept until their meeting's summary is next written. */
export type ForkActionOrigin = 'summary' | 'model' | 'notes' | 'manual';

/** How the last read of a meeting's summary went. */
export type ForkActionRunStatus = 'done' | 'failed';

/** RD-4: where an action stands. `waiting` is "Waiting on others". */
export type ForkActionStatus = 'todo' | 'doing' | 'waiting' | 'done';

/** Where an action came from: a meeting's summary, my voice, or typed. */
export type ForkActionSource = 'meeting' | 'voice' | 'added';

export interface ForkAction {
  id: string;
  /** Null for an action I added myself: it belongs to no meeting. */
  meeting_id: string | null;
  task: string;
  /** Display name, or null when unknown. */
  owner: string | null;
  owner_is_me: boolean;
  /** The owner in People (`fork_people`), when known. */
  person_id: string | null;
  /** `YYYY-MM-DD`, or null. */
  due: string | null;
  /** The original wording of the due date ("next Friday"), or null. */
  due_text: string | null;
  /** Seconds into the recording, or null. */
  at_seconds: number | null;
  done: boolean;
  done_at: string | null;
  status: ForkActionStatus;
  /** My notes on the action, or null. */
  notes: string | null;
  source: ForkActionSource;
  origin: ForkActionOrigin;
  /** True for an item changed by hand before AM-1. */
  edited: boolean;
  /** RD-33: the summary named no owner and nothing could tell whose it is,
   * so it was given to me: worth a look. */
  owner_check: boolean;
  created_at: string;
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

/** The last read of a meeting's summary. */
export interface ForkActionRun {
  status: ForkActionRunStatus;
  /** Plain-English reason when `failed`. */
  error: string | null;
  /** `provider:model`, or null. */
  model: string | null;
  started_at: string;
  finished_at: string | null;
}

/** An action with its meeting, if it has one, and its owner's name in People
 * (the Rust struct flattens the action). */
export interface ForkListedAction extends ForkAction {
  meeting_title: string | null;
  /** When the meeting started, RFC 3339. */
  meeting_started_at: string | null;
  person_name: string | null;
  /** The series it is in: its meeting's, or the one I put my own action in. */
  series_key: string | null;
  series_name: string | null;
}

/** RD-11: what "Replace with new" would change in a meeting's actions. */
export interface ForkActionChanges {
  added: string[];
  removed: string[];
  reworded: { from: string; to: string }[];
}

/** What `fork_actions_get` returns for one meeting. */
export interface ForkActionsView {
  actions: ForkAction[];
  decisions: ForkDecision[];
  run: ForkActionRun | null;
  /** Set while a changed summary waits for "Replace with new" or "Keep current". */
  pending: ForkActionChanges | null;
}

/** `fork-actions` event payload. `meeting_id` is null for an action of my own. */
export interface ForkActionsEvent {
  meeting_id: string | null;
  status: ForkActionRunStatus | 'changed';
}

/** A person I can give an action to (`fork_people`). */
export interface ForkSavedPerson {
  id: string;
  key: string;
  name: string | null;
  email: string | null;
}

/** Who an action is given to in `fork_actions_change`. */
export type ForkOwnerChoice = { kind: 'me' } | { kind: 'person'; id: string } | { kind: 'none' };

/** What the drawer changes; a field left out stays as it is. */
export interface ForkActionChange {
  /** Only for an action of my own: a meeting's wording is its summary's. */
  task?: string;
  status?: ForkActionStatus;
  owner?: ForkOwnerChoice;
  /** `YYYY-MM-DD`; empty clears the due date. */
  due?: string;
  /** Empty clears the notes. */
  notes?: string;
  /** RD-34: a series key for an action of my own; '' takes it out. */
  series?: string;
}

export const FORK_ACTIONS_EVENT = 'fork-actions';

// ------------------------------------------------------------ commands

export const forkActionsGet = (meetingId: string) =>
  invoke<ForkActionsView>('fork_actions_get', { meetingId });

export const forkActionsSetDone = (id: string, done: boolean) =>
  invoke<ForkAction>('fork_actions_set_done', { id, done });

export const forkActionsOpen = () => invoke<ForkListedAction[]>('fork_actions_open');

/** Every action, done or not, from meetings and my own. */
export const forkActionsAll = () => invoke<ForkListedAction[]>('fork_actions_all');

export const forkActionsChange = (id: string, change: ForkActionChange) =>
  invoke<ForkListedAction>('fork_actions_change', { id, change });

/** RD-26: adds an action of my own from one typed line ("Ed to send the deck
 * by Friday"); the owner and the date are read from it. */
export const forkActionsAdd = (text: string, status?: ForkActionStatus, personId?: string) =>
  invoke<ForkListedAction>('fork_actions_add', { text, status: status ?? null, personId: personId ?? null });

/** RD-27: a meeting's action is hidden, one of my own is removed. */
export const forkActionsDelete = (id: string) => invoke<void>('fork_actions_delete', { id });

/** RD-11: my answer to the "Summary updated" banner. */
export const forkActionsResolve = (meetingId: string, replace: boolean) =>
  invoke<ForkActionsView>('fork_actions_resolve', { meetingId, replace });

/** "Rebuild actions": reads the meeting's summary again. */
export const forkActionsReread = (meetingId: string) =>
  invoke<ForkActionsView>('fork_actions_reread', { meetingId });

export const forkPeopleSaved = () => invoke<ForkSavedPerson[]>('fork_people_saved');

/** Calls `handler` with the payload of every `name` event for one meeting,
 * or for all when `meetingId` is null. Returns the clean-up for `useEffect`. */
function listenForMeeting<T extends { meeting_id: string | null }>(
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
export type ForkActionsSectionState = 'hidden' | 'failed' | 'empty' | 'items';

export function forkActionsSectionState(view: ForkActionsView | null, hasSummary: boolean): ForkActionsSectionState {
  const items = (view?.actions.length ?? 0) + (view?.decisions.length ?? 0);
  if (items > 0 || view?.pending) return 'items';
  const run = view?.run ?? null;
  if (!run || !hasSummary) return 'hidden';
  return run.status === 'failed' ? 'failed' : 'empty';
}

function counted(n: number, one: string, many: string): string {
  return `${n} ${n === 1 ? one : many}`;
}

/** What screen readers are told when the list has followed a new summary. */
export function forkActionsAnnouncement(state: ForkActionsSectionState, actions: number, decisions: number): string {
  switch (state) {
    case 'failed':
      return "Couldn't read the actions from this summary.";
    case 'empty':
      return 'No actions or decisions in this summary.';
    case 'items': {
      const found = [
        actions > 0 ? counted(actions, 'action', 'actions') : null,
        decisions > 0 ? counted(decisions, 'decision', 'decisions') : null,
      ].filter(Boolean);
      return `${found.join(' and ')} listed.`;
    }
    default:
      return '';
  }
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
export function forkMeetingDay(startedAt: string | null, locale?: string): string {
  if (!startedAt) return '';
  const date = new Date(startedAt);
  if (Number.isNaN(date.getTime())) return '';
  return date.toLocaleDateString(locale, { day: 'numeric', month: 'short', year: 'numeric' });
}

/** When the action's meeting started, or for one of my own when I added it. */
function startTime(action: ForkListedAction): number {
  const time = new Date(action.meeting_started_at ?? action.created_at).getTime();
  return Number.isNaN(time) ? 0 : time;
}

/** Dated first, soonest first; then undated; within each, newest meeting
 * first. Stable, so the stored order breaks the remaining ties. */
export function forkSortOpenActions(list: ForkListedAction[]): ForkListedAction[] {
  return [...list].sort((a, b) => {
    if (a.due && b.due && a.due !== b.due) return a.due < b.due ? -1 : 1;
    if (a.due && !b.due) return -1;
    if (!a.due && b.due) return 1;
    return startTime(b) - startTime(a);
  });
}

/** RD-4: true when I am waiting for someone: the status says so, or the
 * action is another person's. */
export function forkIsWaiting(action: Pick<ForkAction, 'status' | 'owner' | 'owner_is_me'>): boolean {
  return action.status === 'waiting' || (!action.owner_is_me && !!action.owner?.trim());
}

/** Today's two groups, each sorted: mine to do (with the ones nobody owns),
 * and the ones I am waiting on. */
export function forkGroupOpenActions(list: ForkListedAction[]): {
  mine: ForkListedAction[];
  others: ForkListedAction[];
} {
  const sorted = forkSortOpenActions(list);
  return {
    mine: sorted.filter(a => !forkIsWaiting(a)),
    others: sorted.filter(forkIsWaiting),
  };
}

// ------------------------------------------- All actions (S05, S06, S07)

/** An action's meeting as the meeting helpers take it; empty for one of my own. */
export const forkActionMeeting = (action: Pick<ForkListedAction, 'meeting_id' | 'meeting_title'>) => ({
  id: action.meeting_id ?? '',
  title: action.meeting_title ?? '',
});

export const FORK_STATUSES: { value: ForkActionStatus; label: string }[] = [
  { value: 'todo', label: 'To do' },
  { value: 'doing', label: 'In progress' },
  { value: 'waiting', label: 'Waiting on others' },
  { value: 'done', label: 'Done' },
];

export const forkStatusLabel = (status: ForkActionStatus) =>
  FORK_STATUSES.find(s => s.value === status)?.label ?? 'To do';

/** The owner as shown: "Me", their name in People, the summary's wording, or "". */
export function forkOwnerName(action: Pick<ForkListedAction, 'owner' | 'owner_is_me' | 'person_name'>): string {
  if (action.owner_is_me) return 'Me';
  return action.person_name?.trim() || action.owner?.trim() || '';
}

/** What groups an owner's actions: me, a person in People, or a typed name. */
export function forkOwnerKey(action: Pick<ForkListedAction, 'owner' | 'owner_is_me' | 'person_id' | 'person_name'>): string {
  if (action.owner_is_me) return 'me';
  if (action.person_id) return `person:${action.person_id}`;
  const name = forkOwnerName(action).toLowerCase();
  return name ? `name:${name}` : 'none';
}

/** The owners in a list, me first, then by name; "No owner" is not one. */
export function forkOwnersIn(list: ForkListedAction[]): { key: string; name: string }[] {
  const found = new Map<string, string>();
  for (const action of list) {
    const key = forkOwnerKey(action);
    if (key !== 'none' && !found.has(key)) found.set(key, forkOwnerName(action));
  }
  return [...found.entries()]
    .map(([key, name]) => ({ key, name }))
    .sort((a, b) => (a.key === 'me' ? -1 : b.key === 'me' ? 1 : a.name.localeCompare(b.name)));
}

/** Where an action came from, as the lists show it. */
export function forkSourceLabel(
  action: Pick<ForkListedAction, 'source' | 'meeting_id' | 'meeting_title' | 'meeting_started_at'>,
  meetingName: (meeting: { id: string; title: string }) => string,
  locale?: string,
): string {
  if (action.meeting_id) {
    const name = meetingName(forkActionMeeting(action));
    const day = forkMeetingDay(action.meeting_started_at, locale);
    return day ? `${name} · ${day}` : name;
  }
  return action.source === 'voice' ? 'Voice' : 'Added';
}

const DONE_SHOWN_DAYS = 7;

/** RD-14: a done action stays in view for 7 days after it was ticked. */
export function forkDoneRecently(action: Pick<ForkAction, 'done' | 'done_at'>, now: Date = new Date()): boolean {
  if (!action.done) return false;
  const at = action.done_at ? new Date(action.done_at).getTime() : NaN;
  return Number.isNaN(at) || now.getTime() - at < DONE_SHOWN_DAYS * 86_400_000;
}

export type ForkDueGroup = 'overdue' | 'week' | 'later' | 'none' | 'done';

export const FORK_DUE_GROUPS: { value: ForkDueGroup; label: string }[] = [
  { value: 'overdue', label: 'Overdue' },
  { value: 'week', label: 'This week' },
  { value: 'later', label: 'Later' },
  { value: 'none', label: 'No date' },
  { value: 'done', label: 'Done' },
];

/** The list's group for an action: "This week" runs from today to Sunday. */
export function forkDueGroup(action: Pick<ForkAction, 'due' | 'done'>, today: Date = new Date()): ForkDueGroup {
  if (action.done) return 'done';
  const day = action.due ? forkParseDay(action.due) : null;
  if (!day) return 'none';
  const start = startOfDay(today);
  if (day < start) return 'overdue';
  const toSunday = (7 - start.getDay()) % 7;
  const sunday = new Date(start.getFullYear(), start.getMonth(), start.getDate() + toSunday);
  return day <= sunday ? 'week' : 'later';
}

export interface ForkActionGroup {
  key: string;
  label: string;
  actions: ForkListedAction[];
}

/** S05: Overdue, This week, Later, No date, then Done; empty groups left out. */
export function forkGroupByDue(list: ForkListedAction[], today: Date = new Date()): ForkActionGroup[] {
  const sorted = forkSortOpenActions(list);
  return FORK_DUE_GROUPS.map(group => ({
    key: group.value,
    label: group.label,
    actions: sorted.filter(action => forkDueGroup(action, today) === group.value),
  })).filter(group => group.actions.length > 0);
}

/** Grouped by owner: me first, then people by name, then "No owner". */
export function forkGroupByOwner(list: ForkListedAction[]): ForkActionGroup[] {
  const sorted = forkSortOpenActions(list);
  const groups = forkOwnersIn(sorted).map(owner => ({
    key: owner.key,
    label: owner.name,
    actions: sorted.filter(action => forkOwnerKey(action) === owner.key),
  }));
  const nobody = sorted.filter(action => forkOwnerKey(action) === 'none');
  return nobody.length > 0 ? [...groups, { key: 'none', label: 'No owner', actions: nobody }] : groups;
}

/** Grouped by series, by name, then "No series". */
export function forkGroupBySeries(list: ForkListedAction[]): ForkActionGroup[] {
  const sorted = forkSortOpenActions(list);
  const names = new Map<string, string>();
  for (const action of sorted) if (action.series_key) names.set(action.series_key, action.series_name ?? 'Untitled series');
  const groups = [...names.entries()]
    .sort((a, b) => a[1].localeCompare(b[1]))
    .map(([key, label]) => ({ key, label, actions: sorted.filter(action => action.series_key === key) }));
  const none = sorted.filter(action => !action.series_key);
  return none.length > 0 ? [...groups, { key: 'none', label: 'No series', actions: none }] : groups;
}

/** S06: the board's four columns, always all shown. */
export function forkBoardByStatus(list: ForkListedAction[]): ForkActionGroup[] {
  const sorted = forkSortOpenActions(list);
  return FORK_STATUSES.map(status => ({
    key: status.value,
    label: status.value === 'done' ? 'Done this week' : status.label,
    actions: sorted.filter(action => action.status === status.value),
  }));
}

/** The actions a view shows: one owner's or everyone's, with the done ones
 * left out, or kept for 7 days (RD-14) unless `allDone`. */
export function forkShownActions(
  list: ForkListedAction[],
  { owner, hideDone, allDone = false }: { owner: string; hideDone: boolean; allDone?: boolean },
  now: Date = new Date(),
): ForkListedAction[] {
  return list.filter(action => {
    if (owner && forkOwnerKey(action) !== owner) return false;
    if (!action.done) return true;
    return !hideDone && (allDone || forkDoneRecently(action, now));
  });
}

/** How the "Summary updated" banner sums up what would change. */
export function forkChangesText(changes: ForkActionChanges): string {
  const parts = [
    changes.added.length > 0 ? `${changes.added.length} new` : null,
    changes.removed.length > 0 ? `${changes.removed.length} removed` : null,
    changes.reworded.length > 0 ? `${changes.reworded.length} reworded` : null,
  ].filter(Boolean);
  return parts.join(', ');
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
