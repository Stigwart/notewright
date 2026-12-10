// FORK: plain words for the step names the import and re-transcribe jobs
// report (the app's own names, such as "vad", were shown as they are).
const LABELS: Record<string, string> = {
  copying: 'Copying the file',
  decoding: 'Reading the audio',
  resampling: 'Preparing the audio',
  vad: 'Finding speech',
  speakers: 'Separating speakers',
  transcribing: 'Transcribing',
  saving: 'Saving',
  complete: 'Done',
};

/** The words to show for a step; an unknown step is shown as it came. */
export function forkStageLabel(stage: string): string {
  return LABELS[stage] ?? stage;
}
