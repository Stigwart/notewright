//! FORK: F11 - running a quick action and cancelling it. One run per meeting
//! at a time. A run stores nothing: the panel holds the answer until I copy,
//! save or use it. Nothing here logs material, prompts or answers.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Mutex;

use sqlx::SqlitePool;
use tauri::{AppHandle, Manager, Runtime};
use tokio_util::sync::CancellationToken;

use super::input::{self, Material, Prompt};
use super::{builtin, store, QuickAction, QuickResult};
use crate::fork::llm::{self, LlmError};
use crate::state::AppState;

/// Longest answer kept, in characters; a model that runs on is cut here.
pub const MAX_ANSWER_CHARS: usize = 100_000;
pub const ANSWER_CUT: &str = "The answer was very long and has been cut short.";
pub const ALREADY_RUNNING: &str = "Another quick action is still running for this meeting.";
pub const NOT_FOR_PREVIEWS: &str = "Quick actions do not run on template previews.";
pub const NO_MEETING: &str = "This meeting no longer exists.";
pub const EMPTY_ANSWER: &str = "The model returned nothing.";
pub const REASONING_LEFT: &str =
    "The model's answer still contained its reasoning, so it was not kept. Try again, or choose another model in Settings.";

/// The cancellation token of each meeting's running quick action.
static RUNNING: Mutex<Option<HashMap<String, CancellationToken>>> = Mutex::new(None);

/// Holds a meeting's place in [`RUNNING`] and gives it up when dropped, so a
/// run that fails or panics never blocks the next one.
struct Running {
    meeting_id: String,
}

impl Running {
    fn start(meeting_id: &str) -> Result<(Running, CancellationToken), String> {
        let mut guard = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        let map = guard.get_or_insert_with(HashMap::new);
        if map.contains_key(meeting_id) {
            return Err(ALREADY_RUNNING.to_string());
        }
        let token = CancellationToken::new();
        map.insert(meeting_id.to_string(), token.clone());
        Ok((
            Running {
                meeting_id: meeting_id.to_string(),
            },
            token,
        ))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let mut guard = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(map) = guard.as_mut() {
            map.remove(&self.meeting_id);
        }
    }
}

/// Cancels the meeting's running quick action, if any.
pub fn cancel(meeting_id: &str) {
    let guard = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(token) = guard.as_ref().and_then(|map| map.get(meeting_id)) {
        token.cancel();
    }
}

/// The prompt for a run and the model that will answer it.
pub struct Prepared<M> {
    pub prompt: Prompt,
    /// `provider:model`
    pub label: String,
    pub model: M,
}

/// Cuts an answer to [`MAX_ANSWER_CHARS`]; true if it was cut.
fn cap(answer: &str) -> (String, bool) {
    match answer.char_indices().nth(MAX_ANSWER_CHARS) {
        Some((at, _)) => (answer[..at].trim_end().to_string(), true),
        None => (answer.to_string(), false),
    }
}

