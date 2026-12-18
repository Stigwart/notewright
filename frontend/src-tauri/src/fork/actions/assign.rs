//! FORK: RD-33 - every action has an assignee. When a meeting's summary
//! names no owner for an action, one is filled in: in a meeting with one
//! other person the summary model is asked whether it is mine or theirs;
//! when it cannot tell, or the meeting has several people (or none known),
//! the action is mine and marked so I check the owner.
//!
//! Nothing here logs a name, an action or any meeting text.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::Deserialize;
use sqlx::SqlitePool;
use tauri::{AppHandle, Runtime};
use tokio_util::sync::CancellationToken;

use super::model::{GUESS_DEFAULT, GUESS_MODEL};
use super::store::{self, Assigned, Owner};
use crate::fork::llm;
use crate::fork::speakers::live::OTHER_SPEAKER;
use crate::fork::upcoming::history::{others, person_key, Me};

/// How long the model may take to answer.
const ASK_LIMIT: Duration = Duration::from_secs(45);

pub const SYSTEM_PROMPT: &str = "You read the record of a meeting between two people and say \
who will do each listed action.\n\
Answer with JSON only, in exactly this shape: {\"owners\":[\"me\",\"them\",\"unknown\"]}\n\
Give one entry per action, in the order the actions are listed.\n\
\"me\" means the person the record was made for. \"them\" means the other person.\n\
Use \"unknown\" whenever the record does not make clear who will do it. Do not guess. \
Do not explain.";

/// Whose an action is, as the model answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Me,
    Them,
    Unknown,
}

/// The question for one meeting. `transcript` is left out when `None`.
pub fn user_prompt(
    my_name: &str,
    their_name: &str,
    tasks: &[&str],
    summary: Option<&str>,
    transcript: Option<&str>,
) -> String {
    let me = match my_name.trim() {
        "" => "\"me\" is the person the record was made for; the transcript may call them \"Me\"."
            .to_string(),
        name => format!(
            "\"me\" is {}; the transcript may call them \"Me\" or by name.",
            name
        ),
    };
    let them = match their_name.trim() {
        "" => format!(
            "\"them\" is the other person; the transcript may call them \"{}\".",
            OTHER_SPEAKER
        ),
        name => format!(
            "\"them\" is {}; the transcript may call them \"{}\" or by name.",
            name, OTHER_SPEAKER
        ),
    };
    let mut out = format!("{}\n{}\n\nActions:\n", me, them);
    for (i, task) in tasks.iter().enumerate() {
        out.push_str(&format!("{}. {}\n", i + 1, task.trim()));
    }
    if let Some(summary) = summary.map(str::trim).filter(|s| !s.is_empty()) {
        out.push_str("\nSummary:\n");
        out.push_str(summary);
        out.push('\n');
    }
    if let Some(transcript) = transcript.map(str::trim).filter(|t| !t.is_empty()) {
        out.push_str("\nTranscript:\n");
        out.push_str(transcript);
        out.push('\n');
    }
    out
}

#[derive(Deserialize)]
struct Answer {
    owners: Vec<String>,
}

/// The model's picks, or `None` unless the answer is the shape asked for
/// with exactly one entry per action. A word other than "me" or "them" is
/// unknown.
pub fn parse(answer: &str, count: usize) -> Option<Vec<Pick>> {
    let json = llm::extract_json(answer)?;
    let answer: Answer = serde_json::from_str(json).ok()?;
    if answer.owners.len() != count {
        return None;
    }
    Some(
        answer
            .owners
            .iter()
            .map(|word| match word.trim().to_lowercase().as_str() {
                "me" => Pick::Me,
                "them" => Pick::Them,
                _ => Pick::Unknown,
            })
            .collect(),
    )
}

/// Me as an action's owner, the way the drawer stores it.
pub fn me_owner(my_name: &str) -> Owner {
    Owner {
        name: Some(my_name.trim().to_string()).filter(|n| !n.is_empty()),
        is_me: true,
        person_id: None,
    }
}

/// What each action is given. Without picks (the model was not asked, or did
/// not answer usefully) every action is mine, to be checked.
pub fn decide(
    action_ids: &[&str],
    picks: Option<&[Pick]>,
    me: &Owner,
    them: Option<&Owner>,
) -> Vec<Assigned> {
    action_ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let pick = picks.and_then(|p| p.get(i)).copied();
            let (owner, guess) = match (pick, them) {
                (Some(Pick::Me), _) => (me.clone(), GUESS_MODEL),
                (Some(Pick::Them), Some(them)) => (them.clone(), GUESS_MODEL),
                _ => (me.clone(), GUESS_DEFAULT),
            };
            Assigned {
                action_id: id.to_string(),
                owner,
                guess,
            }
        })
        .collect()
}

