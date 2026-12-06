'use client';

// FORK: F12 - the People page: everyone I have met in a recorded meeting
// matched to a calendar event, with how often and when last; and one
// person's meetings and the open actions from them.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import Link from 'next/link';
import { useRouter } from 'next/navigation';
import { ArrowLeft } from 'lucide-react';
import { toast } from 'sonner';
import { useSidebar } from '@/components/Sidebar/SidebarProvider';
import { ForkActionRow } from '@/components/ForkActionRow';
import { forkListMeeting } from '@/lib/forkMeetingList';
import {
  forkActionsSetDone,
  forkJumpToTranscript,
  forkListenActions,
  forkMeetingDay,
  type ForkOpenAction,
} from '@/lib/forkActions';
import {
  forkFilterPeople,
  forkMetText,
  forkPeopleGet,
  forkPeopleList,
  forkPersonHref,
  forkPersonLabel,
  type ForkPersonDetail,
  type ForkPersonRow,
} from '@/lib/forkUpcoming';

const sectionHeading = 'mb-2 text-xs font-semibold uppercase tracking-wide text-gray-500';
const linkClass =
  'rounded-sm text-blue-700 underline-offset-2 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500';

function useHeadingFocus(ready: boolean) {
  const ref = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    if (ready) ref.current?.focus();
  }, [ready]);
  return ref;
}

