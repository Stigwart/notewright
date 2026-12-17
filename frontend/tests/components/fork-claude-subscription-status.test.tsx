// FORK: CS-1 - the Claude subscription status panel in the summary model settings.
import React from 'react';
import { afterAll, afterEach, beforeEach, expect, mock, test } from 'bun:test';
import { act, create, type ReactTestInstance, type ReactTestRenderer } from 'react-test-renderer';
const originals = await Promise.all(['@tauri-apps/api/core'].map(async path =>
  [path, { ...await import(path) }] as const));
afterAll(() => { for (const [path, exports] of originals) mock.module(path, () => exports); });

const ready = { state: 'ready', message: 'Claude is signed in with your Max plan.', plan: 'max' };
const signedOut = { state: 'signed_out', message: 'Claude is not signed in.', plan: null };
let status: any = ready;
const invoke = mock(async (command: string) => {
  if (command === 'fork_claude_cli_status') {
    if (status instanceof Error) throw status;
    return status;
  }
  throw new Error(`unexpected command ${command}`);
});
mock.module('@tauri-apps/api/core', () => ({ invoke }));

const { ForkClaudeSubscriptionStatus } = await import('../../src/components/ForkClaudeSubscriptionStatus');

let renderer: ReactTestRenderer | undefined;
beforeEach(() => {
  status = ready;
  invoke.mockClear();
});
afterEach(async () => {
  if (renderer) await act(async () => renderer!.unmount());
  renderer = undefined;
});

async function render() {
  await act(async () => {
    renderer = create(<ForkClaudeSubscriptionStatus />);
  });
  return renderer!;
}
const text = (node: ReactTestInstance | string): string =>
  typeof node === 'string' ? node : node.children.map(text).join('');
const statusLine = (r: ReactTestRenderer) => r.root.findByProps({ role: 'status' });

test('says which plan Claude is signed in with', async () => {
  const r = await render();
  expect(text(statusLine(r))).toBe('Claude is signed in with your Max plan.');
  expect(statusLine(r).parent!.props.className).toContain('success');
  expect(text(r.root)).toContain('no API credits are spent');
});

test('shows the fault as a warning and checks again on request', async () => {
  status = signedOut;
  const r = await render();
  expect(text(statusLine(r))).toBe('Claude is not signed in.');
  expect(statusLine(r).parent!.props.className).toContain('warning');

  status = ready;
  await act(async () => {
    r.root.findByType('button').props.onClick();
  });
  expect(invoke).toHaveBeenCalledTimes(2);
  expect(text(statusLine(r))).toBe('Claude is signed in with your Max plan.');
});

test('a failed check is reported, not hidden', async () => {
  status = new Error('boom');
  const r = await render();
  expect(text(statusLine(r))).toBe('Notewright could not check Claude on this Mac.');
});
