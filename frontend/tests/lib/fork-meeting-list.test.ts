import { expect, test } from 'bun:test';
import { forkListMeeting } from '../../src/lib/forkMeetingList';

test('the date prefix is split from the name', () => {
  const meeting = forkListMeeting({ id: 'a', title: '031226 23:59 Budget review' });
  expect(meeting.name).toBe('Budget review');
  expect(meeting.time).toBe('23:59');
  expect(meeting.day?.getFullYear()).toBe(2026);
  expect(meeting.day?.getMonth()).toBe(11);
  expect(meeting.day?.getDate()).toBe(3);
});

test('titles without a valid date prefix are left alone', () => {
  expect(forkListMeeting({ id: 'a', title: 'Imported call' }).time).toBeNull();
  expect(forkListMeeting({ id: 'a', title: '321326 10:00 Odd' }).day).toBeNull();
});
