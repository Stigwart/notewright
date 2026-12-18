// FORK: redesign phase 2 - the rows behind Today, All meetings and the
// meeting page heading. The interfaces mirror src-tauri/src/fork/meetings_list.rs
// by hand: keep the field names identical (snake_case).

import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { forkListMeeting } from '@/lib/forkMeetingList';

export type ForkMeetingStage = 'transcribing' | 'summarising' | 'failed' | 'done' | 'no_summary';

export interface ForkListedPerson {
  key: string;
  name: string;
}

export interface ForkMeetingRow {
  id: string;
  /** As stored, with its `ddmmyy hh:mm` prefix. */
  title: string;
  /** RFC 3339. */
  started_at: string;
  duration_seconds: number | null;
  source: string | null;
  template_id: string | null;
  summary_model: string | null;
  people: ForkListedPerson[];
  series_id: string | null;
  first_line: string | null;
  actions_total: number;
  actions_open: number;
  stage: ForkMeetingStage;
  error: string | null;
}

export const forkMeetingsList = () => invoke<ForkMeetingRow[]>('fork_meetings_list');

/** The title without its date prefix (RD-16). */
export const forkMeetingName = (row: Pick<ForkMeetingRow, 'id' | 'title'>) => forkListMeeting(row).name;

/** "32 min", "1 h 5 min"; '' when the length is not known. Under a minute reads "1 min". */
export function forkLength(seconds: number | null): string {
  if (seconds === null || !(seconds > 0)) return '';
  const minutes = Math.max(1, Math.round(seconds / 60));
  if (minutes < 60) return `${minutes} min`;
  const rest = minutes % 60;
  return rest === 0 ? `${Math.floor(minutes / 60)} h` : `${Math.floor(minutes / 60)} h ${rest} min`;
}

/** "Ed, Ana", "Ed, Ana +2"; '' with nobody. First names only. */
export function forkPeopleText(people: ForkListedPerson[], max = 2): string {
  const names = people.map(p => p.name.trim().split(/\s+/)[0]).filter(Boolean);
  if (names.length <= max) return names.join(', ');
  return `${names.slice(0, max).join(', ')} +${names.length - max}`;
}

/** "3 of 4 open", "All 4 done", or null when the meeting has no actions. */
export function forkActionsBadge(row: Pick<ForkMeetingRow, 'actions_total' | 'actions_open'>): string | null {
  if (row.actions_total <= 0) return null;
  if (row.actions_open <= 0) return `All ${row.actions_total} done`;
  return `${row.actions_open} of ${row.actions_total} open`;
}

export interface ForkStageShown {
  text: string;
  tone: 'muted' | 'warning' | 'danger';
}

export function forkStageShown(stage: ForkMeetingStage): ForkStageShown {
  switch (stage) {
    case 'transcribing':
      return { text: 'Writing final transcript…', tone: 'warning' };
    case 'summarising':
      return { text: 'Summarising…', tone: 'warning' };
    case 'failed':
      return { text: 'Failed – open to retry', tone: 'danger' };
    case 'done':
      return { text: 'Done', tone: 'muted' };
    default:
      return { text: 'No summary', tone: 'muted' };
  }
}

/** "16:02" in local time. */
export function forkStartTime(startedAt: string): string {
  const date = new Date(startedAt);
  if (Number.isNaN(date.getTime())) return '';
  return `${String(date.getHours()).padStart(2, '0')}:${String(date.getMinutes()).padStart(2, '0')}`;
}

const dayKey = (date: Date) => `${date.getFullYear()}-${date.getMonth()}-${date.getDate()}`;

