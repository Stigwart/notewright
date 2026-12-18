// FORK: F10 / AM-1 - the "Actions & decisions" tick list on the meeting page.
import React from 'react';
import { afterAll, afterEach, beforeEach, expect, mock, test } from 'bun:test';
import { act, create, type ReactTestRenderer } from 'react-test-renderer';
import type { ForkAction, ForkActionsView } from '../../src/lib/forkActions';

// Bun shares module mocks between test files; restore them after this suite.
const originals = await Promise.all(['@tauri-apps/api/core', '@tauri-apps/api/event', 'sonner'].map(async path =>
  [path, { ...await import(path) }] as const));
afterAll(() => { for (const [path, exports] of originals) mock.module(path, () => exports); });

// Stand-in listener: the test sends the app events itself.
type Listener = (event: { payload: unknown }) => void;
let listeners: { name: string; handler: Listener }[] = [];
mock.module('@tauri-apps/api/event', () => ({
  listen: async (name: string, handler: Listener) => {
    const entry = { name, handler };
    listeners.push(entry);
    return () => { listeners = listeners.filter(l => l !== entry); };
  },
}));
const toastError = mock((..._args: unknown[]) => {});
mock.module('sonner', () => ({ toast: { error: toastError, success: () => {}, info: () => {}, warning: () => {} } }));

let view: ForkActionsView;
let tickError: string | null = null;
const invoke = mock(async (command: string, args?: Record<string, unknown>): Promise<unknown> => {
  if (command === 'fork_actions_get') return structuredClone(view);
  if (command === 'fork_actions_resolve') {
    if (args!.replace) view.actions = [action('a9', 'Call the venue')];
    view.pending = null;
    return structuredClone(view);
  }
  if (command === 'fork_people_saved') return [];
  if (command === 'fork_actions_set_done') {
    if (tickError) {
      // The summary changed meanwhile: the action is gone from the list too.
      view.actions = view.actions.filter(a => a.id !== args!.id);
      throw tickError;
    }
    const found = view.actions.find(a => a.id === args!.id)!;
    found.done = Boolean(args!.done);
    return structuredClone(found);
  }
  throw new Error(`Unexpected command: ${command}`);
});
mock.module('@tauri-apps/api/core', () => ({ invoke }));
const { ForkActionsSection } = await import('../../src/components/ForkActionsSection');

const action = (id: string, task: string): ForkAction => ({
  id, meeting_id: 'm1', task, owner: null, owner_is_me: false, due: null, due_text: null,
  at_seconds: null, done: false, done_at: null, origin: 'summary', edited: false, owner_check: false,
  person_id: null, status: 'todo', notes: null, source: 'meeting', created_at: '2026-12-06T10:00:00Z',
});
const decision = (id: string, text: string) => ({
  id, meeting_id: 'm1', decision: text, at_seconds: null, origin: 'summary' as const, edited: false,
});
const run = (status: 'done' | 'failed') => ({
  status, error: status === 'failed' ? "Couldn't read the actions from this summary." : null, model: null,
  started_at: '2026-12-06T10:00:00Z', finished_at: '2026-12-06T10:00:00Z',
});

let renderer: ReactTestRenderer;
const regenerate = mock(() => {});
beforeEach(() => {
  listeners = [];
  tickError = null;
  invoke.mockClear();
  toastError.mockClear();
  regenerate.mockClear();
});
afterEach(() => act(() => renderer?.unmount()));

const settle = () => act(async () => { for (let i = 0; i < 5; i++) await Promise.resolve(); });
async function open(hasSummary = true) {
  await act(async () => {
    renderer = create(<ForkActionsSection meetingId="m1" meetingTitle="Sync" hasSummary={hasSummary} onRegenerateSummary={regenerate} />);
  });
  await settle();
}
const statusText = () => {
  const [region] = renderer.root.findAll(n => n.type === 'p' && n.props.role === 'status');
  return [region.props.children].flat().join('');
};
const boxes = () => renderer.root.findAll(n => n.type === 'input' && n.props.type === 'checkbox');
// Every button but the ones that open an action's drawer.
const buttons = () => renderer.root.findAll(n => n.type === 'button' && !n.props.title).map(n => [n.props.children].flat().join(''));
const text = () => JSON.stringify(renderer.toJSON());
async function send(status: string) {
  await act(async () => {
    for (const l of listeners.filter(l => l.name === 'fork-actions')) l.handler({ payload: { meeting_id: 'm1', status } });
  });
  await settle();
}

test('a changed summary shows what would change and waits for my choice', async () => {
  view = {
    actions: [action('a1', 'Send the deck')], decisions: [], run: run('done'),
    pending: { added: ['Call the venue'], removed: ['Send the deck'], reworded: [] },
  };
  await open();
  expect(text()).toContain('Summary updated');
  expect(text()).toContain('1 new, 1 removed');
  expect(buttons()).toEqual(['Replace with new', 'Keep current']);
  // Nothing has changed yet.
  expect(boxes().map(b => b.props['aria-label'])).toEqual(['Done: Send the deck']);

  const replace = renderer.root.findAll(n => n.type === 'button' && [n.props.children].flat().join('') === 'Replace with new')[0];
  await act(async () => { replace.props.onClick(); });
  await settle();
  expect(invoke.mock.calls.at(-1)).toEqual(['fork_actions_resolve', { meetingId: 'm1', replace: true }]);
  expect(boxes().map(b => b.props['aria-label'])).toEqual(['Done: Call the venue']);
  expect(text()).not.toContain('Summary updated');
});

