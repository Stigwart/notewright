'use client';
import { useForkTheme } from '@/lib/forkAppearance'; // FORK: redesign

// FORK: F11 - the quick-action panel: a right-side sheet that shows one run
// (running, result, error, cancelled) or one saved output, with Copy,
// Regenerate, Save to meeting, Replace summary and Open in Mail.
// Nothing is stored by a run; the panel holds the result until I act on it.

import { useEffect, useId, useState, type ReactNode, type RefObject } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useCreateBlockNote } from '@blocknote/react';
import { BlockNoteView } from '@blocknote/shadcn';
import '@blocknote/shadcn/style.css';
import { toast } from 'sonner';
import { forkModelLabel } from '@/lib/forkMeetings';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import {
  FORK_FOLLOW_UP_EMAIL_ID,
  FORK_QUICK_CANCELLED,
  forkBuildMailto,
  forkErrorText,
  forkMailRecipients,
  forkMarkdownToPlainText,
  forkOutputWithName,
  forkParseEmail,
  forkQuickActionsMyEmails,
  forkQuickActionsOpenMail,
  forkQuickActionsOutputs,
  forkQuickActionsReplaceSummary,
  forkQuickActionsSaveOutput,
  type ForkMeetingOutput,
  type ForkPanelState,
} from '@/lib/forkQuickActions';

const buttonClass =
  'h-7 whitespace-nowrap rounded-[7px] border border-input bg-card px-3 text-[13px] text-foreground hover:bg-hover/60 transition-colors disabled:opacity-50';
const primaryButtonClass =
  'h-7 whitespace-nowrap rounded-[7px] bg-primary px-3.5 text-[13px] font-semibold text-primary-foreground hover:bg-primary/90 transition-colors disabled:opacity-50';
const dangerButtonClass =
  'h-7 whitespace-nowrap rounded-[7px] bg-record px-3.5 text-[13px] font-semibold text-white hover:bg-record/90 transition-colors disabled:opacity-50';

