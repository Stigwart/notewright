'use client';

// FORK: F12, redesign S12 - the prep page for one upcoming meeting: the last
// meeting with the same people (first line, decisions, the full summary on
// request), open actions from every earlier matching meeting, up to ten
// earlier meetings, and the people and agenda in a panel on the right. Built from the
// last calendar fetch, so it works offline. No AI: everything is assembled
// from what is already stored.

import { useCallback, useEffect, useRef, useState } from 'react';
import Link from 'next/link';
import { useRouter } from 'next/navigation';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';
import { useForkTheme } from '@/lib/forkAppearance'; // FORK: redesign
import { useCreateBlockNote } from '@blocknote/react';
import { BlockNoteView } from '@blocknote/shadcn';
import '@blocknote/shadcn/style.css';
import { useSidebar } from '@/components/Sidebar/SidebarProvider';
import { ForkAvatar } from '@/components/ForkAvatar';
import { ForkToolbarSlot } from '@/components/ForkToolbarSlot';
import { forkPersonHref } from '@/lib/forkPeople';
import { forkFirstLine, forkNextLabel } from '@/lib/forkMeetings';
import { forkListMeeting } from '@/lib/forkMeetingList';
import {
  forkActionsGet,
  forkActionsSetDone,
  forkDueLabel,
  forkJumpToTranscript,
  forkListenActions,
  forkMeetingDay,
  forkActionMeeting,
  type ForkListedAction,
} from '@/lib/forkActions';
import {
  forkCapList,
  forkDuration,
  forkMeetingDayShort,
  forkTimeRange,
  forkListenUpcoming,
  forkMetText,
  forkIsHttpsUrl,
  forkOpenExternal,
  forkPersonLabel,
  forkReasonLabel,
  forkUpcomingGet,
  type ForkUpcomingDetail,
} from '@/lib/forkUpcoming';

const linkClass =
  'rounded-sm text-primary underline-offset-2 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';

/** A summary shown read-only with the app's Markdown renderer. */
function ForkReadOnlySummary({ markdown }: { markdown: string }) {
  const editor = useCreateBlockNote();
  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const blocks = await editor.tryParseMarkdownToBlocks(markdown);
        if (!cancelled) editor.replaceBlocks(editor.document, blocks);
      } catch (error) {
        console.error('Could not show the summary:', error);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [editor, markdown]);
  const theme = useForkTheme();
  return (
    <BlockNoteView editor={editor} editable={false} theme={theme} />
  );
}