/** "Today", "Yesterday", else "Wednesday 16 December" (with the year when it is not this year). */
export function forkDayHeading(date: Date, today: Date = new Date(), locale?: string): string {
  const midnight = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const days = Math.round((midnight(today) - midnight(date)) / 86_400_000);
  if (days === 0) return 'Today';
  if (days === 1) return 'Yesterday';
  return date.toLocaleDateString(locale, {
    weekday: 'long',
    day: 'numeric',
    month: 'long',
    ...(date.getFullYear() === today.getFullYear() ? {} : { year: 'numeric' }),
  });
}

/** "Wed" for the Today list's two-line date. */
export function forkShortDay(startedAt: string, today: Date = new Date(), locale?: string): string {
  const date = new Date(startedAt);
  if (Number.isNaN(date.getTime())) return '';
  const days = Math.round(
    (new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime() -
      new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime()) /
      86_400_000,
  );
  if (days === 0) return 'Today';
  if (days > 0 && days < 7) return date.toLocaleDateString(locale, { weekday: 'short' });
  return date.toLocaleDateString(locale, { day: 'numeric', month: 'short' });
}

export interface ForkDayGroup {
  day: string;
  rows: ForkMeetingRow[];
}

/** Day groups in the order the rows came in (newest first from the app). */
export function forkGroupByDay(rows: ForkMeetingRow[], today: Date = new Date(), locale?: string): ForkDayGroup[] {
  const groups: (ForkDayGroup & { key: string })[] = [];
  for (const row of rows) {
    const date = new Date(row.started_at);
    const key = dayKey(date);
    const last = groups[groups.length - 1];
    if (last && last.key === key) last.rows.push(row);
    else groups.push({ key, day: forkDayHeading(date, today, locale), rows: [row] });
  }
  return groups.map(({ day, rows: list }) => ({ day, rows: list }));
}

export type ForkDateRange = 'any' | '7' | '30' | '90';

export interface ForkMeetingFilter {
  text: string;
  /** A person's key, or '' for anyone. */
  person: string;
  /** A series key, or '' for any. */
  series: string;
  openActions: boolean;
  range: ForkDateRange;
}

export const FORK_NO_FILTER: ForkMeetingFilter = { text: '', person: '', series: '', openActions: false, range: 'any' };

export function forkFilterMeetings(rows: ForkMeetingRow[], filter: ForkMeetingFilter, now: Date = new Date()): ForkMeetingRow[] {
  const wanted = filter.text.trim().toLowerCase();
  const since = filter.range === 'any' ? null : now.getTime() - Number(filter.range) * 86_400_000;
  return rows.filter(row => {
    if (filter.openActions && row.actions_open <= 0) return false;
    if (filter.person && !row.people.some(p => p.key === filter.person)) return false;
    if (filter.series && row.series_id !== filter.series) return false;
    if (since !== null && new Date(row.started_at).getTime() < since) return false;
    if (!wanted) return true;
    return (
      forkMeetingName(row).toLowerCase().includes(wanted) ||
      (row.first_line ?? '').toLowerCase().includes(wanted) ||
      row.people.some(p => p.name.toLowerCase().includes(wanted))
    );
  });
}

/** Everyone in these meetings, once each, by name. */
export function forkPeopleIn(rows: ForkMeetingRow[]): ForkListedPerson[] {
  const seen = new Map<string, ForkListedPerson>();
  for (const row of rows) for (const person of row.people) if (!seen.has(person.key)) seen.set(person.key, person);
  return [...seen.values()].sort((a, b) => a.name.localeCompare(b.name));
}

/** "Claude Sonnet" style label from a stored "provider:model"; '' when unknown. */
export function forkModelLabel(model: string | null): string {
  if (!model) return '';
  const name = model.includes(':') ? model.slice(model.indexOf(':') + 1) : model;
  return name.trim();
}

const RELOAD_EVENTS = ['fork-actions', 'fork-export', 'fork-calendar-updated', 'fork-summary-started', 'fork-final-transcript'];

/** The meeting rows, reloaded when a meeting changes. `stamp` is anything
 * that changes when the set of meetings does (the sidebar's list). */
