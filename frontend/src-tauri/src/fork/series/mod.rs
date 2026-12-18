//! FORK: RD-17 - a series is a recurring calendar series I have recorded.
//! It is found from the calendar events matched to recordings and saved in
//! `fork_series`, so it can be renamed and pinned to the sidebar. Titles are
//! private: never logged.

pub mod commands;
pub mod store;

use crate::fork::calendar::model::Event;

/// Frontend event `{}`: People, a series or the pins changed.
pub const EVENT_DIRECTORY: &str = "fork-directory";

/// `<lower-cased calendar account>|<recurring event id>`: the same text as
/// the `fork_meeting_calendar.series_key` column works out in SQL. `None`
/// for an event that is not part of a recurring series.
pub fn key_of(event: &Event) -> Option<String> {
    let id = event.recurring_event_id.as_deref()?;
    if id.trim().is_empty() {
        return None;
    }
    Some(format!(
        "{}|{}",
        event.account.trim().to_ascii_lowercase(),
        id
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork::upcoming::history::test_support::{at, event};

    #[test]
    fn only_an_occurrence_of_a_series_has_a_key() {
        let mut e = event("e1", "Weekly", at(1, 10), &[]);
        assert_eq!(key_of(&e), None);
        e.recurring_event_id = Some("  ".into());
        assert_eq!(key_of(&e), None);
        e.recurring_event_id = Some("Series-1".into());
        e.account = " Me@Acme.com ".into();
        assert_eq!(key_of(&e).as_deref(), Some("me@acme.com|Series-1"));
    }
}
