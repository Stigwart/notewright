'use client';

// FORK: redesign phase 4 - Settings › Actions: the shortcut for a voice
// action (RD-6). Hold it anywhere on the Mac, speak, release.
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Switch } from '@/components/ui/switch';
import {
  FORK_VOICE_DEFAULT_SHORTCUT,
  forkVoiceGetSettings,
  forkVoiceSetSettings,
  forkVoiceShortcutFrom,
  type ForkVoiceSettings as Settings,
  type ForkVoiceSettingsView,
} from '@/lib/forkVoice';

const focusRing = 'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';
const button = `h-7 rounded-[7px] border border-input bg-card px-3 text-[13px] hover:bg-hover/60 disabled:opacity-50 ${focusRing}`;

export function ForkVoiceSettings() {
  const [view, setView] = useState<ForkVoiceSettingsView | null>(null);
  const [saving, setSaving] = useState(false);
  const [recording, setRecording] = useState(false);

  useEffect(() => {
    forkVoiceGetSettings()
      .then(setView)
      .catch(error => toast.error('Could not load the settings', { description: String(error) }));
  }, []);

  const save = async (settings: Settings) => {
    setSaving(true);
    try {
      setView(await forkVoiceSetSettings(settings));
    } catch (error) {
      toast.error('Could not save the shortcut', { description: String(error) });
    } finally {
      setSaving(false);
    }
  };

  // While choosing: the next key press with Control, Option or Command is the shortcut.
  useEffect(() => {
    if (!recording || !view) return;
    const onKey = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();
      if (event.key === 'Escape') {
        setRecording(false);
        return;
      }
      const shortcut = forkVoiceShortcutFrom(event);
      if (!shortcut) return;
      setRecording(false);
      void save({ ...view.settings, shortcut });
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [recording, view]);

  const settings = view?.settings;
  const on = !!settings?.shortcut_enabled;

  return (
    <div className="flex flex-col gap-6 text-[13px]">
      <div className="flex flex-col gap-1.5">
        <div className="font-semibold">Voice actions</div>
        <p className="m-0 max-w-[620px] leading-[1.5] text-muted-foreground">
          Say an action instead of typing it: &ldquo;Ed to send the deck by Friday&rdquo;. Your words are written down on
          this Mac by the same two models as a meeting, then your summary model picks out the title, owner and date. If
          your summary model is a cloud one, the words (not the audio) are sent to it; with no connection the built-in
          rules are used. The audio is never kept.
        </p>
      </div>

      <div className="grid grid-cols-[220px_minmax(0,1fr)] items-center gap-y-4 border-t border-border pt-[18px]">
        <label htmlFor="fork-voice-shortcut-on">Shortcut from anywhere</label>
        <span className="flex items-center gap-2.5">
          <Switch
            id="fork-voice-shortcut-on"
            checked={on}
            disabled={!settings || saving}
            onCheckedChange={value => settings && void save({ ...settings, shortcut_enabled: value })}
          />
          <span className="text-muted-foreground">
            {on
              ? 'On: works with the Notewright window closed'
              : 'Off: use the mic button or the menu-bar menu'}
          </span>
        </span>

        <span id="fork-voice-shortcut-label">Shortcut</span>
        <span className="flex flex-wrap items-center gap-2.5">
          <kbd
            aria-labelledby="fork-voice-shortcut-label"
            className={`flex h-7 min-w-[92px] items-center justify-center rounded-[7px] border px-3 font-sans text-[13px] ${
              recording ? 'border-primary bg-selection text-primary' : 'border-input bg-panel'
            } ${on ? '' : 'opacity-50'}`}
          >
            {recording ? 'Press the keys…' : (view?.label ?? '')}
          </kbd>
          <button type="button" className={button} disabled={!settings || saving || !on} onClick={() => setRecording(value => !value)}>
            {recording ? 'Cancel' : 'Change…'}
          </button>
          {settings && settings.shortcut !== FORK_VOICE_DEFAULT_SHORTCUT && !recording && (
            <button
              type="button"
              className={button}
              disabled={saving || !on}
              onClick={() => void save({ ...settings, shortcut: FORK_VOICE_DEFAULT_SHORTCUT })}
            >
              Reset to ⌃⌥Space
            </button>
          )}
        </span>

        <span />
        <span className="flex flex-col gap-2">
          {on && view?.registered && !view.error && (
            <span className="text-muted-foreground">
              Hold {view.label}, say the action, and release. A panel shows your words; nothing is added until you
              press Return.
            </span>
          )}
          {recording && (
            <span className="text-muted-foreground">
              Hold Control, Option or Command and press one other key. Esc cancels.
            </span>
          )}
          {on && view?.error && (
            <span role="alert" className="rounded-lg border border-warning-border bg-warning px-3 py-2 text-warning-foreground">
              {view.error}
            </span>
          )}
        </span>
      </div>
    </div>
  );
}
