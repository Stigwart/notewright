// FORK: F10 - action items and decisions as data. These interfaces mirror
// the Rust types in src-tauri/src/fork/actions/model.rs by hand: keep the
// field names identical (snake_case). Invoke wrappers and helpers are added
// by F10.

/** Where an item came from. */
export type ForkActionOrigin = 'model' | 'notes' | 'manual';

/** Status of a meeting's last extraction. */
export type ForkActionRunStatus = 'running' | 'done' | 'failed';

export interface ForkAction {
  id: string;
  meeting_id: string;
  task: string;
  /** Display name, or null when unknown. */
  owner: string | null;
  owner_is_me: boolean;
  /** `YYYY-MM-DD`, or null. */
  due: string | null;
  /** The original wording of the due date ("next Friday"), or null. */
  due_text: string | null;
  /** Seconds into the recording, or null. */
  at_seconds: number | null;
  done: boolean;
  done_at: string | null;
  origin: ForkActionOrigin;
  /** True once I changed it by hand. */
  edited: boolean;
}

export interface ForkDecision {
  id: string;
  meeting_id: string;
  decision: string;
  /** Seconds into the recording, or null. */
  at_seconds: number | null;
  origin: Exclude<ForkActionOrigin, 'notes'>;
  edited: boolean;
}

/** A meeting's last extraction. */
export interface ForkActionRun {
  status: ForkActionRunStatus;
  /** Plain-English reason when `failed`. */
  error: string | null;
  /** `provider:model`, or null. */
  model: string | null;
  started_at: string;
  finished_at: string | null;
}

/** An open action with the meeting it belongs to (the Rust struct flattens the action). */
export interface ForkOpenAction extends ForkAction {
  meeting_title: string;
  /** When the meeting started, RFC 3339. */
  meeting_started_at: string;
}
