import { describe, expect, test } from 'bun:test';
import { forkStageLabel } from '../../src/lib/forkStageLabel';

describe('forkStageLabel', () => {
  test('shows plain words for the steps the jobs report', () => {
    expect(forkStageLabel('vad')).toBe('Finding speech');
    expect(forkStageLabel('speakers')).toBe('Separating speakers');
    expect(forkStageLabel('transcribing')).toBe('Transcribing');
  });

  test('shows an unknown step as it came', () => {
    expect(forkStageLabel('something-new')).toBe('something-new');
  });
});
