// FORK: redesign phase 4 - the pure helpers behind the voice-action preview.
import { describe, expect, mock, test } from 'bun:test';

mock.module('@tauri-apps/api/core', () => ({ invoke: async () => null }));
mock.module('@tauri-apps/api/event', () => ({ listen: async () => () => undefined }));
mock.module('sonner', () => ({ toast: Object.assign(() => undefined, { success: () => undefined, error: () => undefined }) }));

const {
  forkVoiceAddLabel,
  forkVoiceCountLabel,
  forkVoiceInitials,
  forkVoiceOwnerName,
  forkVoiceOwnerValue,
  forkVoiceShortcutFrom,
  forkVoiceTitle,
  forkVoiceToSave,
  forkVoiceUnknownText,
  forkVoiceWithOwner,
} = await import('@/lib/forkVoice');

const draft = (over: Record<string, unknown> = {}) => ({
  task: 'Send the deck',
  owner_is_me: false,
  owner: null as string | null,
  person_id: null as string | null,
  due: null as string | null,
  due_text: null as string | null,
  unknown: null as { name: string; suggestion: null } | null,
  ...over,
});
const people = [
  { id: 'p-ed', key: 'ed@example.com', name: 'Ed Brooks', email: 'ed@example.com' },
  { id: 'p-x', key: 'x@example.com', name: null, email: 'x@example.com' },
];

describe('voice action labels', () => {
  test('the add button counts the actions', () => {
    expect(forkVoiceAddLabel(1)).toBe('Add action');
    expect(forkVoiceAddLabel(2)).toBe('Add 2 actions');
    expect(forkVoiceCountLabel(0)).toBe('No actions');
    expect(forkVoiceCountLabel(1)).toBe('1 action');
    expect(forkVoiceCountLabel(3)).toBe('3 actions');
  });

  test('the title follows the phase', () => {
    expect(forkVoiceTitle({ phase: 'listening', stage: null })).toBe('Listening · live transcript');
    expect(forkVoiceTitle({ phase: 'finishing', stage: 'writing' })).toBe('Writing it down…');
    expect(forkVoiceTitle({ phase: 'finishing', stage: 'reading' })).toBe('Picking out the actions…');
    expect(forkVoiceTitle({ phase: 'preview', stage: null })).toBe('Check before adding');
  });

  test('a name nobody has is explained, with the calendar event when there is one', () => {
    const today = new Date(2026, 11, 17);
    expect(forkVoiceUnknownText({ name: 'Kim', suggestion: null }, today)).toBe("“Kim” isn't in People yet.");
    const suggestion = { name: 'Kim Patel', email: 'kim@example.com', event_title: 'Intro with Kim', event_day: '2026-12-18' };
    expect(forkVoiceUnknownText({ name: 'Kim', suggestion }, today)).toBe(
      "“Kim” isn't in People yet. Kim Patel was invited to tomorrow's “Intro with Kim”.",
    );
    expect(forkVoiceUnknownText({ name: 'Kim', suggestion: { ...suggestion, event_day: '2026-12-17' } }, today)).toContain("today's");
    expect(forkVoiceUnknownText({ name: 'Kim', suggestion: { ...suggestion, event_day: '2026-12-23' } }, today)).toContain('23');
  });
});

describe('voice action owners', () => {
  test('the chip shows me, a person or the name as said', () => {
    expect(forkVoiceOwnerName(draft({ owner_is_me: true, owner: 'Stuart' }))).toBe('Me');
    expect(forkVoiceOwnerName(draft({ owner: 'Ed Brooks' }))).toBe('Ed Brooks');
    expect(forkVoiceOwnerName(draft())).toBe('Me');
    expect(forkVoiceInitials('Ed Brooks')).toBe('EB');
    expect(forkVoiceInitials('kim')).toBe('KI');
    expect(forkVoiceInitials('  ')).toBe('');
  });

  test('the owner menu reads and sets the owner', () => {
    expect(forkVoiceOwnerValue(draft({ owner_is_me: true }))).toBe('me');
    expect(forkVoiceOwnerValue(draft({ owner: 'Ed Brooks', person_id: 'p-ed' }))).toBe('person:p-ed');
    expect(forkVoiceOwnerValue(draft({ owner: 'Kim' }))).toBe('text');
    expect(forkVoiceOwnerValue(draft())).toBe('me');

    const kim = draft({ owner: 'Kim', unknown: { name: 'Kim', suggestion: null } });
    const mine = forkVoiceWithOwner(kim, 'me', people);
    expect(mine.owner_is_me).toBe(true);
    expect(mine.person_id).toBeNull();
    // Still offered as "Kim (not in People)".
    expect(mine.unknown?.name).toBe('Kim');
    expect(forkVoiceWithOwner(mine, 'text', people).owner).toBe('Kim');

    const ed = forkVoiceWithOwner(kim, 'person:p-ed', people);
    expect(ed).toMatchObject({ owner_is_me: false, owner: 'Ed Brooks', person_id: 'p-ed', unknown: null });
    expect(forkVoiceWithOwner(kim, 'person:p-x', people).owner).toBe('x@example.com');
    expect(forkVoiceWithOwner(kim, 'person:gone', people)).toBe(kim);
  });

  test('empty actions are not saved', () => {
    const saved = forkVoiceToSave([draft({ task: '  Send   the deck ' }), draft({ task: '   ' })]);
    expect(saved).toHaveLength(1);
    expect(saved[0].task).toBe('Send the deck');
  });
});

describe('choosing the shortcut', () => {
  const press = (code: string, mods: Partial<Record<'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey', boolean>> = {}) =>
    forkVoiceShortcutFrom({ code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods });

  test('a key with Control, Option or Command is a shortcut', () => {
    expect(press('Space', { ctrlKey: true, altKey: true })).toBe('Control+Alt+Space');
    expect(press('KeyA', { metaKey: true, shiftKey: true })).toBe('Shift+Super+KeyA');
    expect(press('F5', { altKey: true })).toBe('Alt+F5');
  });

  test('modifiers alone, a bare key, Shift alone and odd keys are not', () => {
    expect(press('ControlLeft', { ctrlKey: true })).toBeNull();
    expect(press('Space')).toBeNull();
    expect(press('KeyA', { shiftKey: true })).toBeNull();
    expect(press('Escape', { ctrlKey: true })).toBeNull();
    expect(press('F25', { ctrlKey: true })).toBeNull();
  });
});
