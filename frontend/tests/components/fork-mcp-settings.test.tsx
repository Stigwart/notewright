// FORK: F13 - Settings → Integrations: the AI tools (MCP) card.
import React from 'react';
import { afterAll, afterEach, beforeEach, expect, mock, test } from 'bun:test';
import { act, create, type ReactTestInstance, type ReactTestRenderer } from 'react-test-renderer';
const originals = await Promise.all(['@tauri-apps/api/core', 'sonner'].map(async path =>
  [path, { ...await import(path) }] as const));
afterAll(() => { for (const [path, exports] of originals) mock.module(path, () => exports); });

const PRIVACY = 'Any AI tool you connect can read your meeting summaries, notes, actions and transcripts. A tool that uses a cloud model sends what it reads to that provider.';
const DESKTOP_JSON = '{\n  "mcpServers": {\n    "notewright-dev": {\n      "command": "/Applications/Notewright Dev.app/Contents/MacOS/notewright-mcp",\n      "args": ["--data-dir", "/Users/someone/Library/Application Support/com.stigwart.notewright.dev"]\n    }\n  }\n}';
const CODE_COMMAND = "claude mcp add --scope user notewright-dev -- '/Applications/Notewright Dev.app/Contents/MacOS/notewright-mcp' --data-dir '/Users/someone/Library/Application Support/com.stigwart.notewright.dev'";

const available = {
  available: true,
  message: null,
  command: '/Applications/Notewright Dev.app/Contents/MacOS/notewright-mcp',
  args: ['--data-dir', '/Users/someone/Library/Application Support/com.stigwart.notewright.dev'],
  server_name: 'notewright-dev',
  claude_desktop_json: DESKTOP_JSON,
  claude_code_command: CODE_COMMAND,
  meetings_folder: '/Users/someone/Documents/Meetings Dev',
};

let info: any = available;
let testResult: any = { ok: true, meetings: 3, message: 'Working – 5 tools, 3 meetings.' };
const invoke = mock(async (command: string) => {
  if (command === 'fork_mcp_info') return info;
  if (command === 'fork_mcp_test') return testResult;
  throw new Error(`unexpected command ${command}`);
});
mock.module('@tauri-apps/api/core', () => ({ invoke }));
const toastSuccess = mock((_title: string) => {});
const toastError = mock((_title: string, _options?: unknown) => {});
mock.module('sonner', () => ({ toast: { success: toastSuccess, error: toastError, info: () => {}, warning: () => {} } }));
const writeText = mock(async (_text: string) => {});

const { ForkMcpSettings } = await import('../../src/components/ForkMcpSettings');

let renderer: ReactTestRenderer | undefined;
beforeEach(() => {
  info = available;
  invoke.mockClear();
  toastSuccess.mockClear();
  writeText.mockClear();
  Object.defineProperty(globalThis.navigator, 'clipboard', { configurable: true, value: { writeText } });
});
afterEach(async () => {
  if (renderer) await act(async () => renderer!.unmount());
  renderer = undefined;
});

async function render() {
  await act(async () => {
    renderer = create(<ForkMcpSettings />);
  });
  return renderer!;
}

const text = (node: ReactTestInstance | string): string =>
  typeof node === 'string' ? node : node.children.map(text).join('');
const allText = () => text(renderer!.root);
const buttons = () => renderer!.root.findAll(node => node.type === 'button');
const button = (label: string) => {
  const found = buttons().find(node => node.props['aria-label'] === label || text(node) === label);
  if (!found) throw new Error(`no button ${label}`);
  return found;
};

test('the card shows the privacy statement, both snippets and the folder being served', async () => {
  await render();
  expect(invoke).toHaveBeenCalledWith('fork_mcp_info');
  expect(allText()).toContain(PRIVACY);
  expect(allText()).toContain(DESKTOP_JSON);
  expect(allText()).toContain(CODE_COMMAND);
  // Decision P-7: the command adds Notewright for the user, in every folder.
  expect(allText()).toContain('works in every folder');
  expect(allText()).not.toContain('it is added for that folder');
  expect(allText()).toContain('/Users/someone/Documents/Meetings Dev');
  const codeBoxes = renderer!.root.findAll(node => node.type === 'pre');
  expect(codeBoxes.length).toBe(2);
  for (const box of codeBoxes) {
    expect(box.props.tabIndex).toBe(0);
    expect(box.props['aria-label']).toBeTruthy();
  }
  expect(allText()).not.toContain('missing');
});

test('copy buttons name what they copy, copy it and say so', async () => {
  await render();
  await act(async () => button('Copy the Claude Desktop configuration').props.onClick());
  expect(writeText).toHaveBeenCalledWith(DESKTOP_JSON);
  await act(async () => button('Copy the Claude Code command').props.onClick());
  expect(writeText).toHaveBeenLastCalledWith(CODE_COMMAND);
  expect(toastSuccess).toHaveBeenCalledWith('Copied');
});

test('without the server an amber note replaces the snippets, and the privacy statement stays', async () => {
  info = {
    ...available,
    available: false,
    message: 'The MCP server (notewright-mcp) is missing from this copy of Notewright, so AI tools cannot be connected. Reinstall Notewright to restore it.',
    command: '',
    claude_desktop_json: '{}',
    claude_code_command: '',
  };
  await render();
  expect(allText()).toContain('is missing from this copy of Notewright');
  expect(allText()).toContain(PRIVACY);
  expect(renderer!.root.findAll(node => node.type === 'pre').length).toBe(0);
  expect(buttons().some(node => String(node.props['aria-label'] ?? '').startsWith('Copy'))).toBe(false);
});

test('the Test button reports the result where screen readers hear it', async () => {
  await render();
  const live = () => renderer!.root.find(node => node.props['aria-live'] === 'polite');
  expect(text(live())).toBe('');
  await act(async () => button('Test').props.onClick());
  expect(invoke).toHaveBeenCalledWith('fork_mcp_test');
  expect(text(live())).toContain('Working – 5 tools, 3 meetings.');

  testResult = { ok: false, meetings: null, message: 'The meetings folder /Volumes/X is not available.' };
  await act(async () => button('Test').props.onClick());
  expect(text(live())).toContain('The meetings folder /Volumes/X is not available.');
});
