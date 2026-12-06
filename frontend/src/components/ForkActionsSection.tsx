'use client';

// FORK: F10 - "Actions & decisions" under the meeting's summary: what was
// extracted after the summary, my checkbox lines, and what I added. Every
// change is saved at once and re-exported.

import { useCallback, useEffect, useId, useRef, useState, type FormEvent, type KeyboardEvent, type RefObject } from 'react';
import { Clock, ListChecks, Loader2, Pencil, Trash2 } from 'lucide-react';
import { toast } from 'sonner';
import { ForkActionEditor, ForkActionRow, forkIconButton, forkTextButton } from './ForkActionRow';
import {
  forkActionsDeleteAction,
  forkActionsDeleteDecision,
  forkActionsAnnouncementOnChange,
  forkActionsExtract,
  forkActionsGet,
  forkActionsSaveAction,
  forkActionsSaveDecision,
  forkActionsSectionState,
  forkActionsSetDone,
  forkClock,
  forkFocusAfterDelete,
  forkJumpToTranscript,
  forkListenActions,
  forkListenMeetingExported,
  forkMeetingHasNotes,
  forkUndoDeleteAction,
  forkUndoDeleteDecision,
  type ForkAction,
  type ForkActionInput,
  type ForkActionsSectionState,
  type ForkActionsView,
  type ForkDecision,
} from '@/lib/forkActions';

function DecisionEditor({
  decision,
  onSave,
  onCancel,
}: {
  decision: ForkDecision | null;
  onSave: (text: string) => Promise<boolean>;
  onCancel: () => void;
}) {
  const id = useId();
  const [text, setText] = useState(decision?.decision ?? '');
  const [saving, setSaving] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (saving) return;
    setSaving(true);
    const saved = await onSave(text);
    setSaving(false);
    if (!saved) inputRef.current?.focus();
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      onCancel();
    }
  };

  return (
    <form onSubmit={submit} onKeyDown={onKeyDown} className="flex flex-wrap items-center gap-2 py-2" aria-label={decision ? 'Edit decision' : 'New decision'}>
      <label htmlFor={`${id}-decision`} className="sr-only">
        Decision
      </label>
      <input
        id={`${id}-decision`}
        ref={inputRef}
        value={text}
        onChange={event => setText(event.target.value)}
        placeholder="What was decided"
        maxLength={1000}
        className="h-8 min-w-[12rem] flex-1 rounded-md border border-gray-200 bg-white px-2 text-sm text-gray-900 focus:outline-none focus:ring-1 focus:ring-blue-500"
      />
      <button type="submit" disabled={saving} className={forkTextButton}>
        Save
      </button>
      <button type="button" onClick={onCancel} className={forkTextButton}>
        Cancel
      </button>
    </form>
  );
}

function DecisionRow({
  decision,
  onSave,
  onDelete,
  onJump,
}: {
  decision: ForkDecision;
  onSave: (text: string) => Promise<boolean>;
  onDelete: () => void;
  onJump: () => void;
}) {
  const [editing, setEditing] = useState(false);
  const editRef = useRef<HTMLButtonElement>(null);
  const returnFocus = useRef(false);
  useEffect(() => {
    if (!editing && returnFocus.current) {
      returnFocus.current = false;
      editRef.current?.focus();
    }
  }, [editing]);
  const close = () => {
    returnFocus.current = true;
    setEditing(false);
  };

  if (editing) {
    return (
      <li className="px-1">
        <DecisionEditor
          decision={decision}
          onCancel={close}
          onSave={async text => {
            const saved = await onSave(text);
            if (saved) close();
            return saved;
          }}
        />
      </li>
    );
  }
  return (
    <li data-fork-item={decision.id} className="group flex items-start gap-2 px-1 py-1.5">
      <p className="min-w-0 flex-1 whitespace-pre-wrap break-words text-sm text-gray-900">{decision.decision}</p>
      {decision.at_seconds !== null && (
        <button
          type="button"
          onClick={onJump}
          aria-label={`Show in the transcript at ${forkClock(decision.at_seconds)}`}
          title="Show in the transcript"
          className={`${forkIconButton} flex flex-shrink-0 items-center gap-1 text-xs tabular-nums`}
        >
          <Clock className="h-3.5 w-3.5" aria-hidden="true" />
          {forkClock(decision.at_seconds)}
        </button>
      )}
      <div className="flex flex-shrink-0 items-center opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100">
        <button
          type="button"
          ref={editRef}
          onClick={() => setEditing(true)}
          aria-label={`Edit decision: ${decision.decision}`}
          title="Edit"
          className={forkIconButton}
        >
          <Pencil className="h-4 w-4" aria-hidden="true" />
        </button>
        <button
          type="button"
          onClick={onDelete}
          aria-label={`Delete decision: ${decision.decision}`}
          title="Delete"
          className={`${forkIconButton} hover:bg-red-50 hover:text-red-600`}
        >
          <Trash2 className="h-4 w-4" aria-hidden="true" />
        </button>
      </div>
    </li>
  );
}

