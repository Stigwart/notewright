'use client';

// FORK: redesign phase 6 (S04) - the recording screen: a top bar with the
// timer, Mark action, Pause and Stop, then the live transcript, my notes, and
// the open actions with the people on the call.

import React, { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { Plus } from 'lucide-react';
import { toast } from 'sonner';
import { useRecordingState } from '@/contexts/RecordingStateContext';
import { useTranscripts } from '@/contexts/TranscriptContext';
import { ForkLiveNotes } from '@/components/ForkLiveNotes';
import {
  FORK_MARK_EVENT, forkCallPeople, forkClearMarks, forkCurrentEvent, forkLiveItems,
  forkLiveSpeaker, forkMarkAction, forkMarks, forkOnMarks, forkOrList, forkRequestStop,
} from '@/lib/forkRecording';
import {
  forkActionsAdd, forkActionsChange, forkActionsOpen, forkClock, forkDueLabel, forkListenActions, forkMeetingDay,
  forkOwnerName, forkSortOpenActions, type ForkListedAction,
} from '@/lib/forkActions';
import { forkFirstLine } from '@/lib/forkMeetings';
import { forkPersonLabel, forkUpcomingGet, forkUpcomingList, type ForkUpcomingDetail } from '@/lib/forkUpcoming';
import type { Transcript } from '@/types';

const focusRing = 'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';
const barButton = `h-[30px] flex-shrink-0 rounded-[7px] border border-border bg-background px-3 text-[13px] font-medium hover:bg-hover/60 disabled:cursor-not-allowed disabled:opacity-50 ${focusRing}`;

interface AutoRecordReport {
  status: { state: string; app?: string } | null;
}

/** Marks an action now, wherever in the window the request came from. */
function useMarkAction() {
  const { isRecording, activeDuration } = useRecordingState();
  const clock = useRef({ seconds: 0, at: 0, running: false });
  const { isPaused } = useRecordingState();
  useEffect(() => {
    clock.current = { seconds: activeDuration ?? 0, at: Date.now(), running: isRecording && !isPaused };
  }, [activeDuration, isRecording, isPaused]);
  return useCallback(() => {
    if (!isRecording) return;
    const { seconds, at, running } = clock.current;
    const now = seconds + (running ? Math.min((Date.now() - at) / 1000, 1) : 0);
    forkMarkAction(now)
      .then(() => toast.success(`Action marked at ${forkClock(now)}`, { description: 'Added to My notes; the summary fills it in.' }))
      .catch(error => toast.error("Couldn't mark the action", { description: String(error) }));
  }, [isRecording]);
}

/** Mounted once in the layout: ⌘⇧A and the menu-bar menu's "Mark an action" work on every page. */
export function ForkMarkActionListener() {
  const { isRecording } = useRecordingState();
  const mark = useMarkAction();
  const markRef = useRef(mark);
  markRef.current = mark;

  useEffect(() => {
    if (isRecording) forkClearMarks();
  }, [isRecording]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.metaKey && event.shiftKey && !event.altKey && !event.ctrlKey && event.key.toLowerCase() === 'a') {
        event.preventDefault();
        markRef.current();
      }
    };
    const onMark = () => markRef.current();
    window.addEventListener('keydown', onKey);
    window.addEventListener(FORK_MARK_EVENT, onMark);
    const unlisten = listen(FORK_MARK_EVENT, () => markRef.current());
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener(FORK_MARK_EVENT, onMark);
      unlisten.then(fn => fn());
    };
  }, []);
  return null;
}

