'use client';

// FORK: UX review - the name and date of the meeting being viewed, with
// Rename and Delete (UX-5), and Quick actions before them (F11).
import React from 'react';
import { Pencil, Trash2 } from 'lucide-react';
import { forkListMeeting } from '@/lib/forkMeetingList';
import { useForkMeetingActions } from '@/components/ForkMeetingActions';

interface Props {
  meetingId: string;
  title: string;
  onRenamed: (title: string) => void;
  /** Controls shown before Rename: the meeting's Quick actions (F11). */
  actions?: React.ReactNode;
}

/** The look of every control in the heading's row (Quick actions, Rename, Delete). */
export const FORK_HEADING_ACTION =
  'flex items-center gap-1.5 rounded-md px-2 py-1 text-sm text-foreground focus-visible:outline-none focus-visible:ring-2';

/** A control's words: hidden on narrow windows, where the icon stays and the name is still read out. */
export const FORK_HEADING_LABEL = 'sr-only md:not-sr-only';

export function ForkMeetingHeading({ meetingId, title, onRenamed, actions }: Props) {
  const { requestRename, requestDelete, dialogs } = useForkMeetingActions({
    onRenamed: (_id, newTitle) => onRenamed(newTitle),
  });
  if (!title) return null;
  const meeting = forkListMeeting({ id: meetingId, title });
  const date = meeting.day?.toLocaleDateString(undefined, {
    weekday: 'short',
    day: 'numeric',
    month: 'short',
    year: 'numeric',
  });
  return (
    <header className="flex flex-shrink-0 items-center gap-3 border-b border-border bg-background px-6 py-3">
      <h1 className="min-w-0 truncate text-lg font-semibold text-foreground" title={meeting.name}>
        {meeting.name}
      </h1>
      {date && (
        <span
          className="min-w-[4rem] flex-shrink truncate whitespace-nowrap text-sm text-muted-foreground"
          title={`${date} · ${meeting.time}`}
        >
          {date} · {meeting.time}
        </span>
      )}
      <div className="ml-auto flex flex-shrink-0 items-center gap-1">
        {actions}
        <button
          type="button"
          onClick={() => requestRename({ id: meetingId, title })}
          title="Rename"
          className={`${FORK_HEADING_ACTION} hover:bg-secondary focus-visible:ring-ring`}
        >
          <Pencil className="h-4 w-4" aria-hidden="true" />
          <span className={FORK_HEADING_LABEL}>Rename</span>
        </button>
        <button
          type="button"
          onClick={() => requestDelete(meetingId)}
          title="Delete"
          className={`${FORK_HEADING_ACTION} hover:bg-destructive/10 hover:text-destructive focus-visible:ring-record`}
        >
          <Trash2 className="h-4 w-4" aria-hidden="true" />
          <span className={FORK_HEADING_LABEL}>Delete</span>
        </button>
      </div>
      {dialogs}
    </header>
  );
}
