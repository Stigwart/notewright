'use client';

// FORK: F10 - one action: tick box, task, owner, due date, jump to the
// transcript, and (where allowed) inline editing and delete. Used by the
// meeting page, the Open actions page and F12's meeting brief.

import { useEffect, useId, useRef, useState, type FormEvent, type KeyboardEvent, type ReactNode } from 'react';
import { Clock, Pencil, Trash2 } from 'lucide-react';
import { Switch } from '@/components/ui/switch';
import { forkClock, forkDueLabel, type ForkAction, type ForkActionInput } from '@/lib/forkActions';

export const forkIconButton =
  'rounded-md p-1.5 text-gray-500 hover:bg-gray-100 hover:text-gray-900 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500';
export const forkTextButton =
  'rounded-md border border-gray-200 px-2.5 py-1 text-sm text-gray-700 hover:bg-gray-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500 disabled:cursor-not-allowed disabled:opacity-50';
const fieldClass =
  'h-8 rounded-md border border-gray-200 bg-white px-2 text-sm text-gray-900 focus:outline-none focus:ring-1 focus:ring-blue-500';

/** The inline form for a new or existing action. Enter saves, Escape cancels. */
export function ForkActionEditor({
  action,
  onSave,
  onCancel,
}: {
  /** The action being changed, or null for a new one. */
  action: ForkAction | null;
  /** Resolves true when saved (the form then closes). */
  onSave: (input: ForkActionInput) => Promise<boolean>;
  onCancel: () => void;
}) {
  const id = useId();
  const [task, setTask] = useState(action?.task ?? '');
  const [owner, setOwner] = useState(action?.owner ?? '');
  const [mine, setMine] = useState(action?.owner_is_me ?? false);
  const [due, setDue] = useState(action?.due ?? '');
  const [saving, setSaving] = useState(false);
  const taskRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    taskRef.current?.focus();
  }, []);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (saving) return;
    setSaving(true);
    const dueChanged = due !== (action?.due ?? '');
    const saved = await onSave({
      id: action?.id ?? null,
      task,
      owner: owner.trim() ? owner : null,
      owner_is_me: mine,
      due: due || null,
      // The wording goes with the date it described.
      due_text: dueChanged && due ? null : action?.due_text ?? null,
    });
    setSaving(false);
    if (!saved) taskRef.current?.focus();
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      onCancel();
    }
  };

  return (
    <form onSubmit={submit} onKeyDown={onKeyDown} className="flex flex-wrap items-center gap-2 py-2" aria-label={action ? 'Edit action' : 'New action'}>
      <label htmlFor={`${id}-task`} className="sr-only">
        Action
      </label>
      <input
        id={`${id}-task`}
        ref={taskRef}
        value={task}
        onChange={event => setTask(event.target.value)}
        placeholder="What needs doing"
        maxLength={500}
        className={`${fieldClass} min-w-[12rem] flex-1`}
      />
      <label htmlFor={`${id}-owner`} className="sr-only">
        Owner
      </label>
      <input
        id={`${id}-owner`}
        value={owner}
        onChange={event => setOwner(event.target.value)}
        placeholder={mine ? 'Me' : 'Owner'}
        maxLength={100}
        className={`${fieldClass} w-32`}
      />
      <span className="flex items-center gap-1.5 text-sm text-gray-700">
        <Switch id={`${id}-mine`} checked={mine} onCheckedChange={setMine} />
        <label htmlFor={`${id}-mine`}>Mine</label>
      </span>
      <label htmlFor={`${id}-due`} className="sr-only">
        Due date
      </label>
      <input
        id={`${id}-due`}
        type="date"
        value={due}
        onChange={event => setDue(event.target.value)}
        className={`${fieldClass} w-36`}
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

export function ForkActionRow({
  action,
  onToggle,
  onSave,
  onDelete,
  onJump,
  extra,
  busy = false,
}: {
  action: ForkAction;
  onToggle: (done: boolean) => void;
  /** Enables Edit. Resolves true when saved. */
  onSave?: (input: ForkActionInput) => Promise<boolean>;
  /** Enables Delete. */
  onDelete?: () => void;
  /** Shown when the action has a time in the recording. */
  onJump?: () => void;
  /** Anything else for the row, such as a link to its meeting. */
  extra?: ReactNode;
  /** A change is being saved: the tick box waits. */
  busy?: boolean;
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

  if (editing && onSave) {
    return (
      <li className="px-1">
        <ForkActionEditor
          action={action}
          onCancel={close}
          onSave={async input => {
            const saved = await onSave(input);
            if (saved) close();
            return saved;
          }}
        />
      </li>
    );
  }

  const due = forkDueLabel(action);
  const jumpable = onJump && action.at_seconds !== null;
  return (
    <li data-fork-item={action.id} className="group flex items-start gap-2 px-1 py-1.5">
      <input
        type="checkbox"
        checked={action.done}
        disabled={busy}
        onChange={event => onToggle(event.target.checked)}
        aria-label={`Done: ${action.task}`}
        className="mt-1 h-4 w-4 flex-shrink-0 rounded border-gray-300 text-blue-600 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500"
      />
      <div className="min-w-0 flex-1">
        <p className={`whitespace-pre-wrap break-words text-sm ${action.done ? 'text-gray-500 line-through' : 'text-gray-900'}`}>
          {action.task}
        </p>
        <div className="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-gray-600">
          {(action.owner || action.owner_is_me) && (
            <span
              className={`rounded-full px-2 py-0.5 ${action.owner_is_me ? 'bg-blue-50 font-medium text-blue-700' : 'bg-gray-100 text-gray-700'}`}
            >
              {action.owner_is_me ? 'Me' : action.owner}
            </span>
          )}
          {due && (
            <span className={due.overdue ? 'font-medium text-red-700' : undefined}>
              Due {due.text}
              {due.overdue && ' – overdue'}
            </span>
          )}
          {extra}
        </div>
      </div>
      {jumpable && (
        <button
          type="button"
          onClick={onJump}
          aria-label={`Show in the transcript at ${forkClock(action.at_seconds ?? 0)}`}
          title="Show in the transcript"
          className={`${forkIconButton} flex flex-shrink-0 items-center gap-1 text-xs tabular-nums`}
        >
          <Clock className="h-3.5 w-3.5" aria-hidden="true" />
          {forkClock(action.at_seconds ?? 0)}
        </button>
      )}
      <div className="flex flex-shrink-0 items-center opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100">
        {onSave && (
          <button
            type="button"
            ref={editRef}
            onClick={() => setEditing(true)}
            aria-label={`Edit action: ${action.task}`}
            title="Edit"
            className={forkIconButton}
          >
            <Pencil className="h-4 w-4" aria-hidden="true" />
          </button>
        )}
        {onDelete && (
          <button
            type="button"
            onClick={onDelete}
            aria-label={`Delete action: ${action.task}`}
            title="Delete"
            className={`${forkIconButton} hover:bg-red-50 hover:text-red-600`}
          >
            <Trash2 className="h-4 w-4" aria-hidden="true" />
          </button>
        )}
      </div>
    </li>
  );
}
