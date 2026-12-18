//! FORK: F11 - builds the prompt for one quick action from a meeting's
//! material. Pure functions only: the service gathers the material, this
//! decides what goes in, checks it fits the model, and says what is missing.

use super::{builtin, QuickAction, INPUT_ALL, INPUT_NOTES, INPUT_SUMMARY, INPUT_TRANSCRIPT};
use crate::fork::actions::model::Action;
use crate::fork::llm::estimate_tokens;

/// Told to the model on every run, before the action's own prompt.
pub const RULES: &str = "You help me with my own meeting records.\n\
- Use only the material given to you. If something is not in it, leave it out; never guess or invent.\n\
- Answer in Markdown, with no preamble and no closing remarks: start directly with the result.";

/// The shared rules, then the action's own prompt; P-18: a speaker label is
/// never a name.
fn shared_rules() -> String {
    format!("{}\n- {}", RULES, crate::fork::speakers::prompt::LABEL_RULE)
}

/// Shown when `all` had to leave the transcript out.
pub const TRANSCRIPT_LEFT_OUT: &str = "Transcript left out: too long for this model.";

/// Everything about one meeting a quick action may read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Material {
    pub title: String,
    /// The meeting's start in my time zone, as words ("Thursday 3 December 2026, 14:05").
    pub local_date: String,
    /// Calendar attendees other than me: their name, or their email when no name is known.
    pub attendees: Vec<String>,
    /// My display name (Settings -> Recordings).
    pub my_name: String,
    pub summary: Option<String>,
    pub notes: Option<String>,
    pub transcript: Option<String>,
    /// The meeting's actions (F10), when there are any.
    pub actions: Vec<Action>,
}

/// The two prompts for one run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub system: String,
    pub user: String,
    /// Shown above the result, e.g. [`TRANSCRIPT_LEFT_OUT`].
    pub notice: Option<String>,
}

fn present(text: &Option<String>) -> Option<&str> {
    text.as_deref().map(str::trim).filter(|t| !t.is_empty())
}

/// The parts one action reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Parts {
    summary: bool,
    notes: bool,
    transcript: bool,
    actions: bool,
}

fn parts(action: &QuickAction) -> Parts {
    let input = action.input.as_str();
    Parts {
        summary: input == INPUT_SUMMARY || input == INPUT_ALL,
        notes: input == INPUT_NOTES
            || input == INPUT_ALL
            || (action.builtin && builtin::reads_notes(&action.id)),
        transcript: input == INPUT_TRANSCRIPT || input == INPUT_ALL,
        actions: action.builtin && builtin::reads_actions(&action.id),
    }
}

/// The system prompt: the shared rules, then the action's own prompt.
pub fn system_prompt(action: &QuickAction) -> String {
    format!("{}\n\n{}", shared_rules(), action.prompt.trim())
}

fn header(m: &Material) -> String {
    let attendees = if m.attendees.is_empty() {
        "not known".to_string()
    } else {
        m.attendees.join(", ")
    };
    format!(
        "Meeting: {}\nDate: {}\nAttendees: {}\nMe: {}",
        m.title.trim(),
        m.local_date,
        attendees,
        m.my_name.trim()
    )
}

