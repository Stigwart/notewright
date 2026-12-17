'use client';

// FORK: redesign S03 (RD-20) - the meeting page's body: the page on the left
// and the transcript in a panel on the right. Drag the edge between them (or
// use the arrow keys on it) to resize; the width and whether the panel is
// shown are remembered.
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';

const WIDTH_KEY = 'notewright.meeting.transcriptWidth';
const SHOWN_KEY = 'notewright.meeting.transcriptShown';
export const FORK_ASIDE_MIN = 280;
export const FORK_ASIDE_MAX = 620;
export const FORK_ASIDE_DEFAULT = 370;

export const forkAsideWidth = (value: unknown): number => {
  const n = typeof value === 'number' ? value : Number(value);
  return Number.isFinite(n) && n > 0 ? Math.min(FORK_ASIDE_MAX, Math.max(FORK_ASIDE_MIN, Math.round(n))) : FORK_ASIDE_DEFAULT;
};

const read = (key: string) => {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
};
const write = (key: string, value: string) => {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Remembering the layout is optional.
  }
};

/** Whether the transcript panel is shown, remembered between meetings. */
export function useForkTranscriptShown(): [boolean, (shown: boolean) => void] {
  const [shown, setShown] = useState(true);
  useEffect(() => {
    setShown(read(SHOWN_KEY) !== 'no');
  }, []);
  const set = useCallback((next: boolean) => {
    setShown(next);
    write(SHOWN_KEY, next ? 'yes' : 'no');
  }, []);
  return [shown, set];
}

export function ForkMeetingAside({ shown, children, aside }: { shown: boolean; children: ReactNode; aside: ReactNode }) {
  const container = useRef<HTMLDivElement>(null);
  const dragging = useRef(false);
  const [width, setWidth] = useState(FORK_ASIDE_DEFAULT);
  useEffect(() => {
    setWidth(forkAsideWidth(read(WIDTH_KEY)));
  }, []);

  const move = (event: React.PointerEvent) => {
    if (!dragging.current || !container.current) return;
    setWidth(forkAsideWidth(container.current.getBoundingClientRect().right - event.clientX));
  };
  const drop = () => {
    if (!dragging.current) return;
    dragging.current = false;
    setWidth(current => {
      write(WIDTH_KEY, String(current));
      return current;
    });
  };
  const key = (event: React.KeyboardEvent) => {
    const next =
      event.key === 'ArrowLeft' ? width + 20 :
      event.key === 'ArrowRight' ? width - 20 :
      event.key === 'Home' ? FORK_ASIDE_MAX :
      event.key === 'End' ? FORK_ASIDE_MIN :
      null;
    if (next === null) return;
    event.preventDefault();
    const clamped = forkAsideWidth(next);
    setWidth(clamped);
    write(WIDTH_KEY, String(clamped));
  };

  return (
    <div ref={container} className="flex min-h-0 min-w-0 flex-1" onPointerMove={move} onPointerUp={drop} onPointerCancel={drop}>
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">{children}</div>
      {/* Kept mounted while hidden, so "jump to the transcript" finds its lines. */}
      <div
        role="separator"
        aria-orientation="vertical"
        aria-label="Resize the transcript panel"
        aria-valuenow={width}
        aria-valuemin={FORK_ASIDE_MIN}
        aria-valuemax={FORK_ASIDE_MAX}
        tabIndex={shown ? 0 : -1}
        className={`group relative z-10 -mr-px w-[5px] flex-shrink-0 cursor-col-resize items-stretch justify-end focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring ${shown ? 'flex' : 'hidden'}`}
        onPointerDown={event => {
          event.preventDefault();
          dragging.current = true;
          event.currentTarget.setPointerCapture(event.pointerId);
        }}
        onKeyDown={key}
      >
        <div className="h-full w-px bg-border transition-[width,background-color] duration-150 group-hover:w-[3px] group-hover:bg-primary/80 group-active:w-[3px] group-active:bg-primary" />
      </div>
      <aside
        aria-label="Transcript"
        className={`fork-transcript-aside min-h-0 flex-shrink-0 flex-col bg-panel text-[13px] ${shown ? 'flex' : 'hidden'}`}
        style={{ width, maxWidth: '55%' }}
      >
        {aside}
      </aside>
    </div>
  );
}
