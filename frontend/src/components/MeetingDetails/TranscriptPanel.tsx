"use client";

import { Transcript, TranscriptSegmentData } from '@/types';
import { TranscriptView } from '@/components/TranscriptView';
import { VirtualizedTranscriptView } from '@/components/VirtualizedTranscriptView';
import { TranscriptButtonGroup } from './TranscriptButtonGroup';
import { useMemo } from 'react';
import { ForkAudioRemovedNote } from '@/components/ForkAudioCleanup'; // FORK
import { useForkMeetingSpeakers } from '@/lib/forkSpeakers'; // FORK: F8
import { ForkFinalTranscriptNote } from '@/components/ForkFinalTranscriptNote'; // FORK
import type { ForkFinalTranscript } from '@/hooks/useForkFinalTranscript'; // FORK

interface TranscriptPanelProps {
  transcripts: Transcript[];
  onCopyTranscript: () => void;
  onOpenMeetingFolder: () => Promise<void>;
  isRecording: boolean;
  disableAutoScroll?: boolean;

  // Optional pagination props (when using virtualization)
  usePagination?: boolean;
  segments?: TranscriptSegmentData[];
  hasMore?: boolean;
  isLoadingMore?: boolean;
  totalCount?: number;
  loadedCount?: number;
  onLoadMore?: () => void;

  // Retranscription props
  meetingId?: string;
  meetingFolderPath?: string | null;
  onRefetchTranscripts?: () => Promise<void>;
  forkFinalTranscript?: ForkFinalTranscript; // FORK: two-pass transcription
  forkBare?: boolean; // FORK: redesign S03 - no button row; the page's "···" menu has those
}

export function TranscriptPanel({
  transcripts,
  onCopyTranscript,
  onOpenMeetingFolder,
  isRecording,
  disableAutoScroll = false,
  usePagination = false,
  segments,
  hasMore,
  isLoadingMore,
  totalCount,
  loadedCount,
  onLoadMore,
  meetingId,
  meetingFolderPath,
  onRefetchTranscripts,
  forkFinalTranscript,
  forkBare = false,
}: TranscriptPanelProps) {
  useForkMeetingSpeakers(meetingId); // FORK: F8 - who said each line

  // Convert transcripts to segments if pagination is not used but we want virtualization
  const convertedSegments = useMemo(() => {
    if (usePagination && segments) {
      return segments;
    }
    // Convert transcripts to segments for virtualization
    return transcripts.map(t => ({
      id: t.id,
      timestamp: t.audio_start_time ?? 0,
      endTime: t.audio_end_time,
      text: t.text,
      confidence: t.confidence,
    }));
  }, [transcripts, usePagination, segments]);

  return (
    <div className={`flex h-full min-w-0 w-full flex-col relative @container ${forkBare ? 'bg-panel' : 'bg-background'}`}>
      {/* Title area */}
      {!forkBare && <div className="p-4 border-b border-border">
        <TranscriptButtonGroup
          transcriptCount={usePagination ? (totalCount ?? convertedSegments.length) : (transcripts?.length || 0)}
          onCopyTranscript={onCopyTranscript}
          onOpenMeetingFolder={onOpenMeetingFolder}
          meetingId={meetingId}
          meetingFolderPath={meetingFolderPath}
          onRefetchTranscripts={onRefetchTranscripts}
        />
      </div>}

      {/* FORK: two-pass transcription - which transcript this is */}
      {forkFinalTranscript && <ForkFinalTranscriptNote finalTranscript={forkFinalTranscript} />}

      {/* FORK: F7 - say so when the audio clean-up removed this meeting's audio */}
      <ForkAudioRemovedNote meetingId={meetingId} />

      {/* Transcript content - use virtualized view for better performance */}
      <div className="flex-1 overflow-hidden pb-4">
        <VirtualizedTranscriptView
          segments={convertedSegments}
          isRecording={isRecording}
          isPaused={false}
          isProcessing={false}
          isStopping={false}
          enableStreaming={false}
          showConfidence={true}
          disableAutoScroll={disableAutoScroll}
          hasMore={hasMore}
          isLoadingMore={isLoadingMore}
          totalCount={totalCount}
          loadedCount={loadedCount}
          onLoadMore={onLoadMore}
        />
      </div>

      {/* FORK: F9 - the "Add context" box is gone; my notes (Notes tab) feed the summary. */}
    </div>
  );
}
