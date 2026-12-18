'use client';

// FORK: F9 - the notes pane beside the live transcript. Notes are kept
// against the recording until it is saved as a meeting, then move with it.

import { useCallback, useEffect, useMemo, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { usePathname, useRouter } from 'next/navigation';
import { useRecordingState } from '@/contexts/RecordingStateContext';
import { ForkNotes, forkFocusLiveNotes, forkOnFocusLiveNotes, forkRegisterLiveAppend } from '@/lib/forkNotes';
import { ForkNotesEditor, ForkNotesEditorHandle } from './ForkNotesEditor';

interface LiveNotes {
  folder_path: string;
  notes: ForkNotes | null;
}

/** Mount once per recording; `sessionKey` reloads the notes if it changes. */
export function ForkLiveNotes({ sessionKey, readOnly }: { sessionKey: string; readOnly: boolean }) {
  const { activeDuration, isPaused } = useRecordingState();
  const editorRef = useRef<ForkNotesEditorHandle>(null);
  const clockRef = useRef<{ seconds: number | null; at: number }>({ seconds: null, at: 0 });

  const runningRef = useRef(false);

  useEffect(() => {
    clockRef.current = { seconds: activeDuration ?? null, at: Date.now() };
  }, [activeDuration]);
  useEffect(() => {
    runningRef.current = !readOnly && !isPaused;
  }, [readOnly, isPaused]);

  // Recording time now: the recorder's last value (polled twice a second)
  // plus the time since, unless paused.
  const clock = useCallback(() => {
    const { seconds, at } = clockRef.current;
    if (seconds == null) return null;
    const since = runningRef.current ? Math.min((Date.now() - at) / 1000, 1) : 0;
    return Math.round((seconds + since) * 10) / 10;
  }, []);

  // One holder per recording, so a save still pending from the previous
  // recording goes to that recording's folder.
  const recording = useMemo(() => ({ folder: null as string | null }), [sessionKey]);

  const load = useCallback(async () => {
    const live = await invoke<LiveNotes | null>('fork_live_notes_get', { folderPath: null });
    recording.folder = live?.folder_path ?? null;
    return live?.notes ?? null;
  }, [recording]);

  const save = useCallback(async (notes: ForkNotes) => {
    recording.folder = await invoke<string>('fork_live_notes_save', {
      folderPath: recording.folder,
      notes,
    });
  }, [recording]);

  // The tray's "Open notes".
  useEffect(() => forkOnFocusLiveNotes(() => setTimeout(() => editorRef.current?.focus(), 50)), []);

  // RD-40: "Mark action" adds its line here while the pane is open.
  useEffect(() => {
    if (readOnly) return;
    return forkRegisterLiveAppend(line => editorRef.current?.append(line));
  }, [readOnly]);

  return (
    <section aria-label="My notes" className="flex min-h-0 flex-1 flex-col bg-background px-6 pb-4 pt-4">
      <h2 className="pb-2.5 font-semibold text-foreground">My notes</h2>
      <ForkNotesEditor
        ref={editorRef}
        sourceKey={sessionKey}
        load={load}
        save={save}
        clock={clock}
        readOnly={readOnly}
        placeholder={'Jot down what matters as it happens:\n# Pricing\n- Ed owns the page update\n- [ ] send deck Fri'}
      />
    </section>
  );
}

/** Mounted once in the layout: the tray's "Open notes" shows the recording view with the notes pane focused. */
export function ForkOpenNotesListener() {
  const router = useRouter();
  const pathname = usePathname();
  const pathRef = useRef(pathname);
  pathRef.current = pathname;

  useEffect(() => {
    const unlisten = listen('fork-open-notes', () => {
      if (pathRef.current !== '/') router.push('/');
      forkFocusLiveNotes();
    });
    return () => {
      unlisten.then(fn => fn());
    };
  }, [router]);
  return null;
}
