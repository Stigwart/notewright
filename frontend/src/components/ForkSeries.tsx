'use client';

// FORK: redesign phase 5 (S11, RD-17) - one recurring calendar series: its
// recorded meetings as a timeline, the next one, the open actions and a log
// of the decisions made in it. It can be renamed and pinned to the sidebar.

import { useCallback, useEffect, useState } from 'react';
import Link from 'next/link';
import { useRouter } from 'next/navigation';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';
import { useSidebar } from '@/components/Sidebar/SidebarProvider';
import { ForkActionDrawer } from '@/components/ForkActionDrawer';
import { ForkFieldsDialog } from '@/components/ForkPeople';
import { ForkToolbarSlot } from '@/components/ForkToolbarSlot';
import { forkListMeeting } from '@/lib/forkMeetingList';
import { forkActionsBadge, forkShortDay } from '@/lib/forkMeetings';
import {
  forkActionsChange, forkDueLabel, forkJumpToTranscript, forkListenActions, forkMeetingDay, forkOwnerName,
  forkPeopleSaved, forkSortOpenActions, type ForkListedAction, type ForkSavedPerson,
} from '@/lib/forkActions';
import {
  forkListenDirectory, forkNextInSeries, forkSeriesGet, forkSeriesTint, forkSeriesUpdate, forkWithText,
  type ForkSeriesDetail,
} from '@/lib/forkPeople';
import {
  forkClockTime, forkListenUpcoming, forkMeetingDayShort, forkUpcomingHref, forkUpcomingList, forkWillRecord,
  type ForkUpcomingRow,
} from '@/lib/forkUpcoming';

const focusRing = 'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';
const barButton = `flex h-7 flex-shrink-0 items-center gap-1.5 rounded-[7px] border border-input bg-card px-3 text-[13px] font-medium hover:bg-hover/60 ${focusRing}`;
const ROW = 'grid grid-cols-[76px_16px_minmax(0,1fr)_auto] gap-x-3 text-left';

const meetingName = (meeting: { id: string; title: string }) => forkListMeeting(meeting).name;

