// FORK: F12 - upcoming meetings and prep. These interfaces mirror the Rust
// types in src-tauri/src/fork/upcoming/{service,people,settings}.rs by hand:
// keep the field names identical (snake_case). Below them: the invoke
// wrappers and pure helpers for the screens (day groups, times, wording).

import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { forkMeetingDay, type ForkListedAction } from '@/lib/forkActions';

/** Why an earlier meeting was matched, strongest first. */
export type ForkMatchReason = 'same series' | 'shared attendees' | 'similar title';

export interface ForkUpcomingRow {
  /** `<account>|<event id>`. */
  key: string;
  title: string;
  /** RFC 3339. */
  start: string;
  end: string;
  /** Other attendees (not me). */
  attendee_count: number;
  met_before: boolean;
  no_record: boolean;
  /** `https:` call link, or null. */
  conference_url: string | null;
}

export interface ForkUpcoming {
  /** False when no calendar is connected: the section is not shown. */
  connected: boolean;
  events: ForkUpcomingRow[];
  /** When the shown events were fetched, or null if never. */
  fetched_at: string | null;
  /** The list may be out of date. */
  stale: boolean;
}

export interface ForkPersonSeen {
  key: string;
  name: string | null;
  email: string | null;
  is_me: boolean;
  met_count: number;
  last_met: string | null;
}

export interface ForkLastMeeting {
  meeting_id: string;
  title: string;
  started_at: string;
  summary_markdown: string | null;
  reason: ForkMatchReason;
}

export interface ForkEarlierMeeting {
  meeting_id: string;
  title: string;
  started_at: string;
  first_line: string | null;
  reason: ForkMatchReason;
}

export interface ForkUpcomingDetail {
  key: string;
  title: string;
  start: string;
  end: string;
  duration_minutes: number;
  organiser: ForkPersonSeen | null;
  attendees: ForkPersonSeen[];
  /** Plain text: render as text, never as HTML. */
  description: string | null;
  conference_url: string | null;
  no_record: boolean;
  last_meeting: ForkLastMeeting | null;
  actions_mine: ForkListedAction[];
  actions_theirs: ForkListedAction[];
  earlier: ForkEarlierMeeting[];
}

export interface ForkPersonRow {
  key: string;
  name: string | null;
  email: string | null;
  meetings: number;
  last_met: string;
}

export interface ForkPersonMeeting {
  meeting_id: string;
  title: string;
  started_at: string;
}

export interface ForkPersonDetail {
  person: ForkPersonRow;
  meetings: ForkPersonMeeting[];
  actions_mine: ForkListedAction[];
  actions_theirs: ForkListedAction[];
}

export interface ForkUpcomingSettings {
  hide_internal: boolean;
}

export const FORK_UPCOMING_EVENT = 'fork-upcoming';
/** The list is reloaded this often while the window is visible. */
export const FORK_UPCOMING_POLL_MS = 5 * 60 * 1000;
/** Attendees listed on the prep page before "and N more". */
export const FORK_ATTENDEES_SHOWN = 30;

// ------------------------------------------------------------ commands

export const forkUpcomingList = (refresh: boolean) => invoke<ForkUpcoming>('fork_upcoming_list', { refresh });

export const forkUpcomingGet = (eventKey: string) => invoke<ForkUpcomingDetail>('fork_upcoming_get', { eventKey });

export const forkUpcomingGetSettings = () => invoke<ForkUpcomingSettings>('fork_upcoming_get_settings');

export const forkUpcomingSetSettings = (settings: ForkUpcomingSettings) =>
  invoke<ForkUpcomingSettings>('fork_upcoming_set_settings', { settings });

export const forkPeopleList = () => invoke<ForkPersonRow[]>('fork_people_list');

export const forkPeopleGet = (personKey: string) => invoke<ForkPersonDetail>('fork_people_get', { personKey });

/** True only for a well-formed `https:` link with no user name or password
 * (the Rust side already checks the call host; this is a second guard). */
export function forkIsHttpsUrl(url: string): boolean {
  if (!url || url !== url.trim()) return false;
  try {
    const parsed = new URL(url);
    return parsed.protocol === 'https:' && !parsed.username && !parsed.password;
  } catch {
    return false;
  }
}

/** Opens an `https:` link in the browser, the way the rest of the app opens
 * external links. Anything else is refused before it reaches the opener. */
export const forkOpenExternal = async (url: string): Promise<void> => {
  if (!forkIsHttpsUrl(url)) throw new Error('Only https links can be opened.');
  await invoke<void>('open_external_url', { url });
};

/** Calls `handler` on every `fork-upcoming` event. Returns the clean-up for `useEffect`. */
export function forkListenUpcoming(handler: () => void): () => void {
  let stopped = false;
  const unlisten: Promise<UnlistenFn> = listen(FORK_UPCOMING_EVENT, () => {
    if (!stopped) handler();
  });
  return () => {
    stopped = true;
    unlisten.then(stop => stop());
  };
}

// ------------------------------------------------------------- helpers

export const forkUpcomingHref = (key: string) => `/upcoming?key=${encodeURIComponent(key)}`;
export const forkPersonHref = (key: string) => `/people?key=${encodeURIComponent(key)}`;