function LiveTranscript({ lines, marks }: { lines: Transcript[]; marks: number[] }) {
  const items = useMemo(() => forkLiveItems(lines, marks), [lines, marks]);
  const boxRef = useRef<HTMLDivElement>(null);
  const [following, setFollowing] = useState(true);

  useEffect(() => {
    const box = boxRef.current;
    if (box && following) box.scrollTop = box.scrollHeight;
  }, [items, following]);

  const onScroll = () => {
    const box = boxRef.current;
    if (!box) return;
    setFollowing(box.scrollHeight - box.scrollTop - box.clientHeight < 40);
  };

  return (
    <section aria-label="Live transcript" className="flex min-h-0 min-w-0 flex-col border-r border-border bg-panel">
      <div className="flex items-baseline gap-2 px-[22px] pb-2.5 pt-4">
        <h2 className="flex-shrink-0 font-semibold">Live transcript</h2>
        {following ? (
          <span className="min-w-0 truncate text-xs text-muted-foreground">Auto-scrolls · scroll up to pause</span>
        ) : (
          <button type="button" onClick={() => setFollowing(true)} className={`min-w-0 truncate rounded text-xs text-primary hover:underline ${focusRing}`}>
            Paused · jump to latest
          </button>
        )}
      </div>
      <div ref={boxRef} onScroll={onScroll} className="flex min-h-0 flex-1 flex-col gap-3.5 overflow-y-auto px-[22px] pb-4 text-sm leading-[1.55]">
        {items.length === 0 && <p className="text-muted-foreground">Words appear here a few seconds after they are spoken.</p>}
        {items.map((item, index) => {
          if (item.kind === 'mark') {
            return (
              <div key={`mark-${item.at}-${index}`} className="rounded-lg bg-success/15 px-2.5 py-2 text-[13px] text-foreground">
                <span className="font-semibold">Action marked at {forkClock(item.at)}</span>
                <span className="text-muted-foreground"> · the summary fills it in from the transcript</span>
              </div>
            );
          }
          const speaker = forkLiveSpeaker(item.line.speaker);
          return (
            <div key={item.line.id}>
              {speaker && <span className={`font-semibold ${speaker === 'Me' ? 'text-primary' : 'text-warning-foreground'}`}>{speaker} </span>}
              <span className="text-[11px] text-muted-foreground">{forkClock(item.at)}</span>
              <br />
              <span className={item.line.is_partial ? 'text-muted-foreground' : ''}>{item.line.text}</span>
            </div>
          );
        })}
      </div>
    </section>
  );
}

function ActionRow({ action, done, onTick, people }: { action: ForkListedAction; done: boolean; onTick: () => void; people: boolean }) {
  const owner = action.owner_is_me ? 'Me' : forkOwnerName(action).split(/\s+/)[0] || 'No owner';
  const due = forkDueLabel(action);
  const from = action.meeting_title
    ? `from ${action.meeting_title}${action.meeting_started_at ? `, ${forkMeetingDay(action.meeting_started_at)}` : ''}`
    : action.source === 'voice' ? 'said by you' : 'added by you';
  return (
    <label className={`flex cursor-pointer gap-2.5 rounded-[10px] border p-2.5 ${done ? 'border-transparent text-muted-foreground' : due?.overdue ? 'border-record/30 bg-background' : 'border-border bg-background'}`}>
      <input type="checkbox" checked={done} disabled={done} onChange={onTick} aria-label={`Done: ${action.task}`} className="mt-0.5 h-[15px] w-[15px] flex-shrink-0" />
      <span className="flex min-w-0 flex-col gap-0.5">
        <span className={done ? 'line-through' : ''}>{action.task}</span>
        <span className={`text-xs ${!done && due?.overdue ? 'text-destructive' : 'text-muted-foreground'}`}>
          {done
            ? `${owner} · ticked during this call`
            : [people ? owner : null, due ? (due.overdue ? `${due.text}, overdue` : due.text) : null, from].filter(Boolean).join(' · ')}
        </span>
      </span>
    </label>
  );
}

