'use client';

// FORK: F12 - Upcoming options in Settings -> Calendar.
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Switch } from '@/components/ui/switch';
import { forkUpcomingGetSettings, forkUpcomingSetSettings, type ForkUpcomingSettings } from '@/lib/forkUpcoming';

export function ForkUpcomingSettings() {
  const [settings, setSettings] = useState<ForkUpcomingSettings | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    forkUpcomingGetSettings()
      .then(setSettings)
      .catch(error => console.error('Could not load the Upcoming settings:', error));
  }, []);

  if (!settings) return null;

  const save = async (hideInternal: boolean) => {
    setSaving(true);
    try {
      setSettings(await forkUpcomingSetSettings({ ...settings, hide_internal: hideInternal }));
    } catch (error) {
      toast.error('Could not save the setting', { description: String(error) });
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="mt-6 rounded-lg border border-border bg-background p-6 shadow-sm">
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0">
          <h3 id="fork-upcoming-internal-title" className="text-base font-semibold text-foreground">
            Leave out internal meetings
          </h3>
          <p id="fork-upcoming-internal-text" className="mt-1 text-sm text-muted-foreground">
            Meetings where everyone is on your own email domain. They are hidden from the Upcoming list on the
            Meetings page.
          </p>
        </div>
        <Switch
          aria-labelledby="fork-upcoming-internal-title"
          aria-describedby="fork-upcoming-internal-text"
          checked={settings.hide_internal}
          disabled={saving}
          onCheckedChange={save}
        />
      </div>
    </div>
  );
}
