"use client";
import { ForkMeetingHeading } from '@/components/ForkMeetingHeading';
import { useForkFinalTranscript } from '@/hooks/useForkFinalTranscript'; // FORK
import { useState, useEffect, useRef, useCallback } from 'react';
import { motion } from 'framer-motion';
import { MeetingSummary, SummaryProcessResponse } from '@/types';
import { useSidebar } from '@/components/Sidebar/SidebarProvider';
import Analytics from '@/lib/analytics';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';
import { TranscriptPanel } from '@/components/MeetingDetails/TranscriptPanel';
import { SummaryPanel } from '@/components/MeetingDetails/SummaryPanel';
import { MeetingDetailsSplitView, type MeetingDetailsTab } from '@/components/MeetingDetails/MeetingDetailsSplitView';
import { ModelConfig } from '@/components/ModelSettingsModal';
import { ForkSummaryNotesTabs } from '@/components/ForkSummaryNotesTabs'; // FORK: F9
import { forkFlushNotes } from '@/lib/forkNotes'; // FORK: F9
import { ForkActionsSection } from '@/components/ForkActionsSection'; // FORK: F10
import { useForkTranscriptJump } from '@/lib/forkActions'; // FORK: F10
import { ForkQuickActionsMenu } from '@/components/ForkQuickActionsMenu'; // FORK: F11
import { ForkMeetingOutputs } from '@/components/ForkMeetingOutputs'; // FORK: F11
import { hasVisibleSummaryContent, parseSummaryContent } from '@/lib/summary-content'; // FORK: F10, F11

// Custom hooks
import { useMeetingData } from '@/hooks/meeting-details/useMeetingData';
import { useSummaryGeneration } from '@/hooks/meeting-details/useSummaryGeneration';
import { useTemplates } from '@/hooks/meeting-details/useTemplates';
import { useCopyOperations } from '@/hooks/meeting-details/useCopyOperations';
import { useMeetingOperations } from '@/hooks/meeting-details/useMeetingOperations';
import { useConfig } from '@/contexts/ConfigContext';

