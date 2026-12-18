'use client';

// FORK: F6, redesign S13 - the search palette (Cmd+K, or Search in the
// toolbar): open actions, meetings, transcript lines and people in groups,
// plus typed commands after ">".
import React, { useCallback, useEffect, useRef, useState } from 'react';
import { useRouter } from 'next/navigation';
import { invoke } from '@tauri-apps/api/core';
import { Search, SlidersHorizontal } from 'lucide-react';
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/ui/dialog';
import { VisuallyHidden } from '@/components/ui/visually-hidden';
import { useSidebar } from '@/components/Sidebar/SidebarProvider';
import { forkFocusLine } from '@/hooks/useForkFocusLine';
import { forkOpenNotesTab } from '@/lib/forkNotes';
// FORK: redesign S13
import { ForkAvatar } from '@/components/ForkAvatar';
import { forkActionsOpen, forkDueLabel, forkOwnerName, type ForkListedAction } from '@/lib/forkActions';
import { forkListMeeting } from '@/lib/forkMeetingList';
import { forkPersonLabel } from '@/lib/forkUpcoming';
import { forkPeopleCards, forkPersonHref, type ForkPersonCard } from '@/lib/forkPeople';
import { forkSearchCommands, forkSearchGroups, type ForkSearchHit, type ForkSearchItem } from '@/lib/forkSearch';

/** Fire this on `window` to open the panel from anywhere. */
export const FORK_OPEN_SEARCH = 'fork-open-search';

type Hit = ForkSearchHit;

interface SearchResponse {
  hits: Hit[];
  more: boolean;
  mark_start: string;
  mark_end: string;
}

interface Filters {
  from: string;
  to: string;
  source: string;
  summary: '' | 'yes' | 'no';
}

const NO_FILTERS: Filters = { from: '', to: '', source: '', summary: '' };

const SOURCES: Record<string, string> = {
  zoom: 'Zoom',
  'google-meet': 'Google Meet',
  'slack-huddle': 'Slack huddle',
  manual: 'Manual',
  import: 'Imported',
};

const FOUND_IN: Record<Hit['found_in'], string> = {
  transcript: 'Transcript',
  notes: 'My notes',
  summary: 'Summary',
  attendees: 'Attendees',
  title: 'Title',
};

function plain(text: string, start: string, end: string) {
  return text.split(start).join('').split(end).join('');
}

/** Renders text with the matched words highlighted. */
function Marked({ text, start, end }: { text: string; start: string; end: string }) {
  const parts: React.ReactNode[] = [];
  text.split(start).forEach((chunk, i) => {
    if (i === 0) {
      parts.push(chunk);
      return;
    }
    const [hit, ...rest] = chunk.split(end);
    parts.push(
      <mark key={i} className="bg-warning-border text-inherit rounded-sm px-0.5">
        {hit}
      </mark>,
    );
    parts.push(rest.join(''));
  });
  return <>{parts}</>;
}

