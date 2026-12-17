'use client';

// FORK: two-pass transcription - the switch in Settings -> Transcription.
import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';
import { Switch } from '@/components/ui/switch';

interface SettingsView {
  enabled: boolean;
}

export function ForkFinalTranscriptSettings() {
  const [view, setView] = useState<SettingsView | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    invoke<SettingsView>('fork_final_transcript_get_settings')
      .then(setView)
      .catch(error => console.error('Could not load the two-pass setting:', error));
  }, []);

  if (!view) return null;

  const save = async (enabled: boolean) => {
    setSaving(true);
    try {
      setView(await invoke<SettingsView>('fork_final_transcript_set_enabled', { enabled }));
    } catch (error) {
      toast.error('Could not save the setting', { description: String(error) });
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="mb-4 rounded-lg border border-border bg-background p-6 shadow-sm">
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0">
          <h3 id="fork-two-pass-title" className="text-base font-semibold text-foreground">
            Final transcript after the meeting
          </h3>
          <p className="mt-1 text-sm text-muted-foreground">
            While you record, the “During the meeting” model writes the transcript as people speak.
            When the meeting ends, the “After the meeting” model writes the final transcript from the
            saved audio, and the summary is written from that. Applies to recordings of 20 seconds or
            more.
          </p>
        </div>
        <Switch
          aria-labelledby="fork-two-pass-title"
          checked={view.enabled}
          disabled={saving}
          onCheckedChange={save}
        />
      </div>
      {!view.enabled && (
        <p className="mt-3 text-sm text-muted-foreground">
          Off: the transcript is written once, by the “During the meeting” model.
        </p>
      )}
    </div>
  );
}
