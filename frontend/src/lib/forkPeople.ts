// FORK: redesign phase 5 (S09, S10, S11) - People and series. These
// interfaces mirror the Rust types in src-tauri/src/fork/people/{store,service}.rs
// and src-tauri/src/fork/series/{store,commands}.rs by hand: keep the field
// names identical (snake_case). Below them: the invoke wrappers and pure
// helpers for the screens.

import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { forkMeetingDay, type ForkListedAction } from '@/lib/forkActions';
import type { ForkListedPerson, ForkMeetingRow } from '@/lib/forkMeetings';
import type { ForkUpcomingRow } from '@/lib/forkUpcoming';

export interface ForkPersonCard {
  id: string;
  /** Their email, or `name:<name>` for someone known by name only. */
  key: string;
  name: string | null;
  email: string | null;
  notes: string | null;
  pinned: boolean;
  pin_position: number | null;
  /** `calendar`: met through the calendar. `manual`: added by hand. */
  origin: 'calendar' | 'manual';
  /** Their email's domain, standing in for a company (RD-36). */
  domain: string | null;
  /** Recorded meetings they were in. */
  meetings: number;
  last_met: string | null;
  /** Open actions given to them. */
  open_actions: number;
  /** When the next calendar event with them starts, or null. */
  next_meeting: string | null;
}

export interface ForkPersonPage extends ForkPersonCard {
  /** The recorded meetings they were in, newest first. */
  recorded: ForkMeetingRow[];
  /** Every action given to them, open and done. */
  actions: ForkListedAction[];
}

export interface ForkPersonChange {
  name?: string;
  /** '' clears the email. */
  email?: string;
  /** '' clears the notes. */
  notes?: string;
  pinned?: boolean;
}

export interface ForkSeriesRow {
  key: string;
  /** My name for it, else the calendar's title. */
  name: string;
  /** The calendar's title, when I renamed it. */
  title: string | null;
  renamed: boolean;
  pinned: boolean;
  pin_position: number | null;
  /** Recorded meetings in it. */
  meetings: number;
}

export interface ForkSeriesDecision {
  decision: string;
  meeting_id: string;
  started_at: string | null;
}

export interface ForkSeriesDetail extends ForkSeriesRow {
  /** "Tuesdays 09:00", when its meetings keep to one. */
  schedule: string | null;
  people: ForkListedPerson[];
  recorded: ForkMeetingRow[];
  actions: ForkListedAction[];
  decisions: ForkSeriesDecision[];
}

/** Sent when people, series or their pins change. */
export const FORK_DIRECTORY_EVENT = 'fork-directory';

// ------------------------------------------------------------ commands

export const forkPeopleCards = () => invoke<ForkPersonCard[]>('fork_people_cards');
export const forkPersonGet = (personId: string) => invoke<ForkPersonPage>('fork_person_get', { personId });
export const forkPersonUpdate = (personId: string, change: ForkPersonChange) =>
  invoke<void>('fork_person_update', { personId, change });
export const forkPersonDelete = (personId: string) => invoke<void>('fork_person_delete', { personId });

export const forkSeriesList = () => invoke<ForkSeriesRow[]>('fork_series_list');
export const forkSeriesGet = (seriesKey: string) => invoke<ForkSeriesDetail>('fork_series_get', { seriesKey });
export const forkSeriesUpdate = (seriesKey: string, change: { name?: string; pinned?: boolean }) =>
  invoke<ForkSeriesRow>('fork_series_update', { seriesKey, name: change.name ?? null, pinned: change.pinned ?? null });
export const forkPinsReorder = (kind: 'series' | 'people', ids: string[]) => invoke<void>('fork_pins_reorder', { kind, ids });

/** Calls `handler` when people, series or pins change. Returns the clean-up for `useEffect`. */
export function forkListenDirectory(handler: () => void): () => void {
  let stopped = false;
  const unlisten: Promise<UnlistenFn> = listen(FORK_DIRECTORY_EVENT, () => {
    if (!stopped) handler();
  });
  return () => {
    stopped = true;
    unlisten.then(stop => stop());
  };
}

