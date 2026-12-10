import { expect, test } from 'bun:test';
import {
  forkActionsAnnouncement,
  forkActionsSectionState,
  forkClock,
  forkDueLabel,
  forkGroupOpenActions,
  forkIsOverdue,
  forkLineAt,
  forkNeedsMoreLines,
  forkParseDay,
  forkSortOpenActions,
  type ForkActionsView,
  type ForkOpenAction,
} from '../../src/lib/forkActions';

const TODAY = new Date(2026, 11, 6, 15, 30); // Sunday 6 December 2026, afternoon

function open(task: string, fields: Partial<ForkOpenAction> = {}): ForkOpenAction {
  return {
    id: `action-${task}`,
    meeting_id: 'm1',
    task,
    owner: null,
    owner_is_me: false,
    due: null,
    due_text: null,
    at_seconds: null,
    done: false,
    done_at: null,
    origin: 'model',
    edited: false,
    meeting_title: 'Sync',
    meeting_started_at: '2026-12-01T10:00:00Z',
    ...fields,
  };
}

test('open actions are grouped into mine and others', () => {
  const { mine, others } = forkGroupOpenActions([
    open('a', { owner: 'Ed' }),
    open('b', { owner: 'Stuart', owner_is_me: true }),
    open('c'),
  ]);
  expect(mine.map(a => a.task)).toEqual(['b']);
  expect(others.map(a => a.task)).toEqual(['a', 'c']);
});

test('dated actions come first, soonest first, then undated by meeting, newest first', () => {
  const sorted = forkSortOpenActions([
    open('undated old', { meeting_started_at: '2026-11-01T10:00:00Z' }),
    open('late', { due: '2026-12-20' }),
    open('undated new', { meeting_started_at: '2026-12-05T10:00:00Z' }),
    open('soon', { due: '2026-12-07' }),
    open('soon, newer meeting', { due: '2026-12-07', meeting_started_at: '2026-12-04T10:00:00Z' }),
  ]);
  expect(sorted.map(a => a.task)).toEqual([
    'soon, newer meeting',
    'soon',
    'late',
    'undated new',
    'undated old',
  ]);
});

test('sorting without any due dates goes by meeting date only', () => {
  const sorted = forkSortOpenActions([
    open('first', { meeting_started_at: '2026-12-01T09:00:00Z' }),
    open('second', { meeting_started_at: '2026-12-03T09:00:00Z' }),
  ]);
  expect(sorted.map(a => a.task)).toEqual(['second', 'first']);
});

test('an open action due before today is overdue; a done one never is', () => {
  expect(forkIsOverdue({ due: '2026-12-05', done: false }, TODAY)).toBe(true);
  expect(forkIsOverdue({ due: '2026-12-06', done: false }, TODAY)).toBe(false);
  expect(forkIsOverdue({ due: '2026-12-05', done: true }, TODAY)).toBe(false);
  expect(forkIsOverdue({ due: null, done: false }, TODAY)).toBe(false);
  expect(forkDueLabel({ due: '2026-12-01', due_text: null, done: false }, TODAY, 'en-GB')).toEqual({
    text: 'Tue 1 Dec',
    overdue: true,
  });
});

test('due dates are formatted, with the wording when there is no date', () => {
  const label = (due: string | null, due_text: string | null = null) =>
    forkDueLabel({ due, due_text, done: false }, TODAY, 'en-GB')?.text ?? null;
  expect(label('2026-12-06')).toBe('Today');
  expect(label('2026-12-07')).toBe('Tomorrow');
  expect(label('2026-12-11')).toBe('Fri 11 Dec');
  const nextYear = label('2027-01-08') ?? '';
  expect(nextYear).toContain('8 Jan');
  expect(nextYear).toContain('2027');
  expect(label(null, 'next quarter')).toBe('next quarter');
  expect(label(null, '  ')).toBeNull();
  expect(label(null)).toBeNull();
  expect(label('2026-02-30', 'end of Feb')).toBe('end of Feb');
  expect(forkParseDay('2026-02-30')).toBeNull();
});

test('the section state follows the last read of the summary and what the meeting has', () => {
  const view = (fields: Partial<ForkActionsView>): ForkActionsView => ({
    actions: [],
    decisions: [],
    run: null,
    ...fields,
  });
  const run = (status: 'done' | 'failed') => ({
    status,
    error: null,
    model: null,
    started_at: '2026-12-06T10:00:00Z',
    finished_at: '2026-12-06T10:00:00Z',
  });
  // Nothing read yet (no summary, or a summary from before the app read them).
  expect(forkActionsSectionState(null, true)).toBe('hidden');
  expect(forkActionsSectionState(view({}), true)).toBe('hidden');
  expect(forkActionsSectionState(view({ run: run('done') }), false)).toBe('hidden');
  expect(forkActionsSectionState(view({ run: run('failed') }), true)).toBe('failed');
  expect(forkActionsSectionState(view({ run: run('done') }), true)).toBe('empty');
  expect(forkActionsSectionState(view({ run: run('done'), actions: [open('a')] }), true)).toBe('items');
  // Items from before are shown whatever the run says.
  expect(forkActionsSectionState(view({ actions: [open('a')] }), false)).toBe('items');
  expect(forkActionsSectionState(view({ run: run('failed'), actions: [open('a')] }), true)).toBe('items');
});

test('a new summary is announced with what it lists', () => {
  expect(forkActionsAnnouncement('items', 3, 1)).toBe('3 actions and 1 decision listed.');
  expect(forkActionsAnnouncement('items', 1, 2)).toBe('1 action and 2 decisions listed.');
  expect(forkActionsAnnouncement('items', 1, 0)).toBe('1 action listed.');
  expect(forkActionsAnnouncement('items', 0, 1)).toBe('1 decision listed.');
  expect(forkActionsAnnouncement('empty', 0, 0)).toBe('No actions or decisions in this summary.');
  expect(forkActionsAnnouncement('failed', 0, 0)).toBe("Couldn't read the actions from this summary.");
  expect(forkActionsAnnouncement('hidden', 0, 0)).toBe('');
});

test('a time finds the transcript line it falls in', () => {
  const segments = [
    { id: 't1', timestamp: 2.4 },
    { id: 't2', timestamp: 10.0 },
    { id: 't3', timestamp: 75.9 },
  ];
  expect(forkLineAt(segments, 0)).toBe('t1');
  expect(forkLineAt(segments, 9)).toBe('t1');
  expect(forkLineAt(segments, 10)).toBe('t2');
  expect(forkLineAt(segments, 75)).toBe('t3');
  expect(forkLineAt(segments, 5000)).toBe('t3');
  expect(forkLineAt([], 5)).toBeNull();
  expect(forkNeedsMoreLines(segments, 500, true)).toBe(true);
  expect(forkNeedsMoreLines(segments, 500, false)).toBe(false);
  expect(forkNeedsMoreLines(segments, 20, true)).toBe(false);
});

test('times in the recording are shown as a clock', () => {
  expect(forkClock(754)).toBe('12:34');
  expect(forkClock(3723.9)).toBe('1:02:03');
  expect(forkClock(-3)).toBe('00:00');
});
