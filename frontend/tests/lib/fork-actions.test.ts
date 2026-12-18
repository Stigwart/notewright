import { expect, test } from 'bun:test';
import {
  forkActionsAnnouncement,
  forkActionsSectionState,
  forkBoardByStatus,
  forkChangesText,
  forkClock,
  forkDoneRecently,
  forkDueGroup,
  forkDueLabel,
  forkGroupByDue,
  forkGroupByOwner,
  forkGroupOpenActions,
  forkOwnerName,
  forkOwnersIn,
  forkShownActions,
  forkSourceLabel,
  forkIsOverdue,
  forkLineAt,
  forkNeedsMoreLines,
  forkParseDay,
  forkSortOpenActions,
  type ForkActionsView,
  type ForkListedAction,
} from '../../src/lib/forkActions';

const TODAY = new Date(2026, 11, 6, 15, 30); // Sunday 6 December 2026, afternoon

function open(task: string, fields: Partial<ForkListedAction> = {}): ForkListedAction {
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
    person_id: null,
    status: 'todo',
    notes: null,
    source: 'meeting',
    created_at: '2026-12-01T10:30:00Z',
    meeting_title: 'Sync',
    meeting_started_at: '2026-12-01T10:00:00Z',
    person_name: null,
    series_key: null,
    series_name: null,
    owner_check: false,
    ...fields,
  };
}

test('open actions are grouped into mine and the ones I am waiting on (RD-4)', () => {
  const { mine, others } = forkGroupOpenActions([
    open('a', { owner: 'Ed' }),
    open('b', { owner: 'Stuart', owner_is_me: true }),
    open('c'),
    open('d', { owner: 'Stuart', owner_is_me: true, status: 'waiting' }),
  ]);
  // Nobody's action is mine to sort out; my own marked "waiting" is waiting.
  expect(mine.map(a => a.task)).toEqual(['b', 'c']);
  expect(others.map(a => a.task)).toEqual(['a', 'd']);
});

const own = (task: string, fields: Partial<ForkListedAction> = {}) =>
  open(task, { meeting_id: null, meeting_title: null, meeting_started_at: null, source: 'added', ...fields });

test('the list groups by due date: overdue, this week to Sunday, later, no date, done', () => {
  // TODAY is Sunday 6 December: the week ends today.
  expect(forkDueGroup({ due: '2026-12-05', done: false }, TODAY)).toBe('overdue');
  expect(forkDueGroup({ due: '2026-12-06', done: false }, TODAY)).toBe('week');
  expect(forkDueGroup({ due: '2026-12-07', done: false }, TODAY)).toBe('later');
  expect(forkDueGroup({ due: null, done: false }, TODAY)).toBe('none');
  expect(forkDueGroup({ due: '2026-12-01', done: true }, TODAY)).toBe('done');
  const thursday = new Date(2026, 11, 17, 9);
  expect(forkDueGroup({ due: '2026-12-17', done: false }, thursday)).toBe('week');
  expect(forkDueGroup({ due: '2026-12-20', done: false }, thursday)).toBe('week');
  expect(forkDueGroup({ due: '2026-12-21', done: false }, thursday)).toBe('later');

  const groups = forkGroupByDue(
    [open('later', { due: '2026-12-30' }), own('mine'), open('late', { due: '2026-12-01' }), open('ticked', { done: true, status: 'done' })],
    TODAY,
  );
  expect(groups.map(g => [g.label, g.actions.map(a => a.task)])).toEqual([
    ['Overdue', ['late']],
    ['Later', ['later']],
    ['No date', ['mine']],
    ['Done', ['ticked']],
  ]);
});

