import { describe, expect, test } from 'bun:test';
import { forkParseAppearance, forkResolveAppearance } from '../../src/lib/forkAppearance';

describe('appearance setting', () => {
  test('unknown or missing values mean System', () => {
    expect(forkParseAppearance(null)).toBe('system');
    expect(forkParseAppearance('')).toBe('system');
    expect(forkParseAppearance('sepia')).toBe('system');
    expect(forkParseAppearance('system')).toBe('system');
  });

  test('Light and Dark are kept', () => {
    expect(forkParseAppearance('light')).toBe('light');
    expect(forkParseAppearance('dark')).toBe('dark');
  });

  test('System follows the Mac; Light and Dark ignore it', () => {
    expect(forkResolveAppearance('system', true)).toBe('dark');
    expect(forkResolveAppearance('system', false)).toBe('light');
    expect(forkResolveAppearance('light', true)).toBe('light');
    expect(forkResolveAppearance('dark', false)).toBe('dark');
  });
});