function CallActions({ detail }: { detail: ForkUpcomingDetail | null }) {
  const [mine, setMine] = useState<ForkListedAction[]>([]);
  const [ticked, setTicked] = useState<ForkListedAction[]>([]);
  const [text, setText] = useState('');
  const [adding, setAdding] = useState(false);

  useEffect(() => {
    if (detail) return;
    const load = () => forkActionsOpen().then(list => setMine(list.filter(action => action.owner_is_me))).catch(() => {});
    load();
    return forkListenActions(null, () => void load());
  }, [detail]);

  const tickedIds = useMemo(() => new Set(ticked.map(action => action.id)), [ticked]);
  const open = useMemo(() => {
    const list = detail ? [...detail.actions_mine, ...detail.actions_theirs] : mine;
    return forkSortOpenActions(list.filter(action => !action.done && !tickedIds.has(action.id))).slice(0, detail ? 30 : 12);
  }, [detail, mine, tickedIds]);

  const tick = (action: ForkListedAction) => {
    setTicked(list => [...list, action]);
    forkActionsChange(action.id, { status: 'done' }).catch(error => {
      setTicked(list => list.filter(other => other.id !== action.id));
      toast.error("Couldn't save the tick", { description: String(error) });
    });
  };

  const add = (event: React.FormEvent) => {
    event.preventDefault();
    const line = text.trim();
    if (!line || adding) return;
    setAdding(true);
    forkActionsAdd(line)
      .then(() => {
        setText('');
        toast.success('Action added', { description: 'It is in All actions.' });
      })
      .catch(error => toast.error("Couldn't add the action", { description: String(error) }))
      .finally(() => setAdding(false));
  };

  const others = detail ? detail.attendees.filter(person => !person.is_me).map(forkPersonLabel) : [];
  const lastLine = forkFirstLine(detail?.last_meeting?.summary_markdown);

  return (
    <aside aria-label="Open actions" className="flex min-h-0 min-w-0 flex-col bg-panel">
      <h2 className="px-5 pb-1 pt-4 font-semibold">{detail ? 'Open actions with these people' : 'Your open actions'}</h2>
      <p className="px-5 pb-2.5 text-xs text-muted-foreground">
        {detail
          ? `From earlier meetings like this one${others.length ? `, and with ${forkOrList(others)}` : ''}`
          : 'No calendar meeting matches this recording, so these are your own.'}
      </p>
      <div className="flex min-h-0 flex-1 flex-col gap-1.5 overflow-y-auto px-3 pb-3">
        {open.length === 0 && ticked.length === 0 && <p className="px-2 text-muted-foreground">Nothing open.</p>}
        {open.map(action => <ActionRow key={action.id} action={action} done={false} onTick={() => tick(action)} people={!!detail} />)}
        {ticked.map(action => <ActionRow key={action.id} action={action} done onTick={() => {}} people={!!detail} />)}
        {detail?.last_meeting && lastLine && (
          <div className="mt-2 flex flex-col gap-1 rounded-[10px] bg-selection/60 p-3">
            <span className="text-[11px] font-semibold uppercase tracking-wide text-primary">
              Last time · {forkMeetingDay(detail.last_meeting.started_at)}
            </span>
            <span className="leading-[1.45]">{lastLine}</span>
          </div>
        )}
      </div>
      <form onSubmit={add} className="border-t border-border px-4 py-3">
        <label className="flex items-center gap-2 rounded-lg border border-dashed border-border px-2.5 py-2 text-muted-foreground focus-within:border-primary">
          <Plus className="h-3.5 w-3.5 flex-shrink-0" aria-hidden="true" />
          <input
            value={text}
            onChange={event => setText(event.target.value)}
            disabled={adding}
            aria-label="Add an action quietly"
            placeholder="Add an action quietly (typed, not spoken)"
            className="min-w-0 flex-1 bg-transparent text-foreground placeholder:text-muted-foreground focus:outline-none"
          />
        </label>
      </form>
    </aside>
  );
}

export interface ForkRecordingViewProps {
  title: string;
  /** "Auto-recorded from Google Meet · Ed, Ana" */
  subtitle: string;
  seconds: number;
  paused: boolean;
  /** Set once the recording has been stopped: what is happening now. */
  ending: string | null;
  busy: boolean;
  lines: Transcript[];
  marks: number[];
  detail: ForkUpcomingDetail | null;
  notes: React.ReactNode;
  onMark: () => void;
  onPause: () => void;
  onStop: () => void;
}

