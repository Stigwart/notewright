'use client';

// FORK: redesign phase 4 - where voice actions meet the main window: the
// dialog host (mounted once in the layout) and the mic button beside the
// "new action" boxes.
import { Mic } from 'lucide-react';
import { useRecordingState } from '@/contexts/RecordingStateContext';
import { ForkVoiceDialog } from '@/components/ForkVoicePanel';
import { forkVoiceStart, useForkVoice } from '@/lib/forkVoice';

/** Shows the voice-action dialog over the main window when one is running here. */
export function ForkVoiceHost() {
  const { state, level } = useForkVoice();
  return <ForkVoiceDialog state={state} level={level} />;
}

/** The mic button: starts a voice action (RD-5). Off while a meeting is
 * being recorded (RD-7). */
export function ForkVoiceButton({ className = '' }: { className?: string }) {
  const { isRecording } = useRecordingState();
  const label = isRecording ? 'Voice actions are off while a meeting is recording' : 'Add action by voice';
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      disabled={isRecording}
      onClick={() => void forkVoiceStart().catch(() => undefined)}
      className={`flex h-7 w-7 flex-shrink-0 items-center justify-center rounded-[7px] text-muted-foreground hover:bg-hover/60 hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-40 disabled:hover:bg-transparent ${className}`}
    >
      <Mic className="h-4 w-4" aria-hidden="true" />
    </button>
  );
}
