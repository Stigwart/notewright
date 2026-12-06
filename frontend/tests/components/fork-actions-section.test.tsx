// FORK: F10 - the "Actions & decisions" section on the meeting page.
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
let deleteError: string | null = null;
const invoke = mock(async (command: string, args?: Record<string, unknown>): Promise<unknown> => {
  if (command === 'fork_actions_get') return structuredClone(view);
  if (command === 'fork_notes_get') return null;
  if (command === 'fork_actions_delete_action') {
    // Someone else removed it first: the list no longer has it either.
    view.actions = view.actions.filter(a => a.id !== args!.id);
    if (deleteError) throw deleteError;
    return null;
  }
  if (command === 'fork_actions_delete_decision') {
    view.decisions = view.decisions.filter(d => d.id !== args!.id);
    if (deleteError) throw deleteError;
    return null;
  }
  throw new Error(`Unexpected command: ${command}`);
});
mock.module('@tauri-apps/api/core', () => ({ invoke }));
const { ForkActionsSection } = await import('../../src/components/ForkActionsSection');

const action = (id: string, task: string): ForkAction => ({
  id, meeting_id: 'm1', task, owner: null, owner_is_me: false, due: null, due_text: null,
  at_seconds: null, done: false, done_at: null, origin: 'model', edited: false,
});
const run = (status: 'running' | 'done') => ({
  status, error: null, model: null, started_at: '2026-12-06T10:00:00Z', finished_at: status === 'done' ? '2026-12-06T10:00:05Z' : null,
});

let renderer: ReactTestRenderer;
beforeEach(() => {
  listeners = [];
  deleteError = null;
  invoke.mockClear();
  toastError.mockClear();
});
afterEach(() => act(() => renderer?.unmount()));

const settle = () => act(async () => { for (let i = 0; i < 5; i++) await Promise.resolve(); });
async function open() {
  await act(async () => { renderer = create(<ForkActionsSection meetingId="m1" hasSummary={true} />); });
  await settle();
}
const statusText = () => {
  const [region] = renderer.root.findAll(n => n.type === 'p' && n.props.role === 'status');
  return [region.props.children].flat().join('');
};
const tasks = () => renderer.root
  .findAll(n => n.type === 'button' && String(n.props['aria-label'] ?? '').startsWith('Delete action: '))
  .map(n => String(n.props['aria-label']).replace('Delete action: ', ''));
async function send(status: string) {
  await act(async () => {
    for (const l of listeners.filter(l => l.name === 'fork-actions')) l.handler({ payload: { meeting_id: 'm1', status } });
  });
  await settle();
}

test('deleting an action that no longer exists says so and takes it off the screen', async () => {
  view = { actions: [action('a1', 'Send the deck'), action('a2', 'Book the room')], decisions: [], run: run('done') };
  await open();
  expect(tasks()).toEqual(['Send the deck', 'Book the room']);

  deleteError = 'This action no longer exists.';
  const button = renderer.root.find(n => n.type === 'button' && n.props['aria-label'] === 'Delete action: Send the deck');
  await act(async () => { button.props.onClick(); });
  await settle();

  expect(toastError).toHaveBeenCalledTimes(1);
  expect(String((toastError.mock.calls[0][1] as { description: string }).description)).toContain('no longer exists');
  expect(tasks()).toEqual(['Book the room']);
  expect(invoke.mock.calls.filter(([command]) => command === 'fork_actions_get').length).toBe(2);
});

test('deleting a decision that no longer exists takes it off the screen too', async () => {
  const decision = (id: string, text: string) => ({
    id, meeting_id: 'm1', decision: text, at_seconds: null, origin: 'model' as const, edited: false,
  });
  view = { actions: [], decisions: [decision('d1', 'Keep the plan'), decision('d2', 'Move the date')], run: run('done') };
  await open();
  deleteError = 'This decision no longer exists.';
  const button = renderer.root.find(n => n.type === 'button' && n.props['aria-label'] === 'Delete decision: Keep the plan');
  await act(async () => { button.props.onClick(); });
  await settle();

  expect(toastError).toHaveBeenCalledTimes(1);
  const left = renderer.root
    .findAll(n => n.type === 'button' && String(n.props['aria-label'] ?? '').startsWith('Delete decision: '))
    .map(n => n.props['aria-label']);
  expect(left).toEqual(['Delete decision: Move the date']);
});

test('opening the page during a run announces nothing; its end is announced', async () => {
  view = { actions: [], decisions: [], run: run('running') };
  await open();
  expect(statusText()).toBe('');

  view = { actions: [action('a1', 'Send the deck')], decisions: [], run: run('done') };
  await send('done');
  expect(statusText()).toBe('Done: 1 action listed.');
});

test('opening a finished meeting announces nothing; a run started here is announced from start to end', async () => {
  view = { actions: [action('a1', 'Send the deck')], decisions: [], run: run('done') };
  await open();
  expect(statusText()).toBe('');

  view = { ...view, run: run('running') };
  await send('running');
  expect(statusText()).toBe('Finding actions and decisions…');

  view = { actions: [action('a1', 'Send the deck'), action('a2', 'Book the room')], decisions: [], run: run('done') };
  await send('done');
  expect(statusText()).toBe('Done: 2 actions listed.');
});

test('the status region is on the page before the section first appears', async () => {
  view = { actions: [], decisions: [], run: null };
  await act(async () => { renderer = create(<ForkActionsSection meetingId="m1" hasSummary={false} />); });
  await settle();
  expect(renderer.root.findAll(n => n.type === 'section')).toHaveLength(0);
  expect(statusText()).toBe('');

  view = { actions: [], decisions: [], run: run('running') };
  await send('running');
  expect(renderer.root.findAll(n => n.type === 'section')).toHaveLength(1);
  expect(statusText()).toBe('Finding actions and decisions…');
});
