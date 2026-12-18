//! FORK: F10 - the action and decision types shared by the store, the
//! summary reader and the commands. Mirrored by hand in
//! `frontend/src/lib/forkActions.ts`: keep the field names identical.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// Where an item came from.
pub const ORIGIN_MODEL: &str = "model";
pub const ORIGIN_NOTES: &str = "notes";
pub const ORIGIN_MANUAL: &str = "manual";
/// AM-1: read from the meeting's summary. Every row written since.
pub const ORIGIN_SUMMARY: &str = "summary";

/// RD-1: where an action came from, as the lists show it.
pub const SOURCE_MEETING: &str = "meeting";
pub const SOURCE_VOICE: &str = "voice";
pub const SOURCE_ADDED: &str = "added";

/// RD-4: an action's status. `done` always goes with `Action::done`.
pub const ACTION_TODO: &str = "todo";
pub const ACTION_DOING: &str = "doing";
pub const ACTION_WAITING: &str = "waiting";
pub const ACTION_DONE: &str = "done";
pub const ACTION_STATUSES: [&str; 4] = [ACTION_TODO, ACTION_DOING, ACTION_WAITING, ACTION_DONE];

/// RD-33: how an owner the summary did not name was filled in
/// (`fork_actions.owner_guess`). The summary model picked me or the other
/// person of a two-person meeting ...
pub const GUESS_MODEL: &str = "model";
/// ... or nothing told whose it is, so it is mine until I check it.
pub const GUESS_DEFAULT: &str = "default";

/// RD-4: the status an open action starts in: someone else's waits on them.
pub fn open_status(owner: Option<&str>, owner_is_me: bool) -> &'static str {
    let named = owner.is_some_and(|o| !o.trim().is_empty());
    if named && !owner_is_me {
        ACTION_WAITING
    } else {
        ACTION_TODO
    }
}

/// Status of a meeting's last extraction (`fork_action_runs.status`).
pub const STATUS_RUNNING: &str = "running";
pub const STATUS_DONE: &str = "done";
pub const STATUS_FAILED: &str = "failed";

/// Length limits, in characters, after trimming.
pub const TASK_MAX: usize = 500;
pub const OWNER_MAX: usize = 100;
pub const DUE_TEXT_MAX: usize = 100;
pub const DECISION_MAX: usize = 1_000;
pub const NOTES_MAX: usize = 4_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, sqlx::FromRow)]
pub struct Action {
    pub id: String,
    /// `None` for an action I typed or spoke: it belongs to no meeting (RD-1).
    pub meeting_id: Option<String>,
    pub task: String,
    pub owner: Option<String>,
    pub owner_is_me: bool,
    /// The person in `fork_people` who owns it, when known (RD-3).
    pub person_id: Option<String>,
    /// `YYYY-MM-DD`.
    pub due: Option<String>,
    /// The original wording of the due date ("next Friday").
    pub due_text: Option<String>,
    /// Seconds into the recording.
    pub at_seconds: Option<f64>,
    pub done: bool,
    pub done_at: Option<String>,
    /// `todo` | `doing` | `waiting` | `done`
    pub status: String,
    pub notes: Option<String>,
    /// `meeting` | `voice` | `added`
    pub source: String,
    /// `summary` | `manual` | `voice` (older rows: `model` | `notes`)
    pub origin: String,
    /// True once I changed it by hand.
    pub edited: bool,
    /// RD-33: the summary named no owner and nothing told whose it is, so it
    /// was given to me: the owner should be checked. Set by the store.
    #[serde(default)]
    #[sqlx(default)]
    pub owner_check: bool,
    /// RFC 3339; set by the store.
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    pub id: String,
    pub meeting_id: String,
    pub decision: String,
    pub at_seconds: Option<f64>,
    /// `model` | `manual`
    pub origin: String,
    pub edited: bool,
}

/// A meeting's last extraction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Run {
    /// `running` | `done` | `failed`
    pub status: String,
    /// Plain-English reason when `failed`.
    pub error: Option<String>,
    /// `provider:model`
    pub model: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
}

/// An action as the lists show it: with its meeting, if it has one, and its
/// owner's name in People.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListedAction {
    #[serde(flatten)]
    pub action: Action,
    pub meeting_title: Option<String>,
    /// When the meeting started, RFC 3339.
    pub meeting_started_at: Option<String>,
    pub person_name: Option<String>,
    /// RD-17, RD-34: the series it belongs to - its meeting's, or the one I
    /// put an action of my own in.
    #[serde(default)]
    pub series_key: Option<String>,
    #[serde(default)]
    pub series_name: Option<String>,
}

/// RD-11: what "Replace with new" would change in a meeting's actions.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Changes {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub reworded: Vec<Reworded>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reworded {
    pub from: String,
    pub to: String,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.reworded.is_empty()
    }
}

pub fn new_action_id() -> String {
    format!("action-{}", uuid::Uuid::new_v4())
}

pub fn new_decision_id() -> String {
    format!("decision-{}", uuid::Uuid::new_v4())
}

/// True for a real calendar date written exactly as `YYYY-MM-DD`.
pub fn is_date(text: &str) -> bool {
    NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .map(|d| d.format("%Y-%m-%d").to_string() == text)
        .unwrap_or(false)
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    pub fn sample_action(meeting_id: &str, task: &str, origin: &str) -> Action {
        Action {
            id: new_action_id(),
            meeting_id: Some(meeting_id.into()),
            task: task.into(),
            owner: None,
            owner_is_me: false,
            person_id: None,
            due: None,
            due_text: None,
            at_seconds: None,
            done: false,
            done_at: None,
            status: ACTION_TODO.into(),
            notes: None,
            source: SOURCE_MEETING.into(),
            origin: origin.into(),
            edited: false,
            owner_check: false,
            created_at: String::new(),
        }
    }

    pub fn sample_decision(meeting_id: &str, text: &str, origin: &str) -> Decision {
        Decision {
            id: new_decision_id(),
            meeting_id: meeting_id.into(),
            decision: text.into(),
            at_seconds: None,
            origin: origin.into(),
            edited: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    #[test]
    fn a_date_must_be_real_and_written_in_full() {
        for good in ["2026-12-11", "2028-02-29"] {
            assert!(is_date(good), "{}", good);
        }
        for bad in [
            "2026-02-30",
            "2027-02-29",
            "2026-1-5",
            "11/12/2026",
            "next Friday",
            "",
        ] {
            assert!(!is_date(bad), "{}", bad);
        }
    }

    #[test]
    fn an_open_action_of_someone_else_starts_waiting_on_them() {
        assert_eq!(open_status(Some("Ed"), false), ACTION_WAITING);
        assert_eq!(open_status(Some("Stu"), true), ACTION_TODO);
        assert_eq!(open_status(None, false), ACTION_TODO);
        assert_eq!(open_status(Some(" "), false), ACTION_TODO);
    }

    #[test]
    fn open_action_serialises_flat_with_snake_case_fields() {
        let open = ListedAction {
            action: sample_action("m1", "Send the deck", ORIGIN_MODEL),
            meeting_title: Some("Sync".into()),
            meeting_started_at: Some("2026-12-05T10:00:00+00:00".into()),
            person_name: None,
            series_key: None,
            series_name: None,
        };
        let json = serde_json::to_value(&open).unwrap();
        assert_eq!(json["task"], "Send the deck");
        assert_eq!(json["owner_is_me"], false);
        assert_eq!(json["meeting_title"], "Sync");
        assert!(json.get("action").is_none());
        let back: ListedAction = serde_json::from_value(json).unwrap();
        assert_eq!(back, open);
    }
}
