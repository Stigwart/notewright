import { ForkTranscriptionModels } from './ForkTranscriptionModels'; // FORK: CT-8 to CT-12


export interface TranscriptModelProps {
    provider: 'localWhisper' | 'parakeet' | 'cohere' | 'deepgram' | 'elevenLabs' | 'groq' | 'openai';
    model: string;
    apiKey?: string | null;
}

export interface TranscriptSettingsProps {
    transcriptModelConfig: TranscriptModelProps;
    setTranscriptModelConfig: (config: TranscriptModelProps) => void;
    onModelSelect?: () => void;
}

// FORK: CT-8 to CT-12 - upstream's provider drop-down, per-engine model
// managers and (unused) cloud API key field are replaced by one model list.
export function TranscriptSettings({ transcriptModelConfig, setTranscriptModelConfig }: TranscriptSettingsProps) {
    return (
        <ForkTranscriptionModels
            onAfterChange={({ provider, model }) =>
                setTranscriptModelConfig({
                    ...transcriptModelConfig,
                    provider: provider as TranscriptModelProps['provider'],
                    model,
                })
            }
        />
    );
}
