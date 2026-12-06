//! FORK: F12 - upcoming meetings and prep: the next 7 days from the
//! connected calendars (cached for the offline view), what was discussed with
//! the same people before, their open actions, and the People page. See
//! `docs/specs/F12.md`. Calendar text, attendees and summaries are private:
//! only counts, ids and error causes are logged. No model calls.

pub mod commands;
pub mod history;
pub mod people;
pub mod service;
pub mod settings;
pub mod store;

/// Frontend event `{}`: the cached calendar changed (a fetch replaced it, or
/// the Upcoming settings changed).
pub const EVENT_UPCOMING: &str = "fork-upcoming";