fn actions_text(actions: &[Action]) -> String {
    actions
        .iter()
        .map(|a| {
            let mut line = format!("- [{}] {}", if a.done { "x" } else { " " }, a.task.trim());
            let owner = match (&a.owner, a.owner_is_me) {
                (Some(owner), _) => Some(owner.trim().to_string()),
                (None, true) => Some("me".to_string()),
                (None, false) => None,
            };
            if let Some(owner) = owner.filter(|o| !o.is_empty()) {
                line.push_str(&format!("; owner: {}", owner));
            }
            match (&a.due, &a.due_text) {
                (Some(due), _) => line.push_str(&format!("; due: {}", due)),
                (None, Some(text)) => line.push_str(&format!("; due: {}", text.trim())),
                (None, None) => {}
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn user_message(m: &Material, parts: Parts, with_transcript: bool) -> String {
    let mut out = header(m);
    let mut section = |tag: &str, body: &str| {
        out.push_str(&format!("\n\n<{tag}>\n{}\n</{tag}>", body.trim()));
    };
    if parts.summary {
        if let Some(summary) = present(&m.summary) {
            section("summary", summary);
        }
    }
    if parts.notes {
        if let Some(notes) = present(&m.notes) {
            section("my_notes", notes);
        }
    }
    if parts.actions && !m.actions.is_empty() {
        section("actions", &actions_text(&m.actions));
    }
    if parts.transcript && with_transcript {
        if let Some(transcript) = present(&m.transcript) {
            section("transcript", transcript);
        }
    }
    out
}

/// The prompt, leaving a 20% margin of the model's limit for its answer.
fn fits(system: &str, user: &str, threshold: usize) -> bool {
    estimate_tokens(system) + estimate_tokens(user) <= threshold.saturating_mul(4) / 5
}

fn too_long(what: &str, model: &str) -> String {
    let advice = if what.starts_with("summary") || what.starts_with("material") {
        "Choose a model with a larger context in Settings."
    } else {
        "Use a prompt that reads the summary, or choose a model with a larger context in Settings."
    };
    format!("This meeting's {} too long for {}. {}", what, model, advice)
}

/// Builds the prompts for `action` on a meeting, or says plainly why it
/// cannot run: material missing, or too long for the model.
pub fn build(
    action: &QuickAction,
    m: &Material,
    threshold: usize,
    model_label: &str,
) -> Result<Prompt, String> {
    let parts = parts(action);
    let has_summary = present(&m.summary).is_some();
    let has_notes = present(&m.notes).is_some();
    let has_transcript = present(&m.transcript).is_some();
    match action.input.as_str() {
        INPUT_SUMMARY if !has_summary => return Err("This meeting has no summary yet.".into()),
        INPUT_NOTES if !has_notes => return Err("This meeting has no notes.".into()),
        INPUT_TRANSCRIPT if !has_transcript => return Err("This meeting has no transcript.".into()),
        INPUT_ALL if !has_summary && !has_notes && !has_transcript => {
            return Err("This meeting has no summary, notes or transcript yet.".into())
        }
        _ => {}
    }
    let system = system_prompt(action);
    let user = user_message(m, parts, true);
    if fits(&system, &user, threshold) {
        return Ok(Prompt {
            system,
            user,
            notice: None,
        });
    }
    match action.input.as_str() {
        INPUT_ALL => {
            let user = user_message(m, parts, false);
            if has_transcript && (has_summary || has_notes) && fits(&system, &user, threshold) {
                Ok(Prompt {
                    system,
                    user,
                    notice: Some(TRANSCRIPT_LEFT_OUT.to_string()),
                })
            } else {
                Err(too_long("material is", model_label))
            }
        }
        INPUT_TRANSCRIPT => Err(too_long("transcript is", model_label)),
        INPUT_NOTES => Err(too_long("notes are", model_label)),
        _ => Err(too_long("summary is", model_label)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork::quick_actions::{builtin, OUTPUT_DOCUMENT};

    const BIG: usize = 1_000_000;

    fn material() -> Material {
        Material {
            title: "Pricing review".into(),
            local_date: "Thursday 3 December 2026, 14:05".into(),
            attendees: vec!["Ed Biden".into(), "sam@example.com".into()],
            my_name: "Stuart".into(),
            summary: Some("## Decisions\n- Keep annual price".into()),
            notes: Some("- ask Ed about the deck".into()),
            transcript: Some("[00:01] Ed: Hello there".into()),
            actions: vec![Action {
                id: "action-1".into(),
                meeting_id: Some("m1".into()),
                task: "Send the pricing deck".into(),
                owner: Some("Ed".into()),
                owner_is_me: false,
                person_id: None,
                due: Some("2026-12-11".into()),
                due_text: Some("next Friday".into()),
                at_seconds: None,
                done: false,
                done_at: None,
                status: "waiting".into(),
                notes: None,
                source: "meeting".into(),
                origin: "model".into(),
                edited: false,
                owner_check: false,
                created_at: String::new(),
            }],
        }
    }

    fn saved(input: &str) -> QuickAction {
        QuickAction {
            id: "prompt-1".into(),
            name: "Mine".into(),
            prompt: "Do the thing.".into(),
            input: input.into(),
            output: OUTPUT_DOCUMENT.into(),
            builtin: false,
        }
    }

    fn by_id(id: &str) -> QuickAction {
        builtin::all().into_iter().find(|a| a.id == id).unwrap()
    }

    fn sections(user: &str) -> Vec<&'static str> {
        ["<summary>", "<my_notes>", "<actions>", "<transcript>"]
            .into_iter()
            .filter(|tag| user.contains(tag))
            .collect()
    }

    #[test]
    fn each_input_kind_includes_exactly_its_parts() {
        let m = material();
        let user = |input: &str| build(&saved(input), &m, BIG, "x:y").unwrap().user;
        assert_eq!(sections(&user(INPUT_SUMMARY)), vec!["<summary>"]);
        assert_eq!(sections(&user(INPUT_NOTES)), vec!["<my_notes>"]);
        assert_eq!(sections(&user(INPUT_TRANSCRIPT)), vec!["<transcript>"]);
        assert_eq!(
            sections(&user(INPUT_ALL)),
            vec!["<summary>", "<my_notes>", "<transcript>"],
            "a saved prompt never gets the actions"
        );
        let all = user(INPUT_ALL);
        assert!(all.contains("<summary>\n## Decisions\n- Keep annual price\n</summary>"));
        assert!(all.contains("<transcript>\n[00:01] Ed: Hello there\n</transcript>"));
    }

    #[test]
    fn the_header_names_the_meeting_the_date_the_attendees_and_me() {
        let p = build(&saved(INPUT_SUMMARY), &material(), BIG, "x:y").unwrap();
        assert!(p.user.starts_with(
            "Meeting: Pricing review\nDate: Thursday 3 December 2026, 14:05\nAttendees: Ed Biden, sam@example.com\nMe: Stuart\n\n<summary>"
        ), "{}", p.user);
        let mut m = material();
        m.attendees.clear();
        let p = build(&saved(INPUT_SUMMARY), &m, BIG, "x:y").unwrap();
        assert!(p.user.contains("Attendees: not known\n"));
    }

    #[test]
    fn the_email_and_slack_built_ins_also_get_the_actions() {
        let m = material();
        let email = build(&by_id(builtin::FOLLOW_UP_EMAIL), &m, BIG, "x:y").unwrap();
        assert_eq!(
            sections(&email.user),
            vec!["<summary>", "<my_notes>", "<actions>"]
        );
        assert!(email.user.contains(
            "<actions>\n- [ ] Send the pricing deck; owner: Ed; due: 2026-12-11\n</actions>"
        ));
        let slack = build(&by_id(builtin::SLACK_UPDATE), &m, BIG, "x:y").unwrap();
        assert_eq!(sections(&slack.user), vec!["<summary>", "<actions>"]);
        let shorten = build(&by_id(builtin::SHORTEN_SUMMARY), &m, BIG, "x:y").unwrap();
        assert_eq!(sections(&shorten.user), vec!["<summary>"]);
        let interview = build(&by_id(builtin::CUSTOMER_INTERVIEW), &m, BIG, "x:y").unwrap();
        assert_eq!(
            sections(&interview.user),
            vec!["<summary>", "<my_notes>", "<transcript>"]
        );
    }

    #[test]
    fn actions_show_done_owner_and_due_and_are_left_out_when_there_are_none() {
        let mut m = material();
        m.actions[0].done = true;
        m.actions[0].owner = None;
        m.actions[0].owner_is_me = true;
        m.actions[0].due = None;
        m.actions.push(Action {
            task: "Book the room".into(),
            owner: None,
            due: None,
            due_text: None,
            ..m.actions[0].clone()
        });
        m.actions[1].owner_is_me = false;
        m.actions[1].done = false;
        let email = build(&by_id(builtin::FOLLOW_UP_EMAIL), &m, BIG, "x:y").unwrap();
        assert!(email.user.contains(
            "<actions>\n- [x] Send the pricing deck; owner: me; due: next Friday\n- [ ] Book the room\n</actions>"
        ), "{}", email.user);
        m.actions.clear();
        let email = build(&by_id(builtin::FOLLOW_UP_EMAIL), &m, BIG, "x:y").unwrap();
        assert!(!email.user.contains("<actions>"));
    }

    /// P-18: every quick action is told a speaker label is never a name.
    #[test]
    fn the_shared_rules_say_a_speaker_label_is_not_a_name() {
        let p = build(&saved(INPUT_SUMMARY), &material(), BIG, "x:y").unwrap();
        assert!(p.system.contains(crate::fork::speakers::prompt::LABEL_RULE));
    }

    #[test]
    fn the_system_prompt_has_the_shared_rules_then_the_action_s_prompt() {
        let p = build(&saved(INPUT_SUMMARY), &material(), BIG, "x:y").unwrap();
        assert!(p.system.starts_with(RULES));
        assert!(p.system.ends_with("\n\nDo the thing."));
        assert!(p.system.contains("Use only the material given"));
        assert!(p.system.contains("leave it out"));
        assert!(p.system.contains("Markdown, with no preamble"));
        assert!(!p.user.contains("Do the thing."));
    }

    #[test]
    fn missing_material_gives_the_specified_messages() {
        let empty = Material {
            summary: Some("   ".into()),
            ..Material::default()
        };
        let err = |input: &str| build(&saved(input), &empty, BIG, "x:y").unwrap_err();
        assert_eq!(err(INPUT_SUMMARY), "This meeting has no summary yet.");
        assert_eq!(err(INPUT_NOTES), "This meeting has no notes.");
        assert_eq!(err(INPUT_TRANSCRIPT), "This meeting has no transcript.");
        assert_eq!(
            err(INPUT_ALL),
            "This meeting has no summary, notes or transcript yet."
        );
        // `all` runs on whatever exists.
        let notes_only = Material {
            notes: Some("- one".into()),
            ..Material::default()
        };
        let p = build(&saved(INPUT_ALL), &notes_only, BIG, "x:y").unwrap();
        assert_eq!(sections(&p.user), vec!["<my_notes>"]);
        // The email needs a summary; notes alone are not enough.
        assert_eq!(
            build(&by_id(builtin::FOLLOW_UP_EMAIL), &notes_only, BIG, "x:y").unwrap_err(),
            "This meeting has no summary yet."
        );
    }

    /// A threshold that fits everything except a long transcript.
    fn small_threshold(m: &Material, action: &QuickAction) -> usize {
        let without = user_message(m, parts(action), false);
        let tokens = estimate_tokens(&system_prompt(action)) + estimate_tokens(&without);
        tokens * 5 / 4 + 10
    }

    #[test]
    fn all_drops_a_transcript_that_does_not_fit_and_says_so() {
        let mut m = material();
        m.transcript = Some("[00:01] word ".repeat(5_000));
        let action = saved(INPUT_ALL);
        let threshold = small_threshold(&m, &action);
        let p = build(&action, &m, threshold, "ollama:small").unwrap();
        assert_eq!(p.notice.as_deref(), Some(TRANSCRIPT_LEFT_OUT));
        assert_eq!(sections(&p.user), vec!["<summary>", "<my_notes>"]);
        // With room, nothing is dropped and there is no notice.
        let p = build(&action, &m, BIG, "ollama:small").unwrap();
        assert_eq!(p.notice, None);
        assert!(p.user.contains("<transcript>"));
    }

    #[test]
    fn too_long_inputs_fail_with_the_model_s_name() {
        let mut m = material();
        m.transcript = Some("word ".repeat(10_000));
        assert_eq!(
            build(&saved(INPUT_TRANSCRIPT), &m, 1_000, "ollama:small").unwrap_err(),
            "This meeting's transcript is too long for ollama:small. Use a prompt that reads the summary, or choose a model with a larger context in Settings."
        );
        m.summary = Some("word ".repeat(10_000));
        m.notes = Some("word ".repeat(10_000));
        assert!(build(&saved(INPUT_SUMMARY), &m, 1_000, "ollama:small")
            .unwrap_err()
            .starts_with("This meeting's summary is too long for ollama:small."));
        assert!(build(&saved(INPUT_NOTES), &m, 1_000, "ollama:small")
            .unwrap_err()
            .starts_with("This meeting's notes are too long for ollama:small."));
        assert!(build(&saved(INPUT_ALL), &m, 1_000, "ollama:small")
            .unwrap_err()
            .starts_with("This meeting's material is too long for ollama:small."));
    }

    #[test]
    fn the_margin_is_twenty_percent_of_the_threshold() {
        let m = material();
        let action = saved(INPUT_SUMMARY);
        let p = build(&action, &m, BIG, "x:y").unwrap();
        let tokens = estimate_tokens(&p.system) + estimate_tokens(&p.user);
        let exact = (tokens * 5).div_ceil(4);
        assert!(build(&action, &m, exact, "x:y").is_ok());
        assert!(build(&action, &m, exact - 2, "x:y").is_err());
    }
}