function startOfDay(date: Date): Date {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate());
}

/** Whole local days from `today` to `date`. */
function daysFrom(today: Date, date: Date): number {
  return Math.round((startOfDay(date).getTime() - startOfDay(today).getTime()) / 86_400_000);
}

/** Only the rows that start today by this Mac's clock and have not ended, or
 * started on an earlier day and are still running: the Meetings page shows
 * today's meetings only (UI-1). An out-of-date calendar copy can hold earlier
 * days' events; those are never listed. */
export function forkTodayOnly(rows: ForkUpcomingRow[], now: Date = new Date()): ForkUpcomingRow[] {
  return rows.filter(
    row => daysFrom(now, new Date(row.start)) <= 0 && new Date(row.end).getTime() > now.getTime(),
  );
}

/** "14:05" in local time. */
export function forkClockTime(date: Date): string {
  return `${String(date.getHours()).padStart(2, '0')}:${String(date.getMinutes()).padStart(2, '0')}`;
}

/** "14:00–14:30" in local time. */
export function forkTimeRange(start: string, end: string): string {
  return `${forkClockTime(new Date(start))}–${forkClockTime(new Date(end))}`;
}

/** "45 min", "1 hour", "1 hour 30 min", "2 hours". */
export function forkDuration(minutes: number): string {
  const total = Math.max(0, Math.round(minutes));
  const hours = Math.floor(total / 60);
  const rest = total % 60;
  if (hours === 0) return `${rest} min`;
  const h = `${hours} ${hours === 1 ? 'hour' : 'hours'}`;
  return rest === 0 ? h : `${h} ${rest} min`;
}

/** "Just me", "1 person", "5 people" (other attendees). */
export function forkPeopleCount(count: number): string {
  if (count <= 0) return 'Just me';
  return count === 1 ? '1 person' : `${count} people`;
}

/** "First meeting", "Met once, last on 4 Dec 2026", "Met 3 times, last on 4 Dec 2026". */
export function forkMetText(count: number, lastMet: string | null, locale?: string): string {
  if (count <= 0) return 'First meeting';
  const times = count === 1 ? 'Met once' : `Met ${count} times`;
  const day = lastMet ? forkMeetingDay(lastMet, locale) : '';
  return day ? `${times}, last on ${day}` : times;
}

/** The first `max` items and how many more there are. */
export function forkCapList<T>(items: T[], max: number = FORK_ATTENDEES_SHOWN): { shown: T[]; more: number } {
  return { shown: items.slice(0, max), more: Math.max(0, items.length - max) };
}

/** How a person is named on screen. */
export function forkPersonLabel(person: { name: string | null; email: string | null; key: string }): string {
  return person.name?.trim() || person.email?.trim() || person.key.replace(/^name:/, '');
}

/** People whose name or email contains the text (any case). */
export function forkFilterPeople(rows: ForkPersonRow[], text: string): ForkPersonRow[] {
  const wanted = text.trim().toLowerCase();
  if (!wanted) return rows;
  return rows.filter(
    row => (row.name ?? '').toLowerCase().includes(wanted) || (row.email ?? '').toLowerCase().includes(wanted),
  );
}

/** The out-of-date note under the Upcoming heading. The time alone when
 * the calendar was read today, else "yesterday 14:05" or "Thu 3 Dec, 14:05". */
export function forkStaleNote(fetchedAt: string | null, now: Date = new Date(), locale?: string): string {
  if (!fetchedAt) return 'Your calendar could not be read just now.';
  const fetched = new Date(fetchedAt);
  const time = forkClockTime(fetched);
  const days = daysFrom(fetched, now);
  const when =
    days <= 0
      ? time
      : days === 1
        ? `yesterday ${time}`
        : `${fetched.toLocaleDateString(locale, {
            weekday: 'short',
            day: 'numeric',
            month: 'short',
            ...(fetched.getFullYear() === now.getFullYear() ? {} : { year: 'numeric' }),
          })}, ${time}`;
  return `Showing your calendar as of ${when} – it may be out of date.`;
}

/** A label for why a meeting was matched. */
export function forkReasonLabel(reason: ForkMatchReason): string {
  switch (reason) {
    case 'same series':
      return 'Same series';
    case 'shared attendees':
      return 'Shared attendees';
    default:
      return 'Similar title';
  }
}

/** "10 Dec" for a short heading. */
export function forkMeetingDayShort(startedAt: string, locale?: string): string {
  const date = new Date(startedAt);
  return Number.isNaN(date.getTime()) ? '' : date.toLocaleDateString(locale, { day: 'numeric', month: 'short' });
}

/** Whether auto-record will pick this event up: "will auto-record", "won't
 * record", or '' when auto-record is off or the event has no call link (it
 * starts from the call app, so an event without a link says nothing). */
export function forkWillRecord(
  row: Pick<ForkUpcomingRow, 'no_record' | 'conference_url'>,
  autoRecordOn: boolean,
  skipped: boolean,
): string {
  if (!autoRecordOn) return '';
  if (row.no_record || skipped) return "won't record";
  return row.conference_url ? 'will auto-record' : '';
}
