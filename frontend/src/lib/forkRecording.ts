// FORK: redesign phase 6 (S04) - the recording screen. Pure helpers, plus
// the "Mark action" signal shared by the button, ⌘⇧A and the menu-bar menu.

import { invoke } from '@tauri-apps/api/core';
import { forkClock } from '@/lib/forkActions';
import { forkAppendLiveNote, type ForkNotes } from '@/lib/forkNotes';
import type { ForkUpcomingRow } from '@/lib/forkUpcoming';

/** What the recorder and the stop flow are doing, as the page already knows it. */
export interface ForkRecordingFlags {
  isRecording: boolean;
  idle: boolean;
  isStopping: boolean;
  isProcessing: boolean;
  isSaving: boolean;
  transcriptCount: number;
}

/** The recording screen replaces Today from the start of a recording until the meeting is saved. */
export function forkRecordingViewShown(flags: ForkRecordingFlags): boolean {
  const quiet =
    !flags.isRecording && flags.idle && !flags.isStopping && !flags.isProcessing && !flags.isSaving &&
    flags.transcriptCount === 0;
  return !quiet;
}

/** A calendar event counts as "now" from this long before it starts. */
export const FORK_EVENT_LEAD_MS = 10 * 60 * 1000;

/**
 * RD-37: the calendar event a recording made now belongs to: one that has
 * started (or starts within ten minutes) and has not ended. With several,
 * the one that started most recently.
 */
export function forkCurrentEvent(rows: ForkUpcomingRow[], now: Date = new Date()): ForkUpcomingRow | null {
  const at = now.getTime();
  const live = rows.filter(row => {
    const start = new Date(row.start).getTime();
    const end = new Date(row.end).getTime();
    return Number.isFinite(start) && Number.isFinite(end) && start - FORK_EVENT_LEAD_MS <= at && at < end;
  });
  if (live.length === 0) return null;
  return live.reduce((best, row) => (new Date(row.start).getTime() > new Date(best.start).getTime() ? row : best));
}

/** "Me", "Them" or nothing, from the recorder's label for a live line (RD-38). */
export function forkLiveSpeaker(speaker: string | null | undefined): 'Me' | 'Them' | null {
  if (speaker === 'mic') return 'Me';
  if (speaker === 'system') return 'Them';
  return null;
}

/** RD-40: the line "Mark action" adds to My notes. */
export function forkMarkLine(seconds: number): string {
  return `- [ ] Action at ${forkClock(seconds)}`;
}

/** `text` with `line` added on a line of its own at the end. */
export function forkWithLine(text: string, line: string): string {
  const body = text.replace(/\s+$/, '');
  return body === '' ? line : `${body}\n${line}`;
}

export type ForkLiveItem<T> = { kind: 'line'; at: number; line: T } | { kind: 'mark'; at: number };

/** The transcript lines with the "Action marked" markers in their places by recording time. */
export function forkLiveItems<T extends { audio_start_time?: number }>(lines: T[], marks: number[]): ForkLiveItem<T>[] {
  const items: ForkLiveItem<T>[] = lines.map(line => ({ kind: 'line', at: line.audio_start_time ?? 0, line }));
  const sorted = [...marks].sort((a, b) => a - b);
  for (const mark of sorted) {
    let index = items.length;
    while (index > 0 && items[index - 1].at > mark) index--;
    items.splice(index, 0, { kind: 'mark', at: mark });
  }
  return items;
}

/** First names for the line under the title: "Ed, Ana" or "Ed, Ana +3". */
export function forkCallPeople(names: string[], max = 3): string {
  const first = names.map(name => name.trim().split(/\s+/)[0]).filter(Boolean);
  if (first.length <= max) return first.join(', ');
  return `${first.slice(0, max).join(', ')} +${first.length - max}`;
}

/** "Ed or Ana", "Ed, Ana or Kim" for the third column's sub-heading. */
export function forkOrList(names: string[], max = 3): string {
  const first = names.map(name => name.trim().split(/\s+/)[0]).filter(Boolean).slice(0, max);
  if (first.length <= 1) return first[0] ?? '';
  return `${first.slice(0, -1).join(', ')} or ${first[first.length - 1]}`;
}

// ---- Mark action ----

let marks: number[] = [];
const markListeners = new Set<() => void>();

export const forkMarks = () => marks;
export function forkOnMarks(listener: () => void): () => void {
  markListeners.add(listener);
  return () => {
    markListeners.delete(listener);
  };
}
/** A new recording starts with no markers. */
export function forkClearMarks() {
  if (marks.length === 0) return;
  marks = [];
  markListeners.forEach(listener => listener());
}

interface LiveNotes {
  folder_path: string;
  notes: ForkNotes | null;
}

/**
 * Marks an action at `seconds` into the recording: a line in My notes (which
 * guide the summary) and a marker in the live transcript. With the notes pane
 * closed (another page is showing), the line is written to the recording's
 * notes directly.
 */
export async function forkMarkAction(seconds: number): Promise<void> {
  const line = forkMarkLine(seconds);
  if (!forkAppendLiveNote(line)) {
    const live = await invoke<LiveNotes | null>('fork_live_notes_get', { folderPath: null });
    const markdown = forkWithLine(live?.notes?.markdown ?? '', line);
    const times = [...(live?.notes?.line_times ?? [])];
    const lines = markdown.split('\n').length;
    while (times.length < lines - 1) times.push(null);
    times.length = lines - 1;
    times.push(seconds);
    await invoke<string>('fork_live_notes_save', {
      folderPath: live?.folder_path ?? null,
      notes: { markdown, line_times: times },
    });
  }
  marks = [...marks, seconds];
  markListeners.forEach(listener => listener());
}

// ---- Stop ----

const stopListeners = new Set<() => void>();
/** The recorder's own stop code registers here. Returns the unregister function. */
export function forkOnStopRequest(listener: () => void): () => void {
  stopListeners.add(listener);
  return () => {
    stopListeners.delete(listener);
  };
}
/** Stop in the recording screen's top bar. */
export function forkRequestStop() {
  stopListeners.forEach(listener => listener());
}

/** The menu-bar menu's "Mark an action". */
export const FORK_MARK_EVENT = 'fork-mark-action';
