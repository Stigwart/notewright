'use client';

// FORK: CT-8 to CT-12 - one list of transcription models, grouped Small and
// Large, with a picker for the live transcript and one for the final one.
import React, { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Label } from '@/components/ui/label';
import { Progress } from '@/components/ui/progress';
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectLabel,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';

export interface ModelRef {
  provider: string;
  model: string;
}

export interface ForkModelView extends ModelRef {
  label: string;
  group: 'small' | 'large';
  download_mb: number;
  uses_gb: number;
  min_ram_gb: number;
  blurb: string;
  installed: boolean;
  download_progress: number | null;
  fits: boolean;
  recommended_live: boolean;
  recommended_after: boolean;
}

interface InUse {
  model: ModelRef;
  label: string;
  instead_of: string | null;
}

export interface ForkModelsView {
  ram_gb: number;
  models: ForkModelView[];
  other_installed: { provider: string; model: string; size_mb: number }[];
  live: ModelRef | null;
  after: ModelRef | null;
  live_in_use: InUse | null;
  after_in_use: InUse | null;
  two_passes: boolean;
  live_ready: boolean;
  switch_offer: boolean;
}

const key = (m: ModelRef) => `${m.provider}:${m.model}`;
const unkey = (k: string): ModelRef => {
  const at = k.indexOf(':');
  return { provider: k.slice(0, at), model: k.slice(at + 1) };
};
export const sizeLabel = (mb: number) => (mb >= 1000 ? `${(mb / 1024).toFixed(1)} GB` : `${mb} MB`);
const olderLabel = (m: ModelRef) => (m.provider === 'localWhisper' ? `Whisper ${m.model}` : m.model);

// Each engine reports its downloads through its own events.
const ENGINES: Record<string, { download: string; cancel: string; events: string }> = {
  cohere: { download: 'fork_cohere_download_model', cancel: 'fork_cohere_cancel_download', events: 'fork-cohere-download' },
  parakeet: { download: 'parakeet_download_model', cancel: 'parakeet_cancel_download', events: 'parakeet-model-download' },
  localWhisper: { download: 'whisper_download_model', cancel: 'whisper_cancel_download', events: 'model-download' },
};

interface Props {
  /** Called when the "After the meeting" choice changes, to keep the rest of the app in step. */
  onAfterChange?: (model: ModelRef) => void;
}

