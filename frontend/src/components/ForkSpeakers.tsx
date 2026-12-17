'use client';

// FORK: F8 - "Me vs Them": the label shown on transcript lines, the feed that
// keeps it current, and the settings card.
import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';
import { listen } from '@tauri-apps/api/event';
import { Switch } from '@/components/ui/switch';
import { Input } from '@/components/ui/input';
import { renameForkSpeaker, useForkSpeaker, useForkSpeakerFeed } from '@/lib/forkSpeakers';

/** Mounted once in the app layout. */
export function ForkSpeakerFeed() {
  useForkSpeakerFeed();
  return null;
}

/** "Stuart" / "Them" in front of a transcript line; nothing when unknown. */
export function ForkSpeakerLabel({ id, seconds, text }: { id: string; seconds: number; text: string }) {
  const speaker = useForkSpeaker(id, seconds, text);
  if (!speaker) return null;
  if (speaker.voice) return <ForkRenamableSpeaker name={speaker.name} voice={speaker.voice} />;
  return (
    <span className={`mr-2 text-sm font-semibold ${speaker.me ? 'text-primary' : 'text-success'}`}>
      {speaker.name}
    </span>
  );
}

/** CT-13: "Speaker 2" (or its name): click to name that speaker in this meeting. */
function ForkRenamableSpeaker({
  name,
  voice,
}: {
  name: string;
  voice: { meetingId: string; number: number; named: boolean };
}) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState('');

  const save = async () => {
    setEditing(false);
    const wanted = draft.trim().replace(/\s+/g, ' ');
    if (wanted === (voice.named ? name : '')) return;
    try {
      await renameForkSpeaker(voice.meetingId, voice.number, wanted);
    } catch (error) {
      toast.error('Could not save the name', { description: String(error) });
    }
  };

  if (editing) {
    return (
      <input
        autoFocus
        aria-label={`Name for Speaker ${voice.number}`}
        className="mr-2 h-6 w-36 rounded border border-success px-1 text-sm font-semibold text-success outline-none"
        value={draft}
        maxLength={40}
        placeholder={`Speaker ${voice.number}`}
        onChange={event => setDraft(event.target.value)}
        onBlur={save}
        onKeyDown={event => {
          if (event.key === 'Enter') (event.target as HTMLInputElement).blur();
          if (event.key === 'Escape') setEditing(false);
        }}
      />
    );
  }
  return (
    <button
      type="button"
      title={`Rename Speaker ${voice.number} in this meeting`}
      className="mr-2 rounded text-sm font-semibold text-success underline decoration-dotted underline-offset-2 hover:bg-success/10"
      onClick={() => {
        setDraft(voice.named ? name : '');
        setEditing(true);
      }}
    >
      {name}
    </button>
  );
}

interface SpeakerSettings {
  enabled: boolean;
  my_name: string;
}

export function ForkSpeakerSettings() {
  const [settings, setSettings] = useState<SpeakerSettings | null>(null);
  const [name, setName] = useState('');

  useEffect(() => {
    invoke<SpeakerSettings>('fork_speakers_get_settings')
      .then(loaded => {
        setSettings(loaded);
        setName(loaded.my_name);
      })
      .catch(error => console.error('Could not load speaker settings:', error));
  }, []);

  const save = async (changes: Partial<SpeakerSettings>) => {
    if (!settings) return;
    const previous = settings;
    setSettings({ ...settings, ...changes });
    try {
      const saved = await invoke<SpeakerSettings>('fork_speakers_set_settings', {
        settings: { ...settings, ...changes },
      });
      setSettings(saved);
      setName(saved.my_name);
    } catch (error) {
      setSettings(previous);
      toast.error('Could not save the setting', { description: String(error) });
    }
  };

  if (!settings) return null;
  return (
    <div className="p-4 border rounded-lg">
      <div className="flex items-center justify-between">
        <div className="flex-1 pr-4">
          <div className="font-medium">Label who is speaking (Me vs Them)</div>
          <div className="text-sm text-muted-foreground">
            Transcribes your microphone and the call&apos;s audio separately, so each line says whether you or
            someone else said it. The audio file keeps you on the left channel and them on the right. Works best
            with headphones: on laptop speakers the call leaks into your microphone, and repeated lines are removed
            automatically. Turn off to go back to one mixed transcript without labels. Applies from the next
            recording.
          </div>
        </div>
        <Switch checked={settings.enabled} onCheckedChange={enabled => save({ enabled })} />
      </div>
      <div className="mt-3 flex items-center gap-2 text-sm">
        <span>Show my lines as</span>
        <Input
          className="h-8 w-48"
          value={name}
          maxLength={40}
          placeholder="Me"
          onChange={event => setName(event.target.value)}
          onBlur={() => name !== settings.my_name && save({ my_name: name })}
          onKeyDown={event => event.key === 'Enter' && (event.target as HTMLInputElement).blur()}
        />
      </div>
    </div>
  );
}

