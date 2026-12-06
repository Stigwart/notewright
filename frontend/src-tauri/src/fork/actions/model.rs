//! FORK: F10 - the action and decision types shared by the store, the
//! extraction and the commands. Mirrored by hand in
//! `frontend/src/lib/forkActions.ts`: keep the field names identical.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// Where an item came from.
pub const ORIGIN_MODEL: &str = "model";
pub const ORIGIN_NOTES: &str = "notes";
pub const ORIGIN_MANUAL: &str = "manual";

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

/// A stored row as re-extraction sees it: tombstones (items I deleted) are
/// included and marked.
#[derive(Debug, Clone, PartialEq)]
pub struct Stored<T> {
    pub item: T,
    pub deleted: bool,
    /// The text the item was extracted with, kept when I edit it; `None` for
    /// items I added (and rows saved before this was recorded). Internal:
    /// never exported or shown.
    pub source_text: Option<String>,
}

impl Stored<Action> {
    /// See [`action_is_kept`].
    pub fn is_kept(&self) -> bool {
        action_is_kept(&self.item, self.deleted)
    }
}

impl Stored<Decision> {
    /// See [`decision_is_kept`].
    pub fn is_kept(&self) -> bool {
        decision_is_kept(&self.item, self.deleted)
    }
}

/// Whether re-extraction must leave a stored action exactly as it is
/// (F10 merge rules). An action is **kept** when it is a tombstone
/// (`deleted`), or `edited`, or `done`, or its origin is anything other than
/// `model` or `notes` (that is, `manual`). Every other action - origin
/// `model` or `notes`, not edited, not done, not deleted - is **replaceable**:
/// `store::replace_notes_actions` (origin `notes`) or
/// `store::replace_model_items` (origin `model`) removes it and inserts the
/// new run's items.
pub fn action_is_kept(action: &Action, deleted: bool) -> bool {
    deleted
        || action.edited
        || action.done
        || (action.origin != ORIGIN_MODEL && action.origin != ORIGIN_NOTES)
}

/// The same rule for decisions, which have no `done` and no `notes` origin:
/// kept when deleted, edited, or not from the model.
pub fn decision_is_kept(decision: &Decision, deleted: bool) -> bool {
    deleted || decision.edited || decision.origin != ORIGIN_MODEL
}

pub fn new_action_id() -> String {
    format!("action-{}", uuid::Uuid::new_v4())
}

pub fn new_decision_id() -> String {
    format!("decision-{}", uuid::Uuid::new_v4())
}

/// The text without control characters other than tab and newline (they
/// arrive only in pasted or model text), trimmed.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\t' | '\n'))
        .collect::<String>()
        .trim()
        .to_string()
}

fn trimmed(value: Option<String>) -> Option<String> {
    value.map(|v| clean(&v)).filter(|v| !v.is_empty())
}

fn chars(text: &str) -> usize {
    text.chars().count()
}

/// True for a real calendar date written exactly as `YYYY-MM-DD`.
pub fn is_date(text: &str) -> bool {
    NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .map(|d| d.format("%Y-%m-%d").to_string() == text)
        .unwrap_or(false)
}

impl Action {
    /// Trims the text fields and removes control characters other than tab
    /// and newline; empty optional text becomes `None`.
    pub fn normalised(mut self) -> Self {
        self.task = clean(&self.task);
        self.owner = trimmed(self.owner);
        self.due = trimmed(self.due);
        self.due_text = trimmed(self.due_text);
        self
    }

    /// Checks the limits on what I can type (plain-English errors).
    pub fn validate(&self) -> Result<(), String> {
        let task = self.task.trim();
        if task.is_empty() {
            return Err("The action needs some text.".into());
        }
        if chars(task) > TASK_MAX {
            return Err(format!(
                "An action can be at most {} characters long.",
                TASK_MAX
            ));
        }
        if let Some(owner) = &self.owner {
            if chars(owner.trim()) > OWNER_MAX {
                return Err(format!(
                    "The owner's name can be at most {} characters long.",
                    OWNER_MAX
                ));
            }
        }
        if let Some(due) = &self.due {
            if !is_date(due.trim()) {
                return Err("The due date is not a real date.".into());
            }
        }
        if let Some(due_text) = &self.due_text {
            if chars(due_text.trim()) > DUE_TEXT_MAX {
                return Err(format!(
                    "The due date's wording can be at most {} characters long.",
                    DUE_TEXT_MAX
                ));
            }
        }
        Ok(())
    }
}

impl Decision {
    /// Trims the text and removes control characters other than tab and
    /// newline.
    pub fn normalised(mut self) -> Self {
        self.decision = clean(&self.decision);
        self
    }

    /// Checks the limits on what I can type (plain-English errors).
    pub fn validate(&self) -> Result<(), String> {
        let decision = self.decision.trim();
        if decision.is_empty() {
            return Err("The decision needs some text.".into());
        }
        if chars(decision) > DECISION_MAX {
            return Err(format!(
                "A decision can be at most {} characters long.",
                DECISION_MAX
            ));
        }
        Ok(())
    }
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
    fn task_must_have_text_and_at_most_500_characters() {
        let mut a = sample_action("m1", "   ", ORIGIN_MANUAL);
        assert_eq!(a.validate().unwrap_err(), "The action needs some text.");
        a.task = "é".repeat(500);
        assert!(a.validate().is_ok(), "500 characters, not bytes");
        a.task = format!("  {}  ", "x".repeat(500));
        assert!(a.validate().is_ok(), "measured after trimming");
        a.task = "x".repeat(501);
        assert!(a.validate().unwrap_err().contains("500"));
    }

