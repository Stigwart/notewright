'use client';

// FORK: redesign - the labelled sidebar (docs/fork/redesign/screens/Sidebar.dc.html).
// Pinned series and pinned people join it in phase 5.
import React, { useEffect, useState } from 'react';
import Link from 'next/link';
import { usePathname } from 'next/navigation';
import { invoke } from '@tauri-apps/api/core';
import { useSidebar } from '@/components/Sidebar/SidebarProvider';
import { useRecordingState } from '@/contexts/RecordingStateContext';
import { useTranscripts } from '@/contexts/TranscriptContext';
import { forkActionsOpen, forkClock, forkListenActions } from '@/lib/forkActions';
import { forkClockTime, forkListenUpcoming, forkPeopleList, forkUpcomingList, FORK_UPCOMING_POLL_MS, type ForkUpcomingRow } from '@/lib/forkUpcoming';
import { forkListMeeting } from '@/lib/forkMeetingList';
import { forkNavKey, forkNextMeeting, type ForkNavKey } from '@/lib/forkShell';

const NAV: { key: ForkNavKey; label: string; href: string; d: string }[] = [
  { key: 'today', label: 'Today', href: '/', d: 'M4 5h16v15H4zM4 10h16M9 3v4M15 3v4' },
  { key: 'meetings', label: 'All meetings', href: '/meetings', d: 'M4 6h16M4 12h16M4 18h11' },
  { key: 'actions', label: 'All actions', href: '/actions', d: 'M9 6h11M9 12h11M9 18h11M4 6l1 1 2-2M4 12l1 1 2-2M4 18l1 1 2-2' },
  { key: 'people', label: 'People', href: '/people', d: 'M9 11a4 4 0 100-8 4 4 0 000 8zM2 21c1-4 4-6 7-6s6 2 7 6M16 3.5a4 4 0 010 7.5M19 15c1.5.8 2.6 2.7 3 6' },
];

const focusRing = 'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';

function AutoRecordCard({ on, next }: { on: boolean | null; next: ForkUpcomingRow | null }) {
  if (on === null) return null;
  return (
    <div className="flex flex-col gap-[3px] rounded-[10px] border border-sidebar-border bg-card px-3 py-2.5">
      <div className="flex items-center gap-[7px] font-semibold">
        <span className={`h-[7px] w-[7px] rounded-full ${on ? 'bg-[#30A14E]' : 'bg-muted-foreground/60'}`} aria-hidden="true" />
        {on ? 'Auto-record is on' : 'Auto-record is off'}
      </div>
      {next && (
        <div className="truncate text-xs text-muted-foreground">
          Next: {next.title} at {forkClockTime(new Date(next.start))}
        </div>
      )}
    </div>
  );
}

export function ForkSidebar() {
  const pathname = usePathname();
  const active = forkNavKey(pathname);
  const { meetings } = useSidebar();
  const { isRecording, activeDuration } = useRecordingState();
  const { meetingTitle } = useTranscripts();

  // Counts beside the labels: my open actions, and the people I have met.
  const [myActions, setMyActions] = useState(0);
  useEffect(() => {
    const count = () =>
      forkActionsOpen()
        .then(list => setMyActions(list.filter(action => action.owner_is_me).length))
        .catch(error => console.error('Could not count the open actions:', error));
    count();
    return forkListenActions(null, count);
  }, [meetings]);
  const [people, setPeople] = useState(0);
  useEffect(() => {
    forkPeopleList()
      .then(list => setPeople(list.length))
      .catch(error => console.error('Could not count the people:', error));
  }, [meetings]);

  // The status card: is auto-record on, and what is next in the calendar.
  const [autoRecord, setAutoRecord] = useState<boolean | null>(null);
  useEffect(() => {
    invoke<{ enabled: boolean }>('fork_autorecord_get_settings')
      .then(settings => setAutoRecord(!!settings.enabled))
      .catch(error => console.error('Could not read the auto-record setting:', error));
  }, [pathname]);
  const [next, setNext] = useState<ForkUpcomingRow | null>(null);
  useEffect(() => {
    let stopped = false;
    const load = () =>
      forkUpcomingList(false)
        .then(data => {
          if (!stopped) setNext(data.connected ? forkNextMeeting(data.events) : null);
        })
        .catch(error => console.error('Could not read the calendar:', error));
    load();
    const stopListening = forkListenUpcoming(load);
    const timer = window.setInterval(load, FORK_UPCOMING_POLL_MS);
    return () => {
      stopped = true;
      stopListening();
      window.clearInterval(timer);
    };
  }, []);

  const counts: Partial<Record<ForkNavKey, number>> = { meetings: meetings.length, actions: myActions, people };
  const liveName = forkListMeeting({ id: 'live', title: meetingTitle }).name;
  const recordingName = liveName === '+ New Call' ? '' : liveName;

  return (
    <nav
      aria-label="Main"
      className="flex h-full w-[236px] flex-shrink-0 flex-col border-r border-sidebar-border bg-sidebar px-2.5 pb-3 text-[13px] text-foreground"
    >
      {/* Room for the window's close, minimise and zoom buttons; drag here to move the window. */}
      <div data-tauri-drag-region className="h-[48px] flex-shrink-0" />
      <div className="flex flex-col gap-0.5">
        {NAV.map(item => {
          const on = item.key === active;
          const count = counts[item.key];
          return (
            <Link
              key={item.key}
              href={item.href}
              aria-current={on ? 'page' : undefined}
              className={`flex items-center gap-[9px] rounded-[7px] px-2.5 py-1.5 ${focusRing} ${on ? 'bg-selection font-semibold' : 'hover:bg-hover/60'}`}
            >
              <svg aria-hidden="true" width="16" height="16" viewBox="0 0 24 24" fill="none" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" className={on ? 'stroke-primary' : 'stroke-muted-foreground'}>
                <path d={item.d} />
              </svg>
              {item.label}
              {!!count && <span className="ml-auto font-normal text-muted-foreground">{count}</span>}
            </Link>
          );
        })}
      </div>

      <div className="mt-auto flex flex-col gap-1.5">
        {isRecording ? (
          <Link
            href="/"
            className={`flex flex-col gap-[3px] rounded-[10px] bg-record px-3 py-2.5 text-white ${focusRing}`}
          >
            <span className="flex items-center gap-[7px] font-semibold">
              <span className="h-2 w-2 rounded-full bg-white" aria-hidden="true" />
              Recording · {forkClock(Math.max(0, Math.floor(activeDuration ?? 0)))}
            </span>
            <span className="truncate text-xs opacity-90">{recordingName ? `${recordingName} – click to open` : 'Click to open'}</span>
          </Link>
        ) : (
          <AutoRecordCard on={autoRecord} next={next} />
        )}
        <Link
          href="/settings"
          aria-current={active === 'settings' ? 'page' : undefined}
          className={`flex items-center gap-[9px] rounded-[7px] px-2.5 py-1.5 ${focusRing} ${active === 'settings' ? 'bg-selection font-semibold' : 'hover:bg-hover/60'}`}
        >
          <svg aria-hidden="true" width="16" height="16" viewBox="0 0 24 24" fill="none" strokeWidth="2" strokeLinecap="round" className={active === 'settings' ? 'stroke-primary' : 'stroke-muted-foreground'}>
            <circle cx="12" cy="12" r="3" />
            <path d="M12 2v3M12 19v3M4.2 4.2l2.1 2.1M17.7 17.7l2.1 2.1M2 12h3M19 12h3M4.2 19.8l2.1-2.1M17.7 6.3l2.1-2.1" />
          </svg>
          Settings
        </Link>
      </div>
    </nav>
  );
}