function PeopleList() {
  const [rows, setRows] = useState<ForkPersonRow[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [filter, setFilter] = useState('');
  const heading = useHeadingFocus(true);

  useEffect(() => {
    forkPeopleList()
      .then(list => {
        setRows(list);
        setProblem(null);
      })
      .catch(error => setProblem(String(error)));
  }, []);

  const shown = useMemo(() => forkFilterPeople(rows ?? [], filter), [rows, filter]);

  return (
    <>
      <h1 ref={heading} tabIndex={-1} className="mt-4 text-2xl font-semibold text-gray-900 focus:outline-none">
        People
      </h1>
      {problem && (
        <p role="alert" className="mt-6 rounded-md bg-red-50 px-3 py-2 text-sm text-red-700">
          {problem}
        </p>
      )}
      {rows && rows.length === 0 && (
        <p className="mt-16 text-center text-sm text-gray-600">
          No one yet. People appear here once a recording is matched to a calendar event.
        </p>
      )}
      {rows && rows.length > 0 && (
        <>
          <label htmlFor="fork-people-filter" className="sr-only">
            Filter by name or email
          </label>
          <input
            id="fork-people-filter"
            type="search"
            value={filter}
            onChange={event => setFilter(event.target.value)}
            placeholder="Filter by name or email"
            className="mt-6 h-9 w-full rounded-md border border-gray-200 px-3 text-sm focus:outline-none focus:ring-2 focus:ring-blue-500"
          />
          <p className="sr-only" role="status" aria-live="polite">
            {shown.length} of {rows.length} people shown
          </p>
          <ul className="mt-4 divide-y divide-gray-100 border-y border-gray-100">
            {shown.map(person => (
              <li key={person.key}>
                <Link
                  href={forkPersonHref(person.key)}
                  className="flex items-baseline gap-4 px-2 py-3 hover:bg-gray-50 focus-visible:bg-gray-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-blue-500"
                >
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-sm font-medium text-gray-900">{forkPersonLabel(person)}</span>
                    {person.name && person.email && (
                      <span className="block truncate text-xs text-gray-600">{person.email}</span>
                    )}
                  </span>
                  <span className="flex-shrink-0 text-xs text-gray-600">{forkMetText(person.meetings, person.last_met)}</span>
                </Link>
              </li>
            ))}
          </ul>
          {shown.length === 0 && <p className="mt-6 text-center text-sm text-gray-600">No one matches “{filter}”.</p>}
        </>
      )}
    </>
  );
}

function PersonPage({ personKey }: { personKey: string }) {
  const router = useRouter();
  const { setCurrentMeeting } = useSidebar();
  const [detail, setDetail] = useState<ForkPersonDetail | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState<Set<string>>(new Set());
  const heading = useHeadingFocus(detail !== null || problem !== null);

  const load = useCallback(async () => {
    try {
      setDetail(await forkPeopleGet(personKey));
      setProblem(null);
    } catch (error) {
      setDetail(null);
      setProblem(String(error));
    }
  }, [personKey]);

  useEffect(() => {
    void load();
    return forkListenActions(null, () => void load());
  }, [load]);

  const openMeeting = (meetingId: string, title: string, seconds: number | null = null) => {
    if (seconds !== null) forkJumpToTranscript(meetingId, seconds);
    setCurrentMeeting({ id: meetingId, title });
    router.push(`/meeting-details?id=${meetingId}`);
  };

  const tick = async (action: ForkOpenAction) => {
    setBusy(current => new Set(current).add(action.id));
    try {
      await forkActionsSetDone(action.id, true);
      setDetail(current =>
        current && {
          ...current,
          actions_mine: current.actions_mine.filter(a => a.id !== action.id),
          actions_theirs: current.actions_theirs.filter(a => a.id !== action.id),
        },
      );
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

  const actionList = (label: string, items: ForkOpenAction[]) =>
    items.length > 0 && (
      <div className="mt-3" role="group" aria-label={label}>
        <h3 className="text-sm font-medium text-gray-700">
          {label} ({items.length})
        </h3>
        <ul className="divide-y divide-gray-100">
          {items.map(action => (
            <ForkActionRow
              key={action.id}
              action={action}
              busy={busy.has(action.id)}
              onToggle={done => {
                if (done) void tick(action);
              }}
              onJump={() => openMeeting(action.meeting_id, action.meeting_title, action.at_seconds)}
              extra={
                <button
                  type="button"
                  onClick={() => openMeeting(action.meeting_id, action.meeting_title)}
                  className={linkClass}
                >
                  {forkListMeeting({ id: action.meeting_id, title: action.meeting_title }).name}
                  {forkMeetingDay(action.meeting_started_at) && ` · ${forkMeetingDay(action.meeting_started_at)}`}
                </button>
              }
            />
          ))}
        </ul>
      </div>
    );

  if (problem) {
    return (
      <>
        <h1 ref={heading} tabIndex={-1} className="mt-4 text-2xl font-semibold text-gray-900 focus:outline-none">
          Person
        </h1>
        <p role="alert" className="mt-6 text-sm text-gray-700">
          {problem}
        </p>
      </>
    );
  }
  if (!detail) return null;

  const { person } = detail;
  return (
    <>
      <h1 ref={heading} tabIndex={-1} className="mt-4 text-2xl font-semibold text-gray-900 focus:outline-none">
        {forkPersonLabel(person)}
      </h1>
      {person.name && person.email && <p className="mt-1 text-sm text-gray-600">{person.email}</p>}
      <p className="mt-1 text-sm text-gray-600">{forkMetText(person.meetings, person.last_met)}</p>

      {(detail.actions_mine.length > 0 || detail.actions_theirs.length > 0) && (
        <section className="mt-8" aria-labelledby="fork-person-actions">
          <h2 id="fork-person-actions" className={sectionHeading}>
            Open actions from these meetings
          </h2>
          {actionList('Mine', detail.actions_mine)}
          {actionList('Theirs', detail.actions_theirs)}
        </section>
      )}

      <section className="mt-8" aria-labelledby="fork-person-meetings">
        <h2 id="fork-person-meetings" className={sectionHeading}>
          Meetings ({detail.meetings.length})
        </h2>
        <ul className="divide-y divide-gray-100 border-y border-gray-100">
          {detail.meetings.map(meeting => (
            <li key={meeting.meeting_id}>
              <button
                type="button"
                onClick={() => openMeeting(meeting.meeting_id, meeting.title)}
                className="flex w-full items-baseline gap-4 px-2 py-3 text-left hover:bg-gray-50 focus-visible:bg-gray-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-blue-500"
              >
                <span className="w-28 flex-shrink-0 text-sm tabular-nums text-gray-500">
                  {forkMeetingDay(meeting.started_at)}
                </span>
                <span className="flex-1 text-sm font-medium text-gray-900">
                  {forkListMeeting({ id: meeting.meeting_id, title: meeting.title }).name}
                </span>
              </button>
            </li>
          ))}
        </ul>
      </section>
    </>
  );
}

/** `/people` (the list) or `/people?key=...` (one person). */
export function ForkPeople({ personKey }: { personKey: string | null }) {
  return (
    <div className="h-full w-full overflow-y-auto bg-white">
      <div className="mx-auto w-full max-w-[750px] px-6 pb-16 pt-10">
        <Link
          href={personKey ? '/people' : '/'}
          className={`inline-flex items-center gap-1.5 text-sm text-gray-600 ${linkClass}`}
        >
          <ArrowLeft className="h-4 w-4" aria-hidden="true" />
          {personKey ? 'Back to people' : 'Back to meetings'}
        </Link>
        {personKey ? <PersonPage personKey={personKey} /> : <PeopleList />}
      </div>
    </div>
  );
}
