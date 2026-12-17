"use client";
import { useForkFinalTranscript } from '@/hooks/useForkFinalTranscript'; // FORK
import { useState, useEffect, useRef, useCallback } from 'react';
import { motion } from 'framer-motion';
import { MeetingSummary, SummaryProcessResponse } from '@/types';
import { useSidebar } from '@/components/Sidebar/SidebarProvider';
import Analytics from '@/lib/analytics';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';
import { TranscriptPanel } from '@/components/MeetingDetails/TranscriptPanel';
import { ModelConfig } from '@/components/ModelSettingsModal';
import { forkFlushNotes, forkTakeNotesTabRequest, type ForkNotes } from '@/lib/forkNotes'; // FORK: F9
import { ForkNotesEditor } from '@/components/ForkNotesEditor'; // FORK: F9
// FORK: redesign S03
import { PanelRight } from 'lucide-react';
import { ForkToolbarSlot } from '@/components/ForkToolbarSlot';
import { ForkMeetingAside, useForkTranscriptShown } from '@/components/ForkMeetingAside';
import { ForkMeetingSummary } from '@/components/ForkMeetingSummary';
import { ForkMeetingMenu } from '@/components/ForkMeetingMenu';
import { useForkMeetingActions } from '@/components/ForkMeetingActions';
import { useForkMeetings } from '@/lib/forkMeetings';

