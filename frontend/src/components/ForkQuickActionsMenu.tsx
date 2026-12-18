'use client';

// FORK: F11, redesign S14 - the "Turn into…" button in the meeting page's
// toolbar, the "Undo replace" button beside it, and the sheet they open.
// Saved outputs (the Outputs tab) open in the same sheet through
// forkShowSavedOutput.

import { useCallback, useEffect, useRef, useState } from 'react';
import { useRouter } from 'next/navigation';
import { invoke } from '@tauri-apps/api/core';
import { Undo2 } from 'lucide-react';
import { toast } from 'sonner';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useRecordingState } from '@/contexts/RecordingStateContext';
import { forkFlushNotes, type ForkNotes } from '@/lib/forkNotes';
import {
  FORK_PANEL_CLOSED,
  FORK_QUICK_CANCELLED,
  forkErrorText,
  forkPanelStep,
  forkQuickActionsCancel,
  forkQuickActionsCanUndo,
  forkQuickActionsList,
  forkQuickActionsRun,
  forkQuickActionsUndoReplace,
  type ForkMeetingOutput,
  type ForkPanelEvent,
  type ForkPanelModel,
  type ForkPanelState,
  type ForkQuickAction,
} from '@/lib/forkQuickActions';
import { ForkConfirm, ForkQuickActionPanel } from './ForkQuickActionPanel';

const savedOutputListeners = new Set<(output: ForkMeetingOutput) => void>();

/** Shows a saved output in the meeting page's quick-action panel. */
export function forkShowSavedOutput(output: ForkMeetingOutput) {
  savedOutputListeners.forEach(listener => listener(output));
}

const buttonClass =
  'flex h-7 flex-shrink-0 items-center gap-1.5 whitespace-nowrap rounded-[7px] border border-input bg-card px-3 text-[13px] font-medium text-foreground hover:bg-hover/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-50';

