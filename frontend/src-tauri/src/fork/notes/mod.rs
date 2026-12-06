//! FORK: F9 - live notes that feed the summary. Notes typed during a recording
//! are kept against the recording's folder until it is saved as a meeting,
//! then against the meeting. They go to the summary model, `notes.md`,
//! `meeting.json` and the search index. Never logged.

pub mod commands;
pub mod store;
pub mod text;

pub use text::Notes;

/// Frontend event: the tray's "Open notes" item was chosen.
pub const EVENT_OPEN: &str = "fork-open-notes";
/// Tray menu item id for "Open notes".
pub const MENU_OPEN: &str = "fork_open_notes";
