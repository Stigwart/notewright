// FORK: F9 - live notes that feed the summary. Pure helpers plus a few
// module-level signals so separate parts of the window can coordinate
// (the stop flow flushes the notes pane; the tray and search open it).

/** My notes as stored: the text as typed, and per line the recording time it was started at. */
export interface ForkNotes {
  markdown: string;
  /** One entry per line: seconds into the recording, or null (written outside a recording). */
  line_times: (number | null)[];
}

const isBlank = (line: string | undefined) => !line || line.trim() === '';

/**
 * Works out each line's start time after an edit. Lines that did not change
 * keep their time; an edited line keeps the time it was started at; a new
 * line, or a blank line that gains text, gets `now`. Blank lines have no time.
 */
export function restampLines(
  previousText: string,
  previousTimes: (number | null)[],
  nextText: string,
  now: number | null,
): (number | null)[] {
  const before = previousText.split('\n');
  const after = nextText.split('\n');
  const timeAt = (i: number) => (isBlank(before[i]) ? null : previousTimes[i] ?? null);

  // Unchanged lines at the start and the end keep their times.
  let start = 0;
  while (start < before.length && start < after.length && before[start] === after[start]) start++;
  let end = 0;
  while (
    end < before.length - start &&
    end < after.length - start &&
    before[before.length - 1 - end] === after[after.length - 1 - end]
  ) {
    end++;
  }

  const times: (number | null)[] = [];
  for (let i = 0; i < start; i++) times.push(timeAt(i));
  const changedBefore = before.length - start - end;
  const changedAfter = after.length - start - end;
  for (let i = 0; i < changedAfter; i++) {
    const line = after[start + i];
    if (isBlank(line)) {
      times.push(null);
    } else if (i < changedBefore && !isBlank(before[start + i])) {
      times.push(timeAt(start + i)); // the same line, edited
    } else {
      times.push(now); // a new line, started now
    }
  }
  for (let i = 0; i < end; i++) times.push(timeAt(before.length - end + i));
  return times;
}

// ---- Signals between parts of the window ----

type Flusher = () => Promise<void>;
const flushers = new Set<Flusher>();

/** A notes editor registers how to save what is still unsaved. Returns the unregister function. */
export function forkRegisterNotesFlush(flush: Flusher): () => void {
  flushers.add(flush);
  return () => {
    flushers.delete(flush);
  };
}

/** Saves every open notes editor now (before a summary starts or a recording is saved). Never throws. */
export async function forkFlushNotes(): Promise<void> {
  await Promise.all([...flushers].map(flush => flush().catch(() => undefined)));
}

let notesTabWanted = false;
/** Opening a meeting next should show the Notes tab (a search hit in the notes). */
export function forkOpenNotesTab(wanted: boolean) {
  notesTabWanted = wanted;
}
/** Read once by the meeting page; clears the request. */
export function forkTakeNotesTabRequest(): boolean {
  const wanted = notesTabWanted;
  notesTabWanted = false;
  return wanted;
}

let liveFocusWanted = false;
const liveFocusListeners = new Set<() => void>();
/** The tray's "Open notes": the live notes pane should take the keyboard. */
export function forkFocusLiveNotes() {
  liveFocusWanted = true;
  liveFocusListeners.forEach(listener => listener());
}
/** The live notes pane listens; the callback is also called at once if a request is waiting. */
export function forkOnFocusLiveNotes(listener: () => void): () => void {
  const wrapped = () => {
    if (!liveFocusWanted) return;
    liveFocusWanted = false;
    listener();
  };
  liveFocusListeners.add(wrapped);
  wrapped();
  return () => {
    liveFocusListeners.delete(wrapped);
  };
}

type Appender = (line: string) => void;
let liveAppender: Appender | null = null;
/** The live notes pane says how to add a line to what is being typed. Returns the unregister function. */
export function forkRegisterLiveAppend(append: Appender): () => void {
  liveAppender = append;
  return () => {
    if (liveAppender === append) liveAppender = null;
  };
}
/** RD-40: adds a line to the live notes pane. False when the pane is not open. */
export function forkAppendLiveNote(line: string): boolean {
  if (!liveAppender) return false;
  liveAppender(line);
  return true;
}
