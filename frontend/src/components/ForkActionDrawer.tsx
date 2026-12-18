'use client';

// FORK: redesign phase 3 (S07) - one action in a drawer from the right, over
// the list, the board or the meeting page. Status, owner, due date and notes
// are mine to change (RD-10); the wording is too for an action I added, but a
// meeting's wording belongs to its summary. Esc closes; ↑ and ↓ move between
// the actions of the view underneath.

import { useEffect, useRef, useState } from 'react';
import Link from 'next/link';
import * as Dialog from '@radix-ui/react-dialog';
import { forkSeriesHref, forkSeriesList, type ForkSeriesRow } from '@/lib/forkPeople';
import { X } from 'lucide-react';
import { toast } from 'sonner';
import { forkListMeeting } from '@/lib/forkMeetingList';
import {
  FORK_STATUSES, forkActionMeeting, forkActionsChange, forkActionsDelete, forkClock, forkDueLabel, forkMeetingDay,
  type ForkActionChange, type ForkActionStatus, type ForkListedAction, type ForkOwnerChoice, type ForkSavedPerson,
} from '@/lib/forkActions';

const focusRing = 'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';
const label = 'text-[11px] font-semibold uppercase tracking-wide text-muted-foreground';
const field = `h-[30px] w-full rounded-[7px] border border-input bg-card px-2 text-[13px] text-foreground ${focusRing}`;
const footerButton = `h-[30px] rounded-[7px] border border-input bg-card px-3 text-[13px] hover:bg-hover/60 disabled:opacity-50 ${focusRing}`;

/** The owner picker's value for a name the summary gave that is nobody in People. */
const TYPED_OWNER = 'typed';

function ownerValue(action: ForkListedAction): string {
  if (action.owner_is_me) return 'me';
  if (action.person_id) return action.person_id;
  return action.owner?.trim() ? TYPED_OWNER : 'none';
}

function ownerChoice(value: string): ForkOwnerChoice {
  if (value === 'me') return { kind: 'me' };
  if (value === 'none') return { kind: 'none' };
  return { kind: 'person', id: value };
}

/** RD-34: the series an action is in. Mine to choose for an action of my
 * own; a meeting's action follows its meeting. */
function SeriesRow({ action, own, onSave }: { action: ForkListedAction; own: boolean; onSave: (series: string) => void }) {
  const [series, setSeries] = useState<ForkSeriesRow[]>([]);
  useEffect(() => {
    if (own) forkSeriesList().then(setSeries).catch(() => undefined);
  }, [own]);
  if (!own && !action.series_key) return null;
  if (own && series.length === 0 && !action.series_key) return null;
  return (
    <div className="-mt-1.5 grid grid-cols-[76px_minmax(0,1fr)] items-center gap-x-3 px-1 text-[13px]">
      <label htmlFor="fork-action-series" className="text-muted-foreground">Series</label>
      {own ? (
        <select id="fork-action-series" value={action.series_key ?? ''} onChange={event => onSave(event.target.value)} className={`${field} py-0 pr-7`}>
          <option value="">None</option>
          {series.map(row => (
            <option key={row.key} value={row.key}>{row.name}</option>
          ))}
        </select>
      ) : (
        <Link href={forkSeriesHref(action.series_key ?? '')} className={`truncate rounded text-primary hover:underline ${focusRing}`}>
          {action.series_name}
        </Link>
      )}
    </div>
  );
}

export interface ForkActionDrawerProps {
  /** The action shown, or null when the drawer is closed. */
  action: ForkListedAction | null;
  people: ForkSavedPerson[];
  onClose: () => void;
  /** ↑ (-1) and ↓ (1): show the action before or after this one. */
  onMove?: (step: -1 | 1) => void;
  onChanged: (saved: ForkListedAction) => void;
  onDeleted: (id: string) => void;
  /** Opens the action's meeting, at a time in the transcript when given. */
  onOpenMeeting?: (action: ForkListedAction, seconds: number | null) => void;
  /** True on the meeting's own page, where "Open meeting" would go nowhere. */
  inMeeting?: boolean;
}

