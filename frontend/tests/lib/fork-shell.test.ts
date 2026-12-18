import { expect, test } from 'bun:test';
import { forkNavKey, forkNextMeeting, forkToolbarInfo } from '../../src/lib/forkShell';

const row = (title: string, start: string, end: string) => ({
  key: `a|${title}`, title, start, end, attendee_count: 1, met_before: false, no_record: false, conference_url: null, series_key: null, attendee_keys: [],
});

test('the sidebar highlights the section a page belongs to', () => {
  expect(forkNavKey('/')).toBe('today');
  expect(forkNavKey('/upcoming/')).toBe('today');
  expect(forkNavKey('/meetings')).toBe('meetings');
  expect(forkNavKey('/meeting-details')).toBe('meetings');
  expect(forkNavKey('/actions')).toBe('actions');
  expect(forkNavKey('/people')).toBe('people');
  expect(forkNavKey('/settings')).toBe('settings');
  expect(forkNavKey('/feedback')).toBe('none');
  expect(forkNavKey(null)).toBe('today');
});

test('top-level pages have no back arrow; pages inside them do', () => {
  expect(forkToolbarInfo('/')).toEqual({ title: 'Today', back: null });
  expect(forkToolbarInfo('/', { recording: true }).title).toBe('Recording');
  expect(forkToolbarInfo('/meetings')).toEqual({ title: 'All meetings', back: null });
  expect(forkToolbarInfo('/meeting-details', { meetingTitle: ' Weekly sync ' })).toEqual({ title: 'Weekly sync', back: '/meetings' });
  expect(forkToolbarInfo('/meeting-details').title).toBe('Meeting');
  expect(forkToolbarInfo('/people')).toEqual({ title: 'People', back: null });
  expect(forkToolbarInfo('/people', { personOpen: true })).toEqual({ title: 'Person', back: '/people' });
  expect(forkToolbarInfo('/settings')).toEqual({ title: 'Settings', back: '/' });
  expect(forkToolbarInfo('/series')).toEqual({ title: 'Series', back: null });
  expect(forkNavKey('/series')).toBe('series');
  expect(forkToolbarInfo('/upcoming').back).toBe('/');
});

test('the next meeting is the first one that has not ended', () => {
  const now = new Date('2026-12-17T10:10:00Z');
  const rows = [
    row('Over', '2026-12-17T09:00:00Z', '2026-12-17T09:30:00Z'),
    row('Running', '2026-12-17T10:00:00Z', '2026-12-17T10:30:00Z'),
    row('Later', '2026-12-17T12:00:00Z', '2026-12-17T12:30:00Z'),
  ];
  expect(forkNextMeeting(rows, now)?.title).toBe('Running');
  expect(forkNextMeeting(rows.slice(0, 1), now)).toBeNull();
  expect(forkNextMeeting([], now)).toBeNull();
});