export function ForkTranscriptionModels({ onAfterChange }: Props) {
  const [view, setView] = useState<ForkModelsView | null>(null);
  const [progress, setProgress] = useState<Record<string, number>>({});
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const refresh = useCallback(() => {
    invoke<ForkModelsView>('fork_models_list')
      .then(setView)
      .catch(error => console.error('Could not load the transcription models:', error));
  }, []);

  useEffect(() => {
    refresh();
    const done = (provider: string, model: string) => {
      setProgress(prev => {
        const next = { ...prev };
        delete next[key({ provider, model })];
        return next;
      });
      refresh();
    };
    const unlisten = Object.entries(ENGINES).flatMap(([provider, engine]) => [
      listen<{ modelName: string; progress: number; status?: string }>(`${engine.events}-progress`, event => {
        const { modelName, progress: percent, status } = event.payload;
        if (status === 'cancelled') return done(provider, modelName);
        setProgress(prev => ({ ...prev, [key({ provider, model: modelName })]: Math.min(99, Math.round(percent)) }));
      }),
      listen<{ modelName: string }>(`${engine.events}-complete`, event => done(provider, event.payload.modelName)),
      listen<{ modelName: string; error: string; cancelled?: boolean }>(`${engine.events}-error`, event => {
        done(provider, event.payload.modelName);
        if (!event.payload.cancelled) {
          toast.error('Download failed', { description: event.payload.error, duration: 15000 });
        }
      }),
    ]);
    return () => {
      unlisten.forEach(promise => promise.then(fn => fn()));
    };
  }, [refresh]);

  if (!view) return null;

  const run = async (command: string, args: Record<string, unknown>, failed: string) => {
    setBusy(true);
    try {
      const next = await invoke<ForkModelsView>(command, args);
      setView(next);
      return next;
    } catch (error) {
      toast.error(failed, { description: String(error) });
      return null;
    } finally {
      setBusy(false);
    }
  };

  const setLive = (k: string) => run('fork_models_set_live', { ...unkey(k) }, 'Could not save the model');
  const setAfter = async (k: string) => {
    const next = await run('fork_models_set_after', { ...unkey(k) }, 'Could not save the model');
    if (next?.after) onAfterChange?.(next.after);
  };
  const answerOffer = async (accept: boolean) => {
    const next = await run('fork_models_answer_switch_offer', { accept }, 'Could not switch models');
    if (accept && next?.after) onAfterChange?.(next.after);
  };

  const download = async (m: ModelRef) => {
    setProgress(prev => ({ ...prev, [key(m)]: 0 }));
    try {
      await invoke(ENGINES[m.provider].download, { modelName: m.model });
    } catch (error) {
      // Whisper and Parakeet also report the failure as an event.
      console.error('Download failed:', error);
      refresh();
    }
  };
  const cancel = (m: ModelRef) =>
    invoke(ENGINES[m.provider].cancel, { modelName: m.model }).catch(error =>
      toast.error('Could not cancel the download', { description: String(error) }),
    );
  const remove = async (m: ModelRef) => {
    setConfirmDelete(null);
    await run('fork_models_delete', { ...m }, 'Could not delete the model');
  };

  const percentOf = (m: ForkModelView) => progress[key(m)] ?? m.download_progress;
  const liveEntry = view.live && view.models.find(m => key(m) === key(view.live!));
  const recommended = view.models.filter(m => m.recommended_live || m.recommended_after);
  const offerDownloadMb = recommended.filter(m => !m.installed).reduce((sum, m) => sum + m.download_mb, 0);

  const picker = (id: string, value: ModelRef | null, onChange: (k: string) => void) => (
    <Select value={value ? key(value) : undefined} onValueChange={onChange} disabled={busy}>
      <SelectTrigger id={id} className="focus:ring-1 focus:ring-ring focus:border-primary">
        <SelectValue placeholder="Choose a model" />
      </SelectTrigger>
      <SelectContent>
        {(['small', 'large'] as const).map(group => (
          <SelectGroup key={group}>
            <SelectLabel>{group === 'small' ? 'Small' : 'Large'}</SelectLabel>
            {view.models
              .filter(m => m.group === group)
              .map(m => (
                <SelectItem key={key(m)} value={key(m)} disabled={!m.installed && key(m) !== (value && key(value))}>
                  {m.label}
                  {!m.installed && ' (not downloaded)'}
                </SelectItem>
              ))}
          </SelectGroup>
        ))}
        {view.other_installed.length > 0 && (
          <SelectGroup>
            <SelectLabel>Older</SelectLabel>
            {view.other_installed.map(m => (
              <SelectItem key={key(m)} value={key(m)}>
                {olderLabel(m)}
              </SelectItem>
            ))}
          </SelectGroup>
        )}
      </SelectContent>
    </Select>
  );

  const standIn = (use: InUse | null) =>
    use?.instead_of && (
      <p className="mt-2 rounded-md bg-warning px-3 py-2 text-sm text-warning-foreground">
        {use.instead_of} is not downloaded, so {use.label} is used for now. Download it below.
      </p>
    );

  const deleteButton = (m: ModelRef) =>
    confirmDelete === key(m) ? (
      <div className="flex gap-2">
        <Button size="sm" variant="destructive" disabled={busy} onClick={() => remove(m)}>
          Delete file
        </Button>
        <Button size="sm" variant="outline" onClick={() => setConfirmDelete(null)}>
          Keep
        </Button>
      </div>
    ) : (
      <Button size="sm" variant="ghost" className="text-muted-foreground" onClick={() => setConfirmDelete(key(m))}>
        Delete
      </Button>
    );

  return (
    <div className="space-y-4 pb-6">
      {view.switch_offer && (
        <div className="rounded-lg border border-primary/30 bg-selection p-4" role="region" aria-label="Better models are available">
          <h3 className="text-base font-semibold text-foreground">Better models are available</h3>
          <p className="mt-1 text-sm text-foreground">
            For this Mac ({view.ram_gb} GB of memory) Notewright recommends{' '}
            {view.models.find(m => m.recommended_live)?.label} during the meeting and{' '}
            {view.models.find(m => m.recommended_after)?.label} after it.
            {offerDownloadMb > 0
              ? ` That is a ${sizeLabel(offerDownloadMb)} download. Your current models keep working until it has finished.`
              : ' Both are already downloaded.'}
          </p>
          <div className="mt-3 flex gap-2">
            <Button size="sm" disabled={busy} onClick={() => answerOffer(true)}>
              {offerDownloadMb > 0 ? 'Download and switch' : 'Switch'}
            </Button>
            <Button size="sm" variant="outline" disabled={busy} onClick={() => answerOffer(false)}>
              Keep my current models
            </Button>
          </div>
        </div>
      )}

      <div className="rounded-lg border border-border bg-background p-6 shadow-sm">
        <div className="grid gap-6 md:grid-cols-2">
          <div>
            <Label htmlFor="fork-model-live" className="text-sm font-medium text-foreground">
              During the meeting
            </Label>
            <p className="mb-2 mt-1 text-sm text-muted-foreground">Writes the live transcript as people speak.</p>
            {picker('fork-model-live', view.live, setLive)}
            {standIn(view.live_in_use)}
            {liveEntry && liveEntry.group === 'large' && (
              <p className="mt-2 rounded-md bg-warning px-3 py-2 text-sm text-warning-foreground">
                A large model runs all through the meeting: it uses about {liveEntry.uses_gb} GB of memory and more
                battery than a small one.
              </p>
            )}
          </div>
          <div>
            <Label htmlFor="fork-model-after" className="text-sm font-medium text-foreground">
              After the meeting
            </Label>
            <p className="mb-2 mt-1 text-sm text-muted-foreground">
              Writes the final transcript from the saved audio. Also used for imported audio and “Retranscribe”.
            </p>
            {picker('fork-model-after', view.after, setAfter)}
            {standIn(view.after_in_use)}
            {!view.two_passes && (
              <p className="mt-2 text-sm text-muted-foreground">
                The final transcript is switched off above, so this model is used for imports and “Retranscribe” only.
              </p>
            )}
          </div>
        </div>
      </div>

      {(['small', 'large'] as const).map(group => (
        <div key={group} className="rounded-lg border border-border bg-background p-6 shadow-sm">
          <h3 className="text-base font-semibold text-foreground">{group === 'small' ? 'Small models' : 'Large models'}</h3>
          <p className="mt-1 text-sm text-muted-foreground">
            {group === 'small'
              ? 'Light enough to run all through a meeting.'
              : 'The most accurate. Meant for the pass after the meeting.'}
          </p>
          <ul className="mt-3 divide-y divide-border">
            {view.models
              .filter(m => m.group === group)
              .map(m => {
                const percent = percentOf(m);
                const downloading = percent !== null && percent !== undefined && !m.installed;
                return (
                  <li key={key(m)} className="flex flex-wrap items-start justify-between gap-3 py-3" data-model={key(m)}>
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-sm font-medium text-foreground">{m.label}</span>
                        {(m.recommended_live || m.recommended_after) && (
                          <span className="rounded-full bg-selection px-2 py-0.5 text-xs font-medium text-primary">
                            Recommended for this Mac
                          </span>
                        )}
                        {m.installed && (
                          <span className="rounded-full bg-success/10 px-2 py-0.5 text-xs font-medium text-success">
                            Downloaded
                          </span>
                        )}
                      </div>
                      <p className="mt-1 text-sm text-muted-foreground">{m.blurb}</p>
                      <p className="mt-1 text-xs text-muted-foreground">
                        {sizeLabel(m.download_mb)} download · uses about {m.uses_gb} GB of memory
                        {!m.fits && ` · meant for Macs with ${m.min_ram_gb} GB or more (this Mac has ${view.ram_gb} GB)`}
                      </p>
                      {downloading && (
                        <div className="mt-2 flex items-center gap-3">
                          <Progress value={percent} className="h-2 flex-1" aria-label={`Downloading ${m.label}`} />
                          <span className="w-10 text-right text-xs text-muted-foreground">{percent}%</span>
                        </div>
                      )}
                    </div>
                    <div className="shrink-0">
                      {downloading ? (
                        <Button size="sm" variant="outline" onClick={() => cancel(m)}>
                          Cancel
                        </Button>
                      ) : m.installed ? (
                        deleteButton(m)
                      ) : (
                        <Button size="sm" variant="outline" onClick={() => download(m)}>
                          Download
                        </Button>
                      )}
                    </div>
                  </li>
                );
              })}
          </ul>
        </div>
      ))}

      {view.other_installed.length > 0 && (
        <div className="rounded-lg border border-border bg-background p-6 shadow-sm">
          <h3 className="text-base font-semibold text-foreground">Older models on this Mac</h3>
          <p className="mt-1 text-sm text-muted-foreground">
            No longer offered for download. They still work if chosen above; delete them to free the space.
          </p>
          <ul className="mt-3 divide-y divide-border">
            {view.other_installed.map(m => (
              <li key={key(m)} className="flex items-center justify-between gap-3 py-3">
                <span className="text-sm text-foreground">
                  {olderLabel(m)} <span className="text-xs text-muted-foreground">· {sizeLabel(m.size_mb)}</span>
                </span>
                {deleteButton(m)}
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
