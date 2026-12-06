'use client';

// FORK: F10 - every open action across meetings, mine first, each linked to
// its meeting and, where known, the moment in the transcript.

import { useCallback, useEffect, useMemo, useState } from 'react';
import { useRouter } from 'next/navigation';
import { ArrowLeft } from 'lucide-react';
import { toast } from 'sonner';
import { useSidebar } from '@/components/Sidebar/SidebarProvider';
import { ForkActionRow } from './ForkActionRow';
import { forkListMeeting } from '@/lib/forkMeetingList';
import {
  forkActionsOpen,
  forkActionsSetDone,
  forkGroupOpenActions,
  forkJumpToTranscript,
  forkListenActions,
  forkMeetingDay,
  type ForkOpenAction,
} from '@/lib/forkActions';

export function ForkOpenActions() {
  const router = useRouter();
  const { setCurrentMeeting } = useSidebar();
  const [list, setList] = useState<ForkOpenAction[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState<Set<string>>(new Set());

  const load = useCallback(async () => {
    try {
      setList(await forkActionsOpen());
      setProblem(null);
    } catch (error) {
      setProblem(String(error));
    }
  }, []);

  useEffect(() => {
    void load();
    return forkListenActions(null, () => void load());
  }, [load]);

  const groups = useMemo(() => forkGroupOpenActions(list ?? []), [list]);

  const openMeeting = (action: ForkOpenAction, seconds: number | null) => {
    if (seconds !== null) forkJumpToTranscript(action.meeting_id, seconds);
    setCurrentMeeting({ id: action.meeting_id, title: action.meeting_title });
    router.push(`/meeting-details?id=${action.meeting_id}`);
  };

  const tick = async (action: ForkOpenAction) => {
    setBusy(current => new Set(current).add(action.id));
    try {
      await forkActionsSetDone(action.id, true);
      setList(current => current && current.filter(a => a.id !== action.id));
      toast.success('Marked done', {
        action: {
          label: 'Undo',
          onClick: () => {
            forkActionsSetDone(action.id, false)
              .then(load)
              .catch(error => toast.error("Couldn't undo", { description: String(error) }));
          },
        },
      });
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

  const group = (label: string, items: ForkOpenAction[]) =>
    items.length > 0 && (
      <section className="mt-8" aria-label={label}>
        <h2 className="mb-1 text-xs font-semibold uppercase tracking-wide text-gray-500">
          {label} ({items.length})
        </h2>
        <ul className="divide-y divide-gray-100 border-y border-gray-100">
          {items.map(action => (
            <ForkActionRow
              key={action.id}
              action={action}
              busy={busy.has(action.id)}
              onToggle={done => {
                if (done) void tick(action);
              }}
              onJump={() => openMeeting(action, action.at_seconds)}
              extra={
                <button
                  type="button"
                  onClick={() => openMeeting(action, null)}
                  className="rounded-sm text-blue-700 underline-offset-2 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500"
                >
                  {forkListMeeting({ id: action.meeting_id, title: action.meeting_title }).name}
                  {forkMeetingDay(action.meeting_started_at) && ` · ${forkMeetingDay(action.meeting_started_at)}`}
                </button>
              }
            />
          ))}
        </ul>
      </section>
    );

  return (
    <div className="h-full w-full overflow-y-auto bg-white">
      <div className="mx-auto w-full max-w-[750px] px-6 pb-16 pt-10">
        <div className="flex items-center gap-3">
          <button
            type="button"
            onClick={() => router.push('/')}
            aria-label="Back to meetings"
            className="rounded-md p-1.5 text-gray-600 hover:bg-gray-100 hover:text-gray-900 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500"
          >
            <ArrowLeft className="h-5 w-5" aria-hidden="true" />
          </button>
          <h1 className="flex-1 text-2xl font-semibold text-gray-900">Open actions</h1>
        </div>
        <div aria-live="polite">
          {problem && (
            <p role="alert" className="mt-6 rounded-md bg-red-50 px-3 py-2 text-sm text-red-700">
              The open actions could not be loaded. {problem}
            </p>
          )}
          {list && list.length === 0 && <p className="mt-16 text-center text-sm text-gray-600">Nothing open.</p>}
        </div>
        {group('Mine', groups.mine)}
        {group("Others'", groups.others)}
      </div>
    </div>
  );
}