/** The screen itself, from plain values. */
export function ForkRecordingView(props: ForkRecordingViewProps) {
  const { title, subtitle, seconds, paused, ending, busy, lines, marks, detail, notes, onMark, onPause, onStop } = props;
  return (
    <div className="flex h-full w-full min-w-0 flex-col bg-background text-[13px] text-foreground">
      <header data-tauri-drag-region className="flex h-16 flex-shrink-0 items-center gap-4 border-b border-record/20 bg-record/5 px-6">
        <span aria-hidden="true" className={`h-3 w-3 flex-shrink-0 rounded-full bg-record ring-4 ring-record/15 ${paused || ending ? 'opacity-40' : ''}`} />
        <div data-tauri-drag-region className="flex min-w-0 flex-col">
          <h1 data-tauri-drag-region className="truncate text-base font-semibold">{title}</h1>
          <span data-tauri-drag-region className="truncate text-xs text-muted-foreground">{subtitle}</span>
        </div>
        <span data-tauri-drag-region aria-label="Recording time" className="ml-3 flex-shrink-0 text-[22px] font-semibold tabular-nums">
          {forkClock(seconds)}
        </span>
        {paused && !ending && <span className="flex-shrink-0 text-xs font-medium text-muted-foreground">Paused</span>}
        <div data-tauri-drag-region className="h-full min-w-2 flex-1" />
        {ending ? (
          <span role="status" className="flex-shrink-0 text-muted-foreground">{ending}</span>
        ) : (
          <>
            <button type="button" onClick={onMark} className={barButton}>Mark action <kbd className="font-sans text-muted-foreground">⌘⇧A</kbd></button>
            <button type="button" onClick={onPause} disabled={busy} className={barButton}>{paused ? 'Resume' : 'Pause'}</button>
            <button
              type="button"
              onClick={onStop}
              className="flex h-[30px] flex-shrink-0 items-center gap-1.5 rounded-[7px] bg-record px-4 font-semibold text-white hover:bg-record/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-record focus-visible:ring-offset-2 focus-visible:ring-offset-background"
            >
              <span aria-hidden="true" className="h-[9px] w-[9px] rounded-sm bg-white" />
              Stop
            </button>
          </>
        )}
      </header>
      <div className="grid min-h-0 flex-1 grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)_minmax(240px,340px)]">
        <LiveTranscript lines={lines} marks={marks} />
        <div className="flex min-h-0 min-w-0 flex-col border-r border-border">{notes}</div>
        <CallActions detail={detail} />
      </div>
    </div>
  );
}

export function ForkRecordingScreen() {
  const { isRecording, isPaused, activeDuration, isStopping, isProcessing, isSaving } = useRecordingState();
  const { meetingTitle, transcripts } = useTranscripts();
  const marks = useSyncExternalStore(forkOnMarks, forkMarks, forkMarks);
  const mark = useMarkAction();
  const [detail, setDetail] = useState<ForkUpcomingDetail | null>(null);
  const [autoApp, setAutoApp] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  // RD-37: the calendar event happening now, looked up when the recording starts.
  useEffect(() => {
    if (!isRecording) return;
    let cancelled = false;
    setDetail(null);
    forkUpcomingList(false)
      .then(upcoming => {
        const event = forkCurrentEvent(upcoming.events);
        return event ? forkUpcomingGet(event.key) : null;
      })
      .then(found => {
        if (!cancelled) setDetail(found);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [isRecording]);

  useEffect(() => {
    const read = (report: AutoRecordReport | null) => {
      const status = report?.status;
      setAutoApp(status && (status.state === 'recording_auto' || status.state === 'recording_kept') ? status.app ?? null : null);
    };
    invoke<AutoRecordReport>('fork_autorecord_status').then(read).catch(() => {});
    const unlisten = listen<AutoRecordReport>('fork-autorecord-status', event => read(event.payload));
    return () => {
      unlisten.then(fn => fn());
    };
  }, []);

  const pause = () => {
    if (busy) return;
    setBusy(true);
    invoke(isPaused ? 'resume_recording' : 'pause_recording')
      .catch(error => toast.error(isPaused ? "Couldn't resume the recording" : "Couldn't pause the recording", { description: String(error) }))
      .finally(() => setBusy(false));
  };

  const others = detail ? detail.attendees.filter(person => !person.is_me).map(forkPersonLabel) : [];
  const source = autoApp ? `Auto-recorded from ${autoApp}` : isRecording ? 'Recording' : 'Recording ended';
  const title = detail?.title || meetingTitle || 'Recording';
  const ending = isRecording && !isStopping
    ? null
    : isSaving ? 'Saving the meeting…' : isProcessing ? 'Finishing the transcript…' : 'Stopping…';

  return (
    <ForkRecordingView
      title={title}
      subtitle={[title === source ? null : source, forkCallPeople(others)].filter(Boolean).join(' · ')}
      seconds={activeDuration ?? 0}
      paused={isPaused}
      ending={ending}
      busy={busy}
      lines={transcripts}
      marks={marks}
      detail={detail}
      // Mounted afresh for each recording: it loads that recording's notes.
      notes={<ForkLiveNotes sessionKey="live" readOnly={!isRecording} />}
      onMark={mark}
      onPause={pause}
      onStop={forkRequestStop}
    />
  );
}
