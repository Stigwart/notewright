'use client';

// FORK: F9 - a plain Markdown notes editor that saves itself about once a
// second while I type, and remembers when each line was started.

import { forwardRef, useCallback, useEffect, useImperativeHandle, useRef, useState } from 'react';
import { toast } from 'sonner';
import { ForkNotes, forkRegisterNotesFlush, restampLines } from '@/lib/forkNotes';

const SAVE_EVERY_MS = 1000;

export interface ForkNotesEditorHandle {
  focus: () => void;
  flush: () => Promise<void>;
  /** Adds a line of its own at the end, as if typed now. */
  append: (line: string) => void;
}

interface Props {
  /** Changes when the notes belong to something else (another meeting or recording): they are loaded again. */
  sourceKey: string;
  load: () => Promise<ForkNotes | null>;
  save: (notes: ForkNotes) => Promise<void>;
  /** Seconds into the recording right now, or null outside a recording. */
  clock: () => number | null;
  readOnly?: boolean;
  placeholder?: string;
  className?: string;
}

type SaveState = 'idle' | 'saving' | 'saved' | 'error';

export const ForkNotesEditor = forwardRef<ForkNotesEditorHandle, Props>(function ForkNotesEditor(
  { sourceKey, load, save, clock, readOnly = false, placeholder, className = '' },
  ref,
) {
  const [text, setText] = useState('');
  const [loaded, setLoaded] = useState(false);
  const [saveState, setSaveState] = useState<SaveState>('idle');
  const textRef = useRef('');
  const timesRef = useRef<(number | null)[]>([]);
  const dirtyRef = useRef(false);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const savingRef = useRef<Promise<void> | null>(null);
  const errorShownRef = useRef(false);
  const areaRef = useRef<HTMLTextAreaElement>(null);
  // Where saves go: set when the notes are loaded, so a save still pending
  // when switching meetings goes to the one the text belongs to.
  const targetRef = useRef(save);
  const keyRef = useRef(sourceKey);

  const flush = useCallback(async () => {
    if (timerRef.current) {
      clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    const previous = savingRef.current;
    if (!dirtyRef.current) {
      if (previous) await previous;
      return;
    }
    // Take what to save now, before waiting for anything.
    dirtyRef.current = false;
    const notes: ForkNotes = { markdown: textRef.current, line_times: [...timesRef.current] };
    const target = targetRef.current;
    const key = keyRef.current;
    setSaveState('saving');
    const run = (async () => {
      if (previous) await previous; // one save at a time, in order
      await target(notes);
    })()
      .then(() => {
        errorShownRef.current = false;
        if (keyRef.current === key) setSaveState(dirtyRef.current ? 'saving' : 'saved');
      })
      .catch(error => {
        if (keyRef.current !== key) return;
        dirtyRef.current = true; // keep it, try again
        setSaveState('error');
        if (!errorShownRef.current) {
          errorShownRef.current = true;
          toast.error('Your notes could not be saved', {
            description: `${error instanceof Error ? error.message : String(error)} Notewright keeps trying.`,
          });
        }
      })
      .finally(() => {
        if (savingRef.current === run) savingRef.current = null;
      });
    savingRef.current = run;
    await run;
  }, []);

  const scheduleSave = useCallback(
    (delay = SAVE_EVERY_MS) => {
      if (timerRef.current) return; // a save is already due: saves about once a second while typing
      timerRef.current = setTimeout(() => {
        timerRef.current = null;
        void flush().then(() => {
          if (dirtyRef.current) scheduleSave(Math.max(delay, 3000)); // failed: retry
        });
      }, delay);
    },
    [flush],
  );


  // Load the notes for this meeting or recording.
  useEffect(() => {
    let cancelled = false;
    targetRef.current = save;
    keyRef.current = sourceKey;
    setLoaded(false);
    load()
      .then(notes => {
        if (cancelled) return;
        const markdown = notes?.markdown ?? '';
        textRef.current = markdown;
        timesRef.current = notes?.line_times ?? [];
        dirtyRef.current = false;
        setText(markdown);
        setSaveState('idle');
        setLoaded(true);
      })
      .catch(error => {
        if (cancelled) return;
        setLoaded(true);
        toast.error('Your notes could not be loaded', {
          description: error instanceof Error ? error.message : String(error),
        });
      });
    return () => {
      cancelled = true;
    };
    // `load` is recreated by parents on every render; `sourceKey` says when it really changes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sourceKey]);

  // Save what is left when leaving, and let the stop flow and summary buttons ask for a save.
  useEffect(() => {
    const unregister = forkRegisterNotesFlush(flush);
    const beforeUnload = () => void flush();
    window.addEventListener('beforeunload', beforeUnload);
    return () => {
      unregister();
      window.removeEventListener('beforeunload', beforeUnload);
      void flush();
    };
  }, [flush, sourceKey]);

  const onChange = (next: string) => {
    timesRef.current = restampLines(textRef.current, timesRef.current, next, clock());
    textRef.current = next;
    dirtyRef.current = true;
    setText(next);
    scheduleSave();
  };

  // RD-40: `append` adds a line of its own at the end, as if typed now.
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;
  useImperativeHandle(
    ref,
    () => ({
      focus: () => areaRef.current?.focus(),
      flush,
      append: (line: string) => {
        const body = textRef.current.replace(/\s+$/, '');
        onChangeRef.current(body === '' ? line : `${body}\n${line}`);
      },
    }),
    [flush],
  );

  const status =
    saveState === 'saving' ? 'Saving…' :
    saveState === 'saved' ? 'Saved' :
    saveState === 'error' ? 'Not saved yet – retrying' :
    '';

  return (
    <div className={`flex min-h-0 flex-1 flex-col ${className}`}>
      <textarea
        ref={areaRef}
        aria-label="My notes"
        value={text}
        onChange={event => onChange(event.target.value)}
        readOnly={readOnly || !loaded}
        spellCheck
        placeholder={
          loaded
            ? placeholder ?? '# Heading\n- point that matters\n- [ ] something to do'
            : 'Loading notes…'
        }
        className="min-h-[160px] w-full flex-1 resize-none rounded-md border border-border bg-background px-3 py-2 font-mono text-sm leading-6 text-foreground shadow-sm focus:border-primary focus:outline-none focus:ring-1 focus:ring-ring read-only:bg-panel"
      />
      <div className="flex items-center justify-between px-1 pt-1 text-xs text-muted-foreground">
        <span>Markdown: # heading, - bullet, - [ ] checkbox. Your notes guide the summary.</span>
        <span aria-live="polite" className={saveState === 'error' ? 'text-destructive' : ''}>
          {status}
        </span>
      </div>
    </div>
  );
});
