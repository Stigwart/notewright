'use client';

// FORK: redesign phase 2 (S01) - Today: the next meeting, the rest of today's
// calendar, recent recordings, and my open actions in a panel on the right.
import React, { useCallback, useEffect, useMemo, useState } from 'react';
import Link from 'next/link';
import { useRouter } from 'next/navigation';
import { RefreshCw } from 'lucide-react';
import { toast } from 'sonner';
import { useSidebar } from '@/components/Sidebar/SidebarProvider';
import { PermissionWarning } from '@/components/PermissionWarning';
import { usePermissionCheck } from '@/hooks/usePermissionCheck';
import { useIsLinux } from '@/hooks/usePlatform';
import { ForkAvatar } from '@/components/ForkAvatar';
import {
  forkActionsAdd, forkActionsOpen, forkActionsSetDone, forkDueLabel, forkGroupOpenActions, forkListenActions, forkOwnerName,
  forkSourceLabel, type ForkListedAction,
} from '@/lib/forkActions';
import { forkListMeeting } from '@/lib/forkMeetingList';
import {
  forkFirstLine, forkLength, forkMeetingName, forkNextLabel, forkShortDay, forkStageShown, forkStartTime,
  useForkMeetings, type ForkMeetingRow,
} from '@/lib/forkMeetings';
import { ForkVoiceButton } from '@/components/ForkVoice';
import { forkOfferOwnerLink } from '@/lib/forkVoice';
import { forkNextMeeting } from '@/lib/forkShell';
import {
  FORK_UPCOMING_POLL_MS, forkListenUpcoming, forkMeetingDayShort, forkMetText, forkOpenExternal, forkPeopleCount,
  forkPersonLabel, forkStaleNote, forkTimeRange, forkTodayOnly, forkUpcomingGet,
  forkUpcomingHref, forkUpcomingList, forkWillRecord, type ForkUpcoming, type ForkUpcomingDetail, type ForkUpcomingRow,
} from '@/lib/forkUpcoming';
import { invoke } from '@tauri-apps/api/core';

const RECENT = 6;
const MINE_SHOWN = 8;
const WAITING_SHOWN = 5;
const focusRing = 'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';
const label = 'text-[11px] font-semibold text-muted-foreground';
const plainButton = `flex h-[30px] items-center rounded-[7px] border border-input bg-card px-3.5 font-medium text-foreground hover:bg-hover/60 ${focusRing}`;

