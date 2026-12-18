// FORK: redesign - what the sidebar and toolbar show for each page.
import type { ForkUpcomingRow } from '@/lib/forkUpcoming';

export type ForkNavKey = 'today' | 'meetings' | 'actions' | 'people' | 'series' | 'settings' | 'none';

const clean = (pathname: string | null | undefined) => (pathname ?? '/').replace(/\/+$/, '') || '/';

/** Which sidebar row is highlighted. */
export function forkNavKey(pathname: string | null | undefined): ForkNavKey {
  const path = clean(pathname);
  if (path === '/' || path === '/upcoming') return 'today';
  if (path === '/meetings' || path === '/meeting-details') return 'meetings';
  if (path === '/actions') return 'actions';
  if (path === '/people') return 'people';
  if (path === '/series') return 'series';
  if (path === '/settings') return 'settings';
  return 'none';
}

export interface ForkToolbarInfo {
  title: string;
  /** Where the back arrow goes; null on a top-level page. */
  back: string | null;
}

/** The toolbar's title and back arrow. `personOpen`: /people?id=... is showing one person. */
export function forkToolbarInfo(
  pathname: string | null | undefined,
  options: { recording?: boolean; personOpen?: boolean; meetingTitle?: string | null } = {},
): ForkToolbarInfo {
  switch (clean(pathname)) {
    case '/':
      return { title: options.recording ? 'Recording' : 'Today', back: null };
    case '/meetings':
      return { title: 'All meetings', back: null };
    case '/meeting-details':
      return { title: options.meetingTitle?.trim() || 'Meeting', back: '/meetings' };
    case '/actions':
      return { title: 'All actions', back: null };
    case '/people':
      return options.personOpen ? { title: 'Person', back: '/people' } : { title: 'People', back: null };
    case '/series':
      return { title: 'Series', back: null };
    case '/upcoming':
      return { title: 'Meeting prep', back: '/' };
    case '/settings':
      return { title: 'Settings', back: null };
    case '/feedback':
      return { title: 'Send feedback', back: '/settings' };
    default:
      return { title: 'Notewright', back: null };
  }
}

/** The next calendar event that has not ended, or null. Rows are in start order. */
export function forkNextMeeting(rows: ForkUpcomingRow[], now: Date = new Date()): ForkUpcomingRow | null {
  return rows.find(row => new Date(row.end).getTime() > now.getTime()) ?? null;
}

/** "Thursday 17 December" for the Today toolbar. */
export function forkLongDate(date: Date = new Date(), locale?: string): string {
  return date.toLocaleDateString(locale, { weekday: 'long', day: 'numeric', month: 'long' });
}
