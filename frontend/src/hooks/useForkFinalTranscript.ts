// FORK: two-pass transcription - the state of a meeting's final transcript.
import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export interface ForkFinalTranscriptStatus {
  meeting_id: string;
  status: 'waiting' | 'running' | 'done' | 'failed' | 'cancelled';
  error: string | null;
  quick_model: string | null;
  final_model: string | null;
  words_changed: number | null;
  changed_percent: number | null;
}

export interface ForkFinalTranscript {
  status: ForkFinalTranscriptStatus | null;
  /** True while the final transcript is still to come. */
  pending: boolean;
  /** 0-100 while it is being written. */
  progress: number | null;
  cancel: () => Promise<void>;
  retry: () => Promise<void>;
}

export function useForkFinalTranscript(
  meetingId: string,
  onFinalWritten?: () => void | Promise<void>,
): ForkFinalTranscript {
  const [status, setStatus] = useState<ForkFinalTranscriptStatus | null>(null);
  const [progress, setProgress] = useState<number | null>(null);
  const onFinalWrittenRef = useRef(onFinalWritten);
  onFinalWrittenRef.current = onFinalWritten;

  useEffect(() => {
    let cancelled = false;
    setStatus(null);
    setProgress(null);
    invoke<ForkFinalTranscriptStatus | null>('fork_final_transcript_status', { meetingId })
      .then(loaded => {
        if (!cancelled) setStatus(loaded);
      })
      .catch(error => console.error('Could not load the final transcript state:', error));

    const unlistenStatus = listen<ForkFinalTranscriptStatus>('fork-final-transcript', event => {
      if (cancelled || event.payload.meeting_id !== meetingId) return;
      setStatus(event.payload);
      if (event.payload.status !== 'running') setProgress(null);
      if (event.payload.status === 'done') void onFinalWrittenRef.current?.();
    });
    const unlistenProgress = listen<{ meeting_id: string; progress_percentage: number }>(
      'retranscription-progress',
      event => {
        if (!cancelled && event.payload.meeting_id === meetingId) {
          setProgress(event.payload.progress_percentage);
        }
      },
    );
    return () => {
      cancelled = true;
      unlistenStatus.then(stop => stop());
      unlistenProgress.then(stop => stop());
    };
  }, [meetingId]);

  const cancel = useCallback(
    () => invoke<void>('fork_final_transcript_cancel', { meetingId }),
    [meetingId],
  );
  const retry = useCallback(
    () => invoke<void>('fork_final_transcript_retry', { meetingId }),
    [meetingId],
  );

  const pending = status?.status === 'waiting' || status?.status === 'running';
  return { status, pending, progress: pending ? progress : null, cancel, retry };
}
