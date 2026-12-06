//! FORK: F11 - the four built-in quick actions. Pure data: they cannot be
//! edited or deleted; "Duplicate" in Settings makes an editable copy.

use super::{QuickAction, INPUT_ALL, INPUT_SUMMARY, OUTPUT_DOCUMENT, OUTPUT_REPLACE_SUMMARY};

pub const FOLLOW_UP_EMAIL: &str = "builtin-follow-up-email";
pub const SHORTEN_SUMMARY: &str = "builtin-shorten-summary";
pub const SLACK_UPDATE: &str = "builtin-slack-update";
pub const CUSTOMER_INTERVIEW: &str = "builtin-customer-interview";

/// Every built-in id starts with this; saved prompts never do.
pub const ID_PREFIX: &str = "builtin-";

const FOLLOW_UP_EMAIL_PROMPT: &str = "\
Write a follow-up email from me to the other people in this meeting.
- Write in the first person, as me. Keep it plain and brief.
- The first line is \"Subject: \" followed by a short subject line. Then one blank line, then the body.
- Greet the attendees by their first names where the material gives them.
- Recap in a few sentences what we discussed and agreed.
- List the agreed actions as bullets, each with its owner and due date when known. Take them from the actions given when there are any; otherwise from the summary. Leave out an owner or a date that is not given.
- Do not invent commitments, dates, owners or facts.
- Sign off with my name only, as given after \"Me:\". Use no other name and no placeholder.";

const SHORTEN_SUMMARY_PROMPT: &str = "\
Rewrite the meeting summary to half its length or less.
- Keep the same headings, in the same order, where they still have content; drop a heading whose content is gone.
- Keep names, numbers, dates and decisions exactly as they are.
- Add nothing new: no facts, no interpretation, no headings that are not in the summary.";

const SLACK_UPDATE_PROMPT: &str = "\
Write a short update about this meeting to post in Slack.
- Exactly five bullet points, one line each, each starting with \"- \".
- Plain text suitable for Slack: no headings, no bold, no tables.
- Cover what the meeting was for, what was decided, and the actions with their owners (from the actions given, when there are any).";

const CUSTOMER_INTERVIEW_PROMPT: &str = "\
Write up this customer interview with exactly these sections, as \"## \" headings, in this order:
## Who and context
## Problems and needs
## Current solutions
## Quotes
## Signals and objections
## Next steps
- Keep each section brief, as bullet points.
- Under Quotes, give only quotes copied word for word from the transcript, in quotation marks, with the speaker when known. Never reword a quote and never take one from the summary or my notes. If there is no transcript or no clear quote, write \"None in the transcript.\"
- If the material says nothing about a section, write \"Nothing noted.\" under it.";

fn builtin(id: &str, name: &str, prompt: &str, input: &str, output: &str) -> QuickAction {
    QuickAction {
        id: id.to_string(),
        name: name.to_string(),
        prompt: prompt.to_string(),
        input: input.to_string(),
        output: output.to_string(),
        builtin: true,
    }
}

/// The built-ins, in menu order.
pub fn all() -> Vec<QuickAction> {
    vec![
        builtin(
            FOLLOW_UP_EMAIL,
            "Follow-up email",
            FOLLOW_UP_EMAIL_PROMPT,
            INPUT_SUMMARY,
            OUTPUT_DOCUMENT,
        ),
        builtin(
            SHORTEN_SUMMARY,
            "Shorten the summary",
            SHORTEN_SUMMARY_PROMPT,
            INPUT_SUMMARY,
            OUTPUT_REPLACE_SUMMARY,
        ),
        builtin(
            SLACK_UPDATE,
            "Slack update",
            SLACK_UPDATE_PROMPT,
            INPUT_SUMMARY,
            OUTPUT_DOCUMENT,
        ),
        builtin(
            CUSTOMER_INTERVIEW,
            "Customer interview write-up",
            CUSTOMER_INTERVIEW_PROMPT,
            INPUT_ALL,
            OUTPUT_DOCUMENT,
        ),
    ]
}

pub fn is_builtin_id(id: &str) -> bool {
    id.starts_with(ID_PREFIX)
}

