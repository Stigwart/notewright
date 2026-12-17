// FORK: redesign phase 4 - voice actions (S08). I speak, the meeting models
// write it down, and the actions are picked out into a preview I edit and
// save. These interfaces mirror the Rust types in
// src-tauri/src/fork/voice/ by hand: keep the field names identical.

import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { toast } from 'sonner';
import { forkActionsChange, forkDueLabel, forkParseDay, type ForkSavedPerson } from '@/lib/forkActions';

export type ForkVoicePhase = 'idle' | 'listening' | 'finishing' | 'preview' | 'failed';

/** Someone in an upcoming calendar event who fits a name I said (RD-31). */
export interface ForkVoiceSuggestion {
  name: string;
  email: string | null;
  event_title: string;
  /** `YYYY-MM-DD`, local. */
  event_day: string;
}

export interface ForkVoiceUnknown {
  name: string;
  suggestion: ForkVoiceSuggestion | null;
}

/** One action in the preview, before it is saved. */
export interface ForkVoiceDraft {
  task: string;
  owner_is_me: boolean;
  owner: string | null;
  person_id: string | null;
  /** `YYYY-MM-DD`, or null. */
  due: string | null;
  due_text: string | null;
  unknown: ForkVoiceUnknown | null;
}

export interface ForkVoiceState {
  id: number;
  phase: ForkVoicePhase;
  /** `main`: a dialog in the main window. `panel`: the floating panel (RD-28). */
  surface: 'main' | 'panel';
  /** Started with the shortcut: it stops when the keys are released. */
  held: boolean;
  stage: 'writing' | 'reading' | null;
  text: string;
  /** true: the accurate model rewrote the words. false: the live words are
   * shown (see `note`). null: one model does both. */
  final_pass: boolean | null;
  note: string | null;
  read_by: 'model' | 'rules' | null;
  drafts: ForkVoiceDraft[];
  error: string | null;
  /** The shortcut as a Mac shows it ("⌃⌥Space"), when it is on. */
  shortcut: string | null;
}

export interface ForkVoiceSettings {
  shortcut_enabled: boolean;
  /** "Control+Alt+Space". */
  shortcut: string;
}

export interface ForkVoiceSettingsView {
  settings: ForkVoiceSettings;
  label: string;
  registered: boolean;
  error: string | null;
}

export interface ForkTypedSuggestion {
  name: string;
  task: string;
  suggestion: ForkVoiceSuggestion;
}

export const FORK_VOICE_EVENT = 'fork-voice';
export const FORK_VOICE_LEVEL_EVENT = 'fork-voice-level';
export const FORK_VOICE_DEFAULT_SHORTCUT = 'Control+Alt+Space';

export const forkVoiceState = () => invoke<ForkVoiceState>('fork_voice_state');
export const forkVoiceStart = () => invoke<void>('fork_voice_start');
export const forkVoiceStop = () => invoke<void>('fork_voice_stop');
export const forkVoiceCancel = () => invoke<void>('fork_voice_cancel');
export const forkVoiceSave = (drafts: ForkVoiceDraft[]) => invoke<number>('fork_voice_save', { drafts });
export const forkVoiceGetSettings = () => invoke<ForkVoiceSettingsView>('fork_voice_get_settings');
export const forkVoiceSetSettings = (settings: ForkVoiceSettings) =>
  invoke<ForkVoiceSettingsView>('fork_voice_set_settings', { settings });
export const forkPeopleAdd = (name: string, email: string | null) =>
  invoke<ForkSavedPerson>('fork_people_add', { name, email });
export const forkTypedSuggestion = (text: string) =>
  invoke<ForkTypedSuggestion | null>('fork_voice_typed_suggestion', { text });

/** The voice action in progress, kept up to date, and the microphone level
 * (0 to 1) while listening. */
export function useForkVoice(): { state: ForkVoiceState | null; level: number } {
  const [state, setState] = useState<ForkVoiceState | null>(null);
  const [level, setLevel] = useState(0);
  useEffect(() => {
    let closed = false;
    const unlisteners: UnlistenFn[] = [];
    const keep = (unlisten: UnlistenFn) => (closed ? unlisten() : unlisteners.push(unlisten));
    void listen<ForkVoiceState>(FORK_VOICE_EVENT, event => {
      setState(event.payload);
      if (event.payload.phase !== 'listening') setLevel(0);
    }).then(keep);
    void listen<{ id: number; level: number }>(FORK_VOICE_LEVEL_EVENT, event => setLevel(event.payload.level)).then(keep);
    forkVoiceState()
      .then(current => !closed && setState(previous => previous ?? current))
      .catch(() => undefined);
    return () => {
      closed = true;
      unlisteners.forEach(unlisten => unlisten());
    };
  }, []);
  return { state, level };
}

// ---- Pure helpers (tests/lib/fork-voice.test.ts) ----

/** "Add 2 actions", "Add action". */
export function forkVoiceAddLabel(count: number): string {
  return count === 1 ? 'Add action' : `Add ${count} actions`;
}

/** "2 actions", "1 action", "No actions". */
export function forkVoiceCountLabel(count: number): string {
  return count === 0 ? 'No actions' : count === 1 ? '1 action' : `${count} actions`;
}

