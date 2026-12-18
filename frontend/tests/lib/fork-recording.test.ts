// FORK: redesign phase 6 (S04) - the recording screen's helpers.
import { describe, expect, test } from 'bun:test';
import {
  forkCallPeople, forkCurrentEvent, forkLiveItems, forkLiveSpeaker, forkMarkLine, forkOrList,
  forkRecordingViewShown, forkWithLine,
} from '../../src/lib/forkRecording';
import type { ForkUpcomingRow } from '../../src/lib/forkUpcoming';

const row = (key: string, start: string, end: string) => ({ key, start, end }) as ForkUpcomingRow;
const quiet = { isRecording: false, idle: true, isStopping: false, isProcessing: false, isSaving: false, transcriptCount: 0 };

describe('forkRecordingViewShown', () => {
  test('Today shows when nothing is being recorded', () => {
    expect(forkRecordingViewShown(quiet)).toBe(false);
  });
  test('the recording screen shows from the start until the meeting is saved', () => {
    expect(forkRecordingViewShown({ ...quiet, isRecording: true })).toBe(true);
    expect(forkRecordingViewShown({ ...quiet, isStopping: true })).toBe(true);
    expect(forkRecordingViewShown({ ...quiet, idle: false, isProcessing: true })).toBe(true);
    expect(forkRecordingViewShown({ ...quiet, idle: false, isSaving: true })).toBe(true);
    expect(forkRecordingViewShown({ ...quiet, transcriptCount: 3 })).toBe(true);
  });
});

describe('forkCurrentEvent (RD-37)', () => {
  const now = new Date('2026-12-18T14:05:00Z');
  test('the event under way is the one', () => {
    const rows = [row('later', '2026-12-18T16:00:00Z', '2026-12-18T16:30:00Z'), row('now', '2026-12-18T14:00:00Z', '2026-12-18T14:30:00Z')];
    expect(forkCurrentEvent(rows, now)?.key).toBe('now');
  });
  test('an event starting within ten minutes counts, a later one does not', () => {
    expect(forkCurrentEvent([row('soon', '2026-12-18T14:14:00Z', '2026-12-18T15:00:00Z')], now)?.key).toBe('soon');
    expect(forkCurrentEvent([row('later', '2026-12-18T14:16:00Z', '2026-12-18T15:00:00Z')], now)).toBeNull();
  });
  test('a finished event does not count', () => {
    expect(forkCurrentEvent([row('done', '2026-12-18T13:00:00Z', '2026-12-18T14:05:00Z')], now)).toBeNull();
  });
  test('with several, the one that started most recently', () => {
    const rows = [row('long', '2026-12-18T09:00:00Z', '2026-12-18T17:00:00Z'), row('call', '2026-12-18T14:00:00Z', '2026-12-18T14:30:00Z')];
    expect(forkCurrentEvent(rows, now)?.key).toBe('call');
  });
});

describe('live transcript', () => {
  test('Me and Them come from the recorder label (RD-38)', () => {
    expect(forkLiveSpeaker('mic')).toBe('Me');
    expect(forkLiveSpeaker('system')).toBe('Them');
    expect(forkLiveSpeaker(undefined)).toBeNull();
    expect(forkLiveSpeaker('Ed')).toBeNull();
  });
  test('markers sit between the lines by recording time', () => {
    const lines = [{ audio_start_time: 5 }, { audio_start_time: 20 }, { audio_start_time: 40 }];
    const kinds = forkLiveItems(lines, [30, 2, 99]).map(item => `${item.kind}@${item.at}`);
    expect(kinds).toEqual(['mark@2', 'line@5', 'line@20', 'mark@30', 'line@40', 'mark@99']);
  });
});

describe('Mark action (RD-40)', () => {
  test('the note line carries the recording time', () => {
    expect(forkMarkLine(680)).toBe('- [ ] Action at 11:20');
    expect(forkMarkLine(3725.4)).toBe('- [ ] Action at 1:02:05');
  });
  test('the line goes on a line of its own at the end', () => {
    expect(forkWithLine('', 'x')).toBe('x');
    expect(forkWithLine('# Pricing\n- point\n\n', 'x')).toBe('# Pricing\n- point\nx');
  });
});

describe('names', () => {
  test('first names under the title', () => {
    expect(forkCallPeople(['Ed Example', 'Ana Sample'])).toBe('Ed, Ana');
    expect(forkCallPeople(['A a', 'B b', 'C c', 'D d', 'E e'])).toBe('A, B, C +2');
    expect(forkCallPeople([])).toBe('');
  });
  test('"Ed or Ana" for the actions column', () => {
    expect(forkOrList(['Ed Example'])).toBe('Ed');
    expect(forkOrList(['Ed Example', 'Ana Sample'])).toBe('Ed or Ana');
    expect(forkOrList(['Ed', 'Ana', 'Kim'])).toBe('Ed, Ana or Kim');
  });
});
