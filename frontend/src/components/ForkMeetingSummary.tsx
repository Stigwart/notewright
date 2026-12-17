'use client';

// FORK: redesign S03 (RD-18) - the Summary tab of the meeting page: the
// meeting's name and details, its decisions and actions, then the whole
// summary, still editable. One scrolling column.
import { type RefObject } from 'react';
import { BlockNoteSummaryView, type BlockNoteSummaryViewRef } from '@/components/AISummary/BlockNoteSummaryView';
import { EmptyStateSummary } from '@/components/EmptyStateSummary';
import { ForkActionsSection } from '@/components/ForkActionsSection';
import { forkListMeeting } from '@/lib/forkMeetingList';
import { forkLength, forkModelLabel, type ForkMeetingRow } from '@/lib/forkMeetings';
import type { MeetingSummary, Summary } from '@/types';

type Status = 'idle' | 'processing' | 'summarizing' | 'regenerating' | 'completed' | 'error';

function when(startedAt: string | undefined): string {
  const date = startedAt ? new Date(startedAt) : null;
  if (!date || Number.isNaN(date.getTime())) return '';
  const day = date.toLocaleDateString(undefined, { weekday: 'short', day: 'numeric', month: 'short' });
  const time = date.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit', hour12: false });
  return `${day}, ${time}`;
}

export function ForkMeetingSummary({
  meeting, meetingTitle, row, templateName, summaryRef, aiSummary, hasSummary, summaryStatus, summaryError,
  awaitingFinalTranscript, hasModel, onGenerate, onRegenerate, onSaveSummary, onSummaryChange, onDirtyChange,
}: {
  meeting: { id: string; title: string; created_at: string };
  meetingTitle: string;
  /** Length, people and model for the line under the title; absent until loaded. */
  row: ForkMeetingRow | undefined;
  templateName: string | null;
  summaryRef: RefObject<BlockNoteSummaryViewRef>;
  aiSummary: MeetingSummary | null;
  hasSummary: boolean;
  summaryStatus: Status;
  summaryError: string | null;
  awaitingFinalTranscript: boolean;
  hasModel: boolean;
  onGenerate: () => void;
  onRegenerate: () => void;
  onSaveSummary: (summary: MeetingSummary) => Promise<void>;
  onSummaryChange: (summary: Summary) => void;
  onDirtyChange: (dirty: boolean) => void;
}) {
  const loading = summaryStatus === 'processing' || summaryStatus === 'summarizing' || summaryStatus === 'regenerating';
  const name = forkListMeeting({ id: meeting.id, title: meetingTitle || meeting.title }).name;
  const details = [
    [when(row?.started_at ?? meeting.created_at), forkLength(row?.duration_seconds ?? null)].filter(Boolean).join(' · '),
    row?.people.map(person => person.name).join(', '),
  ].filter(Boolean);
  const made = [templateName && hasSummary ? `${templateName} template` : '', hasSummary ? forkModelLabel(row?.summary_model ?? null) : '']
    .filter(Boolean)
    .join(' · ');

  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className="flex min-h-full flex-col gap-5 px-11 py-7">
        <header className="flex flex-col gap-[9px]">
          <h1 className="break-words text-[26px] font-bold leading-tight tracking-[-0.015em]">{name}</h1>
          <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1 text-muted-foreground">
            {details.map((text, index) => (
              <span key={index} className="flex items-center gap-2.5">
                {index > 0 && <span aria-hidden="true">·</span>}
                <span>{text}</span>
              </span>
            ))}
            {made && <span className="ml-auto text-xs">{made}</span>}
          </div>
        </header>

        {loading ? (
          <div className="flex flex-1 flex-col items-center justify-center py-16 text-center" role="status">
            <div className="mb-4 inline-block h-10 w-10 animate-spin rounded-full border-b-2 border-t-2 border-primary" aria-hidden="true" />
            <p className="text-muted-foreground">Writing the summary…</p>
          </div>
        ) : !hasSummary && awaitingFinalTranscript ? (
          <div className="flex flex-1 flex-col items-center justify-center py-16 text-center" role="status">
            <div className="mb-4 inline-block h-10 w-10 animate-spin rounded-full border-b-2 border-t-2 border-primary" aria-hidden="true" />
            <h2 className="mb-2 text-lg font-semibold">Waiting for the final transcript</h2>
            <p className="mb-4 max-w-md text-muted-foreground">The summary will be written when the final transcript is ready.</p>
            {summaryError && (
              <p role="alert" className="mb-4 max-w-md rounded-md bg-destructive/10 px-3 py-2 text-destructive">{summaryError}</p>
            )}
            <button
              type="button"
              onClick={onGenerate}
              disabled={!hasModel}
              className="rounded-sm font-medium text-primary underline underline-offset-2 hover:no-underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:text-muted-foreground/70 disabled:no-underline"
            >
              Summarise now from the quick transcript
            </button>
          </div>
        ) : !hasSummary ? (
          <div className="flex-1">
            <EmptyStateSummary onGenerate={onGenerate} hasModel={hasModel} isGenerating={loading} error={summaryError} />
          </div>
        ) : (
          <>
            {summaryStatus === 'error' && summaryError && (
              <p role="alert" className="max-w-[760px] rounded-[10px] bg-destructive/10 px-3 py-2.5 text-destructive">{summaryError}</p>
            )}
            <ForkActionsSection meetingId={meeting.id} meetingTitle={meeting.title} hasSummary={hasSummary} onRegenerateSummary={onRegenerate} />
            <section aria-label="Summary" className="max-w-[868px]">
              <h2 className="mb-1 text-[13px] font-semibold text-muted-foreground">Summary</h2>
              {/* BlockNote pads its text by 54px each side; pull it back to the page's edge. */}
              <div className="fork-compact -mx-[54px]">
                <BlockNoteSummaryView
                  ref={summaryRef}
                  summaryData={aiSummary}
                  onSave={onSaveSummary}
                  onSummaryChange={onSummaryChange}
                  onDirtyChange={onDirtyChange}
                  status={summaryStatus}
                  error={summaryError}
                  onRegenerateSummary={onRegenerate}
                  meeting={{ id: meeting.id, title: meetingTitle, created_at: meeting.created_at }}
                />
              </div>
            </section>
          </>
        )}
      </div>
    </div>
  );
}