/// Besides its `input`, the follow-up email also reads my notes.
pub fn reads_notes(action_id: &str) -> bool {
    action_id == FOLLOW_UP_EMAIL
}

/// The follow-up email and the Slack update also read the meeting's actions
/// (F10), when there are any.
pub fn reads_actions(action_id: &str) -> bool {
    action_id == FOLLOW_UP_EMAIL || action_id == SLACK_UPDATE
}

#[cfg(test)]
mod tests {
    use super::super::settings;
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn there_are_four_built_ins_with_the_spec_s_ids() {
        let ids: Vec<String> = all().into_iter().map(|a| a.id).collect();
        assert_eq!(
            ids,
            vec![
                FOLLOW_UP_EMAIL,
                SHORTEN_SUMMARY,
                SLACK_UPDATE,
                CUSTOMER_INTERVIEW
            ]
        );
        assert!(all().iter().all(|a| a.builtin && is_builtin_id(&a.id)));
    }

    #[test]
    fn ids_and_names_are_unique_ignoring_case() {
        let ids: HashSet<String> = all().iter().map(|a| a.id.to_lowercase()).collect();
        let names: HashSet<String> = all().iter().map(|a| a.name.to_lowercase()).collect();
        assert_eq!(ids.len(), 4);
        assert_eq!(names.len(), 4);
    }

    #[test]
    fn every_built_in_passes_the_saved_prompt_validation() {
        let builtins = all();
        for action in &builtins {
            let others: Vec<QuickAction> = builtins
                .iter()
                .filter(|a| a.id != action.id)
                .cloned()
                .collect();
            assert_eq!(
                settings::validate(action, &others),
                Ok(()),
                "{}",
                action.name
            );
        }
    }

    #[test]
    fn inputs_and_outputs_follow_the_spec_table() {
        let by_id = |id: &str| all().into_iter().find(|a| a.id == id).unwrap();
        assert_eq!(by_id(FOLLOW_UP_EMAIL).output, OUTPUT_DOCUMENT);
        assert_eq!(by_id(SHORTEN_SUMMARY).output, OUTPUT_REPLACE_SUMMARY);
        assert_eq!(by_id(SHORTEN_SUMMARY).input, INPUT_SUMMARY);
        assert_eq!(by_id(SLACK_UPDATE).output, OUTPUT_DOCUMENT);
        assert_eq!(by_id(CUSTOMER_INTERVIEW).input, INPUT_ALL);
        assert!(reads_notes(FOLLOW_UP_EMAIL) && !reads_notes(SLACK_UPDATE));
        assert!(reads_actions(FOLLOW_UP_EMAIL) && reads_actions(SLACK_UPDATE));
        assert!(!reads_actions(SHORTEN_SUMMARY) && !reads_actions(CUSTOMER_INTERVIEW));
        assert!(!reads_actions("prompt-1234"));
    }

    #[test]
    fn prompts_say_what_the_spec_requires() {
        let prompt = |id: &str| all().into_iter().find(|a| a.id == id).unwrap().prompt;
        let email = prompt(FOLLOW_UP_EMAIL);
        for needle in [
            "first person",
            "Subject: ",
            "blank line",
            "owner",
            "due date",
            "actions given",
            "otherwise from the summary",
            "Do not invent commitments",
            "my name only",
        ] {
            assert!(email.contains(needle), "email prompt lacks {:?}", needle);
        }
        let shorten = prompt(SHORTEN_SUMMARY);
        assert!(shorten.contains("half its length or less"));
        assert!(shorten.contains("same headings"));
        assert!(shorten.contains("Add nothing new"));
        let slack = prompt(SLACK_UPDATE);
        assert!(slack.contains("Exactly five bullet points"));
        assert!(slack.contains("no headings"));
        let interview = prompt(CUSTOMER_INTERVIEW);
        for section in [
            "## Who and context",
            "## Problems and needs",
            "## Current solutions",
            "## Quotes",
            "## Signals and objections",
            "## Next steps",
        ] {
            assert!(interview.contains(section), "{}", section);
        }
        assert!(interview.contains("word for word from the transcript"));
    }
}
