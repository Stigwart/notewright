'use client';

// FORK: F11 - the outputs saved to a meeting from "Turn into…": the Outputs
// tab of the meeting page.

import { forkModelLabel } from '@/lib/forkMeetings';
import { useCallback, useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { FileText, Trash2 } from 'lucide-react';
import { toast } from 'sonner';
import {
  FORK_QUICK_OUTPUTS_EVENT,
  forkErrorText,
  forkQuickActionsDeleteOutput,
  forkQuickActionsOutputs,
  type ForkMeetingOutput,
} from '@/lib/forkQuickActions';
import { ForkConfirm } from './ForkQuickActionPanel';
import { forkShowSavedOutput } from './ForkQuickActionsMenu';

const ACTION =
  'rounded-md px-2 py-1 text-xs text-foreground hover:bg-secondary focus:outline-none focus-visible:ring-2 focus-visible:ring-ring';

export function ForkMeetingOutputs({ meetingId, onCount }: { meetingId: string; /** Redesign: the tab shows how many there are. */ onCount?: (count: number) => void }) {
  const [outputs, setOutputs] = useState<ForkMeetingOutput[]>([]);
  const [deleting, setDeleting] = useState<ForkMeetingOutput | null>(null);

  const load = useCallback(() => {
    forkQuickActionsOutputs(meetingId)
      .then(setOutputs)
      .catch(() => setOutputs([]));
  }, [meetingId]);

  useEffect(() => {
    load();
    const unlisten = listen<{ meeting_id: string }>(FORK_QUICK_OUTPUTS_EVENT, event => {
      if (event.payload.meeting_id === meetingId) load();
    });
    return () => {
      unlisten.then(fn => fn());
    };
  }, [meetingId, load]);

  useEffect(() => {
    onCount?.(outputs.length);
  }, [outputs.length, onCount]);

  const remove = async () => {
    const output = deleting;
    setDeleting(null);
    if (!output) return;
    try {
      setOutputs(await forkQuickActionsDeleteOutput(output.id));
      toast.success(`Deleted “${output.name}”`);
    } catch (error) {
      toast.error(forkErrorText(error));
    }
  };

  // FORK: redesign S03 - the Outputs tab of the meeting page.
  return (
    <section aria-label="Saved outputs" className="min-h-0 flex-1 overflow-y-auto px-11 py-7 text-[13px]">
      <h2 className="text-[13px] font-semibold text-muted-foreground">Saved outputs</h2>
      {outputs.length === 0 && (
        <p className="mt-3 max-w-[520px] text-muted-foreground">
          Nothing saved yet. Use Turn into… to write a follow-up email, a Slack update or one of your own prompts, then
          Save to meeting.
        </p>
      )}
      <ul className="mt-2 max-w-[760px]">
        {outputs.map(output => (
          <li key={output.id} className="flex items-center gap-3 border-b border-border px-1 py-2.5">
            <FileText className="h-4 w-4 flex-shrink-0 text-muted-foreground" aria-hidden="true" />
            <span className="min-w-0 flex-1">
              <span className="block truncate text-sm font-medium text-foreground">{output.name}</span>
              <span className="block truncate text-xs text-muted-foreground">
                {output.model ? `${forkModelLabel(output.model)} · ` : ''}
                {new Date(output.updated_at).toLocaleString()}
              </span>
            </span>
            <button type="button" className={ACTION} onClick={() => forkShowSavedOutput(output)} aria-label={`Open ${output.name}`}>
              Open
            </button>
            <button
              type="button"
              className={`${ACTION} hover:bg-destructive/10 hover:text-destructive`}
              onClick={() => setDeleting(output)}
              aria-label={`Delete ${output.name}`}
            >
              <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          </li>
        ))}
      </ul>
      <ForkConfirm
        open={deleting !== null}
        title={deleting ? `Delete “${deleting.name}”?` : ''}
        description="The saved output is removed from this meeting, and its file from the export folder at the next export."
        confirmLabel="Delete"
        danger
        onConfirm={() => void remove()}
        onCancel={() => setDeleting(null)}
      />
    </section>
  );
}
