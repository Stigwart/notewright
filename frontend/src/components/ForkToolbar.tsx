'use client';

// FORK: redesign - the 52px toolbar above every page: title, search and the
// one Record button. Drag it to move the window.
import React, { Suspense, useEffect } from 'react';
import Link from 'next/link';
import { usePathname, useRouter, useSearchParams } from 'next/navigation';
import { ChevronLeft, Search, Upload } from 'lucide-react';
import { useSidebar } from '@/components/Sidebar/SidebarProvider';
import { RecordingStatus, useRecordingState } from '@/contexts/RecordingStateContext';
import { useTranscripts } from '@/contexts/TranscriptContext';
import { forkRecordingViewShown } from '@/lib/forkRecording';
import { useImportDialog } from '@/contexts/ImportDialogContext';
import { useConfig } from '@/contexts/ConfigContext';
import { FORK_OPEN_SEARCH } from '@/components/ForkSearchPanel';
import { forkListMeeting } from '@/lib/forkMeetingList';
import { forkLongDate, forkToolbarInfo } from '@/lib/forkShell';
import { FORK_TOOLBAR_SLOT } from '@/components/ForkToolbarSlot';

const focusRing = 'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';
const button = `flex h-7 items-center gap-1.5 rounded-[7px] border border-input bg-card px-2.5 text-[13px] hover:bg-hover/60 ${focusRing}`;

function ToolbarContent() {
  const pathname = usePathname();
  const router = useRouter();
  const params = useSearchParams();
  const { currentMeeting, handleRecordingToggle } = useSidebar();
  const { isRecording, status, isStopping, isProcessing, isSaving } = useRecordingState();
  const { transcripts } = useTranscripts();
  const { openImportDialog } = useImportDialog();
  const { betaFeatures } = useConfig();

  const onMeeting = pathname?.startsWith('/meeting-details');
  const info = forkToolbarInfo(pathname, {
    recording: isRecording,
    personOpen: !!params.get('id'),
    meetingTitle: onMeeting && currentMeeting ? forkListMeeting(currentMeeting).name : null,
  });
  const ownBar = onMeeting || ['/upcoming', '/people', '/series'].some(path => pathname?.startsWith(path));
  const onToday = info.title === 'Today';
  const onMeetings = info.title === 'All meetings';

  // ⌘, opens Settings, as in every Mac app.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.metaKey && !event.shiftKey && !event.altKey && event.key === ',') {
        event.preventDefault();
        router.push('/settings');
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [router]);

  // S04: the recording screen has its own top bar.
  const recordingView = pathname === '/' && forkRecordingViewShown({
    isRecording,
    idle: status === RecordingStatus.IDLE || status === RecordingStatus.COMPLETED,
    isStopping,
    isProcessing,
    isSaving,
    transcriptCount: transcripts.length,
  });
  if (recordingView) return null;

  return (
    <header
      data-tauri-drag-region
      className="flex h-[52px] flex-shrink-0 items-center gap-2.5 border-b border-border bg-background px-4 text-[13px] text-foreground"
    >
      {info.back && !pathname?.startsWith('/upcoming') && !pathname?.startsWith('/people') && (
        <Link
          href={info.back}
          aria-label="Back"
          // Settings goes back to wherever I opened it from.
          onClick={event => {
            if (pathname?.startsWith('/settings') && window.history.length > 1) {
              event.preventDefault();
              router.back();
            }
          }}
          className={`-ml-1.5 rounded-[7px] p-1 text-muted-foreground hover:bg-hover/60 ${focusRing}`}>
          <ChevronLeft className="h-4 w-4" aria-hidden="true" />
        </Link>
      )}
      {/* The meeting, prep, People and series pages fill the bar themselves (S03, S09-S12). */}
      <div id={FORK_TOOLBAR_SLOT} data-tauri-drag-region className={ownBar ? 'flex h-full min-w-0 flex-1 items-center gap-2.5' : 'hidden'} />
      {!ownBar && (
        <>
          <h1 data-tauri-drag-region className="min-w-0 truncate text-[15px] font-semibold">{info.title}</h1>
          {onToday && <span data-tauri-drag-region className="flex-shrink-0 text-muted-foreground">{forkLongDate()}</span>}
          <div data-tauri-drag-region className="h-full min-w-4 flex-1" />
          <button
            type="button"
            onClick={() => window.dispatchEvent(new Event(FORK_OPEN_SEARCH))}
            className={`flex h-7 w-[220px] flex-shrink items-center gap-1.5 rounded-[7px] bg-secondary px-2.5 text-muted-foreground hover:bg-hover/70 ${focusRing}`}
          >
            <Search className="h-3.5 w-3.5 flex-shrink-0" aria-hidden="true" />
            <span className="flex-1 truncate text-left">Search</span>
            <kbd className="font-sans text-xs">⌘K</kbd>
          </button>
          {onMeetings && betaFeatures.importAndRetranscribe && (
            <button type="button" onClick={() => openImportDialog()} className={button}>
              <Upload className="h-3.5 w-3.5 text-muted-foreground" aria-hidden="true" />
              Upload audio
            </button>
          )}
          <button
            type="button"
            onClick={handleRecordingToggle}
            disabled={isRecording}
            className={`flex h-7 flex-shrink-0 items-center gap-1.5 rounded-[7px] bg-record px-3 text-[13px] font-semibold text-white hover:bg-record/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-record focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-60`}
          >
            <span className="h-2 w-2 rounded-full bg-white" aria-hidden="true" />
            {isRecording ? 'Recording…' : 'Record'}
          </button>
        </>
      )}
    </header>
  );
}

export function ForkToolbar() {
  // useSearchParams needs a Suspense boundary in a static export.
  return (
    <Suspense fallback={<header className="h-[52px] flex-shrink-0 border-b border-border bg-background" />}>
      <ToolbarContent />
    </Suspense>
  );
}