function Fields({ action, people, onClose, onChanged, onDeleted, onOpenMeeting, inMeeting }: ForkActionDrawerProps & { action: ForkListedAction }) {
  const [task, setTask] = useState(action.task);
  const [notes, setNotes] = useState(action.notes ?? '');
  const [saving, setSaving] = useState(false);
  const own = action.meeting_id === null;
  const due = forkDueLabel(action);

  const save = async (change: ForkActionChange) => {
    setSaving(true);
    try {
      onChanged(await forkActionsChange(action.id, change));
    } catch (error) {
      toast.error("Couldn't save the change", { description: String(error) });
    } finally {
      setSaving(false);
    }
  };

  const remove = async () => {
    setSaving(true);
    try {
      await forkActionsDelete(action.id);
      onDeleted(action.id);
      onClose();
    } catch (error) {
      toast.error("Couldn't delete the action", { description: String(error) });
      setSaving(false);
    }
  };

  const meeting = action.meeting_id ? forkListMeeting(forkActionMeeting(action)).name : null;
  const meetingDay = forkMeetingDay(action.meeting_started_at);

  return (
    <>
      <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-5 py-4">
        {own ? (
          <textarea
            aria-label="Action"
            value={task}
            rows={2}
            onChange={event => setTask(event.target.value)}
            onBlur={() => {
              const next = task.trim();
              if (!next) setTask(action.task);
              else if (next !== action.task) void save({ task: next });
            }}
            className={`w-full resize-none rounded-[7px] border border-transparent bg-transparent p-1 text-[20px] font-semibold leading-snug text-foreground hover:border-input focus:border-input ${focusRing}`}
          />
        ) : (
          <Dialog.Description asChild>
            <p className="whitespace-pre-wrap break-words px-1 text-[20px] font-semibold leading-snug text-foreground">{action.task}</p>
          </Dialog.Description>
        )}

        <div className="grid grid-cols-[76px_minmax(0,1fr)] items-center gap-x-3 gap-y-2.5 px-1 text-[13px]">
          <label htmlFor="fork-action-status" className="text-muted-foreground">Status</label>
          <select
            id="fork-action-status"
            value={action.status}
            onChange={event => void save({ status: event.target.value as ForkActionStatus })}
            className={`${field} py-0 pr-7`}
          >
            {FORK_STATUSES.map(status => (
              <option key={status.value} value={status.value}>{status.label}</option>
            ))}
          </select>

          <label htmlFor="fork-action-owner" className="text-muted-foreground">Owner</label>
          <select
            id="fork-action-owner"
            value={ownerValue(action)}
            onChange={event => void save({ owner: ownerChoice(event.target.value) })}
            className={`${field} py-0 pr-7`}
          >
            <option value="me">Me</option>
            <option value="none">No owner</option>
            {ownerValue(action) === TYPED_OWNER && <option value={TYPED_OWNER} disabled>{action.owner}</option>}
            {people.map(person => (
              <option key={person.id} value={person.id}>{person.name?.trim() || person.email || 'Someone'}</option>
            ))}
          </select>

          {action.owner_check && (
            <p className="col-start-2 -mt-1 flex items-center gap-2 text-xs text-muted-foreground">
              The summary named no owner, so this was given to you.
              <button type="button" onClick={() => void save({ owner: { kind: 'me' } })} className={`flex-shrink-0 rounded text-primary hover:underline ${focusRing}`}>
                It&apos;s mine
              </button>
            </p>
          )}

          <label htmlFor="fork-action-due" className="text-muted-foreground">Due</label>
          <div className="flex items-center gap-2">
            <input
              id="fork-action-due"
              type="date"
              value={action.due ?? ''}
              onChange={event => void save({ due: event.target.value })}
              className={`${field} w-[150px]`}
            />
            {action.due ? (
              <>
                <span className={due?.overdue ? 'font-medium text-destructive' : 'text-muted-foreground'}>
                  {due?.overdue ? 'Overdue' : due?.text}
                </span>
                <button type="button" onClick={() => void save({ due: '' })} className={`ml-auto rounded px-1 text-primary hover:underline ${focusRing}`}>
                  Clear
                </button>
              </>
            ) : (
              action.due_text?.trim() && <span className="truncate text-muted-foreground">Said: {action.due_text}</span>
            )}
          </div>
        </div>

        <SeriesRow action={action} own={own} onSave={series => void save({ series })} />

        <div className="flex flex-col gap-1.5">
          <label htmlFor="fork-action-notes" className={`${label} px-1`}>Notes</label>
          <textarea
            id="fork-action-notes"
            value={notes}
            rows={4}
            placeholder="Add a note"
            onChange={event => setNotes(event.target.value)}
            onBlur={() => {
              if (notes.trim() !== (action.notes ?? '')) void save({ notes: notes.trim() });
            }}
            className={`w-full resize-y rounded-[10px] border border-input bg-card px-3 py-2 text-[13px] leading-relaxed text-foreground placeholder:text-muted-foreground ${focusRing}`}
          />
        </div>

        <div className="flex flex-col gap-1.5">
          <h3 className={`${label} px-1`}>{meeting ? 'From the meeting' : 'Source'}</h3>
          <div className="rounded-[10px] border border-border bg-panel px-3 py-2.5 text-[13px]">
            {meeting ? (
              <>
                <p className="font-semibold text-foreground">{meeting}</p>
                {meetingDay && <p className="text-muted-foreground">{meetingDay}</p>}
                <div className="mt-2 flex gap-3">
                  {onOpenMeeting && action.at_seconds !== null && (
                    <button type="button" onClick={() => onOpenMeeting(action, action.at_seconds)} className={`rounded text-primary hover:underline ${focusRing}`}>
                      Show in transcript at {forkClock(action.at_seconds)}
                    </button>
                  )}
                  {onOpenMeeting && !inMeeting && (
                    <button type="button" onClick={() => onOpenMeeting(action, null)} className={`rounded text-primary hover:underline ${focusRing}`}>
                      Open meeting
                    </button>
                  )}
                </div>
                <p className="mt-2 text-xs text-muted-foreground">The wording comes from the meeting&apos;s summary. To change it, edit the summary.</p>
              </>
            ) : (
              <p className="text-muted-foreground">
                {action.source === 'voice' ? 'Spoken' : 'Added by hand'}
                {forkMeetingDay(action.created_at) && ` on ${forkMeetingDay(action.created_at)}`}. It belongs to no meeting.
              </p>
            )}
          </div>
        </div>
      </div>

      <div className="flex items-center gap-2 border-t border-border px-5 py-3">
        <button
          type="button"
          disabled={saving}
          onClick={() => void save({ status: action.done ? 'todo' : 'done' })}
          className={`${footerButton} ${action.done ? '' : 'border-primary bg-primary font-semibold text-primary-foreground hover:bg-primary/90'}`}
        >
          {action.done ? 'Mark not done' : 'Mark done'}
        </button>
        <button type="button" disabled={saving} onClick={() => void remove()} className={`${footerButton} ml-auto text-destructive`}>
          Delete
        </button>
      </div>
    </>
  );
}

