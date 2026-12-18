'use client';

// FORK: F10 / AM-1 - "Actions & decisions" under the meeting's summary: the
// summary's own Action Items and Key Decisions. The summary decides which
// actions there are and how they are worded; the status, owner, due date and
// notes are mine, set in the drawer (RD-10). When a changed summary lists
// other actions, a banner asks before they replace these (RD-11).

import { useCallback, useEffect, useId, useState } from 'react';
import { ForkActionDrawer } from './ForkActionDrawer';
import { Check } from 'lucide-react';
import { toast } from 'sonner';
import { forkTextButton } from './ForkActionRow';
import { ForkOwnerCheck } from '@/components/ForkAvatar';
import { FORK_ME_TINT, forkPersonTint } from '@/lib/forkMeetings';
import {
  forkActionsAnnouncement,
  forkActionsGet,
  forkActionsResolve,
  forkChangesText,
  forkOwnerName,
  forkPeopleSaved,
  forkStatusLabel,
  forkActionsSectionState,
  forkActionsSetDone,
  forkClock,
  forkDueLabel,
  forkJumpToTranscript,
  forkListenActions,
  forkListenMeetingExported,
  type ForkAction,
  type ForkActionsView,
  type ForkListedAction,
  type ForkSavedPerson,
} from '@/lib/forkActions';

export function ForkActionsSection({
  meetingId,
  meetingTitle,
  hasSummary,
  onRegenerateSummary,
}: {
  meetingId: string;
  /** Shown in the action's drawer. */
  meetingTitle: string;
  hasSummary: boolean;
  /** Offered when the summary's actions could not be read. */
  onRegenerateSummary?: () => void;
}) {
  const headingId = useId();
  const [view, setView] = useState<ForkActionsView | null>(null);
  const [busy, setBusy] = useState<Set<string>>(new Set());
  const [openId, setOpenId] = useState<string | null>(null);
  const [people, setPeople] = useState<ForkSavedPerson[]>([]);
  const [answering, setAnswering] = useState(false);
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
    setOpenId(null);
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

  // RD-11: "Replace with new" takes the summary's list; "Keep current" leaves this one.
  const answer = async (replace: boolean) => {
    setAnswering(true);
    try {
      setView(await forkActionsResolve(meetingId, replace));
    } catch (error) {
      toast.error("Couldn't save your choice", { description: String(error) });
      void load();
    } finally {
      setAnswering(false);
    }
  };

  const openDrawer = (action: ForkAction) => {
    setOpenId(action.id);
    forkPeopleSaved().then(setPeople).catch(() => undefined);
  };
  const listed = (action: ForkAction): ForkListedAction => ({
    ...action,
    meeting_title: meetingTitle,
    meeting_started_at: null,
    person_name: null,
    series_key: null,
    series_name: null,
  });
  const opened = view.actions.find(action => action.id === openId) ?? null;
  const move = (step: -1 | 1) => {
    const next = view.actions[view.actions.findIndex(action => action.id === openId) + step];
    if (opened && next) setOpenId(next.id);
  };
  const pending = view.pending;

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

        {pending && (
          <div role="region" aria-label="Summary updated" className="rounded-[10px] border border-warning-border bg-warning px-3.5 py-3 text-[13px] text-warning-foreground">
            <p className="font-semibold">Summary updated</p>
            <p className="mt-0.5">
              The summary now lists different actions ({forkChangesText(pending)}). What you set on an action that is still
              there is kept either way.
            </p>
            <ul className="mt-2 flex flex-col gap-0.5">
              {pending.added.map(task => (
                <li key={`a-${task}`} className="break-words"><span className="font-semibold">New:</span> {task}</li>
              ))}
              {pending.removed.map(task => (
                <li key={`r-${task}`} className="break-words"><span className="font-semibold">Removed:</span> {task}</li>
              ))}
              {pending.reworded.map(change => (
                <li key={`w-${change.from}`} className="break-words">
                  <span className="font-semibold">Reworded:</span> {change.from} → {change.to}
                </li>
              ))}
            </ul>
            <div className="mt-2.5 flex gap-2">
              <button
                type="button"
                disabled={answering}
                onClick={() => void answer(true)}
                className="rounded-[7px] bg-primary px-3 py-1 font-semibold text-primary-foreground hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50"
              >
                Replace with new
              </button>
              <button type="button" disabled={answering} onClick={() => void answer(false)} className={`${forkTextButton} bg-card text-[13px]`}>
                Keep current
              </button>
            </div>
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
              const owner = forkOwnerName({ ...action, person_name: null });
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
                  <button
                    type="button"
                    onClick={() => openDrawer(action)}
                    title="Set the status, owner, due date or notes"
                    className={`rounded text-left text-sm hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring ${action.done ? 'text-muted-foreground line-through' : 'text-foreground'}`}
                  >
                    <span className="whitespace-pre-wrap break-words">{action.task}</span>
                    {(action.status === 'doing' || (action.status === 'waiting' && action.owner_is_me)) && (
                      <span className="ml-2 whitespace-nowrap text-xs text-muted-foreground no-underline">{forkStatusLabel(action.status)}</span>
                    )}
                  </button>
                  {owner ? (
                    <span className="flex items-center gap-1">
                      <span
                        className="max-w-[110px] truncate rounded-[10px] px-2 py-0.5 text-xs font-semibold text-[#1D1D1F]"
                        style={{ background: action.owner_is_me ? FORK_ME_TINT : forkPersonTint(owner) }}
                      >
                        {action.owner_is_me ? 'Me' : owner.split(/\s+/)[0]}
                      </span>
                      {action.owner_check && <ForkOwnerCheck />}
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
          <p className="px-1 py-[9px] text-xs text-muted-foreground">
            From the summary. Click an action to set its status, owner, due date or notes. To change the wording, edit the summary.
          </p>
        </div>
      </section>
      <ForkActionDrawer
        action={opened ? listed(opened) : null}
        people={people}
        inMeeting
        onClose={() => setOpenId(null)}
        onMove={move}
        onChanged={saved => setView(current => current && { ...current, actions: current.actions.map(a => (a.id === saved.id ? saved : a)) })}
        onDeleted={id => setView(current => current && { ...current, actions: current.actions.filter(a => a.id !== id) })}
        onOpenMeeting={(action, seconds) => {
          setOpenId(null);
          if (seconds !== null) forkJumpToTranscript(meetingId, seconds);
        }}
      />
    </>
  );
}
