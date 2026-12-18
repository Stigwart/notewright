'use client';

// FORK: redesign - the labelled sidebar (docs/fork/redesign/screens/Sidebar.dc.html).
// Pinned series and pinned people sit under the four pages; drag to reorder.
import { toast } from 'sonner';
import React, { useCallback, useEffect, useState } from 'react';
import Link from 'next/link';
import { usePathname, useSearchParams } from 'next/navigation';
import { DndContext, PointerSensor, useDraggable, useDroppable, useSensor, useSensors, type DragEndEvent } from '@dnd-kit/core';
import { invoke } from '@tauri-apps/api/core';
import { useSidebar } from '@/components/Sidebar/SidebarProvider';
import { useRecordingState } from '@/contexts/RecordingStateContext';
import { useTranscripts } from '@/contexts/TranscriptContext';
import { forkActionsOpen, forkClock, forkListenActions } from '@/lib/forkActions';
import { forkClockTime, forkListenUpcoming, forkPersonLabel, forkUpcomingList, FORK_UPCOMING_POLL_MS, type ForkUpcomingRow } from '@/lib/forkUpcoming';
import { ForkAvatar } from '@/components/ForkAvatar';
import {
  forkListenDirectory, forkMoved, forkPeopleCards, forkPersonHref, forkPinned, forkPinsReorder, forkSeriesHref,
  forkSeriesList, forkSeriesTint, type ForkPersonCard, type ForkSeriesRow,
} from '@/lib/forkPeople';
import { forkListMeeting } from '@/lib/forkMeetingList';
import { forkNavKey, forkNextMeeting, type ForkNavKey } from '@/lib/forkShell';

const NAV: { key: ForkNavKey; label: string; href: string; d: string }[] = [
  { key: 'today', label: 'Today', href: '/', d: 'M4 5h16v15H4zM4 10h16M9 3v4M15 3v4' },
  { key: 'meetings', label: 'All meetings', href: '/meetings', d: 'M4 6h16M4 12h16M4 18h11' },
  { key: 'actions', label: 'All actions', href: '/actions', d: 'M9 6h11M9 12h11M9 18h11M4 6l1 1 2-2M4 12l1 1 2-2M4 18l1 1 2-2' },
  { key: 'people', label: 'People', href: '/people', d: 'M9 11a4 4 0 100-8 4 4 0 000 8zM2 21c1-4 4-6 7-6s6 2 7 6M16 3.5a4 4 0 010 7.5M19 15c1.5.8 2.6 2.7 3 6' },
];

const focusRing = 'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';

function AutoRecordCard({ on, next, busy, onToggle }: { on: boolean | null; next: ForkUpcomingRow | null; busy: boolean; onToggle: () => void }) {
  if (on === null) return null;
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      disabled={busy}
      onClick={onToggle}
      title={on ? 'Turn auto-record off' : 'Turn auto-record on'}
      className={`flex w-full flex-col gap-[3px] rounded-[10px] border border-sidebar-border bg-card px-3 py-2.5 text-left hover:bg-hover/40 disabled:opacity-70 ${focusRing}`}
    >
      <div className="flex w-full items-center gap-[7px] font-semibold">
        <span className={`h-[7px] w-[7px] rounded-full ${on ? 'bg-[#30A14E]' : 'bg-muted-foreground/60'}`} aria-hidden="true" />
        <span className="min-w-0 flex-1 truncate">{on ? 'Auto-record is on' : 'Auto-record is off'}</span>
        <span className={`relative h-[16px] w-[28px] flex-shrink-0 rounded-full transition-colors ${on ? 'bg-[#30A14E]' : 'bg-muted-foreground/40'}`} aria-hidden="true">
          <span className={`absolute top-[2px] h-[12px] w-[12px] rounded-full bg-white transition-all ${on ? 'left-[14px]' : 'left-[2px]'}`} />
        </span>
      </div>
      {next && (
        <div className="truncate text-xs text-muted-foreground">
          Next: {next.title} at {forkClockTime(new Date(next.start))}
        </div>
      )}
    </button>
  );
}

/** One pinned row: a link that can be dragged onto another to take its place. */
function PinRow({ id, href, on, children }: { id: string; href: string; on: boolean; children: React.ReactNode }) {
  const drag = useDraggable({ id });
  const drop = useDroppable({ id });
  return (
    <Link
      ref={node => {
        drag.setNodeRef(node);
        drop.setNodeRef(node);
      }}
      href={href}
      aria-current={on ? 'page' : undefined}
      {...drag.listeners}
      className={`flex items-center gap-[9px] rounded-[7px] px-2.5 py-[5px] ${focusRing} ${on ? 'bg-selection font-semibold' : 'hover:bg-hover/60'} ${drag.isDragging ? 'opacity-40' : ''} ${drop.isOver && !drag.isDragging ? 'ring-1 ring-primary' : ''}`}
    >
      {children}
    </Link>
  );
}

function PinGroup({ label, ids, onOrder, children }: { label: string; ids: string[]; onOrder: (ids: string[]) => void; children: React.ReactNode }) {
  // A small move starts a drag; a plain click still follows the link.
  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 6 } }));
  const drop = (event: DragEndEvent) => {
    if (!event.over) return;
    const next = forkMoved(ids, String(event.active.id), String(event.over.id));
    if (next !== ids) onOrder(next);
  };
  return (
    <section aria-label={label}>
      <h2 className="px-2.5 pb-1.5 pt-[18px] text-[11px] font-semibold text-muted-foreground">{label}</h2>
      <DndContext sensors={sensors} onDragEnd={drop}>
        <div className="flex flex-col gap-px">{children}</div>
      </DndContext>
    </section>
  );
}