export default function PageContent({
  meeting,
  summaryData,
  initialSummary,
  shouldAutoGenerate = false,
  onAutoGenerateComplete,
  onMeetingUpdated,
  onRefetchTranscripts,
  // Pagination props for efficient transcript loading
  segments,
  hasMore,
  isLoadingMore,
  totalCount,
  loadedCount,
  onLoadMore,
}: {
  meeting: any;
  summaryData: MeetingSummary | null;
  initialSummary: SummaryProcessResponse | null;
  shouldAutoGenerate?: boolean;
  onAutoGenerateComplete?: () => void;
  onMeetingUpdated?: () => Promise<void>;
  onRefetchTranscripts?: () => Promise<void>;
  // Pagination props
  segments?: any[];
  hasMore?: boolean;
  isLoadingMore?: boolean;
  totalCount?: number;
  loadedCount?: number;
  onLoadMore?: () => void;
}) {
  console.log('📄 PAGE CONTENT: Initializing with data:', {
    meetingId: meeting.id,
    summaryDataKeys: summaryData ? Object.keys(summaryData) : null,
    transcriptsCount: meeting.transcripts?.length
  });

  // State
  // FORK: F9 - the "Add context" box is replaced by my notes, which the
  // summary reads itself. The argument stays for upstream code paths.
  const customPrompt = '';
  const isRecording = false;
  const [activeTab, setActiveTab] = useState<MeetingDetailsTab>('transcript');

  // Ref to store the modal open function from SummaryGeneratorButtonGroup
  const openModelSettingsRef = useRef<(() => void) | null>(null);
  const autoSwitchedSummaryMeetingIdsRef = useRef(new Set<string>());
  const manuallySelectedTabMeetingIdsRef = useRef(new Set<string>());
  const autoGenerationStartedMeetingIdRef = useRef<string | null>(null);

  // Sidebar context
  const { serverAddress } = useSidebar();

  // Get model config from ConfigContext
  const { modelConfig, setModelConfig, isModelConfigLoading } = useConfig();

  // Custom hooks
  const meetingData = useMeetingData({ meeting, summaryData, onMeetingUpdated });

  // FORK: F3 - a calendar match may rename this meeting while it is open.
  const forkUpdateTitle = meetingData.updateMeetingTitle;
  useEffect(() => {
    const unlisten = import('@tauri-apps/api/event').then(({ listen }) =>
      listen<{ meeting_id: string; title: string | null }>('fork-calendar-updated', event => {
        if (event.payload.meeting_id === meeting.id && event.payload.title) {
          forkUpdateTitle(event.payload.title);
        }
      }),
    );
    return () => {
      unlisten.then(fn => fn());
    };
  }, [meeting.id, forkUpdateTitle]);
  const templates = useTemplates(meeting.id); // FORK: per-meeting default
  // FORK: two-pass transcription - the final transcript replaces the quick one.
  const forkFinalTranscript = useForkFinalTranscript(meeting.id, onRefetchTranscripts);
  // FORK: F10 - "jump to the transcript" from an action or decision.
  const forkShowTranscript = useCallback(() => setActiveTab('transcript'), []);
  useForkTranscriptJump({
    meetingId: meeting.id,
    segments: segments ?? [],
    hasMore: Boolean(hasMore),
    isLoadingMore: Boolean(isLoadingMore),
    onLoadMore,
    onJump: forkShowTranscript,
  });

  // Callback to register the modal open function
  const handleRegisterModalOpen = (openFn: () => void) => {
    console.log('📝 Registering modal open function in PageContent');
    openModelSettingsRef.current = openFn;
  };

  // Callback to trigger modal open (called from error handler)
  const handleOpenModelSettings = () => {
    console.log('🔔 Opening model settings from PageContent');
    if (openModelSettingsRef.current) {
      openModelSettingsRef.current();
    } else {
      console.warn('⚠️ Modal open function not yet registered');
    }
  };

  // Save model config to backend database and sync via event
  const handleSaveModelConfig = async (config?: ModelConfig) => {
    if (!config) return;
    try {
      await invoke('api_save_model_config', {
        provider: config.provider,
        model: config.model,
        whisperModel: config.whisperModel,
        apiKey: config.apiKey ?? null,
        ollamaEndpoint: config.ollamaEndpoint ?? null,
      });

      // Emit event so ConfigContext and other listeners stay in sync
      const { emit } = await import('@tauri-apps/api/event');
      await emit('model-config-updated', config);

      toast.success('Model settings saved successfully');
    } catch (error) {
      console.error('Failed to save model config:', error);
      toast.error('Failed to save model settings');
    }
  };

  const summaryGeneration = useSummaryGeneration({
    initialSummary,
    meeting,
    transcripts: meetingData.transcripts,
    modelConfig: modelConfig,
    isModelConfigLoading,
    selectedTemplate: templates.selectedTemplate,
    onMeetingUpdated,
    updateMeetingTitle: meetingData.updateMeetingTitle,
    setAiSummary: meetingData.setAiSummary,
    onOpenModelSettings: handleOpenModelSettings,
  });

  // FORK: F9 - the summary reads my notes, so save them first.
  const { handleGenerateSummary, handleRegenerateSummary } = summaryGeneration;
  const forkGenerateSummary = useCallback(async (prompt: string) => {
    await forkFlushNotes();
    return handleGenerateSummary(prompt);
  }, [handleGenerateSummary]);
  const forkRegenerateSummary = useCallback(async () => {
    await forkFlushNotes();
    return handleRegenerateSummary();
  }, [handleRegenerateSummary]);

  // FORK: F11 - after a quick action replaced the summary (or undo put it
  // back), reload it and remount the summary view so it starts clean.
  const [forkSummaryKey, setForkSummaryKey] = useState(0);
  const { setAiSummary: forkSetAiSummary } = meetingData;
  const forkReloadSummary = useCallback(async () => {
    const existing = await invoke<SummaryProcessResponse>('api_get_summary', { meetingId: meeting.id });
    forkSetAiSummary(parseSummaryContent(existing.data));
    setForkSummaryKey(key => key + 1);
  }, [meeting.id, forkSetAiSummary]);

  const copyOperations = useCopyOperations({
    meeting,
    transcripts: meetingData.transcripts,
    meetingTitle: meetingData.meetingTitle,
    aiSummary: meetingData.aiSummary,
    blockNoteSummaryRef: meetingData.blockNoteSummaryRef,
  });

  const meetingOperations = useMeetingOperations({
    meeting,
  });

  // Track page view
  useEffect(() => {
    Analytics.trackPageView('meeting_details');
  }, []);

  useEffect(() => {
    if (
      (meetingData.aiSummary || summaryGeneration.summaryStatus === 'completed')
      && !autoSwitchedSummaryMeetingIdsRef.current.has(meeting.id)
      && !manuallySelectedTabMeetingIdsRef.current.has(meeting.id)
    ) {
      autoSwitchedSummaryMeetingIdsRef.current.add(meeting.id);
      setActiveTab('summary');
    }
  }, [meeting.id, meetingData.aiSummary, summaryGeneration.summaryStatus]);

  // Auto-generate only after the model configuration has settled.
  useEffect(() => {
    if (
      !shouldAutoGenerate
      || summaryGeneration.summaryStatus !== 'idle'
      || isModelConfigLoading
      || meetingData.transcripts.length === 0
      || autoGenerationStartedMeetingIdRef.current === meeting.id
      || forkFinalTranscript.pending // FORK: the summary waits for the final transcript
    ) {
      return;
    }

    autoGenerationStartedMeetingIdRef.current = meeting.id;
    console.log(`🤖 Auto-generating summary with ${modelConfig.provider}/${modelConfig.model}...`);
    onAutoGenerateComplete?.();
    void summaryGeneration.handleGenerateSummary('');
  }, [
    shouldAutoGenerate,
    meeting.id,
    meetingData.transcripts.length,
    isModelConfigLoading,
    modelConfig.provider,
    modelConfig.model,
    summaryGeneration.handleGenerateSummary,
    summaryGeneration.summaryStatus,
    onAutoGenerateComplete,
    forkFinalTranscript.pending,
  ]);

  return (
    <motion.div
      initial={{ opacity: 0, y: 20 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.3, ease: 'easeOut' }}
      className="flex flex-col h-full min-w-0 bg-panel" // FORK: redesign
    >
      {/* FORK: UX review - the meeting's name and date at the top of its page,
          with F11's quick actions in the same row, before Rename and Delete. */}
      <ForkMeetingHeading
        meetingId={meeting.id}
        title={meetingData.meetingTitle}
        onRenamed={meetingData.updateMeetingTitle}
        actions={
          <ForkQuickActionsMenu
            meetingId={meeting.id}
            meetingTitle={meetingData.meetingTitle}
            hasSummary={!!meetingData.aiSummary}
            hasTranscript={meetingData.transcripts.length > 0 || (totalCount ?? 0) > 0}
            summaryStatus={summaryGeneration.summaryStatus}
            summaryDirty={meetingData.isSummaryDirty}
            onSummaryReplaced={forkReloadSummary}
          />
        }
      />
      <div className="flex flex-1 min-w-0 overflow-hidden">
        <MeetingDetailsSplitView
          activeTab={activeTab}
          onTabChange={(tab) => {
            manuallySelectedTabMeetingIdsRef.current.add(meeting.id);
            setActiveTab(tab);
          }}
          transcript={
            <TranscriptPanel
              transcripts={meetingData.transcripts}
              onCopyTranscript={copyOperations.handleCopyTranscript}
              onOpenMeetingFolder={meetingOperations.handleOpenMeetingFolder}
              isRecording={isRecording}
              disableAutoScroll={true}
              usePagination={true}
              segments={segments}
              hasMore={hasMore}
              isLoadingMore={isLoadingMore}
              totalCount={totalCount}
              loadedCount={loadedCount}
              onLoadMore={onLoadMore}
              meetingId={meeting.id}
              meetingFolderPath={meeting.folder_path}
              onRefetchTranscripts={onRefetchTranscripts}
              forkFinalTranscript={forkFinalTranscript}
            />
          }
          summary={
            <ForkSummaryNotesTabs meetingId={meeting.id} summary={
            <div className="flex min-h-0 min-w-0 flex-1 flex-col">{/* FORK: F11 - saved outputs under the summary */}
            <SummaryPanel
              key={forkSummaryKey} // FORK: F11
              meeting={meeting}
              meetingTitle={meetingData.meetingTitle}
              forkAwaitingFinalTranscript={forkFinalTranscript.pending}
              summaryRef={meetingData.blockNoteSummaryRef}
              isSaving={meetingData.isSaving}
              isSummaryDirty={meetingData.isSummaryDirty}
              onSaveAll={meetingData.saveAllChanges}
              onCopySummary={copyOperations.handleCopySummary}
              aiSummary={meetingData.aiSummary}
              summaryStatus={summaryGeneration.summaryStatus}
              transcripts={meetingData.transcripts}
              modelConfig={modelConfig}
              setModelConfig={setModelConfig}
              onSaveModelConfig={handleSaveModelConfig}
              onGenerateSummary={forkGenerateSummary}
              onStopGeneration={summaryGeneration.handleStopGeneration}
              customPrompt={customPrompt}
              onSaveSummary={meetingData.handleSaveSummary}
              onSummaryChange={meetingData.handleSummaryChange}
              onDirtyChange={meetingData.setIsSummaryDirty}
              summaryError={summaryGeneration.summaryError}
              onRegenerateSummary={forkRegenerateSummary}
              getSummaryStatusMessage={summaryGeneration.getSummaryStatusMessage}
              availableTemplates={templates.availableTemplates}
              selectedTemplate={templates.selectedTemplate}
              onTemplateSelect={templates.handleTemplateSelection}
              isModelConfigLoading={isModelConfigLoading}
              onOpenModelSettings={handleRegisterModalOpen}
            />
            {/* FORK: F10 - actions and decisions under the summary */}
            <ForkActionsSection
              meetingId={meeting.id}
              hasSummary={hasVisibleSummaryContent(meetingData.aiSummary)}
              onRegenerateSummary={() => void forkRegenerateSummary()}
            />
            <ForkMeetingOutputs meetingId={meeting.id} />{/* FORK: F11 */}
            </div>
            } />
          }
        />
      </div>
    </motion.div>
  );
}
