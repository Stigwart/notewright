'use client';

// FORK: F11 - the quick-action panel: a right-side sheet that shows one run
// (running, result, error, cancelled) or one saved output, with Copy,
// Regenerate, Save to meeting, Replace summary and Open in Mail.
// Nothing is stored by a run; the panel holds the result until I act on it.

import { useEffect, useId, useState, type RefObject } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useCreateBlockNote } from '@blocknote/react';
import { BlockNoteView } from '@blocknote/shadcn';
import '@blocknote/shadcn/style.css';
import { toast } from 'sonner';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet';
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
  forkQuickActionsOpenMail,
  forkQuickActionsOutputs,
  forkQuickActionsReplaceSummary,
  forkQuickActionsSaveOutput,
  type ForkMeetingOutput,
  type ForkQuickAction,
  type ForkQuickResult,
} from '@/lib/forkQuickActions';

export type ForkPanelState =
  | { kind: 'running'; action: ForkQuickAction }
  | { kind: 'result'; action: ForkQuickAction; result: ForkQuickResult }
  | { kind: 'error'; action: ForkQuickAction; message: string }
  | { kind: 'cancelled'; action: ForkQuickAction }
  | { kind: 'saved'; output: ForkMeetingOutput };

const buttonClass =
  'px-3 py-2 text-sm border border-gray-300 rounded-md hover:bg-gray-50 transition-colors disabled:opacity-50';
const primaryButtonClass =
  'px-3 py-2 text-sm rounded-md bg-blue-600 text-white hover:bg-blue-700 transition-colors disabled:opacity-50';
const dangerButtonClass =
  'px-3 py-2 text-sm rounded-md bg-red-600 text-white hover:bg-red-700 transition-colors disabled:opacity-50';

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
  return <BlockNoteView editor={editor} editable={false} theme="light" />;
}

interface CalendarPerson {
  name: string | null;
  email: string | null;
}

interface MeetingCalendarLite {
  status: string | null;
  event: { account: string; attendees: CalendarPerson[] } | null;
}

type Question =
  | { kind: 'stop' }
  | { kind: 'save'; existing: ForkMeetingOutput }
  | { kind: 'replace' };