function useUpcoming() {
  const [data, setData] = useState<ForkUpcoming | null>(null);
  const load = useCallback(async (refresh: boolean) => {
    try {
      const next = await forkUpcomingList(refresh);
      setData(next);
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
    const stop = forkListenUpcoming(() => void load(false));
    return () => {
      window.clearInterval(timer);
      window.removeEventListener('focus', whenVisible);
      document.removeEventListener('visibilitychange', whenVisible);
      stop();
    };
  }, [load]);
  return { data, load };
}

function NextCard({ next, autoRecordOn, skipped, onTick }: {
  next: ForkUpcomingRow;
  autoRecordOn: boolean;
  skipped: boolean;
  onTick: (action: ForkListedAction) => void;
}) {
  const [detail, setDetail] = useState<ForkUpcomingDetail | null>(null);
  useEffect(() => {
    let current = true;
    setDetail(null);
    forkUpcomingGet(next.key)
      .then(found => current && setDetail(found))
      .catch(() => undefined);
    const stop = forkListenActions(null, () => {
      forkUpcomingGet(next.key).then(found => current && setDetail(found)).catch(() => undefined);
    });
    return () => {
      current = false;
      stop();
    };
  }, [next.key]);

  const others = (detail?.attendees ?? []).filter(person => !person.is_me);
  const first = others[0];
  const withLine = !detail
    ? forkPeopleCount(next.attendee_count)
    : others.length === 0
      ? 'Just me'
      : others.length === 1 && first
        ? `With ${forkPersonLabel(first)} · ${forkMetText(first.met_count, first.last_met).replace(/^./, c => c.toLowerCase())}`
        : `With ${others.slice(0, 3).map(forkPersonLabel).join(', ')}${others.length > 3 ? ` +${others.length - 3}` : ''}`;
  const record = forkWillRecord(next, autoRecordOn, skipped);
  const between = [...(detail?.actions_mine ?? []), ...(detail?.actions_theirs ?? [])].slice(0, 4);
  const lastLine = forkFirstLine(detail?.last_meeting?.summary_markdown);

  return (
    <section aria-label="Next meeting" className="flex flex-col gap-3.5 rounded-[14px] border border-border bg-panel px-[22px] py-5">
      <div className="flex flex-wrap items-center gap-2.5">
        <span className="rounded-md bg-selection px-2 py-[3px] text-[11px] font-semibold tracking-[.04em] text-primary">
          NEXT · {forkNextLabel(next.start, next.end)}
        </span>
        <span className="text-muted-foreground">
          {forkTimeRange(next.start, next.end)}
          {record && ` · ${record}`}
        </span>
      </div>
      <div className="flex items-end gap-3">
        <div className="min-w-0 flex-1">
          <h2 className="truncate text-2xl font-bold tracking-[-0.01em]">{next.title}</h2>
          <div className="mt-[5px] truncate text-muted-foreground">{withLine}</div>
        </div>
        <Link href={forkUpcomingHref(next.key)} className={plainButton}>Prepare</Link>
        {next.conference_url && (
          <button
            type="button"
            onClick={() => forkOpenExternal(next.conference_url ?? '').catch(() => toast.error('The call link could not be opened.'))}
            className={`h-[30px] rounded-[7px] bg-primary px-4 font-semibold text-primary-foreground hover:bg-primary/90 ${focusRing}`}
          >
            Join
          </button>
        )}
      </div>
      {detail && (detail.last_meeting || between.length > 0) && (
        <div className="grid grid-cols-2 gap-[18px] border-t border-border pt-3.5">
          <div className="flex min-w-0 flex-col gap-1.5">
            <div className={label}>
              {detail.last_meeting ? `LAST TIME, ${forkMeetingDayShort(detail.last_meeting.started_at).toUpperCase()}` : 'LAST TIME'}
            </div>
            <div className="line-clamp-3 leading-[1.45]">
              {detail.last_meeting ? (lastLine ?? 'No summary for that meeting.') : 'No earlier meeting found.'}
            </div>
          </div>
          <div className="flex min-w-0 flex-col gap-[7px]">
            <div className={label}>OPEN ACTIONS BETWEEN YOU</div>
            {between.length === 0 && <div className="text-muted-foreground">None open.</div>}
            {between.map(action => {
              const due = forkDueLabel(action);
              return (
                <label key={action.id} className="flex items-center gap-2">
                  <input type="checkbox" checked={false} onChange={() => onTick(action)} aria-label={`Done: ${action.task}`} className="m-0 h-3.5 w-3.5 flex-shrink-0" />
                  <span className="min-w-0 truncate">{action.task}</span>
                  {!action.owner_is_me && action.owner && (
                    <span className="flex-shrink-0 rounded-lg bg-[#F5E7BE] px-1.5 py-px text-[11px] font-semibold text-[#5C4C1C]">
                      {action.owner.split(/\s+/)[0]}
                    </span>
                  )}
                  {due && (
                    <span className={`flex-shrink-0 text-xs ${due.overdue ? 'text-destructive' : 'text-muted-foreground'}`}>
                      {due.overdue ? 'overdue' : due.text}
                    </span>
                  )}
                </label>
              );
            })}
          </div>
        </div>
      )}
    </section>
  );
}

export function ForkToday() {
  const router = useRouter();
  const { meetings, setCurrentMeeting } = useSidebar();
  const { checkPermissions, isChecking, hasSystemAudio, hasMicrophone } = usePermissionCheck();
  const isLinux = useIsLinux();
  const { data: upcoming, load: loadUpcoming } = useUpcoming();
  const { rows } = useForkMeetings(meetings);
  const [open, setOpen] = useState<ForkListedAction[]>([]);
  const [newAction, setNewAction] = useState('');
  const [autoRecordOn, setAutoRecordOn] = useState(false);
  const [skips, setSkips] = useState<string[]>([]);
  const [refreshing, setRefreshing] = useState(false);
  const [refreshFailed, setRefreshFailed] = useState(false);

  const loadActions = useCallback(() => {
    forkActionsOpen().then(setOpen).catch(error => console.error('Could not load the open actions:', error));
  }, []);
  useEffect(() => {
    loadActions();
    return forkListenActions(null, loadActions);
  }, [loadActions]);
  useEffect(() => {
    invoke<{ enabled: boolean }>('fork_autorecord_get_settings').then(s => setAutoRecordOn(s.enabled)).catch(() => undefined);
    invoke<string[]>('fork_autorecord_skips').then(setSkips).catch(() => undefined);
  }, [upcoming]);

  const events = upcoming?.connected ? upcoming.events : [];
  const next = useMemo(() => forkNextMeeting(events), [events]);
  const later = useMemo(() => forkTodayOnly(events).filter(row => row.key !== next?.key), [events, next]);
  const { mine, others } = useMemo(() => forkGroupOpenActions(open), [open]);
  const recent = (rows ?? []).slice(0, RECENT);

  const tick = (action: ForkListedAction) => {
    setOpen(list => list.filter(a => a.id !== action.id));
    forkActionsSetDone(action.id, true)
      .then(() =>
        toast.success('Marked done', {
          action: { label: 'Undo', onClick: () => void forkActionsSetDone(action.id, false).then(loadActions) },
        }),
      )
      .catch(() => {
        toast.error("Couldn't save the tick");
        loadActions();
      });
  };
  // RD-26: a typed line becomes an action of my own.
  const addAction = () => {
    const line = newAction.trim();
    if (!line) return;
    setNewAction('');
    forkActionsAdd(line)
      .then(saved => {
        void forkOfferOwnerLink(line, saved.id); // RD-31
        return loadActions();
      })
      .catch(error => {
        setNewAction(line);
        toast.error("Couldn't add the action", { description: String(error) });
      });
  };
  const openMeeting = (row: Pick<ForkMeetingRow, 'id' | 'title'>) => {
    setCurrentMeeting({ id: row.id, title: row.title });
    router.push(`/meeting-details?id=${row.id}`);
  };
  const refresh = async () => {
    setRefreshing(true);
    const got = await loadUpcoming(true);
    setRefreshFailed(got === null || got.stale);
    setRefreshing(false);
  };

  return (
    <div className="flex h-full w-full min-w-0 bg-background text-[13px] text-foreground">
      <div className="flex min-w-0 flex-1 flex-col gap-[22px] overflow-y-auto px-7 py-6">
        {!isChecking && !isLinux && (!hasMicrophone || !hasSystemAudio) && (
          <PermissionWarning hasMicrophone={hasMicrophone} hasSystemAudio={hasSystemAudio} onRecheck={checkPermissions} isRechecking={isChecking} />
        )}

        {upcoming?.connected && upcoming.stale && (
          <div role="status" className="flex items-center gap-3 rounded-[10px] border border-warning-border bg-warning px-3 py-2 text-warning-foreground">
            <span className="flex-1">
              {forkStaleNote(upcoming.fetched_at)}
              {refreshFailed && ' Refreshing did not work; try again later.'}
            </span>
            <button type="button" onClick={refresh} disabled={refreshing} className={`flex h-[26px] items-center gap-1.5 rounded-[7px] border border-input bg-card px-2.5 text-foreground hover:bg-hover/60 disabled:opacity-60 ${focusRing}`}>
              <RefreshCw className={`h-3.5 w-3.5 ${refreshing ? 'animate-spin' : ''}`} aria-hidden="true" />
              Refresh
            </button>
          </div>
        )}

        {next && <NextCard next={next} autoRecordOn={autoRecordOn} skipped={skips.includes(next.key)} onTick={tick} />}

        {upcoming?.connected && (
          <section>
            <h2 className="px-1 pb-2 font-semibold">Later today</h2>
            {later.length === 0 ? (
              <p className="rounded-[10px] border border-border px-3.5 py-2.5 text-muted-foreground">
                {next ? 'Nothing else today.' : 'No more meetings today.'}
              </p>
            ) : (
              <ul className="overflow-hidden rounded-[10px] border border-border">
                {later.map((row, index) => (
                  <li key={row.key} className={index > 0 ? 'border-t border-border' : undefined}>
                    <Link href={forkUpcomingHref(row.key)} className={`flex items-center gap-3.5 px-3.5 py-2.5 hover:bg-hover/50 ${focusRing}`}>
                      <span className="w-[92px] flex-shrink-0 tabular-nums text-muted-foreground">{forkTimeRange(row.start, row.end)}</span>
                      <span className="min-w-0 flex-1 truncate font-medium">{row.title}</span>
                      {(row.no_record || skips.includes(row.key)) && (
                        <span className="flex-shrink-0 rounded-[5px] bg-secondary px-[7px] py-0.5 text-[11px] text-muted-foreground">Won&apos;t record</span>
                      )}
                      <span className="flex-shrink-0 text-muted-foreground">
                        {row.attendee_count > 0 && !row.met_before ? 'First meeting' : forkPeopleCount(row.attendee_count)}
                      </span>
                    </Link>
                  </li>
                ))}
              </ul>
            )}
          </section>
        )}

        <section>
          <div className="flex items-baseline px-1 pb-1.5">
            <h2 className="font-semibold">Recent recordings</h2>
            <Link href="/meetings" className={`ml-auto rounded text-primary hover:underline ${focusRing}`}>All meetings</Link>
          </div>
          {rows !== null && recent.length === 0 && (
            <p className="px-1 py-6 text-center text-muted-foreground">
              Recordings will appear here.{autoRecordOn ? ' Auto-record is on.' : ''}
            </p>
          )}
          {recent.map(row => {
            const stage = forkStageShown(row.stage);
            const meta = [
              forkLength(row.duration_seconds),
              row.stage === 'done' ? (row.actions_open > 0 ? `${row.actions_open} open` : '') : stage.text,
            ].filter(Boolean).join(' · ');
            return (
              <button
                key={row.id}
                type="button"
                onClick={() => openMeeting(row)}
                className={`grid w-full grid-cols-[62px_minmax(0,1fr)_auto] items-center gap-3.5 rounded-lg px-3.5 py-[9px] text-left hover:bg-hover/50 ${focusRing}`}
              >
                <span className="whitespace-pre-line leading-[1.3] text-muted-foreground">{`${forkShortDay(row.started_at)}\n${forkStartTime(row.started_at)}`}</span>
                <span className="min-w-0">
                  <span className="block truncate font-semibold">{forkMeetingName(row)}</span>
                  <span className="block truncate text-muted-foreground">{row.first_line ?? (row.stage === 'failed' ? (row.error ?? 'The summary failed.') : '')}</span>
                </span>
                <span className={`text-right ${stage.tone === 'danger' ? 'text-destructive' : 'text-muted-foreground'}`}>{meta}</span>
              </button>
            );
          })}
        </section>
      </div>

      <aside aria-label="Your actions" className="flex w-[300px] flex-shrink-0 flex-col gap-3 overflow-y-auto border-l border-border bg-panel px-[18px] py-5">
        <div className="flex items-baseline">
          <h2 className="font-semibold">Your open actions</h2>
          <Link href="/actions" className={`ml-auto rounded text-primary hover:underline ${focusRing}`}>All</Link>
        </div>
        <form
          onSubmit={event => {
            event.preventDefault();
            addAction();
          }}
        >
          <div className="flex items-center gap-1.5">
            <input
              aria-label="New action"
              placeholder="Say or type an action"
              value={newAction}
              onChange={event => setNewAction(event.target.value)}
              className={`h-7 min-w-0 flex-1 rounded-[7px] border border-input bg-card px-2 text-[13px] text-foreground placeholder:text-muted-foreground ${focusRing}`}
            />
            <ForkVoiceButton />
          </div>
        </form>
        {mine.length === 0 && <p className="text-muted-foreground">Nothing open.</p>}
        {mine.slice(0, MINE_SHOWN).map(action => {
          const due = forkDueLabel(action);
          const meta = `${due ? (due.overdue ? 'Overdue' : due.text) : 'No date'} · ${forkSourceLabel(action, meeting => forkListMeeting(meeting).name).split(' · ')[0]}`;
          return (
            <label key={action.id} className="flex gap-2.5 px-0.5 py-1">
              <input type="checkbox" checked={false} onChange={() => tick(action)} aria-label={`Done: ${action.task}`} className="m-0 mt-0.5 h-3.5 w-3.5 flex-shrink-0" />
              <span className="flex min-w-0 flex-col gap-[3px]">
                <span className="break-words">{action.task}</span>
                <span className={`truncate text-xs ${due?.overdue ? 'text-destructive' : 'text-muted-foreground'}`}>{meta}</span>
              </span>
            </label>
          );
        })}
        {mine.length > MINE_SHOWN && (
          <Link href="/actions" className={`rounded text-xs text-primary hover:underline ${focusRing}`}>{mine.length - MINE_SHOWN} more</Link>
        )}
        {others.length > 0 && (
          <>
            <h2 className="border-t border-border pt-2 font-semibold">Waiting on others</h2>
            {others.slice(0, WAITING_SHOWN).map(action => {
              const due = forkDueLabel(action);
              const owner = (action.owner_is_me ? '' : forkOwnerName(action)) || 'Someone';
              return (
                <div key={action.id} className="flex gap-2.5">
                  <ForkAvatar name={owner} size={22} />
                  <span className="min-w-0">
                    <span className="block break-words">{action.task}</span>
                    <span className={`block text-xs ${due?.overdue ? 'text-destructive' : 'text-muted-foreground'}`}>
                      {owner.split(/\s+/)[0]} · {due ? (due.overdue ? 'overdue' : `due ${due.text}`) : 'no date'}
                    </span>
                  </span>
                </div>
              );
            })}
            {others.length > WAITING_SHOWN && (
              <Link href="/actions" className={`rounded text-xs text-primary hover:underline ${focusRing}`}>{others.length - WAITING_SHOWN} more</Link>
            )}
          </>
        )}
      </aside>
    </div>
  );
}
