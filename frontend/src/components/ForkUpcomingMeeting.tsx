'use client';

// FORK: F12 - the prep page for one upcoming meeting: details, the last
// meeting with the same people (full summary), open actions from every
// earlier matching meeting, and up to ten earlier meetings. Built from the
// last calendar fetch, so it works offline. No AI: everything is assembled
// from what is already stored.

import { useCallback, useEffect, useRef, useState } from 'react';
import Link from 'next/link';
import { useRouter } from 'next/navigation';
import { Video } from 'lucide-react';
import { toast } from 'sonner';
import { useForkTheme } from '@/lib/forkAppearance'; // FORK: redesign
import { useCreateBlockNote } from '@blocknote/react';
import { BlockNoteView } from '@blocknote/shadcn';
import '@blocknote/shadcn/style.css';
import { useSidebar } from '@/components/Sidebar/SidebarProvider';
import { ForkActionRow } from '@/components/ForkActionRow';
import { forkListMeeting } from '@/lib/forkMeetingList';
import {
  forkActionsSetDone,
  forkJumpToTranscript,
  forkListenActions,
  forkMeetingDay,
  type ForkOpenAction,
} from '@/lib/forkActions';
import {
  forkCapList,
  forkListenUpcoming,
  forkMetText,
  forkIsHttpsUrl,
  forkOpenExternal,
  forkPersonHref,
  forkPersonLabel,
  forkReasonLabel,
  forkUpcomingGet,
  forkWhen,
  type ForkPersonSeen,
  type ForkUpcomingDetail,
} from '@/lib/forkUpcoming';

const sectionHeading = 'mb-2 text-xs font-semibold uppercase tracking-wide text-muted-foreground';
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

function Person({ person }: { person: ForkPersonSeen }) {
  return (
    <li className="flex flex-wrap items-baseline gap-x-2 text-sm">
      {person.is_me ? (
        <span className="text-foreground">{forkPersonLabel(person)} (me)</span>
      ) : (
        <>
          {person.met_count > 0 ? (
            <Link href={forkPersonHref(person.key)} className={linkClass}>
              {forkPersonLabel(person)}
            </Link>
          ) : (
            <span className="text-foreground">{forkPersonLabel(person)}</span>
          )}
          <span className="text-xs text-muted-foreground">{forkMetText(person.met_count, person.last_met)}</span>
        </>
      )}
    </li>
  );
}