test('keeping the current actions puts the banner away and changes nothing', async () => {
  view = {
    actions: [action('a1', 'Send the deck')], decisions: [], run: run('done'),
    pending: { added: [], removed: [], reworded: [{ from: 'Send the deck', to: 'Send the pricing deck' }] },
  };
  await open();
  expect(text()).toContain('1 reworded');
  const keep = renderer.root.findAll(n => n.type === 'button' && [n.props.children].flat().join('') === 'Keep current')[0];
  await act(async () => { keep.props.onClick(); });
  await settle();
  expect(invoke.mock.calls.at(-1)).toEqual(['fork_actions_resolve', { meetingId: 'm1', replace: false }]);
  expect(boxes().map(b => b.props['aria-label'])).toEqual(['Done: Send the deck']);
  expect(text()).not.toContain('Summary updated');
});

test('the list shows the summary’s items and nothing to add, edit, delete or extract', async () => {
  view = {
    actions: [action('a1', 'Send the deck'), action('a2', 'Book the room')],
    decisions: [decision('d1', 'Keep the plan')],
    run: run('done'),
    pending: null,
  };
  await open();
  expect(boxes().map(b => b.props['aria-label'])).toEqual(['Done: Send the deck', 'Done: Book the room']);
  expect(text()).toContain('Keep the plan');
  expect(buttons()).toEqual([]);
  expect(invoke.mock.calls.map(([command]) => command)).toEqual(['fork_actions_get']);
});

test('ticking an action saves it and shows it ticked', async () => {
  view = { actions: [action('a1', 'Send the deck')], decisions: [], run: run('done'), pending: null };
  await open();
  await act(async () => { boxes()[0].props.onChange({ target: { checked: true } }); });
  await settle();
  expect(invoke.mock.calls.at(-1)).toEqual(['fork_actions_set_done', { id: 'a1', done: true }]);
  expect(boxes()[0].props.checked).toBe(true);
  expect(toastError).not.toHaveBeenCalled();
});

test('ticking an action the summary no longer has says so and shows the list as it is', async () => {
  view = { actions: [action('a1', 'Send the deck'), action('a2', 'Book the room')], decisions: [], run: run('done'), pending: null };
  await open();
  tickError = 'This action no longer exists.';
  await act(async () => { boxes()[0].props.onChange({ target: { checked: true } }); });
  await settle();
  expect(toastError).toHaveBeenCalledTimes(1);
  expect(boxes().map(b => b.props['aria-label'])).toEqual(['Done: Book the room']);
});

test('a summary that could not be read says so and offers to regenerate', async () => {
  view = { actions: [], decisions: [], run: run('failed'), pending: null };
  await open();
  expect(text()).toContain('read the actions from this summary');
  expect(boxes()).toHaveLength(0);
  const button = renderer.root.find(n => n.type === 'button' && !n.props.title);
  expect([button.props.children].flat().join('')).toBe('Regenerate summary');
  await act(async () => { button.props.onClick(); });
  expect(regenerate).toHaveBeenCalledTimes(1);
});

test('a summary with no actions or decisions says so', async () => {
  view = { actions: [], decisions: [], run: run('done'), pending: null };
  await open();
  expect(text()).toContain('No actions or decisions in this summary.');
  expect(buttons()).toEqual([]);
});

test('opening the page announces nothing; a new summary is announced with what it lists', async () => {
  view = { actions: [action('a1', 'Send the deck')], decisions: [], run: run('done'), pending: null };
  await open();
  expect(statusText()).toBe('');

  view = { actions: [action('a1', 'Send the deck'), action('a2', 'Book the room')], decisions: [decision('d1', 'Go')], run: run('done'), pending: null };
  await send('done');
  expect(statusText()).toBe('2 actions and 1 decision listed.');
  expect(boxes()).toHaveLength(2);

  // A tick elsewhere reloads the list without an announcement of its own.
  view.actions[0].done = true;
  await send('changed');
  expect(boxes()[0].props.checked).toBe(true);
  expect(statusText()).toBe('2 actions and 1 decision listed.');
});

test('the status region is on the page before the section first appears', async () => {
  view = { actions: [], decisions: [], run: null, pending: null };
  await open(false);
  expect(renderer.root.findAll(n => n.type === 'section')).toHaveLength(0);
  expect(statusText()).toBe('');

  view = { actions: [action('a1', 'Send the deck')], decisions: [], run: run('done'), pending: null };
  await send('done');
  expect(renderer.root.findAll(n => n.type === 'section')).toHaveLength(1);
  expect(statusText()).toBe('1 action listed.');
});