    #[test]
    fn owner_and_due_wording_are_limited_to_100_characters() {
        let mut a = sample_action("m1", "Send the deck", ORIGIN_MANUAL);
        a.owner = Some("x".repeat(100));
        a.due_text = Some("y".repeat(100));
        assert!(a.validate().is_ok());
        a.owner = Some("x".repeat(101));
        assert!(a.validate().unwrap_err().contains("owner"));
        a.owner = None;
        a.due_text = Some("y".repeat(101));
        assert!(a.validate().unwrap_err().contains("wording"));
    }

    #[test]
    fn due_must_be_a_real_date_written_in_full() {
        let mut a = sample_action("m1", "Send the deck", ORIGIN_MANUAL);
        for good in ["2026-12-11", "2028-02-29"] {
            a.due = Some(good.into());
            assert!(a.validate().is_ok(), "{}", good);
        }
        for bad in [
            "2026-02-30",
            "2027-02-29",
            "2026-1-5",
            "11/12/2026",
            "next Friday",
            "",
        ] {
            a.due = Some(bad.into());
            assert_eq!(
                a.validate().unwrap_err(),
                "The due date is not a real date.",
                "{}",
                bad
            );
        }
    }

    #[test]
    fn decision_must_have_text_and_at_most_1000_characters() {
        let mut d = sample_decision("m1", "", ORIGIN_MANUAL);
        assert_eq!(d.validate().unwrap_err(), "The decision needs some text.");
        d.decision = "x".repeat(1_000);
        assert!(d.validate().is_ok());
        d.decision = "x".repeat(1_001);
        assert!(d.validate().unwrap_err().contains("1000"));
    }

    #[test]
    fn normalising_trims_and_drops_empty_optional_text() {
        let mut a = sample_action("m1", "  Send the deck ", ORIGIN_MANUAL);
        a.owner = Some("  ".into());
        a.due = Some(" 2026-12-11 ".into());
        a.due_text = Some(" next Friday ".into());
        let a = a.normalised();
        assert_eq!(a.task, "Send the deck");
        assert_eq!(a.owner, None);
        assert_eq!(a.due.as_deref(), Some("2026-12-11"));
        assert_eq!(a.due_text.as_deref(), Some("next Friday"));
        assert_eq!(
            sample_decision("m1", " Keep the price ", ORIGIN_MODEL)
                .normalised()
                .decision,
            "Keep the price"
        );
    }

    #[test]
    fn normalising_removes_control_characters_but_keeps_tab_and_newline() {
        let mut a = sample_action(
            "m1",
            "\u{0}Send\u{7f} the\u{85} deck\r\n\tto Ed\u{9b} \u{2028}🎉\u{1b}",
            ORIGIN_MODEL,
        );
        a.owner = Some("E\u{80}d\u{7}".into());
        a.due = Some("2026-12-11\u{0}".into());
        a.due_text = Some("\u{1f}\u{7f}".into());
        let a = a.normalised();
        assert_eq!(a.task, "Send the deck\n\tto Ed \u{2028}🎉");
        assert_eq!(a.owner.as_deref(), Some("Ed"));
        assert_eq!(a.due.as_deref(), Some("2026-12-11"));
        assert_eq!(a.due_text, None, "nothing left");
        assert_eq!(
            sample_decision("m1", "Keep\u{9f} the\u{0} price\u{7f}", ORIGIN_MODEL)
                .normalised()
                .decision,
            "Keep the price"
        );
        let blank = sample_action("m1", "\u{7f}\u{80}", ORIGIN_MANUAL).normalised();
        assert_eq!(blank.validate().unwrap_err(), "The action needs some text.");
    }

    #[test]
    fn only_untouched_extracted_items_are_replaceable() {
        let plain = sample_action("m1", "t", ORIGIN_MODEL);
        assert!(!action_is_kept(&plain, false));
        assert!(!action_is_kept(
            &sample_action("m1", "t", ORIGIN_NOTES),
            false
        ));
        assert!(action_is_kept(&plain, true), "tombstone");
        assert!(action_is_kept(
            &sample_action("m1", "t", ORIGIN_MANUAL),
            false
        ));
        let mut edited = plain.clone();
        edited.edited = true;
        assert!(action_is_kept(&edited, false));
        let mut done = plain.clone();
        done.done = true;
        assert!(action_is_kept(&done, false));

        let d = sample_decision("m1", "d", ORIGIN_MODEL);
        assert!(!decision_is_kept(&d, false));
        assert!(decision_is_kept(&d, true));
        assert!(decision_is_kept(
            &sample_decision("m1", "d", ORIGIN_MANUAL),
            false
        ));
        let mut edited = d.clone();
        edited.edited = true;
        assert!(decision_is_kept(&edited, false));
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
