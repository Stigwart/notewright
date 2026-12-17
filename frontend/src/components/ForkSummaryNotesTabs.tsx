'use client';

// FORK: F9 - the meeting page's right-hand pane: Summary and My notes tabs.
// Both stay mounted so switching never loses an unsaved summary edit.

import { useCallback, useEffect, useState, type ReactNode } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { NotebookPen, Sparkles } from 'lucide-react';
import { ForkNotes, forkTakeNotesTabRequest } from '@/lib/forkNotes';
import { ForkNotesEditor } from './ForkNotesEditor';

type Tab = 'summary' | 'notes';

export function ForkSummaryNotesTabs({ meetingId, summary }: { meetingId: string; summary: ReactNode }) {
  const [tab, setTab] = useState<Tab>('summary');
  // A search hit in my notes opens this tab.
  useEffect(() => {
    if (forkTakeNotesTabRequest()) setTab('notes');
  }, [meetingId]);

  const load = useCallback(
    () => invoke<ForkNotes | null>('fork_notes_get', { meetingId }),
    [meetingId],
  );
  const save = useCallback(
    async (notes: ForkNotes) => {
      await invoke('fork_notes_save', { meetingId, notes });
    },
    [meetingId],
  );
  const noClock = useCallback(() => null, []);

  const tabButton = (value: Tab, label: string, Icon: typeof Sparkles) => (
    <button
      type="button"
      role="tab"
      id={`fork-pane-tab-${value}`}
      aria-selected={tab === value}
      aria-controls={`fork-pane-${value}`}
      onClick={() => setTab(value)}
      className={`flex items-center gap-1.5 border-b-2 px-3 py-2 text-sm ${
        tab === value
          ? 'border-primary font-medium text-primary'
          : 'border-transparent text-muted-foreground hover:text-foreground'
      }`}
    >
      <Icon className="h-4 w-4" />
      {label}
    </button>
  );

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div role="tablist" aria-label="Summary or my notes" className="flex shrink-0 gap-1 border-b border-border bg-background px-3">
        {tabButton('summary', 'Summary', Sparkles)}
        {tabButton('notes', 'My notes', NotebookPen)}
      </div>
      <div
        role="tabpanel"
        id="fork-pane-summary"
        aria-labelledby="fork-pane-tab-summary"
        className={tab === 'summary' ? 'flex min-h-0 min-w-0 flex-1 flex-col' : 'hidden'}
      >
        {summary}
      </div>
      <div
        role="tabpanel"
        id="fork-pane-notes"
        aria-labelledby="fork-pane-tab-notes"
        className={tab === 'notes' ? 'flex min-h-0 flex-1 flex-col bg-background p-4' : 'hidden'}
      >
        <ForkNotesEditor
          sourceKey={meetingId}
          load={load}
          save={save}
          clock={noClock}
          placeholder={'Add notes about this meeting – what mattered, what to follow up.\nRegenerate the summary to build it around them.'}
        />
      </div>
    </div>
  );
}
