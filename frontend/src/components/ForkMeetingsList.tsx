'use client';

// FORK: redesign phase 2 (S02) - All meetings: every recording, grouped by
// day, newest first, with filters and the columns time, meeting, people,
// length, actions and status. Rename, Delete and Open folder show on hover.
import Link from 'next/link';
import { forkSeriesHref, forkSeriesList, type ForkSeriesRow } from '@/lib/forkPeople';
import React, { useEffect, useMemo, useState } from 'react';
import { useRouter } from 'next/navigation';
import { invoke } from '@tauri-apps/api/core';
import { FolderOpen, Pencil, Search, Trash2, X } from 'lucide-react';
import { toast } from 'sonner';
import { useSidebar } from '@/components/Sidebar/SidebarProvider';
import { useForkMeetingActions } from '@/components/ForkMeetingActions';
import {
  FORK_NO_FILTER, forkActionsBadge, forkFilterMeetings, forkGroupByDay, forkLength, forkMeetingName, forkPeopleIn,
  forkPeopleText, forkStageShown, forkStartTime, useForkMeetings, type ForkDateRange, type ForkMeetingFilter,
} from '@/lib/forkMeetings';

const COLUMNS = 'grid grid-cols-[64px_minmax(0,1fr)_120px_64px_104px_150px] gap-3.5 px-5';
const focusRing = 'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';
const pill = `h-[26px] rounded-[13px] border px-2.5 ${focusRing}`;
const pillOff = `${pill} border-input bg-card text-foreground hover:bg-hover/60`;
const pillOn = `${pill} border-primary bg-selection font-semibold text-primary`;
const rowButton = `rounded-md p-1.5 text-muted-foreground hover:bg-selection hover:text-primary ${focusRing}`;
const RANGES: { value: ForkDateRange; label: string }[] = [
  { value: 'any', label: 'Any date' },
  { value: '7', label: 'Last 7 days' },
  { value: '30', label: 'Last 30 days' },
  { value: '90', label: 'Last 90 days' },
];