// ------------------------------------------------------------- helpers

export const forkPersonHref = (id: string) => `/people?id=${encodeURIComponent(id)}`;
export const forkSeriesHref = (key: string) => `/series?key=${encodeURIComponent(key)}`;

/** People whose name, email or domain contains the text (any case). */
export function forkFilterPeople<T extends Pick<ForkPersonCard, 'name' | 'email'>>(rows: T[], text: string): T[] {
  const wanted = text.trim().toLowerCase();
  if (!wanted) return rows;
  return rows.filter(
    row => (row.name ?? '').toLowerCase().includes(wanted) || (row.email ?? '').toLowerCase().includes(wanted),
  );
}

/** "3 open", or '' when there are none. */
export const forkOpenText = (count: number) => (count > 0 ? `${count} open` : '');

/** Under a person's name: "ed@x.com · x.com · met 7 times, last on 15 Dec 2026". */
export function forkPersonLine(person: Pick<ForkPersonCard, 'email' | 'domain' | 'meetings' | 'last_met' | 'origin'>, locale?: string): string {
  const day = person.last_met ? forkMeetingDay(person.last_met, locale) : '';
  const met =
    person.meetings <= 0
      ? person.origin === 'manual'
        ? 'added by you'
        : 'not met in a recording yet'
      : `met ${person.meetings === 1 ? 'once' : `${person.meetings} times`}${day ? `, last on ${day}` : ''}`;
  return [person.email, person.domain, met].filter(Boolean).join(' · ');
}

/** The pinned ones, in the order I dragged them into (new pins last). */
export function forkPinned<T extends { pinned: boolean; pin_position: number | null }>(rows: T[]): T[] {
  return rows
    .filter(row => row.pinned)
    .sort((a, b) => (a.pin_position ?? Number.MAX_SAFE_INTEGER) - (b.pin_position ?? Number.MAX_SAFE_INTEGER));
}

/** `ids` with `moved` taken out and put where `target` is. */
export function forkMoved(ids: string[], moved: string, target: string): string[] {
  const from = ids.indexOf(moved);
  const to = ids.indexOf(target);
  if (from < 0 || to < 0 || from === to) return ids;
  const next = ids.filter(id => id !== moved);
  next.splice(to, 0, moved);
  return next;
}

const SERIES_TINTS = ['#7FA3BF', '#8FA67D', '#CFB877', '#C79A8F'] as const;

/** A series' dot colour: the same every time for the same series. */
export function forkSeriesTint(key: string): string {
  let sum = 0;
  for (let i = 0; i < key.length; i++) sum = (sum * 31 + key.charCodeAt(i)) >>> 0;
  return SERIES_TINTS[sum % SERIES_TINTS.length];
}

const upcoming = (rows: ForkUpcomingRow[], now: Date) => rows.filter(row => new Date(row.end).getTime() > now.getTime());

/** The next calendar event of a series, from the list Today shows (7 days). */
export function forkNextInSeries(rows: ForkUpcomingRow[], seriesKey: string, now: Date = new Date()): ForkUpcomingRow | null {
  return upcoming(rows, now).find(row => row.series_key === seriesKey) ?? null;
}

/** The next calendar event with a person, from the list Today shows (7 days). */
export function forkNextWith(rows: ForkUpcomingRow[], personKey: string, now: Date = new Date()): ForkUpcomingRow | null {
  return upcoming(rows, now).find(row => row.attendee_keys.includes(personKey)) ?? null;
}

/** "with Ed Brooks", "with Ed Brooks and Maya Chen", "with Ed Brooks +3". */
export function forkWithText(people: ForkListedPerson[]): string {
  const names = people.map(person => person.name).filter(Boolean);
  if (names.length === 0) return '';
  if (names.length <= 2) return `with ${names.join(' and ')}`;
  return `with ${names[0]} +${names.length - 1}`;
}
