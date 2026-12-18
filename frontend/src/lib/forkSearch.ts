// FORK: redesign S13 (RD-22) - what the search palette shows: open actions,
// meetings, transcript lines and people in groups, and typed commands.
import type { ForkListedAction } from '@/lib/forkActions';
import type { ForkPersonCard } from '@/lib/forkPeople';

export interface ForkSearchHit {
  meeting_id: string;
  title: string;
  started_at: string;
  source: string;
  has_summary: boolean;
  found_in: 'transcript' | 'notes' | 'summary' | 'attendees' | 'title';
  snippet: string;
  transcript_id: string | null;
  transcript_seconds: number | null;
}

export interface ForkSearchCommand {
  id: 'record' | 'settings';
  label: string;
}

export const FORK_SEARCH_COMMANDS: ForkSearchCommand[] = [
  { id: 'record', label: 'Start recording' },
  { id: 'settings', label: 'Open Settings' },
];

export type ForkSearchItem =
  | { kind: 'command'; command: ForkSearchCommand }
  | { kind: 'action'; action: ForkListedAction }
  | { kind: 'meeting'; hit: ForkSearchHit }
  | { kind: 'line'; hit: ForkSearchHit }
  | { kind: 'person'; person: ForkPersonCard };

export interface ForkSearchGroup {
  label: string;
  items: ForkSearchItem[];
}

const MAX_ACTIONS = 5;
const MAX_PEOPLE = 4;

/** The words typed, lower-cased, without quotes. */
export function forkSearchWords(query: string): string[] {
  return query.toLowerCase().replace(/["“”]/g, ' ').split(/\s+/).filter(Boolean);
}

/** True when every word appears somewhere in the text. */
export function forkSearchMatches(text: string, words: string[]): boolean {
  const lower = text.toLowerCase();
  return words.length > 0 && words.every(word => lower.includes(word));
}

/** ">" starts a command: the commands whose name or word starts with what follows. */
export function forkSearchCommands(query: string): ForkSearchCommand[] | null {
  const trimmed = query.trimStart();
  if (!trimmed.startsWith('>')) return null;
  const typed = trimmed.slice(1).trim().toLowerCase();
  return FORK_SEARCH_COMMANDS.filter(
    command => !typed || command.id.startsWith(typed) || command.label.toLowerCase().includes(typed),
  );
}

/** The palette's groups, in the order shown. Empty groups are left out.
 *  `titleMark` is the marker the search puts before a matched word in a title. */
export function forkSearchGroups(
  query: string,
  hits: ForkSearchHit[],
  actions: ForkListedAction[],
  people: ForkPersonCard[],
  titleMark = '',
): ForkSearchGroup[] {
  const commands = forkSearchCommands(query);
  if (commands) return commands.length ? [{ label: 'COMMANDS', items: commands.map(command => ({ kind: 'command', command })) }] : [];
  const words = forkSearchWords(query);
  const groups: ForkSearchGroup[] = [
    {
      label: 'ACTIONS',
      items: actions
        .filter(action => forkSearchMatches(`${action.task} ${action.owner ?? ''}`, words))
        .slice(0, MAX_ACTIONS)
        .map(action => ({ kind: 'action', action })),
    },
    {
      // A meeting found by its transcript whose title matches too is listed
      // here as well, by its title.
      label: 'MEETINGS',
      items: hits
        .filter(hit => hit.found_in !== 'transcript' || (titleMark !== '' && hit.title.includes(titleMark)))
        .map(hit => ({
          kind: 'meeting',
          hit: hit.found_in === 'transcript' ? { ...hit, found_in: 'title', snippet: '', transcript_id: null, transcript_seconds: null } : hit,
        })),
    },
    { label: 'IN TRANSCRIPTS', items: hits.filter(hit => hit.found_in === 'transcript').map(hit => ({ kind: 'line', hit })) },
    {
      label: 'PEOPLE',
      items: people
        .filter(person => forkSearchMatches(`${person.name ?? ''} ${person.email ?? ''}`, words))
        .slice(0, MAX_PEOPLE)
        .map(person => ({ kind: 'person', person })),
    },
  ];
  return groups.filter(group => group.items.length > 0);
}