/** The header line for each phase. */
export function forkVoiceTitle(state: Pick<ForkVoiceState, 'phase' | 'stage'>): string {
  switch (state.phase) {
    case 'listening':
      return 'Listening · live transcript';
    case 'finishing':
      return state.stage === 'reading' ? 'Picking out the actions…' : 'Writing it down…';
    case 'preview':
      return 'Check before adding';
    case 'failed':
      return 'Voice action';
    default:
      return '';
  }
}

/** "tomorrow's", "today's", "Friday 18 December's". */
function eventDayWords(day: string, today: Date): string {
  const date = forkParseDay(day);
  if (!date) return 'an upcoming';
  const label = forkDueLabel({ due: day, due_text: null, done: false }, today)?.text ?? '';
  if (label === 'Today') return "today's";
  if (label === 'Tomorrow') return "tomorrow's";
  return `${date.toLocaleDateString(undefined, { weekday: 'long', day: 'numeric', month: 'long' })}'s`;
}

/** The hint under an action whose owner is nobody in People (RD-31). */
export function forkVoiceUnknownText(unknown: ForkVoiceUnknown, today: Date = new Date()): string {
  const base = `“${unknown.name}” isn't in People yet.`;
  const suggestion = unknown.suggestion;
  if (!suggestion) return base;
  return `${base} ${suggestion.name} was invited to ${eventDayWords(suggestion.event_day, today)} “${suggestion.event_title}”.`;
}

/** The owner shown on a draft's chip. */
export function forkVoiceOwnerName(draft: Pick<ForkVoiceDraft, 'owner' | 'owner_is_me'>): string {
  if (draft.owner_is_me) return 'Me';
  return draft.owner?.trim() || 'Me';
}

/** Two letters for the owner's avatar. */
export function forkVoiceInitials(name: string): string {
  const words = name.trim().split(/\s+/).filter(Boolean);
  if (words.length === 0) return '';
  const letters = words.length === 1 ? words[0].slice(0, 2) : words[0][0] + words[words.length - 1][0];
  return letters.toUpperCase();
}

/** The value of the owner menu for a draft: `me`, `person:<id>` or `text`. */
export function forkVoiceOwnerValue(draft: Pick<ForkVoiceDraft, 'owner' | 'owner_is_me' | 'person_id'>): string {
  if (draft.owner_is_me || !draft.owner?.trim()) return 'me';
  return draft.person_id ? `person:${draft.person_id}` : 'text';
}

/** A draft given to the owner chosen in the menu. `text` keeps the name I said. */
export function forkVoiceWithOwner(draft: ForkVoiceDraft, value: string, people: ForkSavedPerson[]): ForkVoiceDraft {
  if (value === 'me') return { ...draft, owner_is_me: true, owner: null, person_id: null };
  if (value.startsWith('person:')) {
    const person = people.find(p => p.id === value.slice('person:'.length));
    if (!person) return draft;
    return { ...draft, owner_is_me: false, owner: person.name ?? person.email, person_id: person.id, unknown: null };
  }
  return { ...draft, owner_is_me: false, owner: draft.unknown?.name ?? draft.owner, person_id: null };
}

/** The drafts as saved: empty ones dropped, each trimmed. */
export function forkVoiceToSave(drafts: ForkVoiceDraft[]): ForkVoiceDraft[] {
  return drafts
    .map(draft => ({ ...draft, task: draft.task.replace(/\s+/g, ' ').trim() }))
    .filter(draft => draft.task !== '');
}

const KEY_CODE = /^(Key[A-Z]|Digit[0-9]|F([1-9]|1[0-9]|2[0-4])|Space|Enter|Tab|Backquote|Minus|Equal|Comma|Period|Slash|Semicolon|Quote|BracketLeft|BracketRight|Backslash|Arrow(Up|Down|Left|Right))$/;

/** The shortcut a key press makes ("Control+Alt+Space"), or null while only
 * modifiers are down or the key cannot be a shortcut. A shortcut needs
 * Control, Option or Command: Shift alone types a capital. */
export function forkVoiceShortcutFrom(event: {
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}): string | null {
  if (!KEY_CODE.test(event.code)) return null;
  if (!event.ctrlKey && !event.altKey && !event.metaKey) return null;
  return [
    event.ctrlKey ? 'Control' : '',
    event.altKey ? 'Alt' : '',
    event.shiftKey ? 'Shift' : '',
    event.metaKey ? 'Super' : '',
    event.code,
  ]
    .filter(Boolean)
    .join('+');
}

/** RD-31 for a typed action: if its first word names someone in an upcoming
 * calendar event who is not in People, offer to link them. */
export async function forkOfferOwnerLink(text: string, actionId: string): Promise<void> {
  let found: ForkTypedSuggestion | null = null;
  try {
    found = await forkTypedSuggestion(text);
  } catch {
    return;
  }
  if (!found) return;
  const { name, task, suggestion } = found;
  toast(`“${name}” isn't in People yet`, {
    description: forkVoiceUnknownText({ name, suggestion }).replace(`“${name}” isn't in People yet. `, ''),
    duration: 15_000,
    action: {
      label: `Link to ${suggestion.name}`,
      onClick: () => {
        void (async () => {
          try {
            const person = await forkPeopleAdd(suggestion.name, suggestion.email);
            await forkActionsChange(actionId, { task, owner: { kind: 'person', id: person.id } });
            toast.success(`Given to ${suggestion.name}`);
          } catch (error) {
            toast.error(typeof error === 'string' ? error : 'The action could not be changed.');
          }
        })();
      },
    },
  });
}