/// The one other person of a meeting, as an owner; `None` unless its
/// calendar event has exactly one attendee who is not me.
async fn the_other<R: Runtime>(
    app: &AppHandle<R>,
    pool: &SqlitePool,
    meeting_id: &str,
) -> Option<Owner> {
    let accounts = crate::fork::people::my_accounts(app);
    let me = Me::new(&accounts);
    let past = crate::fork::upcoming::store::past_meetings(pool)
        .await
        .ok()?;
    let event = past
        .iter()
        .find(|m| m.meeting_id == meeting_id)?
        .event
        .as_ref()?;
    let there = others(event, &me);
    let [person] = there.as_slice() else {
        return None;
    };
    let key = person_key(person)?;
    let saved = crate::fork::people::store::list(pool)
        .await
        .ok()?
        .into_iter()
        .find(|p| p.key == key);
    let clean = |t: &Option<String>| {
        t.as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
    };
    let name = saved
        .as_ref()
        .and_then(|p| clean(&p.name).or_else(|| clean(&p.email)))
        .or_else(|| clean(&person.name))
        .or_else(|| clean(&person.email))?;
    Some(Owner {
        name: Some(name),
        is_me: false,
        person_id: saved.map(|p| p.id),
    })
}

/// Asks the summary model whose each action of a two-person meeting is.
/// `None` when there is no model, the meeting cannot be read, the material
/// is too long even without the transcript, or the answer is not usable.
async fn ask<R: Runtime>(
    app: &AppHandle<R>,
    pool: &SqlitePool,
    meeting_id: &str,
    my_name: &str,
    their_name: &str,
    tasks: &[&str],
) -> Option<Vec<Pick>> {
    let model = llm::resolve(app, pool).await.ok()?;
    let (doc, _) = crate::fork::export::gather::load(pool, meeting_id)
        .await
        .ok()??;
    let transcript = crate::fork::autosummary::transcript_text(&doc);
    let summary = doc.summary_markdown.as_deref();
    let fits = |user: &str| {
        llm::estimate_tokens(SYSTEM_PROMPT) + llm::estimate_tokens(user)
            <= model.token_threshold().saturating_mul(4) / 5
    };
    let mut user = user_prompt(my_name, their_name, tasks, summary, Some(&transcript));
    if !fits(&user) {
        user = user_prompt(my_name, their_name, tasks, summary, None);
        if !fits(&user) {
            log::info!(
                "Action owners of meeting {}: too long for the model, not asked",
                meeting_id
            );
            return None;
        }
    }
    let cancel = CancellationToken::new();
    let answer = tokio::time::timeout(
        ASK_LIMIT,
        llm::complete(&model, SYSTEM_PROMPT, &user, &cancel),
    )
    .await;
    cancel.cancel();
    match answer {
        Ok(Ok(answer)) => {
            let picks = parse(&answer, tasks.len());
            if picks.is_none() {
                log::warn!(
                    "Action owners of meeting {}: the model's answer was not the list asked for",
                    meeting_id
                );
            }
            picks
        }
        Ok(Err(_)) => {
            log::warn!(
                "Action owners of meeting {}: the model call failed",
                meeting_id
            );
            None
        }
        Err(_) => {
            log::warn!(
                "Action owners of meeting {}: the model took too long",
                meeting_id
            );
            None
        }
    }
}

