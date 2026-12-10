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

/// Status of a meeting's last extraction (`fork_action_runs.status`).
pub const STATUS_RUNNING: &str = "running";
pub const STATUS_DONE: &str = "done";
pub const STATUS_FAILED: &str = "failed";

/// Length limits, in characters, after trimming.
pub const TASK_MAX: usize = 500;
pub const OWNER_MAX: usize = 100;
pub const DUE_TEXT_MAX: usize = 100;
pub const DECISION_MAX: usize = 1_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Action {
    pub id: String,
    pub meeting_id: String,
    pub task: String,
    pub owner: Option<String>,
    pub owner_is_me: bool,
    /// `YYYY-MM-DD`.
    pub due: Option<String>,
    /// The original wording of the due date ("next Friday").
    pub due_text: Option<String>,
    /// Seconds into the recording.
    pub at_seconds: Option<f64>,
    pub done: bool,
    pub done_at: Option<String>,
    /// `model` | `notes` | `manual`
    pub origin: String,
    /// True once I changed it by hand.
    pub edited: bool,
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

/// An open action with the meeting it belongs to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenAction {
    #[serde(flatten)]
    pub action: Action,
    pub meeting_title: String,
    /// When the meeting started, RFC 3339.
    pub meeting_started_at: String,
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
            meeting_id: meeting_id.into(),
            task: task.into(),
            owner: None,
            owner_is_me: false,
            due: None,
            due_text: None,
            at_seconds: None,
            done: false,
            done_at: None,
            origin: origin.into(),
            edited: false,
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
    fn open_action_serialises_flat_with_snake_case_fields() {
        let open = OpenAction {
            action: sample_action("m1", "Send the deck", ORIGIN_MODEL),
            meeting_title: "Sync".into(),
            meeting_started_at: "2026-12-05T10:00:00+00:00".into(),
        };
        let json = serde_json::to_value(&open).unwrap();
        assert_eq!(json["task"], "Send the deck");
        assert_eq!(json["owner_is_me"], false);
        assert_eq!(json["meeting_title"], "Sync");
        assert!(json.get("action").is_none());
        let back: OpenAction = serde_json::from_value(json).unwrap();
        assert_eq!(back, open);
    }
}
