'use client';

// FORK: F11 - the "Quick actions" menu in the meeting heading's row (before
// Rename and Delete), the "Undo replace" button beside it, and the panel they
// open. Saved outputs listed under the summary open in the same panel through
// forkShowSavedOutput.

import { useCallback, useEffect, useRef, useState } from 'react';
import { useRouter } from 'next/navigation';
import { invoke } from '@tauri-apps/api/core';
import { ChevronDown, Undo2, Wand2 } from 'lucide-react';
import { toast } from 'sonner';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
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
import { FORK_HEADING_ACTION, FORK_HEADING_LABEL } from './ForkMeetingHeading';

const savedOutputListeners = new Set<(output: ForkMeetingOutput) => void>();

/** Shows a saved output in the meeting page's quick-action panel. */
export function forkShowSavedOutput(output: ForkMeetingOutput) {
  savedOutputListeners.forEach(listener => listener(output));
}

// Looks like Rename and Delete next to it.
const buttonClass = `${FORK_HEADING_ACTION} hover:bg-secondary focus-visible:ring-ring data-[state=open]:bg-secondary disabled:cursor-not-allowed disabled:opacity-50 disabled:hover:bg-transparent`;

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
    ? 'Quick actions are off while a recording is running.'
    : !enabledByMaterial
      ? 'This meeting has no summary, notes or transcript yet.'
      : null;

  const trigger = (
    <button
      ref={triggerRef}
      type="button"
      className={buttonClass}
      disabled={disabledReason !== null}
      aria-label="Quick actions"
      title={disabledReason ? undefined : 'Quick actions'}
    >
      <Wand2 className="h-4 w-4" aria-hidden="true" />
      <span className={FORK_HEADING_LABEL}>Quick actions</span>
      <ChevronDown className="h-3.5 w-3.5" aria-hidden="true" />
    </button>
  );

  return (
    <div className="flex items-center gap-1">
      {disabledReason ? (
        <Tooltip>
          <TooltipTrigger asChild>
            <span tabIndex={0} className="inline-flex rounded-md focus:outline-none focus-visible:ring-2 focus-visible:ring-ring">
              {trigger}
            </span>
          </TooltipTrigger>
          <TooltipContent>{disabledReason}</TooltipContent>
        </Tooltip>
      ) : (
        <DropdownMenu modal={false} onOpenChange={open => open && loadActions()}>
          <DropdownMenuTrigger asChild>{trigger}</DropdownMenuTrigger>
          {/* Lines up with the button's right edge, so it stays inside the window. */}
          <DropdownMenuContent align="end" className="w-64">
            {builtins.map(action => (
              <DropdownMenuItem key={action.id} onSelect={() => void run(action)}>
                {action.name}
              </DropdownMenuItem>
            ))}
            <DropdownMenuSeparator />
            {saved.length === 0 ? (
              <DropdownMenuLabel className="text-xs font-normal text-muted-foreground">No saved prompts yet</DropdownMenuLabel>
            ) : (
              saved.map(action => (
                <DropdownMenuItem key={action.id} onSelect={() => void run(action)}>
                  <span className="truncate">{action.name}</span>
                </DropdownMenuItem>
              ))
            )}
            <DropdownMenuSeparator />
            <DropdownMenuItem onSelect={() => router.push('/settings?tab=templates')}>
              Manage quick actions…
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      )}

      {canUndo && (
        <button
          type="button"
          className={buttonClass}
          onClick={() => setConfirmUndo(true)}
          disabled={summaryGenerating}
          title="Undo replace"
        >
          <Undo2 className="h-4 w-4" aria-hidden="true" />
          <span className={FORK_HEADING_LABEL}>Undo replace</span>
        </button>
      )}

      <ForkQuickActionPanel
        state={panel}
        open={model.open}
        askingStop={model.askingStop}
        meetingId={meetingId}
        meetingTitle={meetingTitle}
        summaryDirty={summaryDirty}
        summaryGenerating={summaryGenerating}
        returnFocusRef={triggerRef}
        onClose={() => dispatch({ type: 'close' })}
        onCancelRun={() => dispatch({ type: 'cancel' })}
        onStopConfirmed={() => dispatch({ type: 'stop-confirmed' })}
        onStopDeclined={() => dispatch({ type: 'stop-declined' })}
        onRegenerate={regenerate}
        onSummaryReplaced={replaced}
      />
      <ForkConfirm
        open={confirmUndo}
        title="Put the earlier summary back?"
        description="The summary from before the quick action replaced it comes back. This can only be done once."
        confirmLabel="Undo replace"
        onConfirm={() => void undo()}
        onCancel={() => setConfirmUndo(false)}
      />
    </div>
  );
}