interface VoicesView {
  enabled: boolean;
  models: { state: 'ready' | 'downloading' | 'missing' | 'failed'; percent: number; error: string | null; download_mb: number };
}

/** CT-14: the speaker-separation switch in Settings -> Transcription. */
export function ForkSpeakerSeparationSettings() {
  const [view, setView] = useState<VoicesView | null>(null);

  useEffect(() => {
    invoke<VoicesView>('fork_voices_status')
      .then(setView)
      .catch(error => console.error('Could not load the speaker separation setting:', error));
    const unlisten = listen('fork-voices-status', () => {
      invoke<VoicesView>('fork_voices_status').then(setView).catch(() => {});
    });
    return () => {
      unlisten.then(stop => stop());
    };
  }, []);

  if (!view) return null;

  const run = async (command: string, args?: Record<string, unknown>) => {
    try {
      setView(await invoke<VoicesView>(command, args));
    } catch (error) {
      toast.error('Could not save the setting', { description: String(error) });
    }
  };

  const { models } = view;
  return (
    <div className="mb-4 rounded-lg border border-border bg-background p-6 shadow-sm">
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0">
          <h3 id="fork-voices-title" className="text-base font-semibold text-foreground">
            Separate the speakers on a call
          </h3>
          <p className="mt-1 text-sm text-muted-foreground">
            After the meeting, the other side of the call is split into Speaker 1, Speaker 2 and so on. Click a
            speaker&apos;s label in the transcript to give them a name for that meeting. Your own lines stay as they
            are. Also applies to imported audio and “Retranscribe”. Adds a few minutes per hour of meeting.
          </p>
        </div>
        <Switch
          aria-labelledby="fork-voices-title"
          checked={view.enabled}
          onCheckedChange={enabled => run('fork_voices_set_enabled', { enabled })}
        />
      </div>
      {view.enabled && models.state === 'missing' && (
        <div className="mt-3 flex items-center gap-3 text-sm text-warning-foreground">
          <span>Needs a {models.download_mb} MB download before it can run.</span>
          <button
            type="button"
            className="rounded border border-input bg-background px-3 py-1 text-sm font-medium text-foreground hover:bg-panel"
            onClick={() => run('fork_voices_download')}
          >
            Download
          </button>
        </div>
      )}
      {view.enabled && models.state === 'downloading' && (
        <p className="mt-3 text-sm text-muted-foreground">Downloading the speaker models… {models.percent}%</p>
      )}
      {view.enabled && models.state === 'failed' && (
        <div className="mt-3 flex items-center gap-3 text-sm text-destructive">
          <span>The download failed: {models.error}</span>
          <button
            type="button"
            className="rounded border border-input bg-background px-3 py-1 text-sm font-medium text-foreground hover:bg-panel"
            onClick={() => run('fork_voices_download')}
          >
            Try again
          </button>
        </div>
      )}
      {view.enabled && models.state === 'ready' && (
        <p className="mt-3 text-sm text-muted-foreground">Ready. The speaker models are downloaded.</p>
      )}
    </div>
  );
}
