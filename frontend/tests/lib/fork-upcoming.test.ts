import { expect, test } from 'bun:test';
import {
  forkCapList,
  forkDuration,
  forkFilterPeople,
  forkTodayOnly,
  forkIsHttpsUrl,
  forkRememberConnected,
  forkWasDisconnected,
  forkOpenExternal,
  forkMetText,
  forkPeopleCount,
  forkPersonLabel,
  forkReasonLabel,
  forkStaleNote,
  forkTimeRange,
  forkUpcomingDayLabel,
  forkUpcomingHref,
  type ForkPersonRow,
  type ForkUpcomingRow,
} from '../../src/lib/forkUpcoming';

const TODAY = new Date(2026, 11, 6, 15, 30); // Sunday 6 December 2026, afternoon

function row(key: string, start: Date, minutes = 30): ForkUpcomingRow {
  return {
    key,
    title: key,
    start: start.toISOString(),
    end: new Date(start.getTime() + minutes * 60_000).toISOString(),
    attendee_count: 1,
    met_before: false,
    no_record: false,
    conference_url: null,
  };
}

test('days are labelled today, tomorrow, then weekday and date', () => {
  expect(forkUpcomingDayLabel(new Date(2026, 11, 6, 23, 0), TODAY, 'en-GB')).toBe('Today');
  expect(forkUpcomingDayLabel(new Date(2026, 11, 7, 0, 30), TODAY, 'en-GB')).toBe('Tomorrow');
  expect(forkUpcomingDayLabel(new Date(2026, 11, 9, 10, 0), TODAY, 'en-GB')).toBe('Wednesday 9 December');
  // Another year: the year is added (punctuation is the locale's).
  const nextYear = forkUpcomingDayLabel(new Date(2027, 0, 2, 10, 0), TODAY, 'en-GB');
  expect(nextYear).toContain('Saturday');
  expect(nextYear).toContain('2 January 2027');
});

test('the Meetings page lists today only, with a meeting already in progress', () => {
  const now = new Date(2026, 10, 30, 12, 0); // Monday 30 November
  const rows = [
    row('four days ago', new Date(2026, 10, 26, 10, 0)),
    row('ended yesterday', new Date(2026, 10, 29, 23, 0)),
    row('in progress', new Date(2026, 10, 29, 23, 30), 13 * 60),
    row('ended this morning', new Date(2026, 10, 30, 9, 0)),
    row('a', new Date(2026, 10, 30, 13, 0)),
    row('late', new Date(2026, 10, 30, 23, 59)),
    row('tomorrow', new Date(2026, 11, 1, 0, 0)),
    row('later', new Date(2026, 11, 2, 9, 0)),
  ];
  expect(forkTodayOnly(rows, now).map(r => r.key)).toEqual(['in progress', 'a', 'late']);
  expect(forkTodayOnly(rows.slice(-2), now)).toEqual([]);
});

test('time ranges use local 24-hour times', () => {
  const start = new Date(2026, 11, 7, 9, 5);
  const end = new Date(2026, 11, 7, 14, 30);
  expect(forkTimeRange(start.toISOString(), end.toISOString())).toBe('09:05–14:30');
  const late = new Date(2026, 11, 7, 23, 30);
  const early = new Date(2026, 11, 8, 0, 15);
  expect(forkTimeRange(late.toISOString(), early.toISOString())).toBe('23:30–00:15');
});

test('durations read naturally', () => {
  expect(forkDuration(0)).toBe('0 min');
  expect(forkDuration(45)).toBe('45 min');
  expect(forkDuration(60)).toBe('1 hour');
  expect(forkDuration(90)).toBe('1 hour 30 min');
  expect(forkDuration(120)).toBe('2 hours');
  expect(forkDuration(-5)).toBe('0 min');
});

test('"met N times" wording for none, one and many', () => {
  expect(forkMetText(0, null)).toBe('First meeting');
  expect(forkMetText(1, '2026-12-04T10:00:00Z', 'en-GB')).toBe('Met once, last on 4 Dec 2026');
  expect(forkMetText(3, '2026-12-04T10:00:00Z', 'en-GB')).toBe('Met 3 times, last on 4 Dec 2026');
  expect(forkMetText(2, null)).toBe('Met 2 times');
});

