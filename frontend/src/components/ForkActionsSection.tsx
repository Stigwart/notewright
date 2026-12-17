'use client';

// FORK: F10 / AM-1 - "Actions & decisions" under the meeting's summary: the
// summary's own Action Items and Key Decisions as a tick list. The summary is
// their one source, so nothing is added, edited or deleted here: change the
// summary and the list follows. Ticks are saved at once and re-exported.

import { useCallback, useEffect, useId, useState } from 'react';
import { Check } from 'lucide-react';
import { toast } from 'sonner';
import { forkTextButton } from './ForkActionRow';
import { FORK_ME_TINT, forkPersonTint } from '@/lib/forkMeetings';
import {
  forkActionsAnnouncement,
  forkActionsGet,
  forkActionsSectionState,
  forkActionsSetDone,
  forkClock,
  forkDueLabel,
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

  const label = 'text-[13px] font-semibold text-muted-foreground';
  return (
    <>
      {status}
      {/* FORK: redesign S03 - decisions as cards, then this meeting's actions as rows. */}
      <section aria-labelledby={headingId} className="flex max-w-[760px] flex-col gap-5">
        <h2 id={headingId} className="sr-only">Actions and decisions</h2>

        {state === 'failed' && (
          <div className="rounded-[10px] border border-warning-border bg-warning px-3 py-2.5 text-[13px] text-warning-foreground">
            <p className="font-semibold">Couldn&apos;t read the actions from this summary.</p>
            <p className="mt-0.5">
              The Action Items section needs to be a table or a list, or say &quot;None noted&quot;. Edit the summary, or
              regenerate it.
            </p>
            {onRegenerateSummary && (
              <button type="button" onClick={onRegenerateSummary} className={`${forkTextButton} mt-2 bg-card`}>
                Regenerate summary
              </button>
            )}
          </div>
        )}

        {view.decisions.length > 0 && (
          <div className="flex flex-col gap-2">
            <h3 className={label}>Decisions</h3>
            <ul className="flex flex-col gap-2">
              {view.decisions.map(decision => (
                <li key={decision.id} data-fork-item={decision.id} className="flex items-center gap-2.5 rounded-[10px] bg-decision px-3.5 py-[11px]">
                  <Check className="h-4 w-4 flex-shrink-0 text-primary" aria-hidden="true" />
                  <p className="min-w-0 flex-1 whitespace-pre-wrap break-words text-sm text-foreground">{decision.decision}</p>
                  {decision.at_seconds !== null && (
                    <button
                      type="button"
                      onClick={jump(decision.at_seconds)}
                      aria-label={`Show in the transcript at ${forkClock(decision.at_seconds)}`}
                      title="Show in the transcript"
                      className="flex-shrink-0 rounded text-xs tabular-nums text-primary hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                    >
                      {forkClock(decision.at_seconds)}
                    </button>
                  )}
                </li>
              ))}
            </ul>
          </div>
        )}

        <div className="flex flex-col">
          <h3 className={`${label} mb-1`}>Actions</h3>
          {view.actions.length === 0 && state !== 'failed' && (
            <p className="py-2 text-sm text-muted-foreground">
              {state === 'empty' ? 'No actions or decisions in this summary.' : 'No actions in this summary.'}
            </p>
          )}
          <ul className="fork-actions-list">
            {view.actions.map(action => {
              const due = forkDueLabel(action);
              const owner = action.owner_is_me ? 'Me' : action.owner?.trim() || '';
              return (
                <li
                  key={action.id}
                  data-fork-item={action.id}
                  className="fork-action-row grid grid-cols-[20px_minmax(0,1fr)_auto_78px_44px] items-center gap-3 border-b border-border px-1 py-[9px]"
                >
                  <input
                    type="checkbox"
                    checked={action.done}
                    disabled={busy.has(action.id)}
                    onChange={event => void toggle(action, event.target.checked)}
                    aria-label={`Done: ${action.task}`}
                    className="m-0 h-[15px] w-[15px]"
                  />
                  <span className={`whitespace-pre-wrap break-words text-sm ${action.done ? 'text-muted-foreground line-through' : 'text-foreground'}`}>
                    {action.task}
                  </span>
                  {owner ? (
                    <span
                      className="max-w-[110px] truncate rounded-[10px] px-2 py-0.5 text-xs font-semibold text-[#1D1D1F]"
                      style={{ background: action.owner_is_me ? FORK_ME_TINT : forkPersonTint(owner) }}
                    >
                      {action.owner_is_me ? 'Me' : owner.split(/\s+/)[0]}
                    </span>
                  ) : (
                    <span />
                  )}
                  <span className={`text-xs ${due?.overdue ? 'font-medium text-destructive' : 'text-muted-foreground'}`}>
                    {due ? due.text : 'No date'}
                  </span>
                  {action.at_seconds !== null ? (
                    <button
                      type="button"
                      onClick={jump(action.at_seconds)}
                      aria-label={`Show in the transcript at ${forkClock(action.at_seconds)}`}
                      title="Show in the transcript"
                      className="rounded text-right text-xs tabular-nums text-primary hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                    >
                      {forkClock(action.at_seconds)}
                    </button>
                  ) : (
                    <span />
                  )}
                </li>
              );
            })}
          </ul>
          <p className="px-1 py-[9px] text-xs text-muted-foreground">From the summary. To change them, edit the summary.</p>
        </div>
      </section>
    </>
  );
}