export function ForkMeetingsList() {
  const router = useRouter();
  const { meetings, setCurrentMeeting } = useSidebar();
  const { rows } = useForkMeetings(meetings);
  const { requestRename, requestDelete, dialogs } = useForkMeetingActions();
  const [filter, setFilter] = useState<ForkMeetingFilter>(FORK_NO_FILTER);

  const people = useMemo(() => forkPeopleIn(rows ?? []), [rows]);
  // RD-17: the recurring series these recordings belong to.
  const [series, setSeries] = useState<ForkSeriesRow[]>([]);
  useEffect(() => {
    forkSeriesList().then(setSeries).catch(() => undefined);
  }, [rows]);
  const shown = useMemo(() => forkFilterMeetings(rows ?? [], filter), [rows, filter]);
  const groups = useMemo(() => forkGroupByDay(shown), [shown]);
  const filtered = filter.text.trim() !== '' || filter.person !== '' || filter.series !== '' || filter.openActions || filter.range !== 'any';
  const total = rows?.length ?? 0;

  const open = (id: string, title: string) => {
    setCurrentMeeting({ id, title });
    router.push(`/meeting-details?id=${id}`);
  };
  const openFolder = (meetingId: string) =>
    invoke('open_meeting_folder', { meetingId }).catch(() => toast.error("This meeting's folder could not be opened."));

  return (
    <div className="flex h-full w-full min-w-0 flex-col bg-background text-[13px] text-foreground">
      <div className="flex flex-wrap items-center gap-2 border-b border-border/60 px-5 py-3">
        <label className="flex h-[26px] w-[200px] items-center gap-1.5 rounded-[7px] bg-secondary px-2 text-muted-foreground focus-within:ring-2 focus-within:ring-ring">
          <Search className="h-3.5 w-3.5 flex-shrink-0" aria-hidden="true" />
          <input
            aria-label="Filter meetings"
            placeholder="Filter meetings"
            value={filter.text}
            onChange={event => setFilter({ ...filter, text: event.target.value })}
            className="min-w-0 flex-1 border-0 bg-transparent p-0 text-[13px] text-foreground placeholder:text-muted-foreground focus:outline-none focus:ring-0"
          />
        </label>
        {people.length > 0 && (
          <select
            aria-label="Person"
            value={filter.person}
            onChange={event => setFilter({ ...filter, person: event.target.value })}
            className={`${filter.person ? pillOn : pillOff} max-w-[180px] py-0 pr-7 text-[13px]`}
          >
            <option value="">Person</option>
            {people.map(person => (
              <option key={person.key} value={person.key}>{person.name}</option>
            ))}
          </select>
        )}
        {series.length > 0 && (
          <select
            aria-label="Series"
            value={filter.series}
            onChange={event => setFilter({ ...filter, series: event.target.value })}
            className={`${filter.series ? pillOn : pillOff} max-w-[180px] py-0 pr-7 text-[13px]`}
          >
            <option value="">Series</option>
            {series.map(row => (
              <option key={row.key} value={row.key}>{row.name}</option>
            ))}
          </select>
        )}
        <button
          type="button"
          aria-pressed={filter.openActions}
          onClick={() => setFilter({ ...filter, openActions: !filter.openActions })}
          className={`${filter.openActions ? pillOn : pillOff} flex items-center gap-1`}
        >
          Has open actions
          {filter.openActions && <X className="h-3 w-3" aria-hidden="true" />}
        </button>
        <select
          aria-label="Date"
          value={filter.range}
          onChange={event => setFilter({ ...filter, range: event.target.value as ForkDateRange })}
          className={`${filter.range !== 'any' ? pillOn : pillOff} py-0 pr-7 text-[13px]`}
        >
          {RANGES.map(range => (
            <option key={range.value} value={range.value}>{range.label}</option>
          ))}
        </select>
        {filter.series && (
          <Link href={forkSeriesHref(filter.series)} className={`rounded px-1 text-primary hover:underline ${focusRing}`}>
            Open series
          </Link>
        )}
        {filtered && (
          <button type="button" onClick={() => setFilter(FORK_NO_FILTER)} className={`rounded px-1 text-primary hover:underline ${focusRing}`}>
            Clear
          </button>
        )}
        <span className="ml-auto text-muted-foreground" aria-live="polite">
          {rows === null
            ? ''
            : filtered
              ? `${shown.length} of ${total} ${total === 1 ? 'recording' : 'recordings'}`
              : `${total} ${total === 1 ? 'recording' : 'recordings'} · newest first`}
        </span>
      </div>

      <div className={`${COLUMNS} border-b border-border/60 py-2 text-[11px] font-semibold text-muted-foreground`} aria-hidden="true">
        <span>TIME</span><span>MEETING</span><span>PEOPLE</span><span>LENGTH</span><span>ACTIONS</span><span>STATUS</span>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto pb-10">
        {rows !== null && total === 0 && (
          <p className="mt-20 text-center text-muted-foreground">Recordings will appear here.</p>
        )}
        {rows !== null && total > 0 && shown.length === 0 && (
          <p className="mt-20 text-center text-muted-foreground">No recordings match these filters.</p>
        )}
        {groups.map(group => (
          <section key={group.day}>
            <h2 className="px-5 pb-1 pt-3.5 font-semibold text-foreground/80">{group.day}</h2>
            <ul>
              {group.rows.map(row => {
                const name = forkMeetingName(row);
                const badge = forkActionsBadge(row);
                const stage = forkStageShown(row.stage);
                const tone = stage.tone === 'danger' ? 'text-destructive' : stage.tone === 'warning' ? 'text-warning-foreground' : 'text-muted-foreground';
                return (
                  <li key={row.id} className="group relative border-b border-border/50 hover:bg-hover/40 focus-within:bg-hover/40">
                    <button type="button" onClick={() => open(row.id, row.title)} className={`${COLUMNS} w-full items-center py-2.5 text-left ${focusRing}`}>
                      <span className="tabular-nums text-muted-foreground">{forkStartTime(row.started_at)}</span>
                      <span className="min-w-0">
                        <span className="block truncate font-semibold">{name}</span>
                        <span className="block truncate text-muted-foreground">
                          {row.first_line ?? (row.stage === 'failed' ? `Summary failed${row.error ? `: ${row.error}` : '.'}` : '')}
                        </span>
                      </span>
                      <span className="truncate text-foreground/80" title={row.people.map(p => p.name).join(', ')}>{forkPeopleText(row.people)}</span>
                      <span className="text-muted-foreground">{forkLength(row.duration_seconds)}</span>
                      <span>
                        {badge ? (
                          <span className={`whitespace-nowrap rounded-[10px] px-2 py-0.5 text-xs font-semibold ${row.actions_open > 0 ? 'bg-success/15 text-success' : 'bg-secondary text-muted-foreground'}`}>
                            {badge}
                          </span>
                        ) : (
                          <span className="text-muted-foreground">—</span>
                        )}
                      </span>
                      <span className={`truncate group-hover:invisible group-focus-within:invisible ${tone}`}>{stage.text}</span>
                    </button>
                    <div className="absolute right-4 top-1/2 flex -translate-y-1/2 items-center gap-0.5 opacity-0 transition-opacity duration-150 group-hover:opacity-100 group-focus-within:opacity-100">
                      <button type="button" onClick={() => openFolder(row.id)} aria-label={`Open the folder of ${name}`} title="Open folder" className={rowButton}>
                        <FolderOpen className="h-4 w-4" aria-hidden="true" />
                      </button>
                      <button type="button" onClick={() => requestRename({ id: row.id, title: row.title })} aria-label={`Rename ${name}`} title="Rename" className={rowButton}>
                        <Pencil className="h-4 w-4" aria-hidden="true" />
                      </button>
                      <button type="button" onClick={() => requestDelete(row.id)} aria-label={`Delete ${name}`} title="Delete" className={`rounded-md p-1.5 text-muted-foreground hover:bg-destructive/10 hover:text-destructive focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-record`}>
                        <Trash2 className="h-4 w-4" aria-hidden="true" />
                      </button>
                    </div>
                  </li>
                );
              })}
            </ul>
          </section>
        ))}
      </div>
      {dialogs}
    </div>
  );
}
