'use client';

// FORK: redesign (S15) - Settings › General: Appearance, and whether the
// window opens when a meeting starts.
import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';
import { Switch } from '@/components/ui/switch';
import { forkLoadAppearance, forkSaveAppearance, type ForkAppearance } from '@/lib/forkAppearance';

// The whole auto-record settings object is saved back, so keep fields this screen does not show.
type AutoRecordSettings = { show_window_on_start: boolean } & Record<string, unknown>;

function LightThumb() {
  return (
    <span className="flex h-full w-full bg-[#FFFFFF]">
      <span className="w-[38px] border-r border-[#E5E5EA] bg-[#F1F1F3]" />
      <span className="flex flex-1 flex-col gap-1.5 p-3">
        <span className="h-[7px] w-[70%] rounded-[3px] bg-[#1D1D1F]" />
        <span className="h-[5px] rounded-[3px] bg-[#D2D2D7]" />
        <span className="h-[5px] w-[80%] rounded-[3px] bg-[#D2D2D7]" />
      </span>
    </span>
  );
}

function DarkThumb() {
  return (
    <span className="flex h-full w-full bg-[#1C1C1E]">
      <span className="w-[38px] border-r border-[#38383A] bg-[#242426]" />
      <span className="flex flex-1 flex-col gap-1.5 p-3">
        <span className="h-[7px] w-[70%] rounded-[3px] bg-[#F2F2F7]" />
        <span className="h-[5px] rounded-[3px] bg-[#48484A]" />
        <span className="h-[5px] w-[80%] rounded-[3px] bg-[#48484A]" />
      </span>
    </span>
  );
}

function SystemThumb() {
  return (
    <span className="flex h-full w-full">
      <span className="flex flex-1 flex-col gap-1.5 bg-[#FFFFFF] pl-2.5 pt-3">
        <span className="h-[7px] w-[60%] rounded-[3px] bg-[#1D1D1F]" />
        <span className="h-[5px] w-[80%] rounded-[3px] bg-[#D2D2D7]" />
      </span>
      <span className="flex flex-1 flex-col items-end gap-1.5 bg-[#1C1C1E] pr-2.5 pt-3">
        <span className="h-[7px] w-[60%] rounded-[3px] bg-[#F2F2F7]" />
        <span className="h-[5px] w-[80%] rounded-[3px] bg-[#48484A]" />
      </span>
    </span>
  );
}

const CHOICES: { value: ForkAppearance; label: string; thumb: () => JSX.Element }[] = [
  { value: 'light', label: 'Light', thumb: LightThumb },
  { value: 'dark', label: 'Dark', thumb: DarkThumb },
  { value: 'system', label: 'System', thumb: SystemThumb },
];

export function ForkGeneralSettings() {
  const [appearance, setAppearance] = useState<ForkAppearance>('system');
  useEffect(() => setAppearance(forkLoadAppearance()), []);
  const choose = (value: ForkAppearance) => {
    setAppearance(value);
    forkSaveAppearance(value);
  };

  const [autoRecord, setAutoRecord] = useState<AutoRecordSettings | null>(null);
  const [saving, setSaving] = useState(false);
  useEffect(() => {
    invoke<AutoRecordSettings>('fork_autorecord_get_settings')
      .then(setAutoRecord)
      .catch(error => toast.error('Could not load the settings', { description: String(error) }));
  }, []);
  const setOpenOnStart = async (value: boolean) => {
    if (!autoRecord) return;
    const previous = autoRecord;
    setAutoRecord({ ...autoRecord, show_window_on_start: value });
    setSaving(true);
    try {
      setAutoRecord(
        await invoke<AutoRecordSettings>('fork_autorecord_set_settings', {
          settings: { ...autoRecord, show_window_on_start: value },
        }),
      );
    } catch (error) {
      setAutoRecord(previous);
      toast.error('Could not save the setting', { description: String(error) });
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="flex flex-col gap-6 text-[13px]">
      <div className="flex flex-col gap-3">
        <div className="font-semibold" id="fork-appearance-label">Appearance</div>
        <div role="radiogroup" aria-labelledby="fork-appearance-label" className="flex flex-wrap gap-[18px]">
          {CHOICES.map(choice => {
            const on = appearance === choice.value;
            const Thumb = choice.thumb;
            return (
              <label key={choice.value} className="flex cursor-pointer flex-col items-center gap-2">
                <span
                  className={`block h-24 w-[150px] overflow-hidden rounded-[10px] ${on ? 'border-[3px] border-primary' : 'border border-input'}`}
                >
                  <Thumb />
                </span>
                <span className={`flex items-center gap-1.5 ${on ? 'font-semibold' : ''}`}>
                  <input
                    type="radio"
                    name="fork-appearance"
                    className="m-0 accent-[rgb(var(--primary))]"
                    checked={on}
                    onChange={() => choose(choice.value)}
                  />
                  {choice.label}
                </span>
              </label>
            );
          })}
        </div>
        <div className="text-muted-foreground">System follows your Mac&apos;s Light, Dark or Auto setting.</div>
      </div>

      <div className="grid grid-cols-[220px_minmax(0,1fr)] items-center gap-y-4 border-t border-border pt-[18px]">
        <label htmlFor="fork-open-on-start">Open Notewright when a meeting starts</label>
        <span className="flex items-center gap-2.5">
          <Switch
            id="fork-open-on-start"
            checked={!!autoRecord?.show_window_on_start}
            disabled={!autoRecord || saving}
            onCheckedChange={setOpenOnStart}
          />
          <span className="text-muted-foreground">
            {autoRecord?.show_window_on_start
              ? 'On: the window comes forward when an auto-recording starts'
              : 'Off: auto-record runs quietly from the menu bar'}
          </span>
        </span>
      </div>
    </div>
  );
}
