import { expect, test } from 'bun:test';
import {
  forkFilterPeople, forkMoved, forkNextInSeries, forkNextWith, forkOpenText, forkPersonLine, forkPinned,
  forkSeriesTint, forkWithText,
} from '../../src/lib/forkPeople';
import { forkGroupBySeries, type ForkListedAction } from '../../src/lib/forkActions';
import { forkFilterMeetings, FORK_NO_FILTER, type ForkMeetingRow } from '../../src/lib/forkMeetings';
import type { ForkUpcomingRow } from '../../src/lib/forkUpcoming';

test('people are filtered by name or email', () => {
  const people = [
    { key: 'ed@client.com', name: 'Ed Jones', email: 'ed@client.com' },
    { key: 'name:room 4', name: 'Room 4', email: null },
  ];
  expect(forkFilterPeople(people, 'JONES').map(p => p.key)).toEqual(['ed@client.com']);
  expect(forkFilterPeople(people, 'client.com').map(p => p.key)).toEqual(['ed@client.com']);
  expect(forkFilterPeople(people, ' room').map(p => p.key)).toEqual(['name:room 4']);
  expect(forkFilterPeople(people, '').length).toBe(2);
});

test('the line under a person says how they are known', () => {
  const met = { email: 'ed@x.com', domain: 'x.com', meetings: 7, last_met: '2026-12-15T10:00:00Z', origin: 'calendar' as const };
  expect(forkPersonLine(met, 'en-GB')).toBe('ed@x.com · x.com · met 7 times, last on 15 Dec 2026');
  expect(forkPersonLine({ ...met, meetings: 1, last_met: null })).toBe('ed@x.com · x.com · met once');
  expect(forkPersonLine({ email: null, domain: null, meetings: 0, last_met: null, origin: 'manual' })).toBe('added by you');
  expect(forkPersonLine({ email: 'k@gmail.com', domain: null, meetings: 0, last_met: null, origin: 'calendar' })).toBe(
    'k@gmail.com · not met in a recording yet',
  );
  expect(forkOpenText(0)).toBe('');
  expect(forkOpenText(3)).toBe('3 open');
});

test('pins keep the order they were dragged into, new ones last', () => {
  const rows = [
    { id: 'a', pinned: true, pin_position: 2 },
    { id: 'b', pinned: false, pin_position: null },
    { id: 'c', pinned: true, pin_position: null },
    { id: 'd', pinned: true, pin_position: 0 },
  ];
  expect(forkPinned(rows).map(row => row.id)).toEqual(['d', 'a', 'c']);
  expect(forkMoved(['a', 'b', 'c'], 'c', 'a')).toEqual(['c', 'a', 'b']);
  expect(forkMoved(['a', 'b', 'c'], 'a', 'c')).toEqual(['b', 'c', 'a']);
  const same = ['a', 'b'];
  expect(forkMoved(same, 'a', 'a')).toBe(same);
  expect(forkMoved(same, 'x', 'a')).toBe(same);
});

test('a series keeps one colour, and its people are summed up', () => {
  expect(forkSeriesTint('me@x.com|s1')).toBe(forkSeriesTint('me@x.com|s1'));
  expect(forkWithText([])).toBe('');
  expect(forkWithText([{ key: 'a', name: 'Ed Brooks' }])).toBe('with Ed Brooks');
  expect(forkWithText([{ key: 'a', name: 'Ed' }, { key: 'b', name: 'Maya' }])).toBe('with Ed and Maya');
  expect(forkWithText([{ key: 'a', name: 'Ed' }, { key: 'b', name: 'Maya' }, { key: 'c', name: 'Tom' }])).toBe('with Ed +2');
});

test('the next meeting of a series or with a person comes from the calendar list', () => {
  const row = (key: string, start: string, series: string | null, people: string[]) =>
    ({ key, title: key, start, end: start.replace(':00:00Z', ':30:00Z'), series_key: series, attendee_keys: people }) as ForkUpcomingRow;
  const rows = [
    row('over', '2026-12-17T09:00:00Z', 's1', ['ed@x.com']),
    row('next', '2026-12-18T09:00:00Z', 's1', ['ed@x.com']),
    row('other', '2026-12-19T09:00:00Z', null, ['kim@y.com']),
  ];
  const now = new Date('2026-12-17T12:00:00Z');
  expect(forkNextInSeries(rows, 's1', now)?.key).toBe('next');
  expect(forkNextInSeries(rows, 's2', now)).toBeNull();
  expect(forkNextWith(rows, 'kim@y.com', now)?.key).toBe('other');
  expect(forkNextWith(rows, 'nobody@z.com', now)).toBeNull();
});

test('actions group by series by name, with the rest last', () => {
  const action = (id: string, key: string | null, name: string | null) =>
    ({ id, task: id, done: false, due: null, created_at: '2026-12-01T10:00:00Z', series_key: key, series_name: name }) as ForkListedAction;
  const groups = forkGroupBySeries([action('1', null, null), action('2', 'k2', 'Weekly'), action('3', 'k1', 'Board'), action('4', 'k2', 'Weekly')]);
  expect(groups.map(group => [group.label, group.actions.length])).toEqual([['Board', 1], ['Weekly', 2], ['No series', 1]]);
  expect(forkGroupBySeries([action('1', 'k1', 'Board')]).map(group => group.key)).toEqual(['k1']);
});

test('meetings are filtered by series', () => {
  const meeting = (id: string, series: string | null) =>
    ({ id, title: id, started_at: '2026-12-16T10:00:00Z', people: [], series_id: series, first_line: null, actions_open: 0 }) as unknown as ForkMeetingRow;
  const rows = [meeting('a', 's1'), meeting('b', null), meeting('c', 's2')];
  expect(forkFilterMeetings(rows, { ...FORK_NO_FILTER, series: 's1' }).map(row => row.id)).toEqual(['a']);
  expect(forkFilterMeetings(rows, FORK_NO_FILTER).length).toBe(3);
});
