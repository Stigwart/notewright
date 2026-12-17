'use client';

// FORK: F10 / AM-1 - "Actions & decisions" under the meeting's summary: the
// summary's own Action Items and Key Decisions as a tick list. The summary is
// their one source, so nothing is added, edited or deleted here: change the
// summary and the list follows. Ticks are saved at once and re-exported.

import { useCallback, useEffect, useId, useState } from 'react';
import { Clock, ListChecks } from 'lucide-react';
import { toast } from 'sonner';
import { ForkActionRow, forkIconButton, forkTextButton } from './ForkActionRow';
import {
  forkActionsAnnouncement,
  forkActionsGet,
  forkActionsSectionState,
  forkActionsSetDone,
  forkClock,
  forkJumpToTranscript,
  forkListenActions,
  forkListenMeetingExported,
  type ForkAction,
  type ForkActionsView,
} from '@/lib/forkActions';

export function ForkActionsSection({
  meetingId,
  hasSummary,
  onRegenerateSummary,
}: {
  meetingId: string;
  hasSummary: boolean;
  /** Offered when the summary's actions could not be read. */
  onRegenerateSummary?: () => void;
}) {
  const headingId = useId();
  const [view, setView] = useState<ForkActionsView | null>(null);
  const [busy, setBusy] = useState<Set<string>>(new Set());
  // Said to screen readers when the list follows a new summary; not on open.
  const [announcement, setAnnouncement] = useState('');

  const load = useCallback(async (): Promise<ForkActionsView | null> => {
    try {
      const next = await forkActionsGet(meetingId);
      setView(next);
      return next;
    } catch (error) {
      console.error('Could not load the actions:', error);
      return null;
    }
  }, [meetingId]);

  useEffect(() => {
    setView(null);
    setAnnouncement('');
    void load();
    // The meeting's files are written again after its summary changes.
    const stopExported = forkListenMeetingExported(meetingId, () => void load());
    const stopActions = forkListenActions(meetingId, event => {
      void load().then(next => {
        if (!next || event.status === 'changed') return;
        setAnnouncement(
          forkActionsAnnouncement(forkActionsSectionState(next, true), next.actions.length, next.decisions.length),
        );
      });
    });
    return () => {
      stopExported();
      stopActions();
    };
  }, [meetingId, load]);

  const state = forkActionsSectionState(view, hasSummary);
  // On the page before the section appears, so the first announcement is heard.
  const status = (
    <p role="status" aria-live="polite" className="sr-only">
      {announcement}
    </p>
  );
  if (state === 'hidden' || !view) return status;

  const toggle = async (action: ForkAction, done: boolean) => {
    setBusy(current => new Set(current).add(action.id));
    try {
      const saved = await forkActionsSetDone(action.id, done);
      setView(current => current && { ...current, actions: current.actions.map(a => (a.id === saved.id ? saved : a)) });
    } catch (error) {
      toast.error("Couldn't save the tick", { description: String(error) });
      // It may be gone already (the summary changed): show the list as it is now.
      void load();
    } finally {
      setBusy(current => {
        const next = new Set(current);
        next.delete(action.id);
        return next;
      });
    }
  };

  const jump = (seconds: number | null) => () => {
    if (seconds !== null) forkJumpToTranscript(meetingId, seconds);
  };

  return (
    <>
      {status}
      <section
        aria-labelledby={headingId}
        className="max-h-[45%] shrink-0 overflow-y-auto border-t border-border bg-background px-4 py-3"
      >
        <div className="flex items-center gap-2">
          <ListChecks className="h-4 w-4 text-muted-foreground" aria-hidden="true" />
          <h3 id={headingId} className="text-sm font-semibold text-foreground">
            Actions &amp; decisions
          </h3>
          <p className="min-w-0 flex-1 truncate text-xs text-muted-foreground">From the summary. To change them, edit the summary.</p>
        </div>

        {state === 'failed' && (
          <div className="mt-2 rounded-md bg-warning px-3 py-2 text-sm text-warning-foreground">
            <p>Couldn&apos;t read the actions from this summary.</p>
            <p className="mt-0.5 text-xs">
              The Action Items section needs to be a table or a list, or say &quot;None noted&quot;. Edit the summary, or
              regenerate it.
            </p>
            {onRegenerateSummary && (
              <button type="button" onClick={onRegenerateSummary} className={`${forkTextButton} mt-2 bg-background`}>
                Regenerate summary
              </button>
            )}
          </div>
        )}
        {state === 'empty' && <p className="mt-2 text-sm text-muted-foreground">No actions or decisions in this summary.</p>}

        {view.actions.length > 0 && (
          <>
            <h4 className="mt-3 text-xs font-semibold uppercase tracking-wide text-muted-foreground">Actions</h4>
            <ul className="mt-1 divide-y divide-border">
              {view.actions.map(action => (
                <ForkActionRow
                  key={action.id}
                  action={action}
                  busy={busy.has(action.id)}
                  onToggle={done => void toggle(action, done)}
                  onJump={jump(action.at_seconds)}
                />
              ))}
            </ul>
          </>
        )}

        {view.decisions.length > 0 && (
          <>
            <h4 className="mt-3 text-xs font-semibold uppercase tracking-wide text-muted-foreground">Decisions</h4>
            <ul className="mt-1 divide-y divide-border">
              {view.decisions.map(decision => (
                <li key={decision.id} data-fork-item={decision.id} className="flex items-start gap-2 px-1 py-1.5">
                  <p className="min-w-0 flex-1 whitespace-pre-wrap break-words text-sm text-foreground">{decision.decision}</p>
                  {decision.at_seconds !== null && (
                    <button
                      type="button"
                      onClick={jump(decision.at_seconds)}
                      aria-label={`Show in the transcript at ${forkClock(decision.at_seconds)}`}
                      title="Show in the transcript"
                      className={`${forkIconButton} flex flex-shrink-0 items-center gap-1 text-xs tabular-nums`}
                    >
                      <Clock className="h-3.5 w-3.5" aria-hidden="true" />
                      {forkClock(decision.at_seconds)}
                    </button>
                  )}
                </li>
              ))}
            </ul>
          </>
        )}
      </section>
    </>
  );
}