function when(iso: string) {
  const date = new Date(iso);
  if (isNaN(date.getTime())) return '';
  return date.toLocaleString(undefined, {
    day: 'numeric',
    month: 'short',
    year: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}

function clock(seconds: number) {
  const total = Math.max(0, Math.floor(seconds));
  const pad = (n: number) => String(n).padStart(2, '0');
  const h = Math.floor(total / 3600);
  return `${h > 0 ? `${h}:` : ''}${pad(Math.floor((total % 3600) / 60))}:${pad(total % 60)}`;
}

export function ForkSearchPanel() {
  const router = useRouter();
  const { setCurrentMeeting, handleRecordingToggle } = useSidebar();
  const [actions, setActions] = useState<ForkListedAction[]>([]);
  const [people, setPeople] = useState<ForkPersonCard[]>([]);
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [filters, setFilters] = useState<Filters>(NO_FILTERS);
  const [showFilters, setShowFilters] = useState(false);
  const [response, setResponse] = useState<SearchResponse | null>(null);
  const [searching, setSearching] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [selected, setSelected] = useState(0);
  const latest = useRef(0);
  const listRef = useRef<HTMLDivElement>(null);

  // Cmd+K anywhere, or the sidebar search box.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && !event.shiftKey && !event.altKey && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        setOpen(current => !current);
      }
    };
    const onOpen = () => setOpen(true);
    window.addEventListener('keydown', onKey);
    window.addEventListener(FORK_OPEN_SEARCH, onOpen);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener(FORK_OPEN_SEARCH, onOpen);
    };
  }, []);

  const filtering = filters.from || filters.to || filters.source || filters.summary;

  // Open actions and people are few: fetched once per opening, matched here.
  useEffect(() => {
    if (!open) return;
    forkActionsOpen().then(setActions).catch(() => setActions([]));
    forkPeopleCards().then(setPeople).catch(() => setPeople([]));
  }, [open]);
  const typingCommand = forkSearchCommands(query) !== null;

  useEffect(() => {
    if (!open) return;
    if ((!query.trim() && !filtering) || typingCommand) {
      latest.current += 1;
      setResponse(null);
      setProblem(null);
      setSearching(false);
      return;
    }
    const request = ++latest.current;
    setSearching(true);
    const timer = setTimeout(async () => {
      try {
        const found = await invoke<SearchResponse>('fork_search', {
          query,
          filters: {
            from: filters.from || null,
            to: filters.to || null,
            source: filters.source || null,
            has_summary: filters.summary === '' ? null : filters.summary === 'yes',
          },
        });
        if (request !== latest.current) return;
        setResponse(found);
        setProblem(null);
        setSelected(0);
      } catch (error) {
        if (request !== latest.current) return;
        setResponse(null);
        setProblem(String(error));
      } finally {
        if (request === latest.current) setSearching(false);
      }
    }, 120);
    return () => clearTimeout(timer);
  }, [open, query, filters, filtering, typingCommand]);

  const openHit = useCallback(
    (hit: Hit) => {
      const start = response?.mark_start ?? '';
      const end = response?.mark_end ?? '';
      setCurrentMeeting({ id: hit.meeting_id, title: start ? plain(hit.title, start, end) : hit.title });
      forkFocusLine(hit.found_in === 'transcript' ? hit.transcript_id : null);
      forkOpenNotesTab(hit.found_in === 'notes'); // F9
      router.push(`/meeting-details?id=${hit.meeting_id}`);
    },
    [response, router, setCurrentMeeting],
  );

  const go = (item: ForkSearchItem) => {
    setOpen(false);
    if (item.kind === 'command') {
      if (item.command.id === 'settings') router.push('/settings');
      else handleRecordingToggle();
    } else if (item.kind === 'action') {
      const { action } = item;
      if (action.meeting_id) {
        setCurrentMeeting({ id: action.meeting_id, title: action.meeting_title ?? '' });
        router.push(`/meeting-details?id=${action.meeting_id}`);
      } else {
        // One of my own: its drawer in All actions.
        router.push(`/actions?action=${action.id}`);
      }
    } else if (item.kind === 'person') {
      router.push(forkPersonHref(item.person.id));
    } else {
      openHit(item.hit);
    }
  };

  const hits = response?.hits ?? [];
  const groups = forkSearchGroups(query, hits, query.trim() ? actions : [], query.trim() ? people : [], response?.mark_start ?? '\u0001');
  const items = groups.flatMap(group => group.items);
  const pick = Math.min(selected, Math.max(0, items.length - 1));

  const onKeyDown = (event: React.KeyboardEvent) => {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      if (items.length === 0) return;
      const next = (pick + (event.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length;
      setSelected(next);
      listRef.current?.querySelector(`[data-hit="${next}"]`)?.scrollIntoView({ block: 'nearest' });
    } else if (event.key === 'Enter' && items[pick]) {
      event.preventDefault();
      go(items[pick]);
    }
  };

  const marks = { start: response?.mark_start ?? '\u0001', end: response?.mark_end ?? '\u0002' };
  const row = (item: ForkSearchItem, index: number) => {
    const on = index === pick;
    const base = `flex w-full gap-3 rounded-lg px-2.5 py-[9px] text-left text-foreground ${on ? 'bg-selection' : ''}`;
    const common = { type: 'button' as const, 'data-hit': index, onClick: () => go(item), onMouseMove: () => setSelected(index) };
    const enter = on && <span className="flex-shrink-0 text-primary" aria-hidden="true">↵</span>;
    if (item.kind === 'command') {
      return (
        <button key={item.command.id} {...common} className={`${base} items-center`}>
          <span className="flex-1">{item.command.label}</span>
          {enter}
        </button>
      );
    }
    if (item.kind === 'action') {
      const due = forkDueLabel(item.action);
      const who = forkOwnerName(item.action).split(/\s+/)[0];
      return (
        <button key={item.action.id} {...common} className={`${base} items-center`}>
          <span className="h-3.5 w-3.5 flex-shrink-0 rounded-full border-[1.5px] border-primary" aria-hidden="true" />
          <span className="min-w-0 flex-1 truncate">{item.action.task}</span>
          <span className={`flex-shrink-0 ${due?.overdue ? 'text-destructive' : 'text-muted-foreground'}`}>
            {[who, due ? (due.overdue ? `${due.text}, overdue` : due.text) : null].filter(Boolean).join(' · ')}
          </span>
          {enter}
        </button>
      );
    }
    if (item.kind === 'person') {
      const name = forkPersonLabel(item.person);
      return (
        <button key={item.person.key} {...common} className={`${base} items-center`}>
          <ForkAvatar name={name} tintKey={item.person.key} size={20} />
          <span className="min-w-0 truncate">{name}</span>
          <span className="flex-1 truncate text-muted-foreground">
            {item.person.meetings} {item.person.meetings === 1 ? 'meeting' : 'meetings'}
          </span>
          {enter}
        </button>
      );
    }
    const hit = item.hit;
    const name = forkListMeeting({ id: hit.meeting_id, title: plain(hit.title, marks.start, marks.end) }).name;
    if (item.kind === 'line') {
      return (
        <button key={`line-${hit.meeting_id}`} {...common} className={`${base} flex-col !gap-[3px]`}>
          <span className="flex w-full gap-2">
            <span className="min-w-0 truncate font-semibold">{name}</span>
            <span className="flex-shrink-0 text-muted-foreground">
              {when(hit.started_at)}
              {hit.transcript_seconds != null && ` · ${clock(hit.transcript_seconds)}`}
            </span>
          </span>
          <span className="line-clamp-2 text-foreground/80">
            “<Marked text={hit.snippet} start={marks.start} end={marks.end} />”
          </span>
        </button>
      );
    }
    return (
      <button key={`meeting-${hit.meeting_id}`} {...common} className={`${base} flex-col !gap-[3px]`}>
        <span className="flex w-full items-center gap-3">
          <span className="h-2 w-2 flex-shrink-0 rounded-full bg-primary/50" aria-hidden="true" />
          <span className="min-w-0 truncate font-medium">{name}</span>
          <span className="flex-shrink-0 text-muted-foreground">
            {when(hit.started_at)}
            {query.trim() && hit.found_in !== 'title' && ` · in ${FOUND_IN[hit.found_in].toLowerCase()}`}
          </span>
        </span>
        {hit.snippet && hit.found_in !== 'title' && (
          <span className="line-clamp-1 pl-5 text-foreground/80">
            {/* Summaries and notes are Markdown: leave its marks out of the one line shown. */}
            <Marked text={hit.snippet.replace(/(^|\s)#+\s|\*\*|`/g, '$1')} start={marks.start} end={marks.end} />
          </span>
        )}
      </button>
    );
  };

  const fieldClass =
    'h-7 rounded-[7px] border border-input bg-card px-2 text-[13px] text-foreground focus:outline-none focus:ring-1 focus:ring-ring';

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogContent
        className="top-[110px] w-[680px] max-w-[calc(100vw-48px)] translate-y-0 gap-0 overflow-hidden border-input bg-background p-0 text-[13px] shadow-[0_24px_60px_rgba(0,0,0,.25)] sm:rounded-[14px] [&>button]:hidden"
        onKeyDown={onKeyDown}
      >
        <VisuallyHidden>
          <DialogTitle>Search</DialogTitle>
          <DialogDescription>Search actions, meetings, transcripts and people.</DialogDescription>
        </VisuallyHidden>
        <div className="flex h-14 items-center gap-3 border-b border-border px-[18px]">
          <Search className="h-[18px] w-[18px] shrink-0 text-muted-foreground" aria-hidden="true" />
          <input
            autoFocus
            aria-label="Search everything"
            value={query}
            onChange={event => {
              setQuery(event.target.value);
              setSelected(0);
            }}
            placeholder="Search actions, meetings, transcripts and people"
            className="min-w-0 flex-1 border-0 bg-transparent p-0 text-lg text-foreground placeholder:text-muted-foreground/70 focus:outline-none focus:ring-0"
          />
          <button
            type="button"
            aria-label="Filters"
            title="Filters: date, source, summary"
            onClick={() => setShowFilters(current => !current)}
            className={`rounded-md p-1.5 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring ${showFilters || filtering ? 'bg-selection text-primary' : 'text-muted-foreground hover:bg-secondary'}`}
          >
            <SlidersHorizontal className="h-4 w-4" aria-hidden="true" />
          </button>
          <kbd className="rounded-[5px] border border-input px-1.5 py-0.5 font-sans text-[11px] text-muted-foreground">esc</kbd>
        </div>

        {(showFilters || filtering) && (
          <div className="flex flex-wrap items-center gap-2 border-b border-border bg-panel px-[18px] py-2 text-[13px] text-foreground">
            <label className="flex items-center gap-1">
              From
              <input
                type="date"
                className={fieldClass}
                value={filters.from}
                max={filters.to || undefined}
                onChange={event => setFilters({ ...filters, from: event.target.value })}
              />
            </label>
            <label className="flex items-center gap-1">
              to
              <input
                type="date"
                className={fieldClass}
                value={filters.to}
                min={filters.from || undefined}
                onChange={event => setFilters({ ...filters, to: event.target.value })}
              />
            </label>
            <select
              aria-label="Source"
              className={fieldClass}
              value={filters.source}
              onChange={event => setFilters({ ...filters, source: event.target.value })}
            >
              <option value="">Any source</option>
              {Object.entries(SOURCES).map(([value, label]) => (
                <option key={value} value={value}>
                  {label}
                </option>
              ))}
            </select>
            <select
              aria-label="Summary"
              className={fieldClass}
              value={filters.summary}
              onChange={event => setFilters({ ...filters, summary: event.target.value as Filters['summary'] })}
            >
              <option value="">With or without summary</option>
              <option value="yes">Has a summary</option>
              <option value="no">No summary</option>
            </select>
            {filtering && (
              <button type="button" className="text-primary underline" onClick={() => setFilters(NO_FILTERS)}>
                Clear
              </button>
            )}
          </div>
        )}

        <div ref={listRef} className="flex max-h-[55vh] flex-col overflow-y-auto px-2 pb-2.5 pt-2">
          {problem && <p className="px-2.5 py-5 text-destructive">Search failed: {problem}</p>}
          {!problem && items.length === 0 && (
            <p className="px-2.5 py-5 text-muted-foreground">
              {typingCommand
                ? 'No such command. Try record or settings.'
                : !query.trim() && !filtering
                  ? 'Type to search actions, meetings, transcripts and people. Use "quotes" for an exact phrase.'
                  : searching || !response
                    ? 'Searching…'
                    : 'Nothing found.'}
            </p>
          )}
          {(() => {
            let index = 0;
            return groups.map(group => (
              <div key={group.label} role="group" aria-label={group.label} className="flex flex-col">
                <div className="px-2.5 pb-1 pt-2 text-[11px] font-semibold text-muted-foreground">{group.label}</div>
                {group.items.map(item => row(item, index++))}
              </div>
            ));
          })()}
        </div>

        <div className="flex gap-4 border-t border-border bg-sidebar px-[18px] py-2.5 text-xs text-muted-foreground">
          <span>↑↓ move</span>
          <span>↵ open</span>
          {response?.more && !typingCommand && <span>Showing the best {hits.length} meetings</span>}
          <span className="ml-auto">Type “&gt;” for commands: record, settings</span>
        </div>
      </DialogContent>
    </Dialog>
  );
}
