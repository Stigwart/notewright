//! FORK: F11 - quick actions: one click from a finished meeting to the thing
//! needed next (a follow-up email, a shorter summary, a write-up in a set
//! shape), using the summary model chosen in Settings. Four built-ins plus my
//! own saved prompts; results can be copied, saved to the meeting (and its
//! export folder) or, for "Replace summary" actions, replace the summary with
//! one step of undo.
//!
//! Prompts, meeting material and model answers are private: never logged.
//! Types here are mirrored by hand in `frontend/src/lib/forkQuickActions.ts`:
//! keep the field names identical.

pub mod builtin;
pub mod commands;
pub mod input;
pub mod mail;
pub mod service;
pub mod settings;
pub mod store;

use serde::{Deserialize, Serialize};

/// Frontend event `{ meeting_id }`: a meeting's saved outputs changed.
pub const EVENT_OUTPUTS: &str = "fork-quick-outputs";

/// What a quick action reads (`QuickAction::input`).
pub const INPUT_SUMMARY: &str = "summary";
pub const INPUT_TRANSCRIPT: &str = "transcript";
pub const INPUT_NOTES: &str = "notes";
pub const INPUT_ALL: &str = "all";
pub const INPUTS: [&str; 4] = [INPUT_SUMMARY, INPUT_TRANSCRIPT, INPUT_NOTES, INPUT_ALL];

/// What a quick action makes (`QuickAction::output`).
pub const OUTPUT_DOCUMENT: &str = "document";
pub const OUTPUT_REPLACE_SUMMARY: &str = "replace_summary";
pub const OUTPUTS: [&str; 2] = [OUTPUT_DOCUMENT, OUTPUT_REPLACE_SUMMARY];

/// A built-in quick action or one of my saved prompts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickAction {
    /// `builtin-...` or `prompt-<uuid v4>`; empty for a prompt not saved yet.
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub prompt: String,
    /// summary | transcript | notes | all
    pub input: String,
    /// document | replace_summary
    pub output: String,
    #[serde(default)]
    pub builtin: bool,
}

/// A quick action's result saved to a meeting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Output {
    pub id: String,
    pub meeting_id: String,
    pub action_id: String,
    /// The action's name; also the exported file's name.
    pub name: String,
    pub markdown: String,
    /// `provider:model`
    pub model: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// One run's answer, held by the panel until I act on it. Nothing is stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickResult {
    pub action_id: String,
    pub name: String,
    pub markdown: String,
    /// `provider:model`
    pub model: String,
    /// document | replace_summary
    pub output: String,
    /// Shown above the text, e.g. "Transcript left out: too long for this model."
    pub notice: Option<String>,
}

/// Payload of [`EVENT_OUTPUTS`].
#[derive(Debug, Clone, Serialize)]
pub struct OutputsEvent {
    pub meeting_id: String,
}