export function ForkSeries({ seriesKey }: { seriesKey: string | null }) {
  const router = useRouter();
  const { setCurrentMeeting } = useSidebar();
  const [detail, setDetail] = useState<ForkSeriesDetail | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [people, setPeople] = useState<ForkSavedPerson[]>([]);
  const [upcoming, setUpcoming] = useState<ForkUpcomingRow[]>([]);
  const [autoRecord, setAutoRecord] = useState(false);
  const [openId, setOpenId] = useState<string | null>(null);
  const [renaming, setRenaming] = useState(false);

  const load = useCallback(async () => {
    if (!seriesKey) {
      setProblem('That series no longer exists.');
      return;
    }
    try {
      setDetail(await forkSeriesGet(seriesKey));
      setProblem(null);
    } catch (error) {
      setDetail(null);
      setProblem(String(error));
    }
    forkPeopleSaved().then(setPeople).catch(() => undefined);
  }, [seriesKey]);

  useEffect(() => {
    void load();
    const reload = () => void load();
    const stops = [forkListenActions(null, reload), forkListenDirectory(reload)];
    return () => stops.forEach(stop => stop());
  }, [load]);
  useEffect(() => {
    const read = () => {
      forkUpcomingList(false).then(data => setUpcoming(data.connected ? data.events : [])).catch(() => undefined);
    };
    read();
    invoke<{ enabled: boolean }>('fork_autorecord_get_settings').then(settings => setAutoRecord(!!settings.enabled)).catch(() => undefined);
    return forkListenUpcoming(read);
  }, []);

  const openMeeting = (id: string, title: string, seconds: number | null = null) => {
    if (seconds !== null) forkJumpToTranscript(id, seconds);
    setCurrentMeeting({ id, title });
    router.push(`/meeting-details?id=${id}`);
  };

  const update = async (change: { name?: string; pinned?: boolean }) => {
    if (!seriesKey) return;
    await forkSeriesUpdate(seriesKey, change);
    await load();
  };

  const tick = (action: ForkListedAction) => {
    forkActionsChange(action.id, { status: 'done' })
      .then(() => load())
      .catch(error => toast.error("Couldn't save the tick", { description: String(error) }));
  };

  if (problem || !detail) {
    return (
      <div className="h-full w-full bg-background px-8 py-6 text-[13px] text-foreground">
        <ForkToolbarSlot>
          <span className="text-[15px] font-semibold">Series</span>
        </ForkToolbarSlot>
        {problem && <p role="alert">{problem}</p>}
      </div>
    );
  }

  const next = forkNextInSeries(upcoming, detail.key);
  const actions = forkSortOpenActions(detail.actions);
  const opened = openId ? (detail.actions.find(action => action.id === openId) ?? null) : null;
  const facts = ['Recurring', detail.schedule, forkWithText(detail.people)].filter(Boolean).join(' · ');
  const willRecord = next ? forkWillRecord(next, autoRecord, false) : '';

  return (
    <div className="flex h-full w-full min-w-0 bg-background text-[13px] text-foreground">
      <ForkToolbarSlot>
        <span className="h-2.5 w-2.5 flex-shrink-0 rounded-full" style={{ background: forkSeriesTint(detail.key) }} aria-hidden="true" />
        <h1 className="min-w-0 flex-shrink truncate text-[15px] font-semibold">{detail.name}</h1>
        <span className="min-w-0 flex-shrink-[2] truncate text-muted-foreground">{facts}</span>
        <div data-tauri-drag-region className="h-full min-w-2 flex-1" />
        <button type="button" onClick={() => setRenaming(true)} className={barButton}>Rename</button>
        <button type="button" aria-pressed={detail.pinned} onClick={() => void update({ pinned: !detail.pinned }).catch(error => toast.error(String(error)))} className={barButton}>
          {detail.pinned ? 'Unpin' : 'Pin'}
        </button>
      </ForkToolbarSlot>

      <section className="flex min-w-0 flex-1 flex-col gap-1.5 overflow-y-auto px-8 py-6">
        <h2 className="pb-2 font-semibold">Meetings in this series</h2>
        {next && (
          <Link href={forkUpcomingHref(next.key)} className={`${ROW} rounded ${focusRing}`}>
            <span className="pt-3 font-semibold text-primary">{forkShortDay(next.start)}</span>
            <span className="flex flex-col items-center" aria-hidden="true">
              <span className="mt-[15px] h-[11px] w-[11px] rounded-full border-2 border-primary bg-background" />
              <span className="w-0.5 flex-1 bg-border" />
            </span>
            <span className="mb-2 rounded-[10px] border border-dashed border-primary/40 bg-selection/40 px-3.5 py-2.5">
              <span className="block font-semibold">Next meeting · {forkClockTime(new Date(next.start))}</span>
              <span className="text-muted-foreground">
                Prepare: {actions.length === 1 ? '1 open action' : `${actions.length} open actions`}, last time&apos;s summary
              </span>
            </span>
            <span className="pt-3 text-right text-muted-foreground">{willRecord && willRecord.replace(/^./, c => c.toUpperCase())}</span>
          </Link>
        )}
        {detail.recorded.length === 0 && <p className="text-muted-foreground">No recorded meetings in this series yet.</p>}
        {detail.recorded.map((meeting, index) => (
          <button key={meeting.id} type="button" onClick={() => openMeeting(meeting.id, meeting.title)} className={`${ROW} rounded hover:bg-hover/40 ${focusRing}`}>
            <span className="pt-3 text-muted-foreground">{forkShortDay(meeting.started_at)}</span>
            <span className="flex flex-col items-center" aria-hidden="true">
              <span className="mt-4 h-[9px] w-[9px] flex-shrink-0 rounded-full" style={{ background: forkSeriesTint(detail.key) }} />
              {index < detail.recorded.length - 1 && <span className="w-0.5 flex-1 bg-border" />}
            </span>
            <span className="flex min-w-0 flex-col gap-[3px] pb-3.5 pt-2.5">
              <span className="truncate font-semibold">{meetingName(meeting)}</span>
              {meeting.first_line && <span className="line-clamp-2 text-foreground/80">{meeting.first_line}</span>}
            </span>
            <span className="pt-3 text-right text-success">{forkActionsBadge(meeting) ?? ''}</span>
          </button>
        ))}
      </section>

      <aside className="flex w-[360px] flex-shrink-0 flex-col gap-3 overflow-y-auto border-l border-border bg-panel px-5 py-[22px]">
        <h2 className="font-semibold">Open actions in this series</h2>
        {actions.length === 0 && <p className="text-muted-foreground">Nothing open.</p>}
        {actions.map(action => {
          const due = forkDueLabel(action);
          const owner = action.owner_is_me ? 'Me' : forkOwnerName(action).split(/\s+/)[0] || 'No owner';
          return (
            <div key={action.id} className="flex gap-2.5">
              <input type="checkbox" checked={false} onChange={() => tick(action)} aria-label={`Done: ${action.task}`} className="mt-0.5 h-[15px] w-[15px] flex-shrink-0" />
              <button type="button" onClick={() => setOpenId(action.id)} className={`min-w-0 flex-1 rounded text-left ${focusRing}`}>
                <span className="block break-words">{action.task}</span>
                <span className={`text-xs ${due?.overdue ? 'text-destructive' : 'text-muted-foreground'}`}>
                  {owner} · {due ? (due.overdue ? `overdue, ${due.text}` : due.text) : 'no date'}
                </span>
              </button>
            </div>
          );
        })}
        <h2 className="border-t border-border pt-2.5 font-semibold">Decisions log</h2>
        {detail.decisions.length === 0 && <p className="text-muted-foreground">Decisions from this series&apos; summaries appear here.</p>}
        <div className="flex flex-col gap-2.5 leading-[1.45]">
          {detail.decisions.map((decision, index) => (
            <button
              key={`${decision.meeting_id}-${index}`}
              type="button"
              onClick={() => openMeeting(decision.meeting_id, '')}
              className={`rounded-r border-l-2 pl-2.5 text-left hover:bg-hover/40 ${focusRing}`}
              style={{ borderColor: forkSeriesTint(detail.key) }}
            >
              <span className="block break-words">{decision.decision}</span>
              {decision.started_at && <span className="text-xs text-muted-foreground">{forkMeetingDayShort(decision.started_at)}</span>}
            </button>
          ))}
        </div>
      </aside>

      <ForkActionDrawer
        action={opened}
        people={people}
        onClose={() => setOpenId(null)}
        onChanged={() => void load()}
        onDeleted={() => void load()}
        onOpenMeeting={(action, seconds) => {
          if (action.meeting_id) openMeeting(action.meeting_id, action.meeting_title ?? '', seconds);
        }}
      />
      <ForkFieldsDialog
        open={renaming}
        title="Rename series"
        description={`The name shown in Notewright. Leave it empty to go back to the calendar's name${detail.title ? ` (“${detail.title}”)` : ''}.`}
        fields={[{ label: 'Name', value: detail.renamed ? detail.name : '' , placeholder: detail.title ?? detail.name }]}
        saveLabel="Save"
        onClose={() => setRenaming(false)}
        onSave={([value]) => update({ name: value })}
      />
    </div>
  );
}