fn join_notices(first: Option<String>, second: Option<&str>) -> Option<String> {
    match (first, second) {
        (Some(a), Some(b)) => Some(format!("{} {}", a, b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b.to_string()),
        (None, None) => None,
    }
}

/// Cleans an answer the way generated summaries are cleaned: reasoning
/// blocks (`<think>...</think>`) and a fence wrapped round the whole answer
/// are removed. An answer with nothing left, or with reasoning that could not
/// be removed, is not kept.
fn clean(answer: &str) -> Result<String, String> {
    use crate::summary::processor::{clean_llm_markdown_detailed, contains_reasoning_marker};
    let cleaned = clean_llm_markdown_detailed(answer);
    if contains_reasoning_marker(&cleaned.markdown) {
        return Err(REASONING_LEFT.to_string());
    }
    if cleaned.markdown.is_empty() {
        return Err(EMPTY_ANSWER.to_string());
    }
    Ok(cleaned.markdown)
}

/// One run, with the gathering of material and the model call passed in so
/// the rules (one run per meeting, previews refused, cancellation, empty and
/// very long answers) can be tested without the app or a model.
pub async fn run_core<M, P, PF, C, CF>(
    meeting_id: &str,
    action: &QuickAction,
    prepare: P,
    complete: C,
) -> Result<QuickResult, String>
where
    P: FnOnce() -> PF,
    PF: Future<Output = Result<Prepared<M>, String>>,
    C: FnOnce(M, Prompt, CancellationToken) -> CF,
    CF: Future<Output = Result<String, LlmError>>,
{
    if crate::fork::templates::preview::is_preview(meeting_id) {
        return Err(NOT_FOR_PREVIEWS.to_string());
    }
    let (_running, token) = Running::start(meeting_id)?;
    let prepared = tokio::select! {
        prepared = prepare() => prepared?,
        _ = token.cancelled() => return Err(LlmError::Cancelled.to_string()),
    };
    if token.is_cancelled() {
        return Err(LlmError::Cancelled.to_string());
    }
    let Prepared {
        prompt,
        label,
        model,
    } = prepared;
    let notice = prompt.notice.clone();
    let answer = complete(model, prompt, token.clone())
        .await
        .map_err(|e| e.to_string())?;
    if token.is_cancelled() {
        return Err(LlmError::Cancelled.to_string());
    }
    let markdown = clean(&answer)?;
    let (markdown, cut) = cap(&markdown);
    Ok(QuickResult {
        action_id: action.id.clone(),
        name: action.name.clone(),
        markdown,
        model: label,
        output: action.output.clone(),
        notice: join_notices(notice, cut.then_some(ANSWER_CUT)),
    })
}

/// The attendees' names (or addresses, when there is no name) for the
/// prompt's header, leaving out me: the same rule as "Open in Mail".
fn attendee_names(
    attendees: &[crate::fork::export::document::Attendee],
    mine: &[String],
) -> Vec<String> {
    attendees
        .iter()
        .filter(|a| {
            !a.email
                .as_deref()
                .is_some_and(|e| super::mail::is_mine(e, mine))
        })
        .filter_map(|a| {
            a.name
                .clone()
                .or_else(|| a.email.clone())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .collect()
}

/// "Thursday 3 December 2026, 14:05"
fn local_date(doc: &crate::fork::export::document::MeetingDoc) -> String {
    doc.start.format("%A %-d %B %Y, %H:%M").to_string()
}

/// Gathers the meeting's material and the summary model, and builds the prompt.
async fn prepare<R: Runtime>(
    app: &AppHandle<R>,
    pool: &SqlitePool,
    meeting_id: &str,
    action: &QuickAction,
) -> Result<Prepared<llm::ResolvedModel>, String> {
    let (doc, _) = crate::fork::export::gather::load(pool, meeting_id)
        .await
        .map_err(|e| {
            log::error!(
                "Could not read meeting {} for a quick action: {}",
                meeting_id,
                e
            );
            "This meeting could not be read.".to_string()
        })?
        .ok_or_else(|| NO_MEETING.to_string())?;
    let model = llm::resolve(app, pool).await?;
    let mine = super::mail::my_emails_for_meeting(app, pool, meeting_id).await;
    let attendees = doc
        .calendar
        .as_ref()
        .map(|c| attendee_names(&c.attendees, &mine))
        .unwrap_or_default();
    let actions = if action.builtin && builtin::reads_actions(&action.id) {
        crate::fork::actions::store::actions(pool, meeting_id)
            .await
            .map_err(|e| {
                log::error!(
                    "Could not read the actions of meeting {} for a quick action: {}",
                    meeting_id,
                    e
                );
                "This meeting's actions could not be read.".to_string()
            })?
    } else {
        Vec::new()
    };
    let transcript = crate::fork::autosummary::transcript_text(&doc);
    let material = Material {
        title: crate::fork::calendar::matching::without_prefix(&doc.title).to_string(),
        local_date: local_date(&doc),
        attendees,
        my_name: crate::fork::speakers::settings::load(app).my_name,
        summary: doc.summary_markdown.clone(),
        notes: doc.notes.as_ref().map(|n| n.markdown.clone()),
        transcript: (!transcript.trim().is_empty()).then_some(transcript),
        actions,
    };
    let label = model.label();
    let prompt = input::build(action, &material, model.token_threshold(), &label)?;
    Ok(Prepared {
        prompt,
        label,
        model,
    })
}

/// Runs `action` on a meeting with the summary model chosen in Settings.
pub async fn run<R: Runtime>(
    app: &AppHandle<R>,
    pool: &SqlitePool,
    meeting_id: &str,
    action: &QuickAction,
) -> Result<QuickResult, String> {
    let started = std::time::Instant::now();
    let result = run_core(
        meeting_id,
        action,
        || prepare(app, pool, meeting_id, action),
        |model, prompt, token| async move {
            llm::complete(&model, &prompt.system, &prompt.user, &token).await
        },
    )
    .await;
    match &result {
        Ok(r) => log::info!(
            "Quick action {} on meeting {} finished in {:.1}s; answer_chars={}, notice={}",
            action.id,
            meeting_id,
            started.elapsed().as_secs_f64(),
            r.markdown.chars().count(),
            r.notice.is_some()
        ),
        Err(e) => log::info!(
            "Quick action {} on meeting {} ended without a result after {:.1}s: {}",
            action.id,
            meeting_id,
            started.elapsed().as_secs_f64(),
            e
        ),
    }
    result
}

/// A summary was generated for the meeting: "Undo replace" must never bring
/// back something older than it.
pub fn summary_completed<R: Runtime>(app: &AppHandle<R>, meeting_id: &str) {
    let Some(pool) = app
        .try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
    else {
        return;
    };
    let meeting_id = meeting_id.to_string();
    tauri::async_runtime::spawn(async move {
        forget_undo_after_new_summary(&pool, &meeting_id).await;
    });
}

/// The work of [`summary_completed`]: forgets the summary kept for "Undo replace".
async fn forget_undo_after_new_summary(pool: &SqlitePool, meeting_id: &str) {
    if crate::fork::templates::preview::is_preview(meeting_id) {
        return;
    }
    if let Err(e) = store::clear_undo(pool, meeting_id).await {
        log::error!(
            "Could not clear the summary undo of meeting {}: {}",
            meeting_id,
            e
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork::quick_actions::{OUTPUT_DOCUMENT, OUTPUT_REPLACE_SUMMARY};
    use std::time::Duration;

    fn action(output: &str) -> QuickAction {
        QuickAction {
            id: "prompt-1".into(),
            name: "Haiku".into(),
            prompt: "Write a haiku.".into(),
            input: "summary".into(),
            output: output.into(),
            builtin: false,
        }
    }

    fn prepared(notice: Option<&str>) -> Prepared<()> {
        Prepared {
            prompt: Prompt {
                system: "system".into(),
                user: "user".into(),
                notice: notice.map(str::to_string),
            },
            label: "ollama:llama3.1".into(),
            model: (),
        }
    }

    async fn answer_with(
        meeting_id: &str,
        output: &str,
        notice: Option<&str>,
        answer: Result<String, LlmError>,
    ) -> Result<QuickResult, String> {
        run_core(
            meeting_id,
            &action(output),
            || async move { Ok(prepared(notice)) },
            |_, prompt, _| async move {
                assert_eq!(
                    (prompt.system.as_str(), prompt.user.as_str()),
                    ("system", "user")
                );
                answer
            },
        )
        .await
    }

    #[tokio::test]
    async fn a_run_returns_the_trimmed_answer_with_the_model_and_output_kind() {
        let result = answer_with(
            "svc-ok",
            OUTPUT_REPLACE_SUMMARY,
            Some("Transcript left out: too long for this model."),
            Ok("\n  ## Short\n- one  \n".into()),
        )
        .await
        .unwrap();
        assert_eq!(
            result,
            QuickResult {
                action_id: "prompt-1".into(),
                name: "Haiku".into(),
                markdown: "## Short\n- one".into(),
                model: "ollama:llama3.1".into(),
                output: OUTPUT_REPLACE_SUMMARY.into(),
                notice: Some("Transcript left out: too long for this model.".into()),
            }
        );
    }

    #[tokio::test]
    async fn an_empty_answer_is_an_error() {
        assert_eq!(
            answer_with("svc-empty", OUTPUT_DOCUMENT, None, Ok(" \n ".into())).await,
            Err(EMPTY_ANSWER.to_string())
        );
    }

    #[tokio::test]
    async fn reasoning_is_removed_from_the_answer() {
        let result = answer_with(
            "svc-think",
            OUTPUT_DOCUMENT,
            None,
            Ok("<think>\nThe user wants a haiku.\n</think>\n\n## Haiku\nSoft rain".into()),
        )
        .await
        .unwrap();
        assert_eq!(result.markdown, "## Haiku\nSoft rain");
        let result = answer_with(
            "svc-think",
            OUTPUT_DOCUMENT,
            None,
            Ok("<thinking>plan</thinking>Text".into()),
        )
        .await
        .unwrap();
        assert_eq!(result.markdown, "Text");
    }

    #[tokio::test]
    async fn an_answer_wrapped_in_a_markdown_fence_is_unwrapped() {
        for answer in [
            "```markdown\n## Short\n- one\n```",
            "  ```\n## Short\n- one\n```\n",
            "<think>x</think>```markdown\r\n## Short\n- one\n```",
        ] {
            let result = answer_with("svc-fence", OUTPUT_REPLACE_SUMMARY, None, Ok(answer.into()))
                .await
                .unwrap();
            assert_eq!(result.markdown, "## Short\n- one", "{:?}", answer);
        }
    }

    #[tokio::test]
    async fn an_answer_that_is_only_reasoning_is_the_empty_answer_error() {
        for answer in [
            "<think>only thoughts</think>",
            "```markdown\n```",
            "<think>a</think>\n```\n```",
        ] {
            assert_eq!(
                answer_with("svc-only-think", OUTPUT_DOCUMENT, None, Ok(answer.into())).await,
                Err(EMPTY_ANSWER.to_string()),
                "{:?}",
                answer
            );
        }
    }

    #[tokio::test]
    async fn reasoning_that_cannot_be_removed_is_refused() {
        for answer in [
            "<think>never closed\n## Haiku",
            "thoughts</think>\n## Haiku",
        ] {
            assert_eq!(
                answer_with("svc-open-think", OUTPUT_DOCUMENT, None, Ok(answer.into())).await,
                Err(REASONING_LEFT.to_string()),
                "{:?}",
                answer
            );
        }
    }

    #[tokio::test]
    async fn model_errors_are_their_plain_sentences() {
        assert_eq!(
            answer_with("svc-err", OUTPUT_DOCUMENT, None, Err(LlmError::Failed)).await,
            Err("The model could not be reached or returned an error.".to_string())
        );
        assert_eq!(
            answer_with("svc-err", OUTPUT_DOCUMENT, None, Err(LlmError::TimedOut)).await,
            Err("The model did not answer.".to_string())
        );
    }

    #[tokio::test]
    async fn preparation_errors_are_returned_and_free_the_meeting() {
        let result = run_core(
            "svc-prep",
            &action(OUTPUT_DOCUMENT),
            || async { Err::<Prepared<()>, _>("This meeting has no summary yet.".to_string()) },
            |_, _, _| async { Ok("never".to_string()) },
        )
        .await;
        assert_eq!(result, Err("This meeting has no summary yet.".to_string()));
        assert!(
            answer_with("svc-prep", OUTPUT_DOCUMENT, None, Ok("x".into()))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_very_long_answer_is_cut_with_a_notice() {
        let long = "é".repeat(MAX_ANSWER_CHARS + 50);
        let result = answer_with("svc-long", OUTPUT_DOCUMENT, None, Ok(long))
            .await
            .unwrap();
        assert_eq!(result.markdown.chars().count(), MAX_ANSWER_CHARS);
        assert_eq!(result.notice.as_deref(), Some(ANSWER_CUT));
        let result = answer_with(
            "svc-long",
            OUTPUT_DOCUMENT,
            Some("Transcript left out: too long for this model."),
            Ok("x".repeat(MAX_ANSWER_CHARS + 1)),
        )
        .await
        .unwrap();
        assert_eq!(
            result.notice.as_deref(),
            Some("Transcript left out: too long for this model. The answer was very long and has been cut short.")
        );
    }

    #[tokio::test]
    async fn a_newly_generated_summary_ends_undo_replace() {
        use crate::fork::export::store::test_support::*;
        let pool = pool().await;
        let generated = r###"{"markdown":"## Long"}"###;
        for id in ["m1", "fork-preview-1"] {
            insert_meeting(&pool, id, "Sync", "2026-12-03T10:00:00+00:00", None).await;
            insert_summary(&pool, id, "completed", Some(generated)).await;
            store::replace_summary(&pool, id, "Short")
                .await
                .unwrap()
                .unwrap();
            assert!(store::can_undo(&pool, id).await.unwrap());
        }
        forget_undo_after_new_summary(&pool, "m1").await;
        assert!(!store::can_undo(&pool, "m1").await.unwrap());
        assert_eq!(
            store::undo_replace(&pool, "m1").await.unwrap(),
            Err(store::Refused::NothingToUndo)
        );
        // Template previews are left alone, like every other hook.
        forget_undo_after_new_summary(&pool, "fork-preview-1").await;
        assert!(store::can_undo(&pool, "fork-preview-1").await.unwrap());
        // A meeting without anything kept is fine.
        forget_undo_after_new_summary(&pool, "nothing-kept").await;
    }

    #[test]
    fn the_prompt_names_the_attendees_except_me() {
        use crate::fork::export::document::Attendee;
        let person = |name: Option<&str>, email: Option<&str>| Attendee {
            name: name.map(str::to_string),
            email: email.map(str::to_string),
        };
        let attendees = vec![
            person(Some("Ed"), Some("ed@example.com")),
            person(Some("Stuart"), Some("Stuart@Example.com")),
            person(Some("Me at work"), Some("work@corp.example")),
            person(None, Some("sam@example.com")),
            person(Some("Room"), None),
            person(Some("  "), None),
        ];
        let mine = super::super::mail::my_emails(
            &["stuart@example.com".to_string()],
            Some("WORK@corp.example"),
        );
        assert_eq!(
            attendee_names(&attendees, &mine),
            vec!["Ed", "sam@example.com", "Room"]
        );
    }

    #[tokio::test]
    async fn template_previews_are_refused() {
        assert_eq!(
            answer_with("fork-preview-123", OUTPUT_DOCUMENT, None, Ok("x".into())).await,
            Err(NOT_FOR_PREVIEWS.to_string())
        );
    }

    /// Starts a run that waits for its model until cancelled.
    fn slow_run(meeting_id: &'static str) -> tokio::task::JoinHandle<Result<QuickResult, String>> {
        tokio::spawn(async move {
            run_core(
                meeting_id,
                &action(OUTPUT_DOCUMENT),
                || async { Ok(prepared(None)) },
                |_, _, token: CancellationToken| async move {
                    token.cancelled().await;
                    Err(LlmError::Cancelled)
                },
            )
            .await
        })
    }

    async fn wait_until_running(meeting_id: &str) {
        for _ in 0..200 {
            let running = RUNNING
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|m| m.contains_key(meeting_id));
            if running {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("the run never started");
    }

    #[tokio::test]
    async fn a_second_run_on_the_same_meeting_is_refused_and_another_meeting_is_not() {
        let first = slow_run("svc-busy");
        wait_until_running("svc-busy").await;
        assert_eq!(
            answer_with("svc-busy", OUTPUT_DOCUMENT, None, Ok("x".into())).await,
            Err(ALREADY_RUNNING.to_string())
        );
        assert!(
            answer_with("svc-other", OUTPUT_DOCUMENT, None, Ok("x".into()))
                .await
                .is_ok()
        );
        cancel("svc-busy");
        assert_eq!(first.await.unwrap(), Err("Cancelled.".to_string()));
        assert!(
            answer_with("svc-busy", OUTPUT_DOCUMENT, None, Ok("x".into()))
                .await
                .is_ok(),
            "the meeting is free again"
        );
    }

    #[tokio::test]
    async fn cancelling_stops_the_run_with_cancelled() {
        let run = slow_run("svc-cancel");
        wait_until_running("svc-cancel").await;
        cancel("svc-cancel");
        assert_eq!(run.await.unwrap(), Err(LlmError::Cancelled.to_string()));
        cancel("svc-cancel"); // nothing running: no effect
    }

    #[tokio::test]
    async fn cancelling_while_the_material_is_gathered_stops_before_the_model() {
        let run = tokio::spawn(async {
            run_core(
                "svc-cancel-early",
                &action(OUTPUT_DOCUMENT),
                || async {
                    tokio::time::sleep(Duration::from_secs(30)).await;
                    Ok(prepared(None))
                },
                // Had the model been called, the result would say it failed.
                |_, _, _| async { Err::<String, _>(LlmError::Failed) },
            )
            .await
        });
        wait_until_running("svc-cancel-early").await;
        cancel("svc-cancel-early");
        assert_eq!(run.await.unwrap(), Err("Cancelled.".to_string()));
    }
}