type ForkTab = 'summary' | 'notes' | 'outputs';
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
  const forkModelOpenRef = useRef<() => void>(() => undefined);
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
  const forkShowTranscriptRef = useRef<() => void>(() => undefined);
  const forkShowTranscript = useCallback(() => forkShowTranscriptRef.current(), []);
  useForkTranscriptJump({
    meetingId: meeting.id,
    segments: segments ?? [],
    hasMore: Boolean(hasMore),
    isLoadingMore: Boolean(isLoadingMore),
    onLoadMore,
    onJump: forkShowTranscript,
  });

  // FORK: redesign - the model dialog lives in the "···" menu now.
  const handleOpenModelSettings = () => forkModelOpenRef.current();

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

  // FORK: redesign S03 - the page's tabs, transcript panel and "···" menu.
  const [forkTab, setForkTab] = useState<ForkTab>('summary');
  const [forkOutputCount, setForkOutputCount] = useState(0);
  const [forkModelOpen, setForkModelOpen] = useState(false);
  const [forkTranscriptShown, setForkTranscriptShown] = useForkTranscriptShown();
  forkShowTranscriptRef.current = () => setForkTranscriptShown(true);
  forkModelOpenRef.current = () => setForkModelOpen(true);
  const { betaFeatures } = useConfig();
  const { rows: forkRows } = useForkMeetings(summaryGeneration.summaryStatus);
  const forkRow = forkRows?.find(row => row.id === meeting.id);
  const forkMeetingActions = useForkMeetingActions({
    onRenamed: (_id, newTitle) => meetingData.updateMeetingTitle(newTitle),
  });
  // A search hit in my notes opens that tab.
  useEffect(() => {
    setForkTab(forkTakeNotesTabRequest() ? 'notes' : 'summary');
  }, [meeting.id]);
  const forkLoadNotes = useCallback(() => invoke<ForkNotes | null>('fork_notes_get', { meetingId: meeting.id }), [meeting.id]);
  const forkSaveNotes = useCallback(
    async (notes: ForkNotes) => {
      await invoke('fork_notes_save', { meetingId: meeting.id, notes });
    },
    [meeting.id],
  );
  const forkNoClock = useCallback(() => null, []);

  // Track page view
  useEffect(() => {
    Analytics.trackPageView('meeting_details');
  }, []);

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

  // FORK: redesign S03 - everything below.
  const forkHasSummary = hasVisibleSummaryContent(meetingData.aiSummary);
  const forkHasTranscript = meetingData.transcripts.length > 0 || (totalCount ?? 0) > 0;
  const forkGenerating = ['processing', 'summarizing', 'regenerating'].includes(summaryGeneration.summaryStatus);
  const forkTemplateName =
    templates.availableTemplates.find(template => template.id === templates.selectedTemplate)?.name ?? null;
  const forkTabs: { value: ForkTab; label: string }[] = [
    { value: 'summary', label: 'Summary' },
    { value: 'notes', label: 'My notes' },
    { value: 'outputs', label: forkOutputCount > 0 ? `Outputs · ${forkOutputCount}` : 'Outputs' },
  ];
  const forkPanel = (value: ForkTab) => ({
    role: 'tabpanel' as const,
    id: `fork-meeting-${value}`,
    'aria-labelledby': `fork-meeting-tab-${value}`,
    className: forkTab === value ? 'flex min-h-0 min-w-0 flex-1 flex-col' : 'hidden',
  });

  return (
    <motion.div
      initial={{ opacity: 0, y: 20 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.3, ease: 'easeOut' }}
      className="flex flex-col h-full min-w-0 bg-background text-[13px] text-foreground" // FORK: redesign
    >
      <ForkToolbarSlot>
        <div role="tablist" aria-label="View" className="flex flex-shrink-0 rounded-[7px] bg-segment p-0.5">
          {forkTabs.map(tab => (
            <button
              key={tab.value}
              type="button"
              role="tab"
              id={`fork-meeting-tab-${tab.value}`}
              aria-selected={forkTab === tab.value}
              aria-controls={`fork-meeting-${tab.value}`}
              onClick={() => setForkTab(tab.value)}
              className={`h-6 whitespace-nowrap rounded-[5px] px-3.5 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring ${
                forkTab === tab.value ? 'bg-card font-medium text-foreground shadow-[0_1px_2px_rgba(0,0,0,.15)] dark:bg-hover' : 'text-muted-foreground hover:text-foreground'
              }`}
            >
              {tab.label}
            </button>
          ))}
        </div>
        <div data-tauri-drag-region className="h-full min-w-2 flex-1" />
        {meetingData.isSummaryDirty && forkHasSummary && !forkGenerating && (
          <button
            type="button"
            onClick={() => void meetingData.saveAllChanges()}
            disabled={meetingData.isSaving}
            className="h-7 flex-shrink-0 rounded-[7px] bg-primary px-3.5 font-semibold text-primary-foreground hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:opacity-60"
          >
            {meetingData.isSaving ? 'Saving…' : 'Save'}
          </button>
        )}
        <ForkQuickActionsMenu
          meetingId={meeting.id}
          meetingTitle={meetingData.meetingTitle}
          hasSummary={!!meetingData.aiSummary}
          hasTranscript={forkHasTranscript}
          summaryStatus={summaryGeneration.summaryStatus}
          summaryDirty={meetingData.isSummaryDirty}
          onSummaryReplaced={forkReloadSummary}
        />
        <button
          type="button"
          aria-pressed={forkTranscriptShown}
          aria-label={forkTranscriptShown ? 'Hide the transcript' : 'Show the transcript'}
          title={forkTranscriptShown ? 'Hide the transcript' : 'Show the transcript'}
          onClick={() => setForkTranscriptShown(!forkTranscriptShown)}
          className={`flex h-7 w-[30px] flex-shrink-0 items-center justify-center rounded-[7px] border border-input hover:bg-hover/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring ${
            forkTranscriptShown ? 'bg-selection text-primary' : 'bg-card text-muted-foreground'
          }`}
        >
          <PanelRight className="h-4 w-4" aria-hidden="true" />
        </button>
        <ForkMeetingMenu
          meetingId={meeting.id}
          meetingFolderPath={meeting.folder_path ?? null}
          hasSummary={forkHasSummary}
          hasTranscript={forkHasTranscript}
          generating={forkGenerating}
          generateBlocked={
            isModelConfigLoading
              ? 'Loading the model settings…'
              : forkFinalTranscript.pending && !forkHasSummary
                ? 'Waiting for the final transcript'
                : null
          }
          onGenerate={() => void forkGenerateSummary(customPrompt)}
          onStop={summaryGeneration.handleStopGeneration}
          templates={templates.availableTemplates}
          selectedTemplate={templates.selectedTemplate}
          onTemplateSelect={templates.handleTemplateSelection}
          modelConfig={modelConfig}
          setModelConfig={setModelConfig}
          onSaveModelConfig={handleSaveModelConfig}
          modelOpen={forkModelOpen}
          onModelOpenChange={setForkModelOpen}
          canRetranscribe={betaFeatures.importAndRetranscribe && !!meeting.folder_path}
          onRetranscribed={() => void onRefetchTranscripts?.()}
          onCopySummary={() => void copyOperations.handleCopySummary()}
          onCopyTranscript={() => void copyOperations.handleCopyTranscript()}
          onOpenFolder={() => void meetingOperations.handleOpenMeetingFolder()}
          onRename={() => forkMeetingActions.requestRename({ id: meeting.id, title: meetingData.meetingTitle })}
          onDelete={() => forkMeetingActions.requestDelete(meeting.id)}
        />
      </ForkToolbarSlot>
      {forkMeetingActions.dialogs}

      <ForkMeetingAside
        shown={forkTranscriptShown}
        aside={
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
            forkBare
          />
        }
      >
        {/* All three stay mounted, so switching never loses an unsaved edit. */}
        <div {...forkPanel('summary')}>
          <ForkMeetingSummary
            key={forkSummaryKey} // FORK: F11
            meeting={meeting}
            meetingTitle={meetingData.meetingTitle}
            row={forkRow}
            templateName={forkTemplateName}
            summaryRef={meetingData.blockNoteSummaryRef}
            aiSummary={meetingData.aiSummary}
            hasSummary={forkHasSummary}
            summaryStatus={summaryGeneration.summaryStatus}
            summaryError={summaryGeneration.summaryError}
            awaitingFinalTranscript={forkFinalTranscript.pending}
            hasModel={modelConfig.provider !== null && modelConfig.model !== null}
            onGenerate={() => void forkGenerateSummary(customPrompt)}
            onRegenerate={() => void forkRegenerateSummary()}
            onSaveSummary={meetingData.handleSaveSummary}
            onSummaryChange={meetingData.handleSummaryChange}
            onDirtyChange={meetingData.setIsSummaryDirty}
          />
        </div>
        <div {...forkPanel('notes')}>
          <div className="flex min-h-0 flex-1 flex-col px-11 py-7">
            <ForkNotesEditor
              sourceKey={meeting.id}
              load={forkLoadNotes}
              save={forkSaveNotes}
              clock={forkNoClock}
              placeholder={'Add notes about this meeting – what mattered, what to follow up.\nRegenerate the summary to build it around them.'}
            />
          </div>
        </div>
        <div {...forkPanel('outputs')}>
          <ForkMeetingOutputs meetingId={meeting.id} onCount={setForkOutputCount} />{/* FORK: F11 */}
        </div>
      </ForkMeetingAside>
    </motion.div>
  );
}