function SidebarContent() {
  const pathname = usePathname();
  const params = useSearchParams();
  const active = forkNavKey(pathname);
  const { meetings } = useSidebar();
  const { isRecording, activeDuration } = useRecordingState();
  const { meetingTitle } = useTranscripts();

  // Counts beside the labels: my open actions, and the people in People.
  const [myActions, setMyActions] = useState(0);
  useEffect(() => {
    const count = () =>
      forkActionsOpen()
        .then(list => setMyActions(list.filter(action => action.owner_is_me).length))
        .catch(error => console.error('Could not count the open actions:', error));
    count();
    return forkListenActions(null, count);
  }, [meetings]);

  // People and series, for the count and the pins.
  const [cards, setCards] = useState<ForkPersonCard[]>([]);
  const [series, setSeries] = useState<ForkSeriesRow[]>([]);
  const loadDirectory = useCallback(() => {
    forkPeopleCards().then(setCards).catch(error => console.error('Could not read People:', error));
    forkSeriesList().then(setSeries).catch(error => console.error('Could not read the series:', error));
  }, []);
  useEffect(() => {
    loadDirectory();
    const stops = [forkListenDirectory(loadDirectory), forkListenActions(null, loadDirectory)];
    return () => stops.forEach(stop => stop());
  }, [loadDirectory, meetings]);
  const pinnedSeries = forkPinned(series);
  const pinnedPeople = forkPinned(cards);
  const reorder = (kind: 'series' | 'people', ids: string[]) => {
    // Shown at once; read again if the save fails.
    if (kind === 'series') setSeries(rows => rows.map(row => ({ ...row, pin_position: ids.includes(row.key) ? ids.indexOf(row.key) : row.pin_position })));
    else setCards(rows => rows.map(row => ({ ...row, pin_position: ids.includes(row.id) ? ids.indexOf(row.id) : row.pin_position })));
    forkPinsReorder(kind, ids).catch(error => {
      console.error('Could not save the order of the pins:', error);
      loadDirectory();
    });
  };

  // The status card: is auto-record on, and what is next in the calendar.
  const [autoRecord, setAutoRecord] = useState<boolean | null>(null);
  useEffect(() => {
    invoke<{ enabled: boolean }>('fork_autorecord_get_settings')
      .then(settings => setAutoRecord(!!settings.enabled))
      .catch(error => console.error('Could not read the auto-record setting:', error));
  }, [pathname]);
  // A click on the card switches it; the other auto-record settings are kept.
  const [autoRecordBusy, setAutoRecordBusy] = useState(false);
  const toggleAutoRecord = async () => {
    setAutoRecordBusy(true);
    try {
      const settings = await invoke<{ enabled: boolean }>('fork_autorecord_get_settings');
      const saved = await invoke<{ enabled: boolean }>('fork_autorecord_set_settings', {
        settings: { ...settings, enabled: !settings.enabled },
      });
      setAutoRecord(!!saved.enabled);
      toast.success(saved.enabled ? 'Auto-record is on' : 'Auto-record is off');
    } catch (error) {
      console.error('Could not switch auto-record:', error);
      toast.error('Could not switch auto-record', { description: String(error) });
    } finally {
      setAutoRecordBusy(false);
    }
  };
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

  const counts: Partial<Record<ForkNavKey, number>> = { meetings: meetings.length, actions: myActions, people: cards.length };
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
          // A pinned person's own row is the one lit, not "People".
          const on = item.key === active && !(item.key === 'people' && pinnedPeople.some(person => person.id === params.get('id')));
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

      <div className="min-h-0 flex-1 overflow-y-auto">
        {pinnedSeries.length > 0 && (
          <PinGroup label="Pinned series" ids={pinnedSeries.map(row => row.key)} onOrder={ids => reorder('series', ids)}>
            {pinnedSeries.map(row => (
              <PinRow key={row.key} id={row.key} href={forkSeriesHref(row.key)} on={active === 'series' && params.get('key') === row.key}>
                <span className="h-2 w-2 flex-shrink-0 rounded-full" style={{ background: forkSeriesTint(row.key) }} aria-hidden="true" />
                <span className="min-w-0 truncate">{row.name}</span>
              </PinRow>
            ))}
          </PinGroup>
        )}
        {pinnedPeople.length > 0 && (
          <PinGroup label="Pinned people" ids={pinnedPeople.map(row => row.id)} onOrder={ids => reorder('people', ids)}>
            {pinnedPeople.map(row => (
              <PinRow key={row.id} id={row.id} href={forkPersonHref(row.id)} on={active === 'people' && params.get('id') === row.id}>
                <ForkAvatar name={forkPersonLabel(row)} tintKey={row.key} size={18} />
                <span className="min-w-0 truncate">{forkPersonLabel(row)}</span>
                {row.open_actions > 0 && <span className="ml-auto font-normal text-muted-foreground">{row.open_actions}</span>}
              </PinRow>
            ))}
          </PinGroup>
        )}
      </div>

      <div className="flex flex-shrink-0 flex-col gap-1.5 pt-2">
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
          <AutoRecordCard on={autoRecord} next={next} busy={autoRecordBusy} onToggle={toggleAutoRecord} />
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

export function ForkSidebar() {
  // useSearchParams needs a Suspense boundary in a static export.
  return (
    <React.Suspense fallback={<nav aria-label="Main" className="h-full w-[236px] flex-shrink-0 border-r border-sidebar-border bg-sidebar" />}>
      <SidebarContent />
    </React.Suspense>
  );
}
