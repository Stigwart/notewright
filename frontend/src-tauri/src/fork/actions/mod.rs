//! FORK: F10 - action items and decisions as data. The foundations hold the
//! types and the storage; extraction, commands and the screens are F10's.
//! Actions and decisions are private meeting content: never logged.

pub mod commands;
pub mod extract;
pub mod model;
pub mod service;
pub mod store;

/// Frontend event `{ meeting_id, status }`: an extraction's status
/// (`running`, `done`, `failed`) or `changed` after I changed an item.
pub const EVENT_ACTIONS: &str = "fork-actions";