export function useForkMeetings(stamp: unknown): { rows: ForkMeetingRow[] | null; reload: () => void } {
  const [rows, setRows] = useState<ForkMeetingRow[] | null>(null);
  const reload = useCallback(() => {
    forkMeetingsList()
      .then(setRows)
      .catch(error => {
        console.error('Could not load the meetings:', error);
        setRows(current => current ?? []);
      });
  }, []);
  useEffect(() => {
    reload();
  }, [reload, stamp]);
  useEffect(() => {
    let stopped = false;
    const stops = RELOAD_EVENTS.map(name => listen(name, () => !stopped && reload()));
    return () => {
      stopped = true;
      stops.forEach(stop => stop.then(off => off()));
    };
  }, [reload]);
  return { rows, reload };
}

// ------------------------------------------------------------ people chips

/** The three tints for other people (same in light and dark); mine is blue. */
export const FORK_PERSON_TINTS = ['#F5E7BE', '#CEDBC3', '#F0C0B7'] as const;
export const FORK_ME_TINT = '#C7DAE8';

/** A steady tint for a person, from their key or name. */
export function forkPersonTint(key: string): string {
  let sum = 0;
  for (const ch of key.trim().toLowerCase()) sum = (sum * 31 + ch.charCodeAt(0)) >>> 0;
  return FORK_PERSON_TINTS[sum % FORK_PERSON_TINTS.length];
}

/** "EB" for "Ed Brooks"; one or two letters. */
export function forkInitials(name: string): string {
  const words = name.trim().split(/[\s._-]+/).filter(Boolean);
  if (words.length === 0) return '?';
  if (words.length === 1) return words[0].slice(0, 2).toUpperCase();
  return (words[0][0] + words[words.length - 1][0]).toUpperCase();
}

/** The first line of prose in a summary: headings, the app's own "Meeting
 * details" section and list markers are skipped. Null when there is none. */
export function forkFirstLine(markdown: string | null | undefined, max = 200): string | null {
  if (!markdown) return null;
  let inDetails = false;
  for (const raw of markdown.split('\n')) {
    const line = raw.trim();
    if (line.startsWith('#')) {
      inDetails = /^#+\s*meeting details\s*$/i.test(line);
      continue;
    }
    // The details list ends at the first line that is not one of its items.
    if (inDetails && line && !/^[-*+] /.test(line)) inDetails = false;
    // A line that is only a bold label ("**Summary**") is a heading too.
    if (inDetails || !line || /^(\||[-*_]{3,}$)/.test(line) || /^\*\*[^*]+\*\*$/.test(line)) continue;
    const text = line
      .replace(/^(\s*[-*+]|\s*\d+\.)\s+(\[[ xX]\]\s+)?/, '')
      .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
      .replace(/[*_`>#]/g, '')
      .trim();
    if (!text) continue;
    return text.length <= max ? text : `${text.slice(0, max - 1).trimEnd()}…`;
  }
  return null;
}

/** "NOW", "IN 25 MIN", "IN 2 H", "TOMORROW", "FRIDAY" for the next meeting. */
export function forkNextLabel(start: string, end: string, now: Date = new Date(), locale?: string): string {
  const starts = new Date(start).getTime();
  if (starts <= now.getTime() && new Date(end).getTime() > now.getTime()) return 'NOW';
  const minutes = Math.round((starts - now.getTime()) / 60_000);
  const startDay = new Date(start);
  const days = Math.round(
    (new Date(startDay.getFullYear(), startDay.getMonth(), startDay.getDate()).getTime() -
      new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()) /
      86_400_000,
  );
  if (days <= 0) return minutes < 60 ? `IN ${Math.max(1, minutes)} MIN` : `IN ${Math.round(minutes / 60)} H`;
  if (days === 1) return 'TOMORROW';
  return startDay.toLocaleDateString(locale, { weekday: 'long' }).toUpperCase();
}