export function ForkActionsSection({ meetingId, hasSummary }: { meetingId: string; hasSummary: boolean }) {
  const headingId = useId();
  const [view, setView] = useState<ForkActionsView | null>(null);
  const [hasNotes, setHasNotes] = useState(false);
  const [adding, setAdding] = useState<'action' | 'decision' | null>(null);
  const [busy, setBusy] = useState<Set<string>>(new Set());
  const sectionRef = useRef<HTMLElement>(null);
  const addActionRef = useRef<HTMLButtonElement>(null);
  const addDecisionRef = useRef<HTMLButtonElement>(null);
  // Said to screen readers when a run starts and when it ends; not on open.
  const [announcement, setAnnouncement] = useState('');
  const shownState = useRef<ForkActionsSectionState | null>(null);

  const load = useCallback(async () => {
    try {
      const [next, notes] = await Promise.all([forkActionsGet(meetingId), forkMeetingHasNotes(meetingId)]);
      setView(next);
      setHasNotes(notes);
    } catch (error) {
      console.error('Could not load the actions:', error);
    }
  }, [meetingId]);

  useEffect(() => {
    setView(null);
    setAdding(null);
    setAnnouncement('');
    shownState.current = null;
    void load();
    // A meeting with no summary and no notes shows nothing until one of them
    // arrives; both write the meeting's files again.
    const stopExported = forkListenMeetingExported(meetingId, () => void load());
    const stopActions = forkListenActions(meetingId, event => {
      if (event.status === 'running') {
        setView(current =>
          current && {
            ...current,
            run: {
              status: 'running',
              error: null,
              model: current.run?.model ?? null,
              started_at: new Date().toISOString(),
              finished_at: null,
            },
          },
        );
      }
      void load();
    });
    return () => {
      stopExported();
      stopActions();
    };
  }, [meetingId, load]);

  const state = forkActionsSectionState(view, hasSummary, hasNotes);
  const actionCount = view?.actions.length ?? 0;
  const decisionCount = view?.decisions.length ?? 0;
  useEffect(() => {
    if (!view) return;
    const said = forkActionsAnnouncementOnChange(shownState.current, state, actionCount, decisionCount);
    shownState.current = state;
    if (said !== null) setAnnouncement(said);
  }, [state, actionCount, decisionCount, view]);

  // On the page before the section appears, so the first announcement is heard.
  const status = (
    <p role="status" aria-live="polite" className="sr-only">
      {announcement}
    </p>
  );
  if (state === 'hidden' || !view) return <>{status}{null}</>;
  const running = state === 'running';

  const replaceAction = (saved: ForkAction) =>
    setView(current => {
      if (!current) return current;
      const known = current.actions.some(a => a.id === saved.id);
      return {
        ...current,
        actions: known ? current.actions.map(a => (a.id === saved.id ? saved : a)) : [...current.actions, saved],
      };
    });
  const replaceDecision = (saved: ForkDecision) =>
    setView(current => {
      if (!current) return current;
      const known = current.decisions.some(d => d.id === saved.id);
      return {
        ...current,
        decisions: known
          ? current.decisions.map(d => (d.id === saved.id ? saved : d))
          : [...current.decisions, saved],
      };
    });

  const extract = async () => {
    try {
      await forkActionsExtract(meetingId);
    } catch (error) {
      toast.error("Couldn't start finding actions", { description: String(error) });
    }
  };

  const toggle = async (action: ForkAction, done: boolean) => {
    setBusy(current => new Set(current).add(action.id));
    try {
      replaceAction(await forkActionsSetDone(action.id, done));
    } catch (error) {
      toast.error("Couldn't save the tick", { description: String(error) });
    } finally {
      setBusy(current => {
        const next = new Set(current);
        next.delete(action.id);
        return next;
      });
    }
  };

  const saveAction = async (input: ForkActionInput): Promise<boolean> => {
    try {
      replaceAction(await forkActionsSaveAction(meetingId, input));
      return true;
    } catch (error) {
      toast.error("Couldn't save the action", { description: String(error) });
      return false;
    }
  };

  // After a delete: the next row, else the previous one, else the "Add" button.
  const focusAfterDelete = (id: string | null, fallback: RefObject<HTMLButtonElement>) =>
    requestAnimationFrame(() => {
      const section = sectionRef.current;
      const row = id ? section?.querySelector<HTMLElement>(`[data-fork-item="${id}"]`) : null;
      const target = row?.querySelector<HTMLElement>('input, button') ?? fallback.current ?? section?.querySelector('button');
      target?.focus();
    });

  const deleteAction = async (action: ForkAction) => {
    const next = forkFocusAfterDelete(view.actions.map(a => a.id), action.id);
    try {
      await forkActionsDeleteAction(action.id);
      setView(current => current && { ...current, actions: current.actions.filter(a => a.id !== action.id) });
      focusAfterDelete(next, addActionRef);
      toast.success('Action deleted', {
        action: {
          label: 'Undo',
          onClick: () => {
            forkUndoDeleteAction(action)
              .then(load)
              .catch(error => toast.error("Couldn't bring the action back", { description: String(error) }));
          },
        },
      });
    } catch (error) {
      toast.error("Couldn't delete the action", { description: String(error) });
      // It may be gone already ("no longer exists"): show the list as it is now.
      void load();
    }
  };

  const saveDecision = async (id: string | null, text: string): Promise<boolean> => {
    try {
      replaceDecision(await forkActionsSaveDecision(meetingId, { id, decision: text }));
      return true;
    } catch (error) {
      toast.error("Couldn't save the decision", { description: String(error) });
      return false;
    }
  };

  const deleteDecision = async (decision: ForkDecision) => {
    const next = forkFocusAfterDelete(view.decisions.map(d => d.id), decision.id);
    try {
      await forkActionsDeleteDecision(decision.id);
      setView(current => current && { ...current, decisions: current.decisions.filter(d => d.id !== decision.id) });
      focusAfterDelete(next, addDecisionRef);
      toast.success('Decision deleted', {
        action: {
          label: 'Undo',
          onClick: () => {
            forkUndoDeleteDecision(decision)
              .then(load)
              .catch(error => toast.error("Couldn't bring the decision back", { description: String(error) }));
          },
        },
      });
    } catch (error) {
      toast.error("Couldn't delete the decision", { description: String(error) });
      // It may be gone already ("no longer exists"): show the list as it is now.
      void load();
    }
  };

  const stopAdding = (kind: 'action' | 'decision') => {
    setAdding(null);
    requestAnimationFrame(() => (kind === 'action' ? addActionRef : addDecisionRef).current?.focus());
  };

  const jump = (seconds: number | null) => () => {
    if (seconds !== null) forkJumpToTranscript(meetingId, seconds);
  };

  return (
    <>
      {status}
      <section
        ref={sectionRef}
        aria-labelledby={headingId}
        className="max-h-[45%] shrink-0 overflow-y-auto border-t border-gray-200 bg-white px-4 py-3"
      >
        <div className="flex items-center gap-2">
          <ListChecks className="h-4 w-4 text-gray-500" aria-hidden="true" />
          <h3 id={headingId} className="flex-1 text-sm font-semibold text-gray-900">
            Actions &amp; decisions
          </h3>
        </div>

        <div className="text-sm">
          {running && (
            <p className="mt-2 flex items-center gap-2 text-gray-600">
              <Loader2 className="h-4 w-4 animate-spin" aria-hidden="true" />
              Finding actions and decisions…
            </p>
          )}
          {state === 'failed' && (
            <div className="mt-2 rounded-md bg-amber-50 px-3 py-2 text-amber-900">
              <p>
                Couldn&apos;t extract actions –{' '}
                <button
                  type="button"
                  onClick={extract}
                  className="rounded-sm font-medium underline underline-offset-2 hover:no-underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500"
                >
                  Try again
                </button>
              </p>
              {view.run?.error && <p className="mt-0.5 text-xs">{view.run.error}</p>}
            </div>
          )}
          {state === 'empty' && <p className="mt-2 text-gray-600">No actions or decisions found.</p>}
        </div>

        {state === 'never' && (
          <button type="button" onClick={extract} className={`${forkTextButton} mt-2`}>
            Extract actions and decisions
          </button>
        )}

        {view.actions.length > 0 && (
          <>
            <h4 className="mt-3 text-xs font-semibold uppercase tracking-wide text-gray-500">Actions</h4>
            <ul className="mt-1 divide-y divide-gray-100">
              {view.actions.map(action => (
                <ForkActionRow
                  key={action.id}
                  action={action}
                  busy={busy.has(action.id)}
                  onToggle={done => void toggle(action, done)}
                  onSave={saveAction}
                  onDelete={() => void deleteAction(action)}
                  onJump={jump(action.at_seconds)}
                />
              ))}
            </ul>
          </>
        )}
        {adding === 'action' && (
          <ForkActionEditor
            action={null}
            onCancel={() => stopAdding('action')}
            onSave={async input => {
              const saved = await saveAction(input);
              if (saved) stopAdding('action');
              return saved;
            }}
          />
        )}

        {view.decisions.length > 0 && (
          <>
            <h4 className="mt-3 text-xs font-semibold uppercase tracking-wide text-gray-500">Decisions</h4>
            <ul className="mt-1 divide-y divide-gray-100">
              {view.decisions.map(decision => (
                <DecisionRow
                  key={decision.id}
                  decision={decision}
                  onSave={text => saveDecision(decision.id, text)}
                  onDelete={() => void deleteDecision(decision)}
                  onJump={jump(decision.at_seconds)}
                />
              ))}
            </ul>
          </>
        )}
        {adding === 'decision' && (
          <DecisionEditor
            decision={null}
            onCancel={() => stopAdding('decision')}
            onSave={async text => {
              const saved = await saveDecision(null, text);
              if (saved) stopAdding('decision');
              return saved;
            }}
          />
        )}

        {state !== 'never' && (
          <div className="mt-3 flex flex-wrap gap-2">
            <button
              type="button"
              ref={addActionRef}
              onClick={() => setAdding('action')}
              disabled={adding === 'action'}
              className={forkTextButton}
            >
              Add action
            </button>
            <button
              type="button"
              ref={addDecisionRef}
              onClick={() => setAdding('decision')}
              disabled={adding === 'decision'}
              className={forkTextButton}
            >
              Add decision
            </button>
            {state !== 'failed' && (
              <button type="button" onClick={extract} disabled={running} className={forkTextButton}>
                Extract again
              </button>
            )}
          </div>
        )}
      </section>
    </>
  );
}
