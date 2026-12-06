'use client';

// FORK: F12 - the Upcoming section on the Meetings page: the next 7 days
// from the connected calendars, grouped by day. Each row opens the prep page.
// Works offline from the last fetch; shows a note when it may be out of date.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import Link from 'next/link';
import { RefreshCw } from 'lucide-react';
import {
  FORK_UPCOMING_POLL_MS,
  forkGroupUpcoming,
  forkListenUpcoming,
  forkPeopleCount,
  forkRememberConnected,
  forkStaleNote,
  forkTimeRange,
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

  const groups = useMemo(() => forkGroupUpcoming(data?.events ?? []), [data]);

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
        <div className="mb-2 h-3 w-24 rounded bg-gray-200" />
        <div className="h-10 rounded bg-gray-100" />
      </div>
    );
  }
  if (!data.connected) return null;

  return (
    <section className="mt-8" aria-labelledby="fork-upcoming-heading">
      <div className="mb-1 flex items-center gap-2">
        <h2 id="fork-upcoming-heading" className="flex-1 text-xs font-semibold uppercase tracking-wide text-gray-500">
          Upcoming
        </h2>
      </div>
      <div role="status" aria-live="polite">
        {data.stale && (
          <div className="mb-2 flex items-center gap-3 rounded-md bg-amber-50 px-3 py-2 text-sm text-amber-900">
            <span className="flex-1">
              {forkStaleNote(data.fetched_at)}
              {refreshFailed && !refreshing && ' Refreshing did not work; try again later.'}
            </span>
            <button
              type="button"
              onClick={() => void refresh()}
              disabled={refreshing}
              className="flex items-center gap-1.5 rounded-md border border-amber-200 bg-white px-2.5 py-1 text-sm text-amber-900 hover:bg-amber-100 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500 disabled:opacity-50"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${refreshing ? 'animate-spin' : ''}`} aria-hidden="true" />
              Refresh
            </button>
          </div>
        )}
      </div>
      {data.events.length === 0 ? (
        <p className="border-y border-gray-100 px-2 py-3 text-sm text-gray-600">Nothing in the next 7 days.</p>
      ) : (
        groups.map(group => (
          <div key={group.label} className="mt-2">
            <h3 className="px-2 text-xs font-medium text-gray-500">{group.label}</h3>
            <ul className="divide-y divide-gray-100 border-y border-gray-100">
              {group.rows.map(row => (
                <li key={row.key}>
                  <Link
                    href={forkUpcomingHref(row.key)}
                    className="flex items-baseline gap-4 px-2 py-3 hover:bg-gray-50 focus-visible:bg-gray-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-blue-500"
                  >
                    <span className="w-24 flex-shrink-0 text-sm tabular-nums text-gray-500">
                      {forkTimeRange(row.start, row.end)}
                    </span>
                    <span className="min-w-0 flex-1 truncate text-sm font-medium text-gray-900">{row.title}</span>
                    <span className="flex flex-shrink-0 items-center gap-1.5">
                      {row.met_before && <span className={`${badge} bg-blue-50 text-blue-700`}>Met before</span>}
                      {row.no_record && <span className={`${badge} bg-gray-100 text-gray-700`}>#norecord</span>}
                      <span className="text-xs text-gray-600">{forkPeopleCount(row.attendee_count)}</span>
                    </span>
                  </Link>
                </li>
              ))}
            </ul>
          </div>
        ))
      )}
    </section>
  );
}
