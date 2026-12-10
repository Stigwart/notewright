'use client';

// FORK: F10 - one action: tick box, task, owner, due date and a jump to the
// transcript. Used by the meeting page, the Open actions page and F12's
// meeting brief. AM-1: the text comes from the meeting's summary, so the only
// thing changed here is the tick.

import { type ReactNode } from 'react';
import { Clock } from 'lucide-react';
import { forkClock, forkDueLabel, type ForkAction } from '@/lib/forkActions';

export const forkIconButton =
  'rounded-md p-1.5 text-gray-500 hover:bg-gray-100 hover:text-gray-900 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500';
export const forkTextButton =
  'rounded-md border border-gray-200 px-2.5 py-1 text-sm text-gray-700 hover:bg-gray-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500 disabled:cursor-not-allowed disabled:opacity-50';

export function ForkActionRow({
  action,
  onToggle,
  onJump,
  extra,
  busy = false,
}: {
  action: ForkAction;
  onToggle: (done: boolean) => void;
  /** Shown when the action has a time in the recording. */
  onJump?: () => void;
  /** Anything else for the row, such as a link to its meeting. */
  extra?: ReactNode;
  /** A change is being saved: the tick box waits. */
  busy?: boolean;
}) {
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
    </li>
  );
}
