'use client';

// FORK: UX review (UX-1) - the launch screen: today's calendar and your
// meetings. The live transcript view takes over while a recording is running.
// Redesign: navigation, search and Record live in the sidebar and toolbar.
import React, { useMemo, useState } from 'react';
import { useRouter } from 'next/navigation';
import { Mic, Pencil, Trash2 } from 'lucide-react';
import { useSidebar } from '@/components/Sidebar/SidebarProvider';
import { PermissionWarning } from '@/components/PermissionWarning';
import { usePermissionCheck } from '@/hooks/usePermissionCheck';
import { useIsLinux } from '@/hooks/usePlatform';
import { forkGroupMeetings } from '@/lib/forkMeetingList';
import { useForkMeetingActions } from '@/components/ForkMeetingActions';
import { ForkUpcoming } from '@/components/ForkUpcoming'; // FORK: F12

// `calendar`: Today shows the calendar card above the recordings; All meetings does not.
export function ForkMeetingsHome({ calendar = true }: { calendar?: boolean }) {
  const router = useRouter();
  const { meetings, setCurrentMeeting } = useSidebar();
  const { checkPermissions, isChecking, hasSystemAudio, hasMicrophone } = usePermissionCheck();
  const isLinux = useIsLinux();
  const groups = useMemo(() => forkGroupMeetings(meetings), [meetings]);
  const { requestRename, requestDelete, dialogs } = useForkMeetingActions(); // FORK: UX-5
  // FORK: UI-5 - the Recordings heading shows when the calendar card sits above the list.
  const [calendarConnected, setCalendarConnected] = useState(false);

  return (
    <div className="h-full w-full overflow-y-auto bg-background">
      <div className="mx-auto w-full max-w-[750px] px-6 pb-16 pt-2">
        {!isChecking && !isLinux && (
          <div>
            <PermissionWarning
              hasMicrophone={hasMicrophone}
              hasSystemAudio={hasSystemAudio}
              onRecheck={checkPermissions}
              isRechecking={isChecking}
            />
          </div>
        )}

        {calendar && <ForkUpcoming onConnected={setCalendarConnected} />} {/* FORK: F12 */}

        {groups.length === 0 ? (
          <p className="mt-16 text-center text-sm text-muted-foreground">
            Recordings will appear here.
          </p>
        ) : (
          <>
          {/* FORK: UI-5 - a heading for the recordings, when the calendar card sits above them */}
          {calendarConnected && (
            <div className="mt-10 flex items-center gap-2 border-b border-input pb-2">
              <Mic className="h-4 w-4 text-muted-foreground" aria-hidden="true" />
              <h2 className="flex-1 text-lg font-semibold text-foreground">Recordings</h2>
              <span className="text-xs text-muted-foreground">
                {meetings.length} {meetings.length === 1 ? 'meeting' : 'meetings'}
              </span>
            </div>
          )}
          {groups.map(group => (
            <section key={group.label} className={calendarConnected ? 'mt-5' : 'mt-8'}>
              <h2 className="mb-1 text-xs font-semibold uppercase tracking-wide text-muted-foreground">
                {group.label}
              </h2>
              <ul className="divide-y divide-border border-y border-border">
                {group.meetings.map(meeting => (
                  <li key={meeting.id} className="group flex items-center hover:bg-panel focus-within:bg-panel">
                    <button
                      type="button"
                      onClick={() => {
                        setCurrentMeeting({ id: meeting.id, title: meeting.title });
                        router.push(`/meeting-details?id=${meeting.id}`);
                      }}
                      className="flex min-w-0 flex-1 items-baseline gap-4 px-2 py-3 text-left focus-visible:outline-none"
                    >
                      <span className="w-12 flex-shrink-0 text-sm tabular-nums text-muted-foreground">
                        {meeting.time ?? ''}
                      </span>
                      <span className="flex-1 text-sm font-medium text-foreground">{meeting.name}</span>
                    </button>
                    {/* FORK: UX-5 - rename and delete, shown on hover or keyboard focus. */}
                    <div className="flex flex-shrink-0 items-center gap-1 pr-2 text-muted-foreground opacity-0 transition-opacity duration-150 group-hover:opacity-100 group-focus-within:opacity-100">
                      <button
                        type="button"
                        onClick={() => requestRename({ id: meeting.id, title: meeting.title })}
                        aria-label={`Rename ${meeting.name}`}
                        title="Rename"
                        className="rounded-md p-1.5 hover:bg-selection hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                      >
                        <Pencil className="h-4 w-4" aria-hidden="true" />
                      </button>
                      <button
                        type="button"
                        onClick={() => requestDelete(meeting.id)}
                        aria-label={`Delete ${meeting.name}`}
                        title="Delete"
                        className="rounded-md p-1.5 hover:bg-destructive/10 hover:text-destructive focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-record"
                      >
                        <Trash2 className="h-4 w-4" aria-hidden="true" />
                      </button>
                    </div>
                  </li>
                ))}
              </ul>
            </section>
          ))}
          </>
        )}
      </div>
      {dialogs}
    </div>
  );
}
