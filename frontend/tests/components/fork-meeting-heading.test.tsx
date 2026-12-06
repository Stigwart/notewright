// FORK: F11 - Quick actions sits in the meeting heading's row, before Rename and Delete.
import React from 'react';
import { afterAll, afterEach, beforeEach, expect, mock, test } from 'bun:test';
import { act, create, type ReactTestInstance, type ReactTestRenderer } from 'react-test-renderer';

// Bun shares module mocks between test files; restore them after this suite.
const mocked = [
  '@tauri-apps/api/core',
  'sonner',
  'next/navigation',
  '../../src/contexts/RecordingStateContext',
  '../../src/components/Sidebar/SidebarProvider',
  '../../src/components/ui/tooltip',
  '../../src/components/ui/dropdown-menu',
  '../../src/components/ForkQuickActionPanel',
];
const originals = await Promise.all(mocked.map(async path => [path, { ...await import(path) }] as const));
afterAll(() => { for (const [path, exports] of originals) mock.module(path, () => exports); });

let canUndo = false;
const invoke = mock(async (command: string): Promise<unknown> => {
  if (command === 'fork_quick_actions_list') {
    return [{ id: 'slack', name: 'Slack update', builtin: true }];
  }
  if (command === 'fork_quick_actions_can_undo') return canUndo;
  if (command === 'fork_notes_get') return null;
  throw new Error(`Unexpected command: ${command}`);
});
mock.module('@tauri-apps/api/core', () => ({ invoke }));
mock.module('sonner', () => ({ toast: { error: () => {}, success: () => {}, info: () => {}, warning: () => {} } }));
mock.module('next/navigation', () => ({ useRouter: () => ({ push: () => {}, replace: () => {} }) }));
mock.module('../../src/contexts/RecordingStateContext', () => ({ useRecordingState: () => ({ isRecording: false }) }));
mock.module('../../src/components/Sidebar/SidebarProvider', () => ({
  useSidebar: () => ({ meetings: [], setMeetings: () => {}, currentMeeting: null, setCurrentMeeting: () => {} }),
}));
mock.module('../../src/components/ui/tooltip', () => ({
  Tooltip: ({ children }: any) => <div>{children}</div>,
  TooltipTrigger: ({ children }: any) => <div>{children}</div>,
  TooltipContent: ({ children }: any) => <div role="tooltip">{children}</div>,
}));
// No DOM here: stand-ins for the menu parts, keeping the props the menu passes.
mock.module('../../src/components/ui/dropdown-menu', () => ({
  DropdownMenu: ({ children }: any) => <>{children}</>,
  DropdownMenuTrigger: ({ children }: any) => <>{children}</>,
  DropdownMenuContent: ({ children, align }: any) => <div role="menu" data-align={align}>{children}</div>,
  DropdownMenuItem: ({ children }: any) => <div role="menuitem">{children}</div>,
  DropdownMenuLabel: ({ children }: any) => <div>{children}</div>,
  DropdownMenuSeparator: () => <hr />,
}));
// The result panel and its confirm dialog open in their own layer; not part of this row.
mock.module('../../src/components/ForkQuickActionPanel', () => ({
  ForkQuickActionPanel: () => null,
  ForkConfirm: () => null,
}));

const { ForkMeetingHeading } = await import('../../src/components/ForkMeetingHeading');
const { ForkQuickActionsMenu } = await import('../../src/components/ForkQuickActionsMenu');

let renderer: ReactTestRenderer;
beforeEach(() => {
  canUndo = false;
  invoke.mockClear();
});
afterEach(() => act(() => renderer?.unmount()));

const settle = () => act(async () => { for (let i = 0; i < 5; i++) await Promise.resolve(); });

async function open({ hasSummary = true } = {}) {
  await act(async () => {
    renderer = create(
      <ForkMeetingHeading
        meetingId="m1"
        title="QA quick actions"
        onRenamed={() => {}}
        actions={
          <ForkQuickActionsMenu
            meetingId="m1"
            meetingTitle="QA quick actions"
            hasSummary={hasSummary}
            hasTranscript={false}
            summaryStatus="completed"
            summaryDirty={false}
            onSummaryReplaced={async () => {}}
          />
        }
      />,
    );
  });
  await settle();
}

const text = (node: ReactTestInstance): string =>
  node.children.map(child => (typeof child === 'string' ? child : text(child))).join('');
const buttons = () => renderer.root.findAll(n => n.type === 'button');
const names = () => buttons().map(b => String(b.props['aria-label'] ?? text(b)));
const header = () => renderer.root.findByType('header');
const rowOf = (node: ReactTestInstance) => {
  let current: ReactTestInstance | null = node;
  while (current && current.type !== 'header') current = current.parent;
  return current;
};
// Only the heading draws a line under itself: there is no second row.
const bordered = () => renderer.root.findAll(n => typeof n.type === 'string' && String(n.props.className ?? '').includes('border-b'));

test('Quick actions is in the heading row, before Rename and Delete', async () => {
  await open();
  expect(names()).toEqual(['Quick actions', 'Rename', 'Delete']);
  for (const button of buttons()) expect(rowOf(button)).toBe(header());
  const [quick, rename] = buttons();
  // Same group of controls as Rename, at the right end of the row.
  expect(rename.parent!.findAll(n => n.type === 'button')).toContain(quick);
  expect(quick.props.disabled).toBe(false);
  // The menu lines up with the button's right edge, so it stays inside the window.
  expect(renderer.root.findByProps({ role: 'menu' }).props['data-align']).toBe('end');
  // Same look as Rename: no outline box of its own.
  expect(String(quick.props.className)).not.toContain('border');
  expect(bordered()).toEqual([header()]);
});

test('with nothing to work on, Quick actions stays in the row, greyed out with the reason', async () => {
  await open({ hasSummary: false });
  expect(names()).toEqual(['Quick actions', 'Rename', 'Delete']);
  const [quick] = buttons();
  expect(quick.props.disabled).toBe(true);
  expect(rowOf(quick)).toBe(header());
  expect(text(renderer.root.findByProps({ role: 'tooltip' }))).toBe('This meeting has no summary, notes or transcript yet.');
  expect(bordered()).toEqual([header()]);
});

test('Undo replace appears next to Quick actions, still before Rename', async () => {
  canUndo = true;
  await open();
  expect(names()).toEqual(['Quick actions', 'Undo replace', 'Rename', 'Delete']);
  for (const button of buttons()) expect(rowOf(button)).toBe(header());
});