export function ForkUpcomingMeeting({ eventKey }: { eventKey: string }) {
  const router = useRouter();
  const { setCurrentMeeting } = useSidebar();
  const [detail, setDetail] = useState<ForkUpcomingDetail | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState<Set<string>>(new Set());
  const headingRef = useRef<HTMLHeadingElement>(null);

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

  const openMeeting = (meetingId: string, title: string, seconds: number | null = null) => {
    if (seconds !== null) forkJumpToTranscript(meetingId, seconds);
    setCurrentMeeting({ id: meetingId, title });
    router.push(`/meeting-details?id=${meetingId}`);
  };

  const tick = async (action: ForkOpenAction) => {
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

  const actionList = (label: string, items: ForkOpenAction[]) =>
    items.length > 0 && (
      <div className="mt-3" role="group" aria-label={label}>
        <h3 className="text-sm font-medium text-foreground">
          {label} ({items.length})
        </h3>
        <ul className="divide-y divide-border">
          {items.map(action => (
            <ForkActionRow
              key={action.id}
              action={action}
              busy={busy.has(action.id)}
              onToggle={done => {
                if (done) void tick(action);
              }}
              onJump={() => openMeeting(action.meeting_id, action.meeting_title, action.at_seconds)}
              extra={
                <button
                  type="button"
                  onClick={() => openMeeting(action.meeting_id, action.meeting_title)}
                  className={linkClass}
                >
                  {forkListMeeting({ id: action.meeting_id, title: action.meeting_title }).name}
                  {forkMeetingDay(action.meeting_started_at) && ` · ${forkMeetingDay(action.meeting_started_at)}`}
                </button>
              }
            />
          ))}
        </ul>
      </div>
    );

  const attendees = forkCapList(detail?.attendees ?? []);
  const hasHistory = Boolean(detail?.last_meeting) || (detail?.earlier.length ?? 0) > 0;

  return (
    <div className="h-full w-full overflow-y-auto bg-background">
      <div className="mx-auto w-full max-w-[750px] px-6 pb-16 pt-2">

        {problem && (
          <>
            <h1 ref={headingRef} tabIndex={-1} className="mt-4 text-2xl font-semibold text-foreground focus:outline-none">
              Upcoming meeting
            </h1>
            <p role="alert" className="mt-6 text-sm text-foreground">
              {problem}
            </p>
          </>
        )}

        {detail && (
          <>
            {/* 1. Details */}
            <h1 ref={headingRef} tabIndex={-1} className="mt-4 text-2xl font-semibold text-foreground focus:outline-none">
              {detail.title}
            </h1>
            <p className="mt-1 text-sm text-muted-foreground">{forkWhen(detail.start, detail.end, detail.duration_minutes)}</p>
            <div className="mt-3 flex flex-wrap items-center gap-3">
              {detail.conference_url && forkIsHttpsUrl(detail.conference_url) && (
                <button
                  type="button"
                  onClick={() => void join(detail.conference_url as string)}
                  className="flex h-9 items-center gap-2 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2"
                >
                  <Video className="h-4 w-4" aria-hidden="true" />
                  Join
                </button>
              )}
              {detail.no_record && (
                <span className="rounded-md bg-secondary px-2.5 py-1 text-sm text-foreground">
                  #norecord – this meeting will not be recorded automatically.
                </span>
              )}
            </div>

            <section className="mt-8" aria-labelledby="fork-prep-details">
              <h2 id="fork-prep-details" className={sectionHeading}>
                Details
              </h2>
              {detail.organiser && (
                <div className="mb-2">
                  <span className="text-sm text-muted-foreground">Organiser: </span>
                  <ul className="inline">
                    <Person person={detail.organiser} />
                  </ul>
                </div>
              )}
              {attendees.shown.length > 0 ? (
                <ul className="space-y-1" aria-label="Attendees">
                  {attendees.shown.map(person => (
                    <Person key={person.key} person={person} />
                  ))}
                  {attendees.more > 0 && <li className="text-sm text-muted-foreground">and {attendees.more} more</li>}
                </ul>
              ) : (
                <p className="text-sm text-muted-foreground">No other attendees.</p>
              )}
              {detail.description && (
                <div className="mt-4">
                  <h3 className="text-sm font-medium text-foreground">Agenda</h3>
                  {/* Untrusted calendar text: shown as plain text, links are not live. */}
                  <p className="mt-1 whitespace-pre-wrap break-words text-sm text-foreground">{detail.description}</p>
                </div>
              )}
            </section>

            {!hasHistory ? (
              <p className="mt-8 border-y border-border py-3 text-sm text-muted-foreground">No previous meetings</p>
            ) : (
              <>
                {/* 2. Last meeting */}
                {detail.last_meeting && (
                  <section className="mt-8" aria-labelledby="fork-prep-last">
                    <h2 id="fork-prep-last" className={sectionHeading}>
                      Last meeting
                    </h2>
                    <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
                      <span className="text-base font-medium text-foreground">
                        {forkListMeeting({ id: detail.last_meeting.meeting_id, title: detail.last_meeting.title }).name}
                      </span>
                      <span className="text-sm text-muted-foreground">{forkMeetingDay(detail.last_meeting.started_at)}</span>
                      <span className="rounded-full bg-secondary px-2 py-0.5 text-xs text-foreground">
                        {forkReasonLabel(detail.last_meeting.reason)}
                      </span>
                      <button
                        type="button"
                        onClick={() => {
                          const last = detail.last_meeting;
                          if (last) openMeeting(last.meeting_id, last.title);
                        }}
                        className={`text-sm ${linkClass}`}
                      >
                        Open meeting
                      </button>
                    </div>
                    <div className="mt-3 rounded-md border border-border py-2">
                      {detail.last_meeting.summary_markdown ? (
                        <ForkReadOnlySummary markdown={detail.last_meeting.summary_markdown} />
                      ) : (
                        <p className="px-3 text-sm text-muted-foreground">No summary for this meeting.</p>
                      )}
                    </div>
                  </section>
                )}

                {/* 3. Actions */}
                {(detail.actions_mine.length > 0 || detail.actions_theirs.length > 0) && (
                  <section className="mt-8" aria-labelledby="fork-prep-actions">
                    <h2 id="fork-prep-actions" className={sectionHeading}>
                      Open actions
                    </h2>
                    {actionList('Mine', detail.actions_mine)}
                    {actionList('Theirs', detail.actions_theirs)}
                  </section>
                )}

                {/* 4. Earlier meetings */}
                {detail.earlier.length > 0 && (
                  <section className="mt-8" aria-labelledby="fork-prep-earlier">
                    <h2 id="fork-prep-earlier" className={sectionHeading}>
                      Earlier meetings
                    </h2>
                    <ul className="divide-y divide-border border-y border-border">
                      {detail.earlier.map(meeting => (
                        <li key={meeting.meeting_id}>
                          <button
                            type="button"
                            onClick={() => openMeeting(meeting.meeting_id, meeting.title)}
                            className="flex w-full flex-col gap-0.5 px-2 py-2.5 text-left hover:bg-panel focus-visible:bg-panel focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
                          >
                            <span className="flex flex-wrap items-baseline gap-x-3">
                              <span className="text-sm tabular-nums text-muted-foreground">{forkMeetingDay(meeting.started_at)}</span>
                              <span className="text-sm font-medium text-foreground">
                                {forkListMeeting({ id: meeting.meeting_id, title: meeting.title }).name}
                              </span>
                              <span className="rounded-full bg-secondary px-2 py-0.5 text-xs text-foreground">
                                {forkReasonLabel(meeting.reason)}
                              </span>
                            </span>
                            {meeting.first_line && <span className="text-sm text-muted-foreground">{meeting.first_line}</span>}
                          </button>
                        </li>
                      ))}
                    </ul>
                  </section>
                )}
              </>
            )}
          </>
        )}
      </div>
    </div>
  );
}
