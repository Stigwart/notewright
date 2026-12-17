import { expect, test } from 'bun:test';
import {
  FORK_NO_FILTER, forkActionsBadge, forkFilterMeetings, forkFirstLine, forkGroupByDay, forkInitials, forkLength,
  forkModelLabel, forkNextLabel, forkPeopleIn, forkPeopleText, forkPersonTint, forkStageShown, type ForkMeetingRow,
} from '../../src/lib/forkMeetings';

const row = (over: Partial<ForkMeetingRow>): ForkMeetingRow => ({
  id: 'm', title: '161226 16:02 Pricing sync', started_at: '2026-12-16T16:02:00', duration_seconds: 1920, source: null,
  template_id: null, summary_model: null, people: [], series_id: null, first_line: null, actions_total: 0,
  actions_open: 0, stage: 'done', error: null, ...over,
});
const today = new Date(2026, 11, 17, 9, 0);

test('lengths read in minutes and hours', () => {
  expect(forkLength(null)).toBe('');
  expect(forkLength(20)).toBe('1 min');
  expect(forkLength(1920)).toBe('32 min');
  expect(forkLength(3600)).toBe('1 h');
  expect(forkLength(3900)).toBe('1 h 5 min');
});

test('people show as first names, then a count', () => {
  const people = [{ key: 'a', name: 'Ed Brooks' }, { key: 'b', name: 'Ana Ruiz' }, { key: 'c', name: 'Jon' }];
  expect(forkPeopleText([])).toBe('');
  expect(forkPeopleText(people.slice(0, 2))).toBe('Ed, Ana');
  expect(forkPeopleText(people)).toBe('Ed, Ana +1');
  expect(forkInitials('Ed Brooks')).toBe('EB');
  expect(forkInitials('fay')).toBe('FA');
  expect(forkPersonTint('ed@x.example')).toBe(forkPersonTint(' ED@x.example'));
});

test('the action badge and status wording', () => {
  expect(forkActionsBadge(row({}))).toBeNull();
  expect(forkActionsBadge(row({ actions_total: 4, actions_open: 3 }))).toBe('3 of 4 open');
  expect(forkActionsBadge(row({ actions_total: 2, actions_open: 0 }))).toBe('All 2 done');
  expect(forkStageShown('failed').tone).toBe('danger');
  expect(forkStageShown('summarising').text).toBe('Summarising…');
  expect(forkModelLabel('claude:claude-sonnet')).toBe('claude-sonnet');
  expect(forkModelLabel(null)).toBe('');
});

test('meetings group by the day they started', () => {
  const groups = forkGroupByDay(
    [row({ id: 'a', started_at: '2026-12-17T08:00:00' }), row({ id: 'b' }), row({ id: 'c', started_at: '2026-12-16T09:00:00' })],
    today, 'en-GB',
  );
  expect(groups.map(g => [g.day, g.rows.map(r => r.id).join('')])).toEqual([['Today', 'a'], ['Yesterday', 'bc']]);
});

test('filters combine', () => {
  const rows = [
    row({ id: 'a', actions_total: 1, actions_open: 1, people: [{ key: 'ed', name: 'Ed' }] }),
    row({ id: 'b', title: 'Intro call', started_at: '2026-10-01T10:00:00', first_line: 'Talked about pricing' }),
  ];
  expect(forkFilterMeetings(rows, FORK_NO_FILTER, today).length).toBe(2);
  expect(forkFilterMeetings(rows, { ...FORK_NO_FILTER, openActions: true }, today).map(r => r.id)).toEqual(['a']);
  expect(forkFilterMeetings(rows, { ...FORK_NO_FILTER, person: 'ed' }, today).map(r => r.id)).toEqual(['a']);
  expect(forkFilterMeetings(rows, { ...FORK_NO_FILTER, range: '30' }, today).map(r => r.id)).toEqual(['a']);
  expect(forkFilterMeetings(rows, { ...FORK_NO_FILTER, text: 'PRICING' }, today).map(r => r.id)).toEqual(['a', 'b']);
  expect(forkPeopleIn(rows)).toEqual([{ key: 'ed', name: 'Ed' }]);
});

test('the first line of a summary skips headings and the details section', () => {
  expect(forkFirstLine('## Meeting details\n\n- **Date:** Thu\n\n## Summary\n\nWe agreed **the plan**.')).toBe('We agreed the plan.');
  expect(forkFirstLine('- [ ] Send the [deck](https://x.y)')).toBe('Send the deck');
  expect(forkFirstLine('# Only a heading')).toBeNull();
  expect(forkFirstLine(null)).toBeNull();
});

test('the next-meeting label', () => {
  expect(forkNextLabel('2026-12-17T09:25:00', '2026-12-17T10:00:00', today)).toBe('IN 25 MIN');
  expect(forkNextLabel('2026-12-17T08:50:00', '2026-12-17T09:30:00', today)).toBe('NOW');
  expect(forkNextLabel('2026-12-17T12:00:00', '2026-12-17T12:30:00', today)).toBe('IN 3 H');
  expect(forkNextLabel('2026-12-18T10:00:00', '2026-12-18T10:30:00', today)).toBe('TOMORROW');
  expect(forkNextLabel('2026-12-19T10:00:00', '2026-12-19T10:30:00', today, 'en-GB')).toBe('SATURDAY');
});

test('the first line skips the details list and a bold label', () => {
  const summary = '## Meeting details\n\n- **Date:** Thu 10 Dec\n- **Recorded from:** Zoom\n\n**Summary**\n\nThe team agreed **the plan**.\n\n## Key Decisions\n';
  expect(forkFirstLine(summary)).toBe('The team agreed the plan.');
  expect(forkFirstLine('## Meeting details\n\n- **Date:** x\n')).toBeNull();
  expect(forkFirstLine('## Meeting details\n\n* **Date:** Thu\n\n* **From:** Zoom\n\n**Summary**\n\nWe met.')).toBe('We met.');
});