export function ForkQuickActionPanel({
  state,
  open,
  meetingId,
  meetingTitle,
  summaryDirty,
  summaryGenerating,
  returnFocusRef,
  onClose,
  onCancelRun,
  onRegenerate,
  onSummaryReplaced,
}: {
  state: ForkPanelState | null;
  open: boolean;
  meetingId: string;
  meetingTitle: string;
  summaryDirty: boolean;
  summaryGenerating: boolean;
  returnFocusRef: RefObject<HTMLElement | null>;
  onClose: () => void;
  onCancelRun: () => void;
  onRegenerate: () => void;
  onSummaryReplaced: () => Promise<void>;
}) {
  const [showSource, setShowSource] = useState(false);
  const [question, setQuestion] = useState<Question | null>(null);
  const [busy, setBusy] = useState(false);
  const progressId = useId();

  const running = state?.kind === 'running';
  const title = state ? (state.kind === 'saved' ? state.output.name : state.action.name) : 'Quick action';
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

  const requestClose = () => {
    if (running) setQuestion({ kind: 'stop' });
    else onClose();
  };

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
      toast.success('Summary replaced. Use “Undo replace” to put the old one back.');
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
      const [calendar, status] = await Promise.all([
        invoke<MeetingCalendarLite>('fork_calendar_for_meeting', { meetingId }).catch(() => null),
        invoke<{ accounts: { email: string }[] }>('fork_calendar_status').catch(() => null),
      ]);
      const event = calendar?.status === 'matched' ? calendar.event : null;
      const mine = (status?.accounts ?? []).map(account => account.email);
      if (event?.account) mine.push(event.account);
      const to = forkMailRecipients(event?.attendees ?? [], mine);
      const { subject, body } = forkParseEmail(markdown, meetingTitle);
      const plain = forkMarkdownToPlainText(body);
      const { url, truncated } = forkBuildMailto({ to, subject, body: plain });
      if (truncated) {
        await navigator.clipboard.writeText(plain).catch(() => undefined);
      }
      await forkQuickActionsOpenMail(url);
      toast.success(
        truncated
          ? 'Draft opened in your mail app. The email was too long for a mail link, so it was shortened there: the full text is on the clipboard. Nothing has been sent.'
          : 'Draft opened in your mail app. Nothing has been sent.',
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
    if (current?.kind === 'stop') {
      onCancelRun();
      onClose();
    } else if (current?.kind === 'save') {
      void save(true);
    } else if (current?.kind === 'replace') {
      void replace();
    }
  };

  const isEmail = actionId === FORK_FOLLOW_UP_EMAIL_ID;
  const output = state?.kind === 'result' ? state.result.output : null;

  return (
    <>
      <Sheet open={open} onOpenChange={next => !next && requestClose()}>
        <SheetContent
          side="right"
          className="flex w-full flex-col gap-0 p-0 sm:max-w-xl"
          aria-describedby={progressId}
          onEscapeKeyDown={event => {
            if (running) {
              event.preventDefault();
              setQuestion({ kind: 'stop' });
            }
          }}
          onInteractOutside={event => {
            if (running) {
              event.preventDefault();
              setQuestion({ kind: 'stop' });
            }
          }}
          onCloseAutoFocus={event => {
            event.preventDefault();
            returnFocusRef.current?.focus();
          }}
        >
          <SheetHeader className="border-b border-gray-200 px-6 py-4 pr-12 text-left">
            <SheetTitle className="truncate">{title}</SheetTitle>
            <SheetDescription id={progressId} aria-live="polite" className="text-sm text-gray-600">
              {state?.kind === 'running' && 'Writing… This can take a minute.'}
              {model && `Written by ${model}`}
              {state?.kind === 'saved' &&
                ` · Saved ${new Date(state.output.updated_at).toLocaleString()}`}
              {state?.kind === 'cancelled' && FORK_QUICK_CANCELLED}
              {state?.kind === 'error' && 'The quick action did not finish.'}
            </SheetDescription>
          </SheetHeader>

          <div className="min-h-0 flex-1 overflow-y-auto px-6 py-4">
            {state?.kind === 'running' && (
              <div className="space-y-3" aria-hidden="true">
                <div className="h-4 w-3/4 animate-pulse rounded bg-gray-200" />
                <div className="h-4 w-full animate-pulse rounded bg-gray-200" />
                <div className="h-4 w-5/6 animate-pulse rounded bg-gray-200" />
              </div>
            )}
            {state?.kind === 'error' && (
              <p role="alert" className="rounded-md border border-red-200 bg-red-50 p-3 text-sm text-red-800">
                {state.message}
              </p>
            )}
            {state?.kind === 'cancelled' && (
              <p className="text-sm text-gray-600">You stopped this quick action. Nothing was kept.</p>
            )}
            {state?.kind === 'result' && state.result.notice && (
              <p className="mb-3 rounded-md border border-amber-200 bg-amber-50 p-3 text-sm text-amber-900">
                {state.result.notice}
              </p>
            )}
            {markdown !== null &&
              (showSource ? (
                <pre className="whitespace-pre-wrap break-words rounded-md bg-gray-50 p-3 font-mono text-xs text-gray-800">
                  {markdown}
                </pre>
              ) : (
                <div className="-mx-12">
                  <ForkMarkdownView markdown={markdown} />
                </div>
              ))}
          </div>

          <div className="flex flex-wrap items-center gap-2 border-t border-gray-200 px-6 py-3">
            {running && (
              <button type="button" className={buttonClass} onClick={() => setQuestion({ kind: 'stop' })}>
                Cancel
              </button>
            )}
            {markdown !== null && (
              <>
                <button type="button" className={buttonClass} onClick={copy} disabled={busy}>
                  Copy
                </button>
                <label className="flex items-center gap-1.5 text-sm text-gray-700">
                  <input
                    type="checkbox"
                    className="h-4 w-4"
                    checked={showSource}
                    onChange={event => setShowSource(event.target.checked)}
                  />
                  Show source
                </label>
              </>
            )}
            {state && state.kind !== 'running' && state.kind !== 'saved' && (
              <button type="button" className={buttonClass} onClick={onRegenerate} disabled={busy}>
                {state.kind === 'result' ? 'Regenerate' : 'Try again'}
              </button>
            )}
            <span className="flex-1" />
            {isEmail && markdown !== null && (
              <button type="button" className={buttonClass} onClick={openInMail} disabled={busy}>
                Open in Mail
              </button>
            )}
            {output === 'document' && (
              <button type="button" className={primaryButtonClass} onClick={() => save(false)} disabled={busy}>
                Save to meeting
              </button>
            )}
            {output === 'replace_summary' && (
              <button type="button" className={primaryButtonClass} onClick={askReplace} disabled={busy}>
                Replace summary
              </button>
            )}
          </div>
        </SheetContent>
      </Sheet>

      <ForkConfirm
        open={question?.kind === 'stop'}
        title="Stop this quick action?"
        description="What it has written so far is not kept."
        confirmLabel="Stop"
        cancelLabel="Keep running"
        danger
        onConfirm={answerQuestion}
        onCancel={() => setQuestion(null)}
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