export function ForkUpcomingMeeting({ eventKey }: { eventKey: string }) {
  const router = useRouter();
  const { setCurrentMeeting } = useSidebar();
  const [detail, setDetail] = useState<ForkUpcomingDetail | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState<Set<string>>(new Set());
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [decisions, setDecisions] = useState<string[]>([]);
  const [showSummary, setShowSummary] = useState(false);
  const [autoOn, setAutoOn] = useState(false);
  const [skips, setSkips] = useState<string[]>([]);

  const load = useCallback(async () => {
    try {
      setDetail(await forkUpcomingGet(eventKey));
      setProblem(null);
    } catch (error) {
      setDetail(null);
      setProblem(String(error));
    }
  }, [eventKey]);

  useEffect(() => {
    void load();
    const stopUpcoming = forkListenUpcoming(() => void load());
    const stopActions = forkListenActions(null, () => void load());
    return () => {
      stopUpcoming();
      stopActions();
    };
  }, [load]);

  // Focus moves to the page heading on navigation.
  const loaded = detail !== null || problem !== null;
  useEffect(() => {
    if (loaded) headingRef.current?.focus();
  }, [loaded, eventKey]);

  const openMeeting = (meetingId: string | null, title: string | null, seconds: number | null = null) => {
    if (!meetingId) return;
    if (seconds !== null) forkJumpToTranscript(meetingId, seconds);
    setCurrentMeeting({ id: meetingId, title: title ?? '' });
    router.push(`/meeting-details?id=${meetingId}`);
  };

  const tick = async (action: ForkListedAction) => {
    setBusy(current => new Set(current).add(action.id));
    try {
      await forkActionsSetDone(action.id, true);
      setDetail(current =>
        current && {
          ...current,
          actions_mine: current.actions_mine.filter(a => a.id !== action.id),
          actions_theirs: current.actions_theirs.filter(a => a.id !== action.id),
        },
      );
    } catch (error) {
      toast.error("Couldn't save the tick", { description: String(error) });
    } finally {
      setBusy(current => {
        const next = new Set(current);
        next.delete(action.id);
        return next;
      });
    }
  };

  const join = async (url: string) => {
    try {
      await forkOpenExternal(url);
    } catch (error) {
      toast.error("Couldn't open the call link", { description: String(error) });
    }
  };

  // FORK: redesign S12 - the last meeting's decisions, as chips on its card.
  const lastId = detail?.last_meeting?.meeting_id ?? null;
  useEffect(() => {
    setDecisions([]);
    setShowSummary(false);
    if (!lastId) return;
    let current = true;
    forkActionsGet(lastId)
      .then(view => current && setDecisions(view.decisions.map(decision => decision.decision)))
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [lastId]);

  // RD-23: auto-record can be switched off for this one event.
  const loadRecording = useCallback(() => {
    invoke<{ enabled: boolean }>('fork_autorecord_get_settings').then(s => setAutoOn(s.enabled)).catch(() => undefined);
    invoke<string[]>('fork_autorecord_skips').then(setSkips).catch(() => undefined);
  }, []);
  useEffect(loadRecording, [loadRecording, eventKey]);
  const skipped = skips.includes(eventKey);
  const willRecord = autoOn && !skipped && !(detail?.no_record ?? false);
  const recordNote = !autoOn
    ? 'Auto-record is off in Settings.'
    : detail?.no_record
      ? 'This event is marked #norecord in your calendar.'
      : willRecord
        ? 'This meeting will be recorded automatically when the call starts.'
        : 'Auto-record is off for this meeting.';
  const setSkip = async (skip: boolean) => {
    if (!detail) return;
    try {
      setSkips(await invoke<string[]>('fork_autorecord_set_skip', { eventKey, end: detail.end, skip }));
    } catch (error) {
      toast.error("Couldn't save that", { description: String(error) });
    }
  };

  const others = (detail?.attendees ?? []).filter(person => !person.is_me && person.key !== detail?.organiser?.key);
  const organiser = detail?.organiser && !detail.organiser.is_me ? detail.organiser : null;
  const people = forkCapList([...(organiser ? [organiser] : []), ...others]);
  const between = [...(detail?.actions_mine ?? []), ...(detail?.actions_theirs ?? [])];
  const hasHistory = Boolean(detail?.last_meeting) || (detail?.earlier.length ?? 0) > 0;
  const label = 'text-[11px] font-semibold text-muted-foreground';
  const lastLine = forkFirstLine(detail?.last_meeting?.summary_markdown);

  return (
    <div className="flex h-full w-full min-w-0 bg-background text-[13px] text-foreground">
      <ForkToolbarSlot>
        <Link href="/" className={`rounded-sm text-muted-foreground hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring`}>
          Today
        </Link>
        <span className="text-muted-foreground/60" aria-hidden="true">/</span>
        <span className="min-w-0 truncate font-semibold">{detail?.title ?? 'Meeting prep'}</span>
        <div data-tauri-drag-region className="h-full min-w-2 flex-1" />
        {detail && (
          <label className="flex flex-shrink-0 items-center gap-2 text-foreground/80" title={recordNote}>
            Auto-record
            <button
              type="button"
              role="switch"
              aria-checked={willRecord}
              aria-label="Auto-record this meeting"
              aria-description={recordNote}
              disabled={!autoOn || detail.no_record}
              onClick={() => void setSkip(!skipped)}
              className={`relative h-[18px] w-8 rounded-full transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-60 ${willRecord ? 'bg-success' : 'bg-input'}`}
            >
              <span className={`absolute top-0.5 h-3.5 w-3.5 rounded-full bg-white transition-[left] ${willRecord ? 'left-4' : 'left-0.5'}`} />
            </button>
          </label>
        )}
        {detail?.conference_url && forkIsHttpsUrl(detail.conference_url) && (
          <button
            type="button"
            onClick={() => void join(detail.conference_url as string)}
            className="h-7 flex-shrink-0 rounded-[7px] bg-primary px-4 font-semibold text-primary-foreground hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
          >
            Join
          </button>
        )}
      </ForkToolbarSlot>

      <section className="flex min-w-0 flex-1 flex-col gap-[22px] overflow-y-auto px-9 py-[26px]">
        {problem && (
          <>
            <h1 ref={headingRef} tabIndex={-1} className="text-[26px] font-bold focus:outline-none">Upcoming meeting</h1>
            <p role="alert">{problem}</p>
          </>
        )}

        {detail && (
          <>
            <div>
              <div className="text-[11px] font-semibold uppercase tracking-[.04em] text-primary">
                {forkNextLabel(detail.start, detail.end)} · {forkTimeRange(detail.start, detail.end)} · {forkDuration(detail.duration_minutes)}
              </div>
              <h1 ref={headingRef} tabIndex={-1} className="mt-1.5 break-words text-[26px] font-bold leading-tight focus:outline-none">
                {detail.title}
              </h1>
              <p className="mt-1 text-muted-foreground">{recordNote}</p>
            </div>

            {!hasHistory && <p className="border-y border-border py-3 text-muted-foreground">No previous meetings</p>}

            {detail.last_meeting && (
              <div className="flex flex-col gap-2" role="group" aria-label="Last meeting">
                <h2 className={label}>
                  LAST MEETING · {forkMeetingDay(detail.last_meeting.started_at).toUpperCase()} ·{' '}
                  {forkReasonLabel(detail.last_meeting.reason).toUpperCase()}
                </h2>
                <div className="flex flex-col gap-2.5 rounded-xl border border-border px-[18px] py-4 leading-[1.55]">
                  <span className="font-semibold">
                    {forkListMeeting({ id: detail.last_meeting.meeting_id, title: detail.last_meeting.title }).name}
                  </span>
                  {!detail.last_meeting.summary_markdown ? (
                    <span className="text-muted-foreground">No summary for this meeting.</span>
                  ) : showSummary ? (
                    <div className="fork-compact -mx-[54px]">
                      <ForkReadOnlySummary markdown={detail.last_meeting.summary_markdown} />
                    </div>
                  ) : (
                    <span className="text-sm">{lastLine ?? 'The summary has no opening line.'}</span>
                  )}
                  {decisions.length > 0 && (
                    <span className="flex flex-wrap gap-2">
                      {decisions.slice(0, 4).map((decision, index) => (
                        <span key={index} className="rounded-[10px] bg-decision px-[9px] py-[3px] text-xs text-primary">
                          Decided: {decision}
                        </span>
                      ))}
                    </span>
                  )}
                  <span className="flex flex-wrap gap-4">
                    <button
                      type="button"
                      onClick={() => {
                        const last = detail.last_meeting;
                        if (last) openMeeting(last.meeting_id, last.title);
                      }}
                      className={`font-medium ${linkClass}`}
                    >
                      Open meeting →
                    </button>
                    {detail.last_meeting.summary_markdown && (
                      <button type="button" aria-expanded={showSummary} onClick={() => setShowSummary(!showSummary)} className={linkClass}>
                        {showSummary ? 'Hide the full summary' : 'Show the full summary'}
                      </button>
                    )}
                  </span>
                </div>
              </div>
            )}

            {between.length > 0 && (
              <div className="flex flex-col gap-1" role="group" aria-label="Open actions between you">
                <h2 className={`${label} pb-1`}>OPEN ACTIONS BETWEEN YOU</h2>
                {between.map(action => {
                  const due = forkDueLabel(action);
                  const who = action.owner_is_me ? 'Me' : action.owner?.split(/\s+/)[0] || 'Someone';
                  return (
                    <div key={action.id} className="flex items-center gap-3 border-b border-border px-1 py-[9px] last:border-b-0">
                      <input
                        type="checkbox"
                        checked={false}
                        disabled={busy.has(action.id)}
                        onChange={() => void tick(action)}
                        aria-label={`Done: ${action.task}`}
                        className="m-0 h-[15px] w-[15px] flex-shrink-0"
                      />
                      <button
                        type="button"
                        onClick={() => openMeeting(action.meeting_id, action.meeting_title, action.at_seconds)}
                        title={`From ${forkListMeeting(forkActionMeeting(action)).name}`}
                        className="min-w-0 flex-1 truncate rounded-sm text-left text-sm hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                      >
                        {action.task}
                      </button>
                      <span className={`flex-shrink-0 ${due?.overdue ? 'text-destructive' : 'text-muted-foreground'}`}>
                        {who} · {due ? (due.overdue ? 'overdue' : due.text) : 'no date'}
                      </span>
                    </div>
                  );
                })}
              </div>
            )}

            {detail.earlier.length > 0 && (
              <div className="flex flex-col gap-1" role="group" aria-label="Earlier meetings">
                <h2 className={`${label} pb-1`}>EARLIER MEETINGS</h2>
                {detail.earlier.map(meeting => (
                  <button
                    key={meeting.meeting_id}
                    type="button"
                    onClick={() => openMeeting(meeting.meeting_id, meeting.title)}
                    className="flex gap-3 rounded-md px-1 py-1.5 text-left hover:bg-hover/50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                  >
                    <span className="w-20 flex-shrink-0 text-muted-foreground">{forkMeetingDayShort(meeting.started_at)}</span>
                    <span className="min-w-0 flex-1 truncate">
                      {forkListMeeting({ id: meeting.meeting_id, title: meeting.title }).name}
                      {meeting.first_line && <span className="text-muted-foreground"> – {meeting.first_line}</span>}
                    </span>
                    <span className="flex-shrink-0 text-muted-foreground">{forkReasonLabel(meeting.reason)}</span>
                  </button>
                ))}
              </div>
            )}
          </>
        )}
      </section>

      {detail && (
        <aside aria-label="People and agenda" className="flex w-[320px] flex-shrink-0 flex-col gap-3 overflow-y-auto border-l border-border bg-panel px-5 py-[22px]">
          <h2 className="font-semibold">People</h2>
          {people.shown.length === 0 && <p className="text-muted-foreground">No other attendees.</p>}
          {people.shown.map(person => {
            const name = forkPersonLabel(person);
            const note = [person.key === organiser?.key ? 'Organiser' : '', forkMetText(person.met_count, person.last_met)].filter(Boolean).join(' · ');
            const inner = (
              <>
                <ForkAvatar name={name} tintKey={person.key} size={30} />
                <span className="flex min-w-0 flex-col">
                  <span className="truncate font-semibold">{name}</span>
                  <span className="truncate text-xs text-muted-foreground">{note}</span>
                </span>
              </>
            );
            return (
              <div key={person.key} className="flex flex-col gap-1">
                {person.person_id ? (
                  <Link href={forkPersonHref(person.person_id)} className="flex items-center gap-2.5 rounded-md hover:bg-hover/50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
                    {inner}
                  </Link>
                ) : (
                  <div className="flex items-center gap-2.5">{inner}</div>
                )}
                {/* My notes about them, from their People page. */}
                {person.notes && <p className="whitespace-pre-wrap pl-10 text-xs leading-normal text-foreground/80">{person.notes}</p>}
              </div>
            );
          })}
          {people.more > 0 && <p className="text-muted-foreground">and {people.more} more</p>}
          <div className="flex items-center gap-2.5">
            <ForkAvatar name="Me" me size={30} />
            <span className="font-semibold">You</span>
          </div>
          {detail.description && (
            <>
              <h2 className="border-t border-border pt-2.5 font-semibold">Agenda from the invite</h2>
              {/* Untrusted calendar text: shown as plain text, links are not live. */}
              <p className="whitespace-pre-wrap break-words leading-[1.55] text-foreground/80">{detail.description}</p>
            </>
          )}
        </aside>
      )}
    </div>
  );
}
