'use client';

// FORK: F12 - the "Today's calendar" card on the Meetings page: today's meetings
// from the connected calendars (UI-1, UI-5). Each row opens the prep page.
// Works offline from the last fetch; shows a note when it may be out of date.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import Link from 'next/link';
import { CalendarDays, RefreshCw } from 'lucide-react';
import {
  FORK_UPCOMING_POLL_MS,
  forkListenUpcoming,
  forkPeopleCount,
  forkRememberConnected,
  forkStaleNote,
  forkTimeRange,
  forkTodayOnly,
  forkUpcomingHref,
  forkUpcomingList,
  forkWasDisconnected,
  type ForkUpcoming as ForkUpcomingData,
} from '@/lib/forkUpcoming';

const badge = 'rounded-full px-2 py-0.5 text-xs';

// Runs before the first paint in the app; plain effect when pre-rendered.
const useBeforePaint = typeof window === 'undefined' ? useEffect : useLayoutEffect;

export function ForkUpcoming({ onConnected }: { onConnected?: (connected: boolean) => void }) {
  const [data, setData] = useState<ForkUpcomingData | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [refreshFailed, setRefreshFailed] = useState(false);
  // The last answer was "no calendar connected": no placeholder while loading.
  const [quiet, setQuiet] = useState(false);
  useBeforePaint(() => setQuiet(forkWasDisconnected()), []);
  const onConnectedRef = useRef(onConnected);
  onConnectedRef.current = onConnected;

  const load = useCallback(async (refresh: boolean) => {
    try {
      const next = await forkUpcomingList(refresh);
      setData(next);
      forkRememberConnected(next.connected);
      onConnectedRef.current?.(next.connected);
      return next;
    } catch (error) {
      console.error('Could not load the upcoming meetings:', error);
      return null;
    }
  }, []);

  useEffect(() => {
    void load(false);
    const whenVisible = () => {
      if (document.visibilityState === 'visible') void load(false);
    };
    const timer = window.setInterval(whenVisible, FORK_UPCOMING_POLL_MS);
    window.addEventListener('focus', whenVisible);
    document.addEventListener('visibilitychange', whenVisible);
    const stopListening = forkListenUpcoming(() => void load(false));
    return () => {
      window.clearInterval(timer);
      window.removeEventListener('focus', whenVisible);
      document.removeEventListener('visibilitychange', whenVisible);
      stopListening();
    };
  }, [load]);

  const todays = useMemo(() => forkTodayOnly(data?.events ?? []), [data]);

  const refresh = async () => {
    setRefreshing(true);
    const next = await load(true);
    setRefreshFailed(next === null || next.stale);
    setRefreshing(false);
  };

  if (!data) {
    // First load only: later loads keep the list on screen. No placeholder
    // when the last answer was "no calendar connected", so nothing flashes.
    if (quiet) return null;
    return (
      <div className="mt-8 animate-pulse" aria-hidden="true">
        <div className="mb-2 h-3 w-24 rounded bg-hover" />
        <div className="h-10 rounded bg-secondary" />
      </div>
    );
  }
  if (!data.connected) return null;

  // FORK: UI-5 - a tinted card, so the calendar cannot be mistaken for the recordings below.
  const todayLabel = new Date().toLocaleDateString(undefined, { weekday: 'long', day: 'numeric', month: 'long' });

  return (
    <section
      className="mt-8 rounded-xl border border-primary/30 bg-selection px-4 py-3.5"
      aria-labelledby="fork-upcoming-heading"
    >
      <div className="mb-2 flex items-center gap-2 text-primary">
        <CalendarDays className="h-4 w-4" aria-hidden="true" />
        <h2 id="fork-upcoming-heading" className="flex-1 text-sm font-semibold">
          Today&apos;s calendar
        </h2>
        <span className="text-xs">{todayLabel}</span>
      </div>
      <div role="status" aria-live="polite">
        {data.stale && (
          <div className="mb-2 flex items-center gap-3 rounded-md bg-warning px-3 py-2 text-sm text-warning-foreground">
            <span className="flex-1">
              {forkStaleNote(data.fetched_at)}
              {refreshFailed && !refreshing && ' Refreshing did not work; try again later.'}
            </span>
            <button
              type="button"
              onClick={() => void refresh()}
              disabled={refreshing}
              className="flex items-center gap-1.5 rounded-md border border-warning-border bg-background px-2.5 py-1 text-sm text-warning-foreground hover:bg-warning focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${refreshing ? 'animate-spin' : ''}`} aria-hidden="true" />
              Refresh
            </button>
          </div>
        )}
      </div>
      {todays.length === 0 ? (
        <p className="rounded-md border border-border bg-background px-3 py-3 text-sm text-muted-foreground">No more meetings today.</p>
      ) : (
        <ul className="divide-y divide-border overflow-hidden rounded-md border border-border bg-background">
          {todays.map(row => (
            <li key={row.key}>
              <Link
                href={forkUpcomingHref(row.key)}
                className="flex items-baseline gap-4 px-3 py-3 hover:bg-panel focus-visible:bg-panel focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
              >
                <span className="w-24 flex-shrink-0 text-sm tabular-nums text-muted-foreground">
                  {forkTimeRange(row.start, row.end)}
                </span>
                <span className="min-w-0 flex-1 truncate text-sm font-medium text-foreground">{row.title}</span>
                <span className="flex flex-shrink-0 items-center gap-1.5">
                  {row.met_before && <span className={`${badge} bg-selection text-primary`}>Met before</span>}
                  {row.no_record && <span className={`${badge} bg-secondary text-foreground`}>#norecord</span>}
                  <span className="text-xs text-muted-foreground">{forkPeopleCount(row.attendee_count)}</span>
                </span>
              </Link>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
