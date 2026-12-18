//! FORK: F10 - action items and decisions as data. The foundations hold the
//! types and the storage. AM-1: they are read from the meeting's summary
//! (`summary`), which is their one source; `service` keeps them in step.
//! Actions and decisions are private meeting content: never logged.

pub mod assign;
pub mod commands;
pub mod diff;
pub mod model;
pub mod quick;
pub mod service;
pub mod store;
pub mod summary;

/// Frontend event `{ meeting_id, status }`: how reading the summary went
/// (`done`, `failed`) or `changed` after I ticked an action.
pub const EVENT_ACTIONS: &str = "fork-actions";
