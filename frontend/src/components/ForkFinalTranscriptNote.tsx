'use client';

// FORK: two-pass transcription - tells the reader which transcript they are
// looking at while the final one is being written, or if it could not be.
import React from 'react';
import { Loader2 } from 'lucide-react';
import { toast } from 'sonner';
import type { ForkFinalTranscript } from '@/hooks/useForkFinalTranscript';

const LINK =
  'font-medium underline underline-offset-2 hover:no-underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring rounded-sm';

export function ForkFinalTranscriptNote({ finalTranscript }: { finalTranscript: ForkFinalTranscript }) {
  const { status, progress, cancel, retry } = finalTranscript;
  if (!status || status.status === 'done') return null;

  const act = (action: () => Promise<void>, failure: string) => () => {
    action().catch(error => toast.error(failure, { description: String(error) }));
  };

  if (status.status === 'waiting' || status.status === 'running') {
    const running = status.status === 'running';
    return (
      <div role="status" className="flex items-start gap-2 border-b border-primary/30 bg-selection px-4 py-2 text-sm text-primary">
        <Loader2 className={`mt-0.5 h-4 w-4 flex-shrink-0 ${running ? 'animate-spin' : ''}`} aria-hidden="true" />
        <p className="min-w-0 flex-1">
          This is the quick transcript from the meeting.{' '}
          {running
            ? `The final transcript is being written${progress !== null ? ` (${progress}%)` : ''}.`
            : 'The final transcript is waiting its turn and will replace it.'}
        </p>
        <button type="button" className={LINK} onClick={act(cancel, 'Could not cancel')}>
          Cancel
        </button>
      </div>
    );
  }

  const failed = status.status === 'failed';
  return (
    <div role="status" className="flex items-start gap-2 border-b border-warning-border bg-warning px-4 py-2 text-sm text-warning-foreground">
      <p className="min-w-0 flex-1">
        {failed
          ? 'The final transcript could not be written, so this is the quick transcript from the meeting.'
          : 'The final transcript was cancelled, so this is the quick transcript from the meeting.'}
        {failed && status.error ? ` (${status.error})` : ''}
      </p>
      <button type="button" className={LINK} onClick={act(retry, 'Could not start again')}>
        {failed ? 'Try again' : 'Write it now'}
      </button>
    </div>
  );
}
