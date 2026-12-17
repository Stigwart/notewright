// FORK: redesign (RD-13) - Light, Dark or System appearance.
// The choice is kept in localStorage so it can be applied before the first
// paint; `.dark` on <html> switches the colour tokens in globals.css.
import { useEffect, useState } from 'react';

export type ForkAppearance = 'light' | 'dark' | 'system';
export type ForkTheme = 'light' | 'dark';

export const FORK_APPEARANCE_KEY = 'notewright-appearance';
export const FORK_APPEARANCE_EVENT = 'fork-appearance';
const DARK_QUERY = '(prefers-color-scheme: dark)';

/** Anything that is not a known choice counts as System (the default). */
export function forkParseAppearance(value: unknown): ForkAppearance {
  return value === 'light' || value === 'dark' ? value : 'system';
}

export function forkResolveAppearance(appearance: ForkAppearance, systemIsDark: boolean): ForkTheme {
  if (appearance === 'system') return systemIsDark ? 'dark' : 'light';
  return appearance;
}

export function forkLoadAppearance(): ForkAppearance {
  try {
    return forkParseAppearance(window.localStorage.getItem(FORK_APPEARANCE_KEY));
  } catch {
    return 'system';
  }
}

const systemIsDark = () =>
  typeof window !== 'undefined' && !!window.matchMedia && window.matchMedia(DARK_QUERY).matches;

/** Sets `.dark` on <html> and tells the native window which chrome to draw. */
export function forkApplyAppearance(appearance: ForkAppearance): ForkTheme {
  const theme = forkResolveAppearance(appearance, systemIsDark());
  document.documentElement.classList.toggle('dark', theme === 'dark');
  window.dispatchEvent(new CustomEvent(FORK_APPEARANCE_EVENT));
  // null = follow the Mac. Outside Tauri (tests, a plain browser) this fails quietly.
  import('@tauri-apps/api/window')
    .then(({ getCurrentWindow }) => getCurrentWindow().setTheme(appearance === 'system' ? null : appearance))
    .catch(() => {});
  return theme;
}

export function forkSaveAppearance(appearance: ForkAppearance): void {
  try {
    window.localStorage.setItem(FORK_APPEARANCE_KEY, appearance);
  } catch (error) {
    console.error('Could not save the appearance setting:', error);
  }
  forkApplyAppearance(appearance);
}

/** Applies the saved choice and follows the Mac while it is System. */
export function forkWatchAppearance(): () => void {
  forkApplyAppearance(forkLoadAppearance());
  const media = window.matchMedia(DARK_QUERY);
  const onSystem = () => {
    if (forkLoadAppearance() === 'system') forkApplyAppearance('system');
  };
  media.addEventListener('change', onSystem);
  return () => media.removeEventListener('change', onSystem);
}

const currentTheme = (): ForkTheme =>
  typeof document !== 'undefined' && document.documentElement.classList.contains('dark') ? 'dark' : 'light';

/** The theme on screen now, for components that take a theme prop (BlockNote). */
export function useForkTheme(): ForkTheme {
  const [theme, setTheme] = useState<ForkTheme>(currentTheme);
  useEffect(() => {
    const update = () => setTheme(currentTheme());
    update();
    window.addEventListener(FORK_APPEARANCE_EVENT, update);
    return () => window.removeEventListener(FORK_APPEARANCE_EVENT, update);
  }, []);
  return theme;
}

/** Runs in <head> before the first paint, so a dark window never flashes white. */
export const FORK_APPEARANCE_SCRIPT = `(function(){try{var a=localStorage.getItem('${FORK_APPEARANCE_KEY}');var d=a==='dark'||(a!=='light'&&window.matchMedia('${DARK_QUERY}').matches);if(d)document.documentElement.classList.add('dark');}catch(e){}})();`;