test('owners: me first, people by their name in People, the summary’s wording otherwise', () => {
  const list = [
    open('a', { owner: 'Ed', person_id: 'p1', person_name: 'Ed Brooks' }),
    open('b', { owner: 'ed brooks', person_id: 'p1', person_name: 'Ed Brooks' }),
    open('c', { owner: 'Stuart', owner_is_me: true }),
    open('d', { owner: 'Ana' }),
    own('e'),
  ];
  expect(forkOwnerName(list[0])).toBe('Ed Brooks');
  expect(forkOwnerName(list[2])).toBe('Me');
  expect(forkOwnerName(list[4])).toBe('');
  expect(forkOwnersIn(list)).toEqual([
    { key: 'me', name: 'Me' },
    { key: 'name:ana', name: 'Ana' },
    { key: 'person:p1', name: 'Ed Brooks' },
  ]);
  expect(forkGroupByOwner(list).map(g => [g.label, g.actions.map(a => a.task)])).toEqual([
    ['Me', ['c']],
    ['Ana', ['d']],
    ['Ed Brooks', ['a', 'b']],
    ['No owner', ['e']],
  ]);
});

test('the board always has its four columns', () => {
  const columns = forkBoardByStatus([open('a', { status: 'waiting' }), open('b', { status: 'done', done: true })]);
  expect(columns.map(c => [c.key, c.label, c.actions.length])).toEqual([
    ['todo', 'To do', 0],
    ['doing', 'In progress', 0],
    ['waiting', 'Waiting on others', 1],
    ['done', 'Done this week', 1],
  ]);
});

test('done actions stay in view for 7 days, unless hidden or all are asked for', () => {
  const recent = open('recent', { done: true, status: 'done', done_at: '2026-12-03T10:00:00Z' });
  const old = open('old', { done: true, status: 'done', done_at: '2026-11-20T10:00:00Z' });
  const mine = open('mine', { owner_is_me: true });
  expect(forkDoneRecently(recent, TODAY)).toBe(true);
  expect(forkDoneRecently(old, TODAY)).toBe(false);
  expect(forkDoneRecently(mine, TODAY)).toBe(false);
  const shown = (options: { owner: string; hideDone: boolean; allDone?: boolean }) =>
    forkShownActions([recent, old, mine], options, TODAY).map(a => a.task);
  expect(shown({ owner: '', hideDone: true })).toEqual(['mine']);
  expect(shown({ owner: '', hideDone: false })).toEqual(['recent', 'mine']);
  expect(shown({ owner: '', hideDone: false, allDone: true })).toEqual(['recent', 'old', 'mine']);
  expect(shown({ owner: 'me', hideDone: false, allDone: true })).toEqual(['mine']);
  expect(shown({ owner: 'none', hideDone: false })).toEqual(['recent']);
});

test('an action names its meeting, or says it was added or spoken', () => {
  const name = (meeting: { id: string; title: string }) => meeting.title.toUpperCase();
  expect(forkSourceLabel(open('a'), name, 'en-GB')).toBe('SYNC · 1 Dec 2026');
  expect(forkSourceLabel(own('b'), name)).toBe('Added');
  expect(forkSourceLabel(own('c', { source: 'voice' }), name)).toBe('Voice');
});

test('an action of my own sorts by when I added it', () => {
  const sorted = forkSortOpenActions([
    open('meeting', { meeting_started_at: '2026-12-03T09:00:00Z' }),
    own('older', { created_at: '2026-12-02T09:00:00Z' }),
    own('newer', { created_at: '2026-12-05T09:00:00Z' }),
  ]);
  expect(sorted.map(a => a.task)).toEqual(['newer', 'meeting', 'older']);
});

test('the banner sums up what a changed summary would change', () => {
  expect(forkChangesText({ added: ['a', 'b'], removed: ['c'], reworded: [{ from: 'd', to: 'e' }] })).toBe('2 new, 1 removed, 1 reworded');
  expect(forkChangesText({ added: [], removed: ['c'], reworded: [] })).toBe('1 removed');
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
    pending: null,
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
  // A changed summary waiting for my choice is shown even with nothing listed yet.
  expect(forkActionsSectionState(view({ run: run('done'), pending: { added: ['a'], removed: [], reworded: [] } }), true)).toBe('items');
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