export function ForkQuickActionsMenu({
  meetingId,
  meetingTitle,
  hasSummary,
  hasTranscript,
  summaryStatus,
  summaryDirty,
  onSummaryReplaced,
}: {
  meetingId: string;
  meetingTitle: string;
  hasSummary: boolean;
  hasTranscript: boolean;
  summaryStatus: string;
  summaryDirty: boolean;
  /** Reloads the summary shown on the page after it was replaced or put back. */
  onSummaryReplaced: () => Promise<void>;
}) {
  const router = useRouter();
  const { isRecording } = useRecordingState();
  const [actions, setActions] = useState<ForkQuickAction[]>([]);
  const [hasNotes, setHasNotes] = useState(false);
  const [canUndo, setCanUndo] = useState(false);
  const [confirmUndo, setConfirmUndo] = useState(false);
  const [picking, setPicking] = useState(false);
  const [model, setModel] = useState<ForkPanelModel>(FORK_PANEL_CLOSED);
  const modelRef = useRef<ForkPanelModel>(FORK_PANEL_CLOSED);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const runRef = useRef(0);

  const summaryGenerating = ['processing', 'summarizing', 'regenerating'].includes(summaryStatus);

  // Every change to the panel goes through forkPanelStep (tested in tests/lib).
  const dispatch = useCallback(
    (event: ForkPanelEvent) => {
      const step = forkPanelStep(modelRef.current, event);
      modelRef.current = step.model;
      setModel(step.model);
      if (step.cancelRun) forkQuickActionsCancel(meetingId).catch(() => undefined);
    },
    [meetingId],
  );

  const loadActions = useCallback(() => {
    forkQuickActionsList()
      .then(setActions)
      .catch(error => toast.error(forkErrorText(error)));
  }, []);

  const loadCanUndo = useCallback(() => {
    forkQuickActionsCanUndo(meetingId)
      .then(setCanUndo)
      .catch(() => setCanUndo(false));
  }, [meetingId]);

  useEffect(loadActions, [loadActions]);

  // A newly generated summary clears the undo, so check again whenever the status changes.
  useEffect(loadCanUndo, [loadCanUndo, summaryStatus]);

  const enabledByMaterial = hasSummary || hasTranscript || hasNotes;
  useEffect(() => {
    if (hasSummary || hasTranscript) return;
    let current = true;
    const check = () =>
      invoke<ForkNotes | null>('fork_notes_get', { meetingId })
        .then(notes => current && setHasNotes(!!notes?.markdown.trim()))
        .catch(() => undefined);
    check();
    // Notes typed while this page is open count too.
    const timer = setInterval(check, 5000);
    return () => {
      current = false;
      clearInterval(timer);
    };
  }, [meetingId, hasSummary, hasTranscript]);

  // Leaving the meeting stops a run that is still going and forgets the panel,
  // so a late answer is never shown on another meeting.
  useEffect(() => {
    return () => {
      if (modelRef.current.panel?.kind === 'running') forkQuickActionsCancel(meetingId).catch(() => undefined);
      modelRef.current = FORK_PANEL_CLOSED;
      setModel(FORK_PANEL_CLOSED);
      setPicking(false);
    };
  }, [meetingId]);

  useEffect(() => {
    const show = (output: ForkMeetingOutput) => {
      if (output.meeting_id === meetingId) dispatch({ type: 'show-saved', output });
    };
    savedOutputListeners.add(show);
    return () => {
      savedOutputListeners.delete(show);
    };
  }, [meetingId, dispatch]);

  const currentPanel = (): ForkPanelState | null => modelRef.current.panel;

  const run = async (action: ForkQuickAction) => {
    if (currentPanel()?.kind === 'running') return;
    const id = ++runRef.current;
    dispatch({ type: 'start', action, run: id });
    try {
      await forkFlushNotes();
      // Read afresh: the panel may have changed while the notes were saved.
      const current = currentPanel();
      if (current?.kind !== 'running' || current.run !== id) return;
      // Cancelled while the notes were being saved: the run never started.
      if (current.stopping) {
        dispatch({ type: 'failed', run: id, message: FORK_QUICK_CANCELLED });
        return;
      }
      const result = await forkQuickActionsRun(meetingId, action.id);
      dispatch({ type: 'finished', run: id, result });
    } catch (error) {
      dispatch({ type: 'failed', run: id, message: forkErrorText(error) });
    }
  };

  const panel = model.panel;

  const regenerate = () => {
    if (panel && panel.kind !== 'saved' && panel.kind !== 'running') void run(panel.action);
  };

  const replaced = async () => {
    await onSummaryReplaced();
    loadCanUndo();
  };

  const undo = async () => {
    setConfirmUndo(false);
    if (summaryDirty) {
      toast.error('Save or discard your edits to the summary first.');
      return;
    }
    try {
      await forkQuickActionsUndoReplace(meetingId);
      await onSummaryReplaced();
      toast.success('The earlier summary is back.');
    } catch (error) {
      toast.error(forkErrorText(error));
    }
    loadCanUndo();
  };

  const builtins = actions.filter(action => action.builtin);
  const saved = actions.filter(action => !action.builtin);
  const disabledReason = isRecording
    ? 'Turn into… is off while a recording is running.'
    : !enabledByMaterial
      ? 'This meeting has no summary, notes or transcript yet.'
      : null;

  // FORK: redesign S14 - the sheet opens on the list; choosing a format runs it.
  const sheetOpen = picking || model.open;
  const close = () => {
    dispatch({ type: 'close' });
    // Still open only while "Stop writing this?" is being asked.
    if (!modelRef.current.askingStop) setPicking(false);
  };
  const chosen = panel ? (panel.kind === 'saved' ? panel.output.action_id : panel.action.id) : null;
  const busyRunning = panel?.kind === 'running';
  const item = (action: ForkQuickAction) => (
    <button
      key={action.id}
      type="button"
      onClick={() => void run(action)}
      disabled={busyRunning}
      aria-current={chosen === action.id ? 'true' : undefined}
      className={`truncate rounded-[7px] px-2.5 py-2 text-left text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed ${
        chosen === action.id ? 'bg-selection font-semibold' : 'hover:bg-hover/60 disabled:opacity-60'
      }`}
    >
      {action.name}
    </button>
  );
  const sidebar = (
    <nav aria-label="Formats" className="flex w-[240px] flex-shrink-0 flex-col gap-0.5 overflow-y-auto border-r border-border bg-sidebar px-2.5 py-4">
      <div className="px-2.5 pb-2.5 font-semibold">Turn into…</div>
      {builtins.map(item)}
      <div className="mx-2.5 mb-1 mt-2.5 text-[11px] font-semibold text-muted-foreground">YOURS</div>
      {saved.length === 0 ? <p className="px-2.5 py-1 text-xs text-muted-foreground">No saved prompts yet.</p> : saved.map(item)}
      <button
        type="button"
        onClick={() => {
          close();
          router.push('/settings?tab=quickactions');
        }}
        disabled={busyRunning}
        className="mt-auto rounded-[7px] px-2.5 py-2 text-left text-primary hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-60"
      >
        Manage quick actions…
      </button>
    </nav>
  );

  const trigger = (
    <button
      ref={triggerRef}
      type="button"
      className={buttonClass}
      disabled={disabledReason !== null}
      onClick={() => {
        loadActions();
        setPicking(true);
      }}
    >
      Turn into…
    </button>
  );

  return (
    <div className="flex items-center gap-2">
      {disabledReason ? (
        <Tooltip>
          <TooltipTrigger asChild>
            <span tabIndex={0} className="inline-flex rounded-[7px] focus:outline-none focus-visible:ring-2 focus-visible:ring-ring">
              {trigger}
            </span>
          </TooltipTrigger>
          <TooltipContent>{disabledReason}</TooltipContent>
        </Tooltip>
      ) : (
        trigger
      )}

      {canUndo && (
        <button
          type="button"
          className={buttonClass}
          onClick={() => setConfirmUndo(true)}
          disabled={summaryGenerating}
          title="Put back the summary from before it was replaced"
        >
          <Undo2 className="h-3.5 w-3.5 text-muted-foreground" aria-hidden="true" />
          Undo replace
        </button>
      )}

      <ForkQuickActionPanel
        state={panel}
        open={sheetOpen}
        askingStop={model.askingStop}
        meetingId={meetingId}
        meetingTitle={meetingTitle}
        summaryDirty={summaryDirty}
        summaryGenerating={summaryGenerating}
        returnFocusRef={triggerRef}
        sidebar={sidebar}
        onClose={close}
        onCancelRun={() => dispatch({ type: 'cancel' })}
        onStopConfirmed={() => {
          dispatch({ type: 'stop-confirmed' });
          setPicking(false);
        }}
        onStopDeclined={() => dispatch({ type: 'stop-declined' })}
        onRegenerate={regenerate}
        onSummaryReplaced={async () => {
          await replaced();
          setPicking(false);
        }}
      />
      <ForkConfirm
        open={confirmUndo}
        title="Put the earlier summary back?"
        description="The summary from before it was replaced comes back. This can only be done once."
        confirmLabel="Undo replace"
        onConfirm={() => void undo()}
        onCancel={() => setConfirmUndo(false)}
      />
    </div>
  );
}
