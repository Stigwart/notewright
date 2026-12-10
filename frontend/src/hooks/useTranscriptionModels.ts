import { useState, useCallback, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import type { ForkModelsView } from '@/components/ForkTranscriptionModels'; // FORK

export interface ModelOption {
  provider: 'whisper' | 'parakeet' | 'cohere'; // FORK: CT-3
  name: string;
  displayName: string;
  size_mb: number;
}

interface TranscriptModelConfig {
  provider?: string;
  model?: string;
}

/**
 * Custom hook for fetching and managing transcription models (Whisper and Parakeet).
 *
 * This hook centralizes the model fetching logic that was previously duplicated
 * in ImportAudioDialog and RetranscribeDialog components.
 *
 * @param transcriptModelConfig - User's saved model configuration from context
 * @returns Object containing available models, selected model key, loading state, and fetch function
 */
export function useTranscriptionModels(transcriptModelConfig: TranscriptModelConfig | undefined) {
  const [availableModels, setAvailableModels] = useState<ModelOption[]>([]);
  const [selectedModelKey, setSelectedModelKey] = useState<string>('');
  const [loadingModels, setLoadingModels] = useState(false);
  // Track whether the user has manually changed the model selection
  const userSelectedRef = useRef(false);

  // Wrap setSelectedModelKey to track user-initiated changes
  const setSelectedModelKeyWithTracking = useCallback((key: string) => {
    userSelectedRef.current = true;
    setSelectedModelKey(key);
  }, []);

  const fetchModels = useCallback(async () => {
    setLoadingModels(true);
    const allModels: ModelOption[] = [];

    // FORK: CT-8 - the same list as Settings: downloaded models only, and the
    // "After the meeting" model first chosen.
    let configuredMatch: ModelOption | undefined;
    try {
      const view = await invoke<ForkModelsView>('fork_models_list');
      // 'localWhisper' in settings is 'whisper' here (what the batch commands expect).
      const provider = (name: string) => (name === 'localWhisper' ? 'whisper' : name) as ModelOption['provider'];
      allModels.push(
        ...view.models
          .filter((m) => m.installed)
          .map((m) => ({ provider: provider(m.provider), name: m.model, displayName: m.label, size_mb: m.download_mb })),
        ...view.other_installed.map((m) => ({
          provider: provider(m.provider),
          name: m.model,
          displayName: m.provider === 'localWhisper' ? `Whisper ${m.model}` : m.model,
          size_mb: m.size_mb,
        })),
      );
      const chosen = view.after_in_use?.model ?? transcriptModelConfig;
      configuredMatch = allModels.find((m) => m.provider === provider(chosen?.provider ?? '') && m.name === chosen?.model);
    } catch (err) {
      console.error('Failed to fetch transcription models:', err);
    }

    setAvailableModels(allModels);

    // Only set default model if user hasn't manually selected one
    if (!userSelectedRef.current) {
      if (configuredMatch) {
        // Use the configured model if available
        setSelectedModelKey(`${configuredMatch.provider}:${configuredMatch.name}`);
      } else if (allModels.length > 0) {
        // Fall back to first available model
        setSelectedModelKey(`${allModels[0].provider}:${allModels[0].name}`);
      }
    }

    setLoadingModels(false);
  }, [transcriptModelConfig]);

  // Reset user selection tracking (call when dialog opens fresh)
  const resetSelection = useCallback(() => {
    userSelectedRef.current = false;
  }, []);

  return {
    availableModels,
    selectedModelKey,
    setSelectedModelKey: setSelectedModelKeyWithTracking,
    loadingModels,
    fetchModels,
    resetSelection,
  };
}