export function ForkActionDrawer(props: ForkActionDrawerProps) {
  const { action, onClose, onMove } = props;
  const content = useRef<HTMLDivElement>(null);
  // The last action stays drawn while the drawer slides shut.
  const [shown, setShown] = useState(action);
  useEffect(() => {
    if (action) setShown(action);
  }, [action]);
  const drawn = action ?? shown;

  return (
    <Dialog.Root open={action !== null} onOpenChange={open => !open && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-black/25 data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=open]:animate-in data-[state=open]:fade-in-0" />
        <Dialog.Content
          ref={content}
          aria-describedby={undefined}
          onOpenAutoFocus={event => {
            // Keep the keyboard on the drawer itself so ↑ and ↓ work at once.
            event.preventDefault();
            content.current?.focus();
          }}
          onKeyDown={event => {
            if (!onMove || (event.key !== 'ArrowUp' && event.key !== 'ArrowDown')) return;
            const tag = (event.target as HTMLElement).tagName;
            if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
            event.preventDefault();
            onMove(event.key === 'ArrowUp' ? -1 : 1);
          }}
          tabIndex={-1}
          className="fixed inset-y-0 right-0 z-50 flex w-[460px] max-w-full flex-col border-l border-border bg-background text-foreground shadow-xl outline-none duration-200 data-[state=closed]:animate-out data-[state=closed]:slide-out-to-right data-[state=open]:animate-in data-[state=open]:slide-in-from-right"
        >
          <div className="flex h-[52px] flex-shrink-0 items-center gap-2 border-b border-border px-5 text-[13px]">
            <Dialog.Title className="font-semibold">Action</Dialog.Title>
            {onMove && <span className="text-muted-foreground">↑↓ to move between actions</span>}
            <Dialog.Close aria-label="Close" className={`-mr-1.5 ml-auto rounded-[7px] p-1.5 text-muted-foreground hover:bg-hover/60 ${focusRing}`}>
              <X className="h-4 w-4" aria-hidden="true" />
            </Dialog.Close>
          </div>
          {drawn && <Fields key={drawn.id} {...props} action={drawn} />}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