/// Fills in the owner of every meeting action that has none (of one
/// meeting, or all). The model is only asked for the one meeting whose
/// summary was just read: at launch (`meeting_id` = `None`) older actions
/// are simply given to me, to be checked, so no old meeting is sent anywhere.
/// Returns whether any owner was filled in.
pub async fn run<R: Runtime>(
    app: &AppHandle<R>,
    pool: &SqlitePool,
    meeting_id: Option<&str>,
) -> bool {
    let unowned = match store::unowned(pool, meeting_id).await {
        Ok(rows) if rows.is_empty() => return false,
        Ok(rows) => rows,
        Err(e) => {
            log::warn!("Could not read the actions without an owner: {}", e);
            return false;
        }
    };
    let my_name = crate::fork::speakers::settings::load(app).my_name;
    let me = me_owner(&my_name);
    let mut by_meeting: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
    for (id, meeting, task) in &unowned {
        by_meeting
            .entry(meeting.as_str())
            .or_default()
            .push((id.as_str(), task.as_str()));
    }
    let mut assigned = Vec::new();
    for (meeting, rows) in by_meeting {
        let ids: Vec<&str> = rows.iter().map(|r| r.0).collect();
        let tasks: Vec<&str> = rows.iter().map(|r| r.1).collect();
        let mut them = None;
        let mut picks = None;
        if meeting_id == Some(meeting) {
            them = the_other(app, pool, meeting).await;
            if let Some(them) = &them {
                let their_name = them.name.as_deref().unwrap_or("");
                picks = ask(app, pool, meeting, &my_name, their_name, &tasks).await;
            }
        }
        let given = decide(&ids, picks.as_deref(), &me, them.as_ref());
        log::info!(
            "Action owners of meeting {}: {} filled in ({} to check)",
            meeting,
            given.len(),
            given.iter().filter(|a| a.guess == GUESS_DEFAULT).count()
        );
        assigned.extend(given);
    }
    if let Err(e) = store::assign(pool, &assigned).await {
        log::warn!("Could not save the filled-in action owners: {}", e);
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ed() -> Owner {
        Owner {
            name: Some("Ed Example".into()),
            is_me: false,
            person_id: Some("person-1".into()),
        }
    }

    #[test]
    fn the_question_lists_the_actions_in_order_and_names_both_people() {
        let prompt = user_prompt(
            "Stu",
            "Ed Example",
            &["Send the deck", " Book the room "],
            Some("## Summary\nWe agreed the plan."),
            Some("[00:01] Me: I will book the room"),
        );
        assert!(prompt.contains("\"me\" is Stu"));
        assert!(prompt.contains("\"them\" is Ed Example"));
        assert!(prompt.contains("1. Send the deck\n2. Book the room\n"));
        assert!(prompt.contains("\nSummary:\n## Summary"));
        assert!(prompt.contains("\nTranscript:\n[00:01] Me:"));
    }

    #[test]
    fn the_transcript_can_be_left_out() {
        let prompt = user_prompt("", "", &["Send the deck"], None, None);
        assert!(!prompt.contains("Transcript:"));
        assert!(!prompt.contains("Summary:"));
        assert!(prompt.contains("the other person"));
    }

    #[test]
    fn an_answer_is_read_only_in_the_shape_asked_for() {
        assert_eq!(
            parse("{\"owners\":[\"me\",\"Them\",\"unknown\"]}", 3),
            Some(vec![Pick::Me, Pick::Them, Pick::Unknown])
        );
        // Prose and a code fence around it are ignored.
        assert_eq!(
            parse("Here you go:\n```json\n{\"owners\": [\"them\"]}\n```", 1),
            Some(vec![Pick::Them])
        );
        // Another word is unknown, never a guess.
        assert_eq!(parse("{\"owners\":[\"Ed\"]}", 1), Some(vec![Pick::Unknown]));
        // The wrong number of entries, another shape or no JSON: not usable.
        assert_eq!(parse("{\"owners\":[\"me\"]}", 2), None);
        assert_eq!(parse("[\"me\"]", 1), None);
        assert_eq!(parse("me", 1), None);
    }

    #[test]
    fn picks_become_owners_and_everything_else_is_mine_to_check() {
        let me = me_owner("Stu");
        let them = ed();
        let given = decide(
            &["a1", "a2", "a3"],
            Some(&[Pick::Me, Pick::Them, Pick::Unknown]),
            &me,
            Some(&them),
        );
        assert_eq!(given[0].owner, me);
        assert_eq!(given[0].guess, GUESS_MODEL);
        assert_eq!(given[1].owner, them);
        assert_eq!(given[1].guess, GUESS_MODEL);
        assert_eq!(given[2].owner, me);
        assert_eq!(given[2].guess, GUESS_DEFAULT);
    }

    #[test]
    fn without_an_answer_every_action_is_mine_to_check() {
        let me = me_owner("");
        assert_eq!(me.name, None);
        assert!(me.is_me);
        for given in decide(&["a1", "a2"], None, &me, Some(&ed())) {
            assert_eq!(given.owner, me);
            assert_eq!(given.guess, GUESS_DEFAULT);
        }
        // "them" without a known other person is mine to check too.
        let given = decide(&["a1"], Some(&[Pick::Them]), &me, None);
        assert_eq!(given[0].guess, GUESS_DEFAULT);
    }
}
