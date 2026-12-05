'use client';

// FORK: two-pass transcription - the switch in Settings -> Transcription.
import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';
import { Switch } from '@/components/ui/switch';

interface SettingsView {
  enabled: boolean;
  live_model_ready: boolean;
  live_model: string;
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
    <div className="mb-4 rounded-lg border border-gray-200 bg-white p-6 shadow-sm">
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0">
          <h3 id="fork-two-pass-title" className="text-base font-semibold text-gray-900">
            Final transcript after the meeting
          </h3>
          <p className="mt-1 text-sm text-gray-600">
            While you record, a fast model writes the transcript as people speak. When the meeting
            ends, the model chosen below writes the final transcript from the saved audio, and the
            summary is written from that. Applies to recordings of 20 seconds or more.
          </p>
        </div>
        <Switch
          aria-labelledby="fork-two-pass-title"
          checked={view.enabled}
          disabled={saving}
          onCheckedChange={save}
        />
      </div>
      {view.enabled && !view.live_model_ready && (
        <p className="mt-3 rounded-md bg-amber-50 px-3 py-2 text-sm text-amber-900">
          The fast live model (Parakeet) is not downloaded, so the model chosen below is used while
          recording as well. Download Parakeet below to speed up the live transcript.
        </p>
      )}
      {!view.enabled && (
        <p className="mt-3 text-sm text-gray-600">
          Off: the model chosen below is used while recording and the transcript is written once.
        </p>
      )}
    </div>
  );
}