test('attendee counts, capped lists and labels', () => {
  expect(forkPeopleCount(0)).toBe('Just me');
  expect(forkPeopleCount(1)).toBe('1 person');
  expect(forkPeopleCount(12)).toBe('12 people');
  const many = Array.from({ length: 250 }, (_, i) => i);
  expect(forkCapList(many).shown.length).toBe(30);
  expect(forkCapList(many).more).toBe(220);
  expect(forkCapList([1, 2]).more).toBe(0);
  expect(forkPersonLabel({ key: 'ed@x.com', name: ' ', email: 'ed@x.com' })).toBe('ed@x.com');
  expect(forkPersonLabel({ key: 'name:room 4', name: null, email: null })).toBe('room 4');
  expect(forkReasonLabel('similar title')).toBe('Similar title');
});

test('people are filtered by name or email', () => {
  const people: ForkPersonRow[] = [
    { key: 'ed@client.com', name: 'Ed Jones', email: 'ed@client.com', meetings: 2, last_met: '2026-12-04T10:00:00Z' },
    { key: 'name:room 4', name: 'Room 4', email: null, meetings: 1, last_met: '2026-12-01T10:00:00Z' },
  ];
  expect(forkFilterPeople(people, 'JONES').map(p => p.key)).toEqual(['ed@client.com']);
  expect(forkFilterPeople(people, 'client.com').map(p => p.key)).toEqual(['ed@client.com']);
  expect(forkFilterPeople(people, ' room').map(p => p.key)).toEqual(['name:room 4']);
  expect(forkFilterPeople(people, '').length).toBe(2);
});

test('the stale note and links', () => {
  const fetched = new Date(2026, 11, 6, 14, 5).toISOString();
  expect(forkStaleNote(fetched, TODAY)).toBe('Showing your calendar as of 14:05 – it may be out of date.');
  expect(forkStaleNote(null)).toBe('Your calendar could not be read just now.');
  expect(forkUpcomingHref('me@acme.com|abc_1')).toBe('/upcoming?key=me%40acme.com%7Cabc_1');
});

test('only https links are opened', async () => {
  expect(forkIsHttpsUrl('https://meet.google.com/abc-defg-hij')).toBe(true);
  expect(forkIsHttpsUrl('https://us02web.zoom.us/j/1')).toBe(true);
  expect(forkIsHttpsUrl('http://zoom.us/j/1')).toBe(false);
  expect(forkIsHttpsUrl('javascript:alert(1)')).toBe(false);
  expect(forkIsHttpsUrl('JAVASCRIPT:alert(1)//https://zoom.us')).toBe(false);
  expect(forkIsHttpsUrl(' https://zoom.us/j/1')).toBe(false);
  expect(forkIsHttpsUrl('file:///etc/passwd')).toBe(false);
  expect(forkIsHttpsUrl('https://user:pw@evil.example/')).toBe(false);
  expect(forkIsHttpsUrl('')).toBe(false);
  expect(forkIsHttpsUrl('not a url')).toBe(false);
  await expect(forkOpenExternal('javascript:alert(1)')).rejects.toThrow('Only https links can be opened.');
});

test('the stale note gives the day when the calendar was not read today', () => {
  const now = new Date(2026, 11, 6, 9, 0);
  const today = new Date(2026, 11, 6, 8, 5).toISOString();
  expect(forkStaleNote(today, now, 'en-GB')).toBe('Showing your calendar as of 08:05 – it may be out of date.');
  const yesterday = new Date(2026, 11, 5, 14, 5).toISOString();
  expect(forkStaleNote(yesterday, now, 'en-GB')).toBe(
    'Showing your calendar as of yesterday 14:05 – it may be out of date.',
  );
  const older = new Date(2026, 11, 3, 14, 5).toISOString();
  expect(forkStaleNote(older, now, 'en-GB')).toBe('Showing your calendar as of Thu 3 Dec, 14:05 – it may be out of date.');
  expect(forkStaleNote(null, now)).toBe('Your calendar could not be read just now.');
});

test('the last "not connected" answer is remembered, so no placeholder shows', () => {
  const store = new Map<string, string>();
  const storage = {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => void store.set(k, v),
  };
  expect(forkWasDisconnected(storage)).toBe(false);
  forkRememberConnected(false, storage);
  expect(forkWasDisconnected(storage)).toBe(true);
  forkRememberConnected(true, storage);
  expect(forkWasDisconnected(storage)).toBe(false);
  // No storage, or storage that throws: show the placeholder as before.
  expect(forkWasDisconnected(null)).toBe(false);
  const broken = {
    getItem: () => {
      throw new Error('denied');
    },
    setItem: () => {
      throw new Error('denied');
    },
  };
  expect(forkWasDisconnected(broken)).toBe(false);
  forkRememberConnected(false, broken);
});
