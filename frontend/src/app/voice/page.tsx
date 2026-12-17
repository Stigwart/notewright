'use client';

// FORK: RD-28 - the floating voice-action panel: a small window of its own,
// shown when the main window is closed or behind other apps. The window is
// see-through; the card is all there is, and the window is kept its size.
import { useEffect, useRef } from 'react';
import { ForkVoicePanel } from '@/components/ForkVoicePanel';
import { useForkVoice } from '@/lib/forkVoice';

const WIDTH = 600;

export default function ForkVoiceWindow() {
  const { state, level } = useForkVoice();
  const box = useRef<HTMLDivElement>(null);
  const shown = !!state && state.phase !== 'idle' && state.surface === 'panel';

  useEffect(() => {
    const element = box.current;
    if (!element || !shown) return;
    let last = 0;
    const fit = () => {
      const height = Math.ceil(element.getBoundingClientRect().height);
      if (height < 40 || height === last) return;
      last = height;
      void import('@tauri-apps/api/window')
        .then(({ getCurrentWindow, LogicalSize }) => getCurrentWindow().setSize(new LogicalSize(WIDTH, height)))
        .catch(() => undefined);
    };
    const observer = new ResizeObserver(fit);
    observer.observe(element);
    fit();
    return () => observer.disconnect();
  }, [shown]);

  return (
    <div ref={box} className="w-full">
      {shown && state && <ForkVoicePanel state={state} level={level} floating />}
    </div>
  );
}