/** A yes/no question in a small dialog. Used by the panel, the outputs list and the settings card. */
export function ForkConfirm({
  open,
  title,
  description,
  confirmLabel,
  cancelLabel = 'Cancel',
  danger = false,
  onConfirm,
  onCancel,
}: {
  open: boolean;
  title: string;
  description?: string;
  confirmLabel: string;
  cancelLabel?: string;
  danger?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  return (
    <Dialog open={open} onOpenChange={next => !next && onCancel()}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          {description && <DialogDescription>{description}</DialogDescription>}
        </DialogHeader>
        <DialogFooter>
          <button type="button" className={buttonClass} onClick={onCancel}>
            {cancelLabel}
          </button>
          <button
            type="button"
            className={danger ? dangerButtonClass : primaryButtonClass}
            onClick={onConfirm}
          >
            {confirmLabel}
          </button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Markdown shown read-only with the app's existing renderer (BlockNote); never as raw HTML. */
function ForkMarkdownView({ markdown }: { markdown: string }) {
  const editor = useCreateBlockNote({ initialContent: undefined });
  useEffect(() => {
    let current = true;
    editor
      .tryParseMarkdownToBlocks(markdown)
      .then(blocks => {
        if (current) editor.replaceBlocks(editor.document, blocks);
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [editor, markdown]);
  const theme = useForkTheme();
  return <BlockNoteView editor={editor} editable={false} theme={theme} />;
}

interface CalendarPerson {
  name: string | null;
  email: string | null;
}

interface MeetingCalendarLite {
  status: string | null;
  event: { attendees: CalendarPerson[] } | null;
}

type Question = { kind: 'save'; existing: ForkMeetingOutput } | { kind: 'replace' };

export function ForkQuickActionPanel({
  state,
  open,
  askingStop,
  meetingId,
  meetingTitle,
  summaryDirty,
  summaryGenerating,
  returnFocusRef,
  sidebar,
  onClose,
  onCancelRun,
  onStopConfirmed,
  onStopDeclined,
  onRegenerate,
  onSummaryReplaced,
}: {
  state: ForkPanelState | null;
  open: boolean;
  /** "Stop this quick action?" is showing. */
  askingStop: boolean;
  meetingId: string;
  meetingTitle: string;
  summaryDirty: boolean;
  summaryGenerating: boolean;
  returnFocusRef: RefObject<HTMLElement | null>;
  /** FORK: redesign S14 - the list of formats, down the left of the sheet. */
  sidebar: ReactNode;
  /** Escape, the X or a click outside; asks first while running. */
  onClose: () => void;
  /** The Cancel button: stops the run and keeps the panel open. */
  onCancelRun: () => void;
  onStopConfirmed: () => void;
  onStopDeclined: () => void;
  onRegenerate: () => void;
  onSummaryReplaced: () => Promise<void>;
}) {
  const [showSource, setShowSource] = useState(false);
  const [question, setQuestion] = useState<Question | null>(null);
  const [busy, setBusy] = useState(false);
  const progressId = useId();

  const running = state?.kind === 'running';
  const stopping = state?.kind === 'running' && state.stopping;
  const title = state ? (state.kind === 'saved' ? state.output.name : state.action.name) : 'Turn this meeting into…';
  const markdown =
    state?.kind === 'result' ? state.result.markdown : state?.kind === 'saved' ? state.output.markdown : null;
  const model =
    state?.kind === 'result' ? state.result.model : state?.kind === 'saved' ? state.output.model : null;
  const actionId =
    state?.kind === 'saved' ? state.output.action_id : state ? state.action.id : '';

  // A new run or output starts in the rendered view.
  useEffect(() => {
    setShowSource(false);
  }, [state]);

  const copy = async () => {
    if (markdown === null) return;
    try {
      await navigator.clipboard.writeText(markdown);
      toast.success('Copied');
    } catch {
      toast.error('Could not copy to the clipboard.');
    }
  };

  const save = async (confirmed: boolean) => {
    if (state?.kind !== 'result') return;
    setBusy(true);
    try {
      if (!confirmed) {
        const existing = forkOutputWithName(await forkQuickActionsOutputs(meetingId), state.action.name);
        if (existing) {
          setQuestion({ kind: 'save', existing });
          return;
        }
      }
      await forkQuickActionsSaveOutput(
        meetingId,
        state.action.id,
        state.action.name,
        state.result.markdown,
        state.result.model,
      );
      toast.success(`Saved “${state.action.name}” to this meeting`);
    } catch (error) {
      toast.error(forkErrorText(error));
    } finally {
      setBusy(false);
    }
  };

  const askReplace = () => {
    if (summaryDirty) {
      toast.error('Save or discard your edits to the summary first.');
      return;
    }
    if (summaryGenerating) {
      toast.error('Wait for the summary to finish.');
      return;
    }
    setQuestion({ kind: 'replace' });
  };

  const replace = async () => {
    if (state?.kind !== 'result') return;
    setBusy(true);
    try {
      await forkQuickActionsReplaceSummary(meetingId, state.result.markdown);
      await onSummaryReplaced();
      toast.success('Summary replaced. “Undo replace” in the ··· menu puts the old one back.');
      onClose();
    } catch (error) {
      toast.error(forkErrorText(error));
    } finally {
      setBusy(false);
    }
  };

  const openInMail = async () => {
    if (markdown === null) return;
    setBusy(true);
    try {
      const [calendar, mine] = await Promise.all([
        invoke<MeetingCalendarLite>('fork_calendar_for_meeting', { meetingId }).catch(() => null),
        forkQuickActionsMyEmails(meetingId).catch(() => [] as string[]),
      ]);
      const event = calendar?.status === 'matched' ? calendar.event : null;
      const to = forkMailRecipients(event?.attendees ?? [], mine);
      const { subject, body } = forkParseEmail(markdown, meetingTitle);
      const plain = forkMarkdownToPlainText(body);
      const { url, truncated, recipientsDropped } = forkBuildMailto({ to, subject, body: plain });
      if (truncated) {
        await navigator.clipboard.writeText(plain).catch(() => undefined);
      }
      await forkQuickActionsOpenMail(url);
      toast.success(
        [
          'Draft opened in your mail app.',
          truncated &&
            'The email was too long for a mail link, so it was shortened there: the full text is on the clipboard.',
          recipientsDropped && 'There were too many recipients for a mail link, so add them yourself.',
          'Nothing has been sent.',
        ]
          .filter(Boolean)
          .join(' '),
      );
    } catch (error) {
      toast.error(forkErrorText(error));
    } finally {
      setBusy(false);
    }
  };

  const answerQuestion = () => {
    const current = question;
    setQuestion(null);
    if (current?.kind === 'save') {
      void save(true);
    } else if (current?.kind === 'replace') {
      void replace();
    }
  };

  const isEmail = actionId === FORK_FOLLOW_UP_EMAIL_ID;
  const output = state?.kind === 'result' ? state.result.output : null;

  return (
    <>
      {/* FORK: redesign S14 - a centred sheet: formats on the left, the result on the right. */}
      <Dialog open={open} onOpenChange={next => !next && onClose()}>
        <DialogContent
          className="flex h-[620px] max-h-[calc(100vh-48px)] w-[840px] max-w-[calc(100vw-48px)] gap-0 overflow-hidden border-input p-0 text-[13px] sm:rounded-[14px]"
          aria-describedby={progressId}
          onEscapeKeyDown={event => {
            if (running) {
              event.preventDefault();
              onClose();
            }
          }}
          onInteractOutside={event => {
            if (running) {
              event.preventDefault();
              onClose();
            }
          }}
          onCloseAutoFocus={event => {
            event.preventDefault();
            returnFocusRef.current?.focus();
          }}
        >
          {sidebar}
          <section className="flex min-w-0 flex-1 flex-col bg-background">
            <DialogHeader className="space-y-1 border-b border-border px-[22px] py-4 pr-12 text-left">
              <DialogTitle className="truncate text-[15px] font-semibold leading-snug">{title}</DialogTitle>
              <DialogDescription id={progressId} aria-live="polite" className="text-[13px] text-muted-foreground">
                {!state && 'Choose a format on the left. Nothing is sent anywhere until you say so.'}
                {state?.kind === 'running' && (stopping ? 'Stopping…' : 'Writing… This can take a minute.')}
                {state?.kind === 'result' && (isEmail ? 'A draft. Nothing has been sent.' : 'Ready.')}
                {state?.kind === 'saved' && `Saved ${new Date(state.output.updated_at).toLocaleString()}`}
                {state?.kind === 'cancelled' && FORK_QUICK_CANCELLED}
                {state?.kind === 'error' && 'This did not finish.'}
              </DialogDescription>
            </DialogHeader>

            <div className="min-h-0 flex-1 overflow-y-auto px-[22px] py-[18px] text-sm leading-[1.6]">
              {state?.kind === 'running' && (
                <div className="space-y-3" aria-hidden="true">
                  <div className="h-4 w-3/4 animate-pulse rounded bg-hover" />
                  <div className="h-4 w-full animate-pulse rounded bg-hover" />
                  <div className="h-4 w-5/6 animate-pulse rounded bg-hover" />
                </div>
              )}
              {state?.kind === 'error' && (
                <p role="alert" className="rounded-md border border-destructive/30 bg-destructive/10 p-3 text-sm text-destructive">
                  {state.message}
                </p>
              )}
              {state?.kind === 'cancelled' && (
                <p className="text-sm text-muted-foreground">You stopped this. Nothing was kept.</p>
              )}
              {state?.kind === 'result' && state.result.notice && (
                <p className="mb-3 rounded-md border border-warning-border bg-warning p-3 text-sm text-warning-foreground">
                  {state.result.notice}
                </p>
              )}
              {markdown !== null &&
                (showSource ? (
                  <pre className="whitespace-pre-wrap break-words rounded-md bg-panel p-3 font-mono text-xs text-foreground">
                    {markdown}
                  </pre>
                ) : (
                  <div className="fork-compact -mx-[54px]">
                    <ForkMarkdownView markdown={markdown} />
                  </div>
                ))}
            </div>

            <div className="flex flex-wrap items-center gap-2 border-t border-border bg-panel px-4 py-3">
              {model && <span className="text-xs text-muted-foreground">{forkModelLabel(model)}</span>}
              {markdown !== null && (
                <label className="flex items-center gap-1.5 text-xs text-muted-foreground">
                  <input
                    type="checkbox"
                    className="m-0 h-3.5 w-3.5"
                    checked={showSource}
                    onChange={event => setShowSource(event.target.checked)}
                  />
                  Show source
                </label>
              )}
              <span className="flex-1" />
              {running && (
                <button type="button" className={buttonClass} onClick={onCancelRun} disabled={stopping}>
                  {stopping ? 'Stopping…' : 'Cancel'}
                </button>
              )}
              {state && state.kind !== 'running' && state.kind !== 'saved' && (
                <button type="button" className={buttonClass} onClick={onRegenerate} disabled={busy}>
                  {state.kind === 'result' ? 'Regenerate' : 'Try again'}
                </button>
              )}
              {markdown !== null && (
                <button type="button" className={buttonClass} onClick={copy} disabled={busy}>
                  Copy
                </button>
              )}
              {output === 'document' && (
                <button type="button" className={isEmail ? buttonClass : primaryButtonClass} onClick={() => save(false)} disabled={busy}>
                  Save to meeting
                </button>
              )}
              {output === 'replace_summary' && (
                <button type="button" className={primaryButtonClass} onClick={askReplace} disabled={busy}>
                  Replace summary
                </button>
              )}
              {isEmail && markdown !== null && (
                <button type="button" className={primaryButtonClass} onClick={openInMail} disabled={busy}>
                  Open in Mail
                </button>
              )}
            </div>
          </section>
        </DialogContent>
      </Dialog>

      <ForkConfirm
        open={askingStop}
        title="Stop writing this?"
        description="What it has written so far is not kept."
        confirmLabel="Stop"
        cancelLabel="Keep running"
        danger
        onConfirm={onStopConfirmed}
        onCancel={onStopDeclined}
      />
      <ForkConfirm
        open={question?.kind === 'save'}
        title={question?.kind === 'save' ? `Replace the saved ${question.existing.name}?` : ''}
        description="The output saved earlier under this name is replaced by this one."
        confirmLabel="Replace"
        onConfirm={answerQuestion}
        onCancel={() => setQuestion(null)}
      />
      <ForkConfirm
        open={question?.kind === 'replace'}
        title="Replace this meeting's summary? You can undo this once."
        description="The summary is replaced by this text. “Undo replace” puts the old one back until a new summary is generated."
        confirmLabel="Replace summary"
        onConfirm={answerQuestion}
        onCancel={() => setQuestion(null)}
      />
    </>
  );
}
