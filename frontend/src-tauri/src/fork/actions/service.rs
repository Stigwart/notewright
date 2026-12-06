//! FORK: F10 - runs an extraction in the background after a summary has
//! really completed, or when I ask for one. One extraction at a time across
//! the app; a second request for a meeting already waiting or running is
//! ignored. It never fails or delays the summary or the export: the summary's
//! folder is written first, and again once the run has finished.
//!
//! Logs carry meeting ids, counts and statuses only: never the prompt, the
//! answer, or any action or decision text.

use std::collections::HashSet;
use std::future::Future;
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tokio::sync::MutexGuard;
use tokio_util::sync::CancellationToken;

use super::extract::{self, Checkbox, Context, Extracted};
use super::model::{Action, STATUS_DONE, STATUS_FAILED, STATUS_RUNNING};
use super::store;
use super::EVENT_ACTIONS;
use crate::fork::autosummary::transcript_text;
use crate::fork::db_lock;
use crate::fork::export::document::MeetingDoc;
use crate::fork::export::gather;
use crate::fork::llm::{self, LlmError, ResolvedModel};
use crate::fork::templates::preview;
use crate::state::AppState;

/// Event status after I changed an item (the run's own statuses are
/// `running`, `done` and `failed`).
pub const STATUS_CHANGED: &str = "changed";
/// A run that was still going when the app quit, shown at the next launch.
pub const INTERRUPTED: &str = "Stopped when the app quit.";
/// The meeting's data could not be read.
const UNREADABLE_MEETING: &str = "The meeting could not be read.";
/// Writing the result failed.
const NOT_SAVED: &str = "The actions could not be saved.";

/// `fork-actions` payload.
#[derive(Debug, Clone, Serialize)]
pub struct ActionsEvent {
    pub meeting_id: String,
    /// `running` | `done` | `failed` | `changed`
    pub status: &'static str,
}

/// One extraction at a time across the app.
static RUN_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// Serialises my edits with the moments an extraction reads and replaces a
/// meeting's rows, so the merge always sees what it replaces.
static EDIT_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// Meetings with an extraction waiting or running.
static ACTIVE: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// Held while an item is changed by hand (see [`EDIT_LOCK`]).
pub(super) async fn edit_lock() -> MutexGuard<'static, ()> {
    EDIT_LOCK.lock().await
}

/// Marks a meeting as having an extraction; cleared when dropped.
struct Claim(String);

impl Claim {
    fn take(meeting_id: &str) -> Option<Claim> {
        let mut guard = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .get_or_insert_with(HashSet::new)
            .insert(meeting_id.to_string())
            .then(|| Claim(meeting_id.to_string()))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        let mut guard = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(active) = guard.as_mut() {
            active.remove(&self.0);
        }
    }
}

/// The model, as the extraction uses it. The app passes the summary model
/// chosen in Settings; tests pass recorded answers.
pub(crate) trait Completer {
    /// `provider:model`
    fn label(&self) -> String;
    fn token_threshold(&self) -> usize;
    async fn complete(&self, system: &str, user: &str) -> Result<String, LlmError>;
}

impl Completer for ResolvedModel {
    fn label(&self) -> String {
        ResolvedModel::label(self)
    }

    fn token_threshold(&self) -> usize {
        ResolvedModel::token_threshold(self)
    }

    async fn complete(&self, system: &str, user: &str) -> Result<String, LlmError> {
        llm::complete(self, system, user, &CancellationToken::new()).await
    }
}

/// How a request ended.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Outcome {
    /// A template-preview meeting: never extracted.
    Skipped,
    /// The meeting already has an extraction waiting or running.
    Busy,
    /// The meeting was deleted; nothing is recorded.
    Gone,
    Done,
    /// With the plain-English reason stored on the run.
    Failed(String),
}

/// Where an extraction stopped, before its status is recorded.
enum Step {
    Done {
        model: Option<String>,
    },
    Failed {
        error: String,
        model: Option<String>,
    },
    Gone,
}

/// Runs one extraction for `meeting_id` and records its status. `resolve`
/// gives the model (or the reason there is none); `notify` is told each
/// status as it is recorded.
pub(crate) async fn run<C, M, F>(
    pool: &SqlitePool,
    meeting_id: &str,
    my_name: &str,
    resolve: M,
    notify: impl Fn(&'static str),
) -> Outcome
where
    C: Completer,
    M: FnOnce() -> F,
    F: Future<Output = Result<C, String>>,
{
    if preview::is_preview(meeting_id) {
        return Outcome::Skipped;
    }
    let Some(_claim) = Claim::take(meeting_id) else {
        log::info!(
            "Extraction for meeting {} is already waiting or running",
            meeting_id
        );
        return Outcome::Busy;
    };
    // Shown as running while it waits for its turn.
    if let Err(e) = store::set_run(pool, meeting_id, STATUS_RUNNING, None, None).await {
        return record_error(pool, meeting_id, e).await;
    }
    notify(STATUS_RUNNING);
    let _turn = RUN_LOCK.lock().await;

    let (status, error, model) = match extract_meeting(pool, meeting_id, my_name, resolve).await {
        Step::Gone => {
            log::info!(
                "Meeting {} was deleted during extraction; result discarded",
                meeting_id
            );
            return Outcome::Gone;
        }
        Step::Done { model } => (STATUS_DONE, None, model),
        Step::Failed { error, model } => (STATUS_FAILED, Some(error), model),
    };
    if let Err(e) =
        store::set_run(pool, meeting_id, status, error.as_deref(), model.as_deref()).await
    {
        return record_error(pool, meeting_id, e).await;
    }
    notify(status);
    log::info!("Extraction for meeting {} finished: {}", meeting_id, status);
    match error {
        None => Outcome::Done,
        Some(error) => Outcome::Failed(error),
    }
}

/// A status could not be written: quiet when the meeting is gone (its rows
/// went with it), otherwise logged.
async fn record_error(pool: &SqlitePool, meeting_id: &str, e: sqlx::Error) -> Outcome {
    if !meeting_exists(pool, meeting_id).await {
        return Outcome::Gone;
    }
    log::error!(
        "Could not record the extraction status of meeting {}: {}",
        meeting_id,
        e
    );
    Outcome::Failed(NOT_SAVED.to_string())
}

async fn meeting_exists(pool: &SqlitePool, meeting_id: &str) -> bool {
    sqlx::query_as::<_, (i64,)>("SELECT 1 FROM meetings WHERE id = ?")
        .bind(meeting_id)
        .fetch_optional(pool)
        .await
        .map(|row| row.is_some())
        .unwrap_or(true)
}

/// What the prompt says about the meeting.
fn context(doc: &MeetingDoc, my_name: &str) -> Context {
    Context {
        meeting_id: doc.meeting_id.clone(),
        title: doc.title.clone(),
        start: doc.start,
        my_name: my_name.to_string(),
        attendees: doc
            .calendar
            .iter()
            .flat_map(|c| c.attendees.iter())
            .filter_map(|a| a.name.clone().or_else(|| a.email.clone()))
            .filter(|n| !n.trim().is_empty())
            .collect(),
        summary: doc.summary_markdown.clone(),
        notes: doc.notes.clone(),
        duration: doc.duration_seconds,
    }
}

async fn extract_meeting<C, M, F>(
    pool: &SqlitePool,
    meeting_id: &str,
    my_name: &str,
    resolve: M,
) -> Step
where
    C: Completer,
    M: FnOnce() -> F,
    F: Future<Output = Result<C, String>>,
{
    let doc = match gather::load(pool, meeting_id).await {
        Ok(Some((doc, _))) => doc,
        Ok(None) => return Step::Gone,
        Err(e) => {
            log::error!(
                "Could not read meeting {} for extraction: {}",
                meeting_id,
                e
            );
            return failed(UNREADABLE_MEETING, None);
        }
    };
    let ctx = context(&doc, my_name);
    let boxes = ctx
        .notes
        .as_ref()
        .map(extract::checkboxes)
        .unwrap_or_default();
    // My checkbox lines are saved first, so they exist even if the model fails.
    let mut mine = extract::notes_actions(&ctx, &boxes);
    match save_notes(pool, meeting_id, &mine).await {
        Ok(true) => {}
        Ok(false) => return Step::Gone,
        Err(step) => return step,
    }

    let transcript = transcript_text(&doc);
    let has_notes = ctx.notes.as_ref().is_some_and(|n| !n.is_blank());
    if transcript.trim().is_empty() && !has_notes {
        return Step::Done { model: None };
    }
    let model = match resolve().await {
        Ok(model) => model,
        Err(error) => return failed(&error, None),
    };
    let label = model.label();
    let found = match ask_all(&model, &ctx, &boxes, &transcript, meeting_id).await {
        Ok(found) => found,
        Err(error) => return failed(&error, Some(label)),
    };
    log::info!(
        "Extraction for meeting {} found {} action(s), {} decision(s), {} note update(s)",
        meeting_id,
        found.actions.len(),
        found.decisions.len(),
        found.overrides.len()
    );

    if !found.overrides.is_empty() {
        extract::apply_overrides(&mut mine, &found.overrides);
        match save_notes(pool, meeting_id, &mine).await {
            Ok(true) => {}
            Ok(false) => return Step::Gone,
            Err(step) => return step,
        }
    }
    match save_model(pool, meeting_id, found).await {
        Ok(true) => Step::Done { model: Some(label) },
        Ok(false) => Step::Gone,
        Err(step) => step,
    }
}

fn failed(error: &str, model: Option<String>) -> Step {
    Step::Failed {
        error: error.to_string(),
        model,
    }
}

/// Step 1 of saving: my checkbox actions, merged against the stored rows.
async fn save_notes(
    pool: &SqlitePool,
    meeting_id: &str,
    mine: &[(usize, Action)],
) -> Result<bool, Step> {
    let lines: Vec<Action> = mine.iter().map(|(_, a)| a.clone()).collect();
    let lines = &lines;
    retry_busy(meeting_id, || async move {
        let _edits = edit_lock().await;
        let existing = store::actions_including_deleted(pool, meeting_id).await?;
        let new = extract::merge_notes(&existing, lines.clone());
        let order = extract::notes_order(&existing, lines, &new);
        store::replace_notes_actions(pool, meeting_id, &new, &order).await
    })
    .await
    .or_else(|e| save_failed(meeting_id, e))
}

/// Step 2 of saving: the model's items, merged against the stored rows. A
/// retry merges the same answer again: the model is not asked twice.
async fn save_model(pool: &SqlitePool, meeting_id: &str, found: Extracted) -> Result<bool, Step> {
    let found = &found;
    retry_busy(meeting_id, || async move {
        let _edits = edit_lock().await;
        let actions = store::actions_including_deleted(pool, meeting_id).await?;
        let decisions = store::decisions_including_deleted(pool, meeting_id).await?;
        let (new_actions, new_decisions) = extract::merge_model(
            &actions,
            &decisions,
            found.actions.clone(),
            found.decisions.clone(),
        );
        store::replace_model_items(pool, meeting_id, &new_actions, &new_decisions).await
    })
    .await
    .or_else(|e| save_failed(meeting_id, e))
}

/// Waits before the second and the third try of a save that found the
/// database busy: three tries over about two seconds.
const SAVE_RETRY_WAITS: [Duration; 2] = [Duration::from_millis(500), Duration::from_millis(1500)];

/// Runs `attempt` (one whole save: read, merge, write, in its own
/// transaction) and tries it again while it fails because another
/// connection had the database locked (SQLite code 5 or 6), waiting
/// [`SAVE_RETRY_WAITS`] in between. Any other error is returned at once. A
/// failed try wrote nothing (its transaction rolled back), and no lock is
/// held while it waits: `attempt` takes the edit lock itself.
async fn retry_busy<T, F, Fut>(meeting_id: &str, mut attempt: F) -> Result<T, sqlx::Error>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, sqlx::Error>>,
{
    let mut tries = 0;
    let mut busy_code = None;
    let result = loop {
        tries += 1;
        match attempt().await {
            Err(e) if db_lock::is_busy(&e) && tries <= SAVE_RETRY_WAITS.len() => {
                busy_code = db_lock::sqlite_code(&e);
                tokio::time::sleep(SAVE_RETRY_WAITS[tries - 1]).await;
            }
            other => break other,
        }
    };
    if tries > 1 {
        log::warn!(
            "Saving the extraction of meeting {} took {} tries: database busy (code {}); {}",
            meeting_id,
            tries,
            busy_code.unwrap_or_default(),
            if result.is_ok() { "saved" } else { "gave up" }
        );
    }
    result
}

fn save_failed(meeting_id: &str, e: sqlx::Error) -> Result<bool, Step> {
    log::error!(
        "Could not save the extraction of meeting {}: {}",
        meeting_id,
        e
    );
    Err(failed(NOT_SAVED, None))
}

/// One call per transcript piece, then the answers combined.
async fn ask_all<C: Completer>(
    model: &C,
    ctx: &Context,
    boxes: &[Checkbox],
    transcript: &str,
    meeting_id: &str,
) -> Result<Extracted, String> {
    let system = extract::system_prompt();
    let Some(budget) =
        extract::transcript_budget(model.token_threshold(), fixed_tokens(ctx, boxes))
    else {
        log::warn!(
            "Extraction for meeting {} stopped: the summary and notes leave no room for the transcript in the model's limit",
            meeting_id
        );
        return Err(extract::TOO_LONG.to_string());
    };
    let pieces = if llm::estimate_tokens(transcript) <= budget {
        vec![transcript.to_string()]
    } else {
        extract::split_transcript(transcript, budget, llm::estimate_tokens)
    };
    if pieces.len() > 1 {
        log::info!(
            "Extraction for meeting {} is split into {} parts",
            meeting_id,
            pieces.len()
        );
    }
    let mut parts = Vec::with_capacity(pieces.len());
    for (i, piece) in pieces.iter().enumerate() {
        let user = extract::user_prompt(ctx, boxes, piece, Some((i + 1, pieces.len())));
        parts.push(ask(model, &system, &user, ctx, boxes.len(), meeting_id).await?);
    }
    Ok(extract::combine(parts))
}

/// Tokens of every call apart from its transcript: the instructions, the
/// meeting's details, the summary and my notes.
fn fixed_tokens(ctx: &Context, boxes: &[Checkbox]) -> usize {
    llm::estimate_tokens(&extract::system_prompt())
        + llm::estimate_tokens(&extract::user_prompt(ctx, boxes, "", None))
}

/// One question, with one retry if the answer cannot be read.
async fn ask<C: Completer>(
    model: &C,
    system: &str,
    user: &str,
    ctx: &Context,
    boxes: usize,
    meeting_id: &str,
) -> Result<Extracted, String> {
    let answer = model.complete(system, user).await.map_err(no_answer)?;
    let reason = match extract::parse_answer(&answer, ctx, boxes) {
        Ok(found) => return Ok(found),
        Err(reason) => reason,
    };
    log::warn!(
        "The model's answer for meeting {} could not be read; asking once more",
        meeting_id
    );
    let again = model
        .complete(system, &extract::retry_prompt(user, &reason))
        .await
        .map_err(no_answer)?;
    extract::parse_answer(&again, ctx, boxes).map_err(|_| extract::UNREADABLE.to_string())
}

/// The run's error for a model call that gave no answer.
fn no_answer(error: LlmError) -> String {
    match error {
        LlmError::Cancelled | LlmError::TimedOut => llm::NO_ANSWER.to_string(),
        LlmError::Failed => error.to_string(),
    }
}

// ------------------------------------------------------------- the app

fn app_pool<R: Runtime>(app: &AppHandle<R>) -> Option<SqlitePool> {
    app.try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
}

fn emit<R: Runtime>(app: &AppHandle<R>, meeting_id: &str, status: &'static str) {
    let _ = app.emit(
        EVENT_ACTIONS,
        ActionsEvent {
            meeting_id: meeting_id.to_string(),
            status,
        },
    );
}

/// I changed an item: tell the screens and re-export the meeting.
pub(super) fn changed<R: Runtime>(app: &AppHandle<R>, meeting_id: &str) {
    emit(app, meeting_id, STATUS_CHANGED);
    crate::fork::export::hooks::meeting_edited(app, meeting_id);
}

/// At launch: a run still marked running was stopped by the app quitting.
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(pool) = app_pool(&app) else { return };
        match store::fail_running(&pool, INTERRUPTED).await {
            Ok(0) => {}
            Ok(n) => log::info!("{} extraction(s) were stopped when the app quit", n),
            Err(e) => log::warn!("Could not check for unfinished extractions: {}", e),
        }
    });
}

/// Who started an extraction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Trigger {
    /// A summary really completed. `exports`: whether that completion updates
    /// the meeting's files (`fork::export::service::summary_completion_exports`),
    /// decided before the summary's own export runs.
    Summary { exports: bool },
    /// I asked: "Extract", "Try again" or "Extract again".
    User,
}

/// How the meeting's files are updated after a run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ExportAfter {
    /// Exported now, as the summary's own export is
    /// (`fork::export::service::export_now`): the folder written with the
    /// summary gets its actions too.
    Now,
    /// Like any edit (`fork::export::hooks::meeting_edited`): debounced, and
    /// only if "Update files on edit" is on.
    Edited,
}

/// The export a finished run asks for. A run started by a summary updates the
/// files exactly when the summary's own export did (the first summary, or a
/// regenerated one with "Update files on edit" on), also when the run failed
/// (my notes' checkbox actions are saved even then); one I started counts as
/// an edit. Nothing for a run that did not happen (preview, already running)
/// or whose meeting is gone.
pub(crate) fn export_after(trigger: Trigger, outcome: &Outcome) -> Option<ExportAfter> {
    match outcome {
        Outcome::Done | Outcome::Failed(_) => match trigger {
            Trigger::Summary { exports: true } => Some(ExportAfter::Now),
            Trigger::Summary { exports: false } => None,
            Trigger::User => Some(ExportAfter::Edited),
        },
        Outcome::Skipped | Outcome::Busy | Outcome::Gone => None,
    }
}

/// A summary really completed (called from `export::hooks::summary_completed`).
/// `exports`: whether that completion updates the meeting's files.
pub fn summary_completed<R: Runtime>(app: &AppHandle<R>, meeting_id: &str, exports: bool) {
    spawn_run(app, meeting_id, Trigger::Summary { exports });
}

/// Starts an extraction I asked for in the background and returns at once.
pub fn extract<R: Runtime>(app: &AppHandle<R>, meeting_id: &str) {
    spawn_run(app, meeting_id, Trigger::User);
}

/// Runs an extraction, then hands `export` the export the run asks for, if any.
pub(crate) async fn run_and_export<C, M, F, E, EF>(
    pool: &SqlitePool,
    meeting_id: &str,
    my_name: &str,
    trigger: Trigger,
    resolve: M,
    notify: impl Fn(&'static str),
    export: E,
) -> Outcome
where
    C: Completer,
    M: FnOnce() -> F,
    F: Future<Output = Result<C, String>>,
    E: FnOnce(ExportAfter) -> EF,
    EF: Future<Output = ()>,
{
    let outcome = run(pool, meeting_id, my_name, resolve, notify).await;
    if let Some(after) = export_after(trigger, &outcome) {
        export(after).await;
    }
    outcome
}

fn spawn_run<R: Runtime>(app: &AppHandle<R>, meeting_id: &str, trigger: Trigger) {
    if preview::is_preview(meeting_id) {
        return;
    }
    let app = app.clone();
    let meeting_id = meeting_id.to_string();
    tauri::async_runtime::spawn(async move {
        let Some(pool) = app_pool(&app) else { return };
        let my_name = crate::fork::speakers::settings::load(&app).my_name;
        run_and_export(
            &pool,
            &meeting_id,
            &my_name,
            trigger,
            || llm::resolve(&app, &pool),
            |status| emit(&app, &meeting_id, status),
            |after| {
                let (app, meeting_id) = (&app, &meeting_id);
                async move {
                    match after {
                        ExportAfter::Now => {
                            crate::fork::export::service::export_now(app, meeting_id, false).await;
                        }
                        ExportAfter::Edited => {
                            crate::fork::export::hooks::meeting_edited(app, meeting_id);
                        }
                    }
                }
            },
        )
        .await;
    });
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use tokio::sync::Notify;

    use super::super::model::test_support::sample_action;
    use super::super::model::{ORIGIN_MANUAL, ORIGIN_MODEL, ORIGIN_NOTES};
    use super::*;
    use crate::fork::db_lock::test_support::FileDb;
    use crate::fork::export;
    use crate::fork::export::settings::ExportSettings;
    use crate::fork::export::store::test_support::*;

    /// Recorded answers in order, and every prompt it was given.
    struct Fake {
        answers: Mutex<VecDeque<Result<String, LlmError>>>,
        prompts: Mutex<Vec<String>>,
        threshold: usize,
        gate: Option<Arc<Notify>>,
    }

    impl Fake {
        fn new(answers: &[Result<&str, LlmError>]) -> Fake {
            Fake {
                answers: Mutex::new(answers.iter().map(|a| a.map(str::to_string)).collect()),
                prompts: Mutex::new(Vec::new()),
                threshold: 100_000,
                gate: None,
            }
        }

        fn prompts(&self) -> Vec<String> {
            self.prompts.lock().unwrap().clone()
        }
    }

    impl Completer for &Fake {
        fn label(&self) -> String {
            "ollama:test".into()
        }

        fn token_threshold(&self) -> usize {
            self.threshold
        }

        async fn complete(&self, _system: &str, user: &str) -> Result<String, LlmError> {
            if let Some(gate) = &self.gate {
                gate.notified().await;
            }
            self.prompts.lock().unwrap().push(user.to_string());
            self.answers
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(Ok("{}".into()))
        }
    }

    const GOOD: &str = r#"{"actions":[{"task":"Send the pricing deck","owner":"Ed","owner_is_me":false,"due":"2026-12-11","due_text":"next Friday","at":"00:04","note":null}],"decisions":[{"decision":"Keep the annual plan","at":"00:02"}]}"#;

    async fn meeting(pool: &SqlitePool, id: &str) {
        insert_meeting(pool, id, "Pricing sync", "2026-12-04T10:30:00+00:00", None).await;
        insert_segment(
            pool,
            id,
            1,
            "We keep the annual plan.",
            Some(2.0),
            Some(3.5),
        )
        .await;
        insert_segment(
            pool,
            id,
            2,
            "Ed will send the deck by next Friday.",
            Some(4.0),
            Some(6.0),
        )
        .await;
    }

    async fn notes(pool: &SqlitePool, id: &str, markdown: &str) {
        let notes = crate::fork::notes::Notes {
            markdown: markdown.into(),
            line_times: vec![Some(5.0)],
        }
        .normalised();
        crate::fork::notes::store::save(pool, id, &notes)
            .await
            .unwrap();
    }

    async fn go(pool: &SqlitePool, id: &str, fake: &Fake) -> Outcome {
        run(
            pool,
            id,
            "Stuart",
            || async { Ok::<_, String>(fake) },
            |_| {},
        )
        .await
    }

    fn tasks(list: &[Action]) -> Vec<&str> {
        list.iter().map(|a| a.task.as_str()).collect()
    }

    #[tokio::test]
    async fn a_good_answer_is_stored_with_every_field() {
        let pool = pool().await;
        meeting(&pool, "svc-good").await;
        let fake = Fake::new(&[Ok(GOOD)]);
        let statuses = Mutex::new(Vec::new());
        let outcome = run(
            &pool,
            "svc-good",
            "Stuart",
            || async { Ok::<_, String>(&fake) },
            |s| statuses.lock().unwrap().push(s),
        )
        .await;
        assert_eq!(outcome, Outcome::Done);
        assert_eq!(*statuses.lock().unwrap(), [STATUS_RUNNING, STATUS_DONE]);
        let prompt = &fake.prompts()[0];
        assert!(
            prompt.contains("[00:04] Ed will send the deck by next Friday."),
            "{}",
            prompt
        );
        assert!(prompt.contains("Me: Stuart"));

        let actions = store::actions(&pool, "svc-good").await.unwrap();
        assert_eq!(actions.len(), 1);
        let a = &actions[0];
        assert_eq!(
            (a.task.as_str(), a.owner.as_deref(), a.owner_is_me),
            ("Send the pricing deck", Some("Ed"), false)
        );
        assert_eq!(
            (a.due.as_deref(), a.due_text.as_deref(), a.at_seconds),
            (Some("2026-12-11"), Some("next Friday"), Some(4.0))
        );
        assert_eq!(a.origin, ORIGIN_MODEL);
        let decisions = store::decisions(&pool, "svc-good").await.unwrap();
        assert_eq!(decisions[0].decision, "Keep the annual plan");
        assert_eq!(decisions[0].at_seconds, Some(2.0));
        let run = store::run(&pool, "svc-good").await.unwrap().unwrap();
        assert_eq!(run.status, STATUS_DONE);
        assert_eq!(run.model.as_deref(), Some("ollama:test"));
        assert!(run.error.is_none() && run.finished_at.is_some());
    }

    #[tokio::test]
    async fn a_bad_first_answer_is_retried_once_with_the_error() {
        let pool = pool().await;
        meeting(&pool, "svc-retry").await;
        let fake = Fake::new(&[Ok("Sorry, here you go: actions: none"), Ok(GOOD)]);
        assert_eq!(go(&pool, "svc-retry", &fake).await, Outcome::Done);
        let prompts = fake.prompts();
        assert_eq!(prompts.len(), 2);
        assert!(prompts[1].starts_with(&prompts[0]));
        assert!(prompts[1].contains(
            "Your last answer was not valid: it did not contain a JSON object. Answer with only the JSON object."
        ));
        assert_eq!(store::actions(&pool, "svc-retry").await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn two_bad_answers_fail_and_leave_everything_as_it_was() {
        let pool = pool().await;
        meeting(&pool, "svc-bad").await;
        insert_summary(
            &pool,
            "svc-bad",
            "completed",
            Some(r#"{"markdown":"Summary text"}"#),
        )
        .await;
        let earlier = Fake::new(&[Ok(GOOD)]);
        assert_eq!(go(&pool, "svc-bad", &earlier).await, Outcome::Done);
        let before = store::actions(&pool, "svc-bad").await.unwrap();

        let fake = Fake::new(&[
            Ok("no"),
            Ok(r#"{"actions":[{"task":"x","owner_is_me":"yes"}]}"#),
        ]);
        assert_eq!(
            go(&pool, "svc-bad", &fake).await,
            Outcome::Failed(extract::UNREADABLE.into())
        );
        assert_eq!(fake.prompts().len(), 2, "exactly one retry");
        assert_eq!(store::actions(&pool, "svc-bad").await.unwrap(), before);
        assert_eq!(store::decisions(&pool, "svc-bad").await.unwrap().len(), 1);
        let run = store::run(&pool, "svc-bad").await.unwrap().unwrap();
        assert_eq!(run.status, STATUS_FAILED);
        assert_eq!(
            run.error.as_deref(),
            Some("The model's answer could not be read.")
        );
        let (summary,): (String,) =
            sqlx::query_as("SELECT result FROM summary_processes WHERE meeting_id = 'svc-bad'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(
            summary, r#"{"markdown":"Summary text"}"#,
            "summary untouched"
        );
    }

    #[tokio::test]
    async fn model_errors_fail_with_a_plain_reason_and_no_retry() {
        let pool = pool().await;
        meeting(&pool, "svc-timeout").await;
        let fake = Fake::new(&[Err(LlmError::TimedOut)]);
        assert_eq!(
            go(&pool, "svc-timeout", &fake).await,
            Outcome::Failed("The model did not answer.".into())
        );
        assert_eq!(fake.prompts().len(), 1);
        let fake = Fake::new(&[Err(LlmError::Cancelled)]);
        assert_eq!(
            go(&pool, "svc-timeout", &fake).await,
            Outcome::Failed(llm::NO_ANSWER.into())
        );
        let fake = Fake::new(&[Err(LlmError::Failed)]);
        assert_eq!(
            go(&pool, "svc-timeout", &fake).await,
            Outcome::Failed(llm::FAILED.into())
        );
    }

    #[tokio::test]
    async fn no_model_chosen_fails_with_the_summary_message() {
        let pool = pool().await;
        meeting(&pool, "svc-nomodel").await;
        notes(&pool, "svc-nomodel", "- [ ] Send the deck").await;
        let outcome = run(
            &pool,
            "svc-nomodel",
            "Stuart",
            || async { Err::<&Fake, _>(llm::NO_MODEL.to_string()) },
            |_| {},
        )
        .await;
        assert_eq!(outcome, Outcome::Failed(llm::NO_MODEL.into()));
        let run = store::run(&pool, "svc-nomodel").await.unwrap().unwrap();
        assert_eq!(run.error.as_deref(), Some(llm::NO_MODEL));
        assert_eq!(
            tasks(&store::actions(&pool, "svc-nomodel").await.unwrap()),
            ["Send the deck"]
        );
    }

    #[tokio::test]
    async fn notes_actions_exist_even_when_the_model_fails() {
        let pool = pool().await;
        meeting(&pool, "svc-notes").await;
        notes(
            &pool,
            "svc-notes",
            "- [ ] Send the deck\n- [x] Book the room",
        )
        .await;
        let fake = Fake::new(&[Err(LlmError::Failed)]);
        assert!(matches!(
            go(&pool, "svc-notes", &fake).await,
            Outcome::Failed(_)
        ));
        let actions = store::actions(&pool, "svc-notes").await.unwrap();
        assert_eq!(tasks(&actions), ["Send the deck", "Book the room"]);
        assert!(actions
            .iter()
            .all(|a| a.origin == ORIGIN_NOTES && a.owner_is_me));
        assert_eq!(actions[0].owner.as_deref(), Some("Stuart"));
        assert_eq!(actions[0].at_seconds, Some(5.0));
        assert!(!actions[0].done && actions[1].done);
        assert!(fake.prompts()[0].contains("[N1] - [ ] Send the deck"));
    }

    #[tokio::test]
    async fn the_model_can_change_a_checkbox_owner_and_due_date_only() {
        let pool = pool().await;
        meeting(&pool, "svc-override").await;
        notes(&pool, "svc-override", "- [ ] Send the deck").await;
        let fake = Fake::new(&[Ok(
            r#"{"actions":[{"task":"Ed sends the deck","owner":"Ed","due":"2026-12-11","note":"N1"}],"decisions":[]}"#,
        )]);
        assert_eq!(go(&pool, "svc-override", &fake).await, Outcome::Done);
        let actions = store::actions(&pool, "svc-override").await.unwrap();
        assert_eq!(actions.len(), 1, "not added a second time");
        let a = &actions[0];
        assert_eq!(a.task, "Send the deck");
        assert_eq!(a.origin, ORIGIN_NOTES);
        assert_eq!((a.owner.as_deref(), a.owner_is_me), (Some("Ed"), false));
        assert_eq!(a.due.as_deref(), Some("2026-12-11"));
    }

    /// The click-through's meeting A ("F10 test – Pricing sync"): four
    /// transcript lines and my notes with checkbox lines.
    async fn pricing_sync(pool: &SqlitePool, id: &str) {
        insert_meeting(pool, id, "Pricing sync", "2026-12-04T10:00:00+00:00", None).await;
        for (n, (text, at)) in [
            (
                "We agreed to keep the annual plan at the current price.",
                2.0,
            ),
            (
                "Ed will send the pricing deck to the board by next Friday.",
                40.0,
            ),
            ("I will book the room for the January offsite.", 75.0),
            (
                "Ana will check the contract with legal, no date yet.",
                125.0,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            insert_segment(pool, id, n as u32, text, Some(at), Some(at + 5.0)).await;
        }
        notes(
            pool,
            id,
            "## Follow-up\n- [ ] Send Ed the numbers\n- [x] Share the agenda\n- [ ] Order the cake 🎂 for Friday",
        )
        .await;
    }

    #[tokio::test]
    async fn the_models_own_actions_are_stored_beside_similar_notes_items() {
        let pool = pool().await;
        pricing_sync(&pool, "svc-pricing").await;
        // A good answer: three actions from the transcript (no `note`), one of
        // them close in wording to "Send Ed the numbers", plus the notes lines
        // named without any change.
        let answer = r#"{"actions":[
            {"task":"Send Ed the pricing deck by next Friday","owner":"Ed","owner_is_me":false,"due":"2026-12-11","due_text":"next Friday","at":"00:40","note":null},
            {"task":"Book the room for the January offsite","owner":"Me","owner_is_me":true,"due":null,"due_text":null,"at":"01:15","note":null},
            {"task":"Check the contract with legal","owner":"Ana","owner_is_me":false,"due":null,"due_text":null,"at":"02:05","note":null},
            {"task":"Send Ed the numbers","owner":null,"owner_is_me":true,"due":null,"due_text":null,"at":null,"note":"N1"},
            {"task":"Share the agenda","owner":null,"owner_is_me":true,"due":null,"due_text":null,"at":null,"note":"N2"}],
          "decisions":[{"decision":"Keep the annual plan at the current price","at":"00:02"}]}"#;
        let fake = Fake::new(&[Ok(answer)]);
        assert_eq!(go(&pool, "svc-pricing", &fake).await, Outcome::Done);
        assert_eq!(fake.prompts().len(), 1);

        let actions = store::actions(&pool, "svc-pricing").await.unwrap();
        let find = |task: &str| {
            actions
                .iter()
                .find(|a| a.task == task)
                .unwrap_or_else(|| panic!("{} missing from {:?}", task, tasks(&actions)))
        };
        let deck = find("Send Ed the pricing deck by next Friday");
        assert_eq!(deck.origin, ORIGIN_MODEL);
        assert_eq!(
            (deck.owner.as_deref(), deck.owner_is_me),
            (Some("Ed"), false)
        );
        assert_eq!(
            (
                deck.due.as_deref(),
                deck.due_text.as_deref(),
                deck.at_seconds
            ),
            (Some("2026-12-11"), Some("next Friday"), Some(40.0))
        );
        let room = find("Book the room for the January offsite");
        assert_eq!(
            (
                room.origin.as_str(),
                room.owner.as_deref(),
                room.owner_is_me
            ),
            (ORIGIN_MODEL, Some("Stuart"), true)
        );
        assert_eq!(room.at_seconds, Some(75.0));
        let contract = find("Check the contract with legal");
        assert_eq!(
            (
                contract.origin.as_str(),
                contract.owner.as_deref(),
                contract.due.as_deref()
            ),
            (ORIGIN_MODEL, Some("Ana"), None)
        );

        // My notes line does not take the owner or date of a merely similar item.
        let numbers = find("Send Ed the numbers");
        assert_eq!(numbers.origin, ORIGIN_NOTES);
        assert_eq!(
            (numbers.owner.as_deref(), numbers.owner_is_me),
            (Some("Stuart"), true)
        );
        assert_eq!(
            (numbers.due.as_deref(), numbers.due_text.as_deref()),
            (None, None)
        );
        assert_eq!(actions.len(), 6, "{:?}", tasks(&actions));
        assert_eq!(
            store::decisions(&pool, "svc-pricing").await.unwrap().len(),
            1
        );
    }

    #[tokio::test]
    async fn the_click_through_rows_come_from_one_note_update_and_no_model_action() {
        // The Dev log for the click-through run says the answer was 227
        // characters and held 0 actions, 1 decision and 1 note update. This
        // answer (220 characters) gives exactly the rows that run stored.
        let pool = pool().await;
        pricing_sync(&pool, "svc-click").await;
        let answer = r#"{"actions":[{"task":"Send Ed the numbers","owner":null,"owner_is_me":true,"due":"2026-12-11","due_text":"next Friday","at":null,"note":"N1"}],"decisions":[{"decision":"Keep the annual plan at the current price","at":"00:02"}]}"#;
        assert!(answer.len() <= 227, "{}", answer.len());
        assert_eq!(
            go(&pool, "svc-click", &Fake::new(&[Ok(answer)])).await,
            Outcome::Done
        );
        let actions = store::actions(&pool, "svc-click").await.unwrap();
        assert!(actions.iter().all(|a| a.origin == ORIGIN_NOTES));
        let numbers = actions
            .iter()
            .find(|a| a.task == "Send Ed the numbers")
            .unwrap();
        assert_eq!(
            (
                numbers.owner.as_deref(),
                numbers.due.as_deref(),
                numbers.due_text.as_deref()
            ),
            (Some("Stuart"), Some("2026-12-11"), Some("next Friday"))
        );
    }

    /// The click-through's answer: one note update on N1, one decision.
    const NOTE_UPDATE: &str = r#"{"actions":[{"task":"Send Ed the numbers","owner":null,"owner_is_me":true,"due":"2026-12-11","due_text":"next Friday","at":null,"note":"N1"}],"decisions":[{"decision":"Keep the annual plan at the current price","at":"00:02"}]}"#;

    const NUMBERS: &str = "Send Ed the numbers";
    const AGENDA: &str = "Share the agenda";
    const CAKE: &str = "Order the cake 🎂 for Friday";

    async fn positions(pool: &SqlitePool, id: &str) -> Vec<i64> {
        sqlx::query_as::<_, (i64,)>(
            "SELECT position FROM fork_actions WHERE meeting_id = ? AND deleted = 0 ORDER BY position",
        )
        .bind(id)
        .fetch_all(pool)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.0)
        .collect()
    }

    #[tokio::test]
    async fn notes_actions_keep_the_order_of_the_notes_on_every_run() {
        // P-12 (click-through nit 3): "Share the agenda" is ticked in the
        // notes and the model updates "Send Ed the numbers"; the list still
        // follows the notes, from position 0, run after run, with the same ids.
        let pool = pool().await;
        pricing_sync(&pool, "svc-order").await;
        let mut first_ids: Option<Vec<String>> = None;
        for run in 1..=3 {
            assert_eq!(
                go(&pool, "svc-order", &Fake::new(&[Ok(NOTE_UPDATE)])).await,
                Outcome::Done
            );
            let actions = store::actions(&pool, "svc-order").await.unwrap();
            assert_eq!(tasks(&actions), [NUMBERS, AGENDA, CAKE], "run {}", run);
            assert_eq!(
                positions(&pool, "svc-order").await,
                [0, 1, 2],
                "run {}",
                run
            );
            assert_eq!(actions[0].due.as_deref(), Some("2026-12-11"), "run {}", run);
            assert!(!actions[0].done && actions[1].done && !actions[2].done);
            let ids: Vec<String> = actions.iter().map(|a| a.id.clone()).collect();
            match &first_ids {
                None => first_ids = Some(ids),
                Some(first) => assert_eq!(&ids, first, "run {}: same ids", run),
            }
        }
    }

    #[tokio::test]
    async fn my_changes_in_the_app_stay_and_notes_actions_keep_the_notes_order() {
        let pool = pool().await;
        pricing_sync(&pool, "svc-order-mine").await;
        let again = || Fake::new(&[Ok(NOTE_UPDATE)]);
        assert_eq!(go(&pool, "svc-order-mine", &again()).await, Outcome::Done);
        let stored = store::actions(&pool, "svc-order-mine").await.unwrap();
        let (numbers, agenda, cake) = (&stored[0], &stored[1], &stored[2]);

        // I tick the cake in the app and add an item of my own; the next run
        // replaces "Send Ed the numbers" (the model updates it) and keeps the
        // ticked lines where they were.
        store::set_done(&pool, &cake.id, true).await.unwrap();
        let manual = store::insert_action(
            &pool,
            &sample_action("svc-order-mine", "Added by me", ORIGIN_MANUAL),
        )
        .await
        .unwrap();
        assert_eq!(go(&pool, "svc-order-mine", &again()).await, Outcome::Done);
        let after = store::actions(&pool, "svc-order-mine").await.unwrap();
        assert_eq!(
            tasks(&after),
            [NUMBERS, AGENDA, CAKE, "Added by me"],
            "notes in notes order; my own item after them"
        );
        assert_eq!(after[3].id, manual.id);
        assert!(after[2].done, "ticked in the app stays ticked");
        assert_eq!(positions(&pool, "svc-order-mine").await, [0, 1, 2, 3]);

        // I reword "Send Ed the numbers" and delete "Share the agenda": my
        // wording stays, the model's update no longer applies to it, and the
        // deleted line does not come back.
        let mut edited = numbers.clone();
        edited.task = "Send Ed the Q4 numbers".into();
        edited.due = None;
        edited.due_text = None;
        store::update_action(&pool, &edited).await.unwrap();
        store::delete_action(&pool, &agenda.id).await.unwrap();
        assert_eq!(go(&pool, "svc-order-mine", &again()).await, Outcome::Done);
        let after = store::actions(&pool, "svc-order-mine").await.unwrap();
        assert_eq!(
            tasks(&after),
            ["Send Ed the Q4 numbers", CAKE, "Added by me"]
        );
        assert_eq!(after[0].id, numbers.id);
        assert!(after[0].edited && after[0].due.is_none());
        assert!(after[1].done);
        let deleted = store::actions_including_deleted(&pool, "svc-order-mine")
            .await
            .unwrap()
            .into_iter()
            .filter(|s| s.deleted)
            .map(|s| s.item.id)
            .collect::<Vec<_>>();
        assert_eq!(deleted, [agenda.id.clone()], "still deleted, once");
    }

    #[tokio::test]
    async fn a_line_ticked_in_the_notes_and_unticked_in_the_app_is_ticked_again() {
        // P-9, a known limitation left as it is: the next extraction ticks it
        // again. It keeps its id and its place in the notes order.
        let pool = pool().await;
        pricing_sync(&pool, "svc-order-p9").await;
        assert_eq!(
            go(&pool, "svc-order-p9", &Fake::new(&[Ok(NOTE_UPDATE)])).await,
            Outcome::Done
        );
        let agenda = store::actions(&pool, "svc-order-p9").await.unwrap()[1].clone();
        store::set_done(&pool, &agenda.id, false).await.unwrap();
        assert_eq!(
            go(&pool, "svc-order-p9", &Fake::new(&[Ok(NOTE_UPDATE)])).await,
            Outcome::Done
        );
        let after = store::actions(&pool, "svc-order-p9").await.unwrap();
        assert_eq!(tasks(&after), [NUMBERS, AGENDA, CAKE]);
        assert_eq!(after[1].id, agenda.id);
        assert!(after[1].done, "ticked again from the notes");
    }

    #[tokio::test]
    async fn notes_actions_stay_together_and_other_items_keep_their_order() {
        // A ticked notes line is a kept row; before P-12 the lines replaced
        // around it went after my own item. Now the notes actions stay one
        // group in notes order, where the first of them was; my own item and
        // the model's items keep their order after it.
        let pool = pool().await;
        pricing_sync(&pool, "svc-order-slots").await;
        assert_eq!(
            go(&pool, "svc-order-slots", &Fake::new(&[Ok("{}")])).await,
            Outcome::Done
        );
        let manual = store::insert_action(
            &pool,
            &sample_action("svc-order-slots", "Added by me", ORIGIN_MANUAL),
        )
        .await
        .unwrap();
        let with_model = r#"{"actions":[{"task":"Send Ed the numbers","owner":null,"owner_is_me":true,"due":"2026-12-11","due_text":"next Friday","at":null,"note":"N1"},{"task":"Check the contract with legal","owner":"Ana","owner_is_me":false,"due":null,"due_text":null,"at":"02:05","note":null}],"decisions":[]}"#;
        assert_eq!(
            go(&pool, "svc-order-slots", &Fake::new(&[Ok(with_model)])).await,
            Outcome::Done
        );
        let after = store::actions(&pool, "svc-order-slots").await.unwrap();
        assert_eq!(
            tasks(&after),
            [
                NUMBERS,
                AGENDA,
                CAKE,
                "Added by me",
                "Check the contract with legal"
            ]
        );
        assert_eq!(after[3].id, manual.id);
        assert_eq!(after[4].origin, ORIGIN_MODEL);
        assert_eq!(positions(&pool, "svc-order-slots").await, [0, 1, 2, 3, 4]);
    }

    /// P-13: an item I add by hand, before the first extraction (`mine_first`)
    /// or after it, stays exactly where it was over three "Extract again" runs,
    /// with the notes changed to `runs[i]` before run `i`. `expected[i]` is the
    /// list after run `i`, with "Mine" for my item.
    async fn my_item_stays_put(
        id: &str,
        mine_first: bool,
        first: &str,
        runs: [&str; 3],
        expected: [&[&str]; 3],
    ) {
        let pool = pool().await;
        meeting(&pool, id).await;
        let add_mine = || async {
            store::insert_action(&pool, &sample_action(id, "Mine", ORIGIN_MANUAL))
                .await
                .unwrap()
        };
        let mut mine = None;
        if mine_first {
            mine = Some(add_mine().await);
        }
        notes(&pool, id, first).await;
        assert_eq!(go(&pool, id, &Fake::new(&[Ok("{}")])).await, Outcome::Done);
        if !mine_first {
            mine = Some(add_mine().await);
        }
        let mine = mine.unwrap();
        for (run, (markdown, expected)) in runs.iter().zip(expected).enumerate() {
            notes(&pool, id, markdown).await;
            assert_eq!(go(&pool, id, &Fake::new(&[Ok("{}")])).await, Outcome::Done);
            let after = store::actions(&pool, id).await.unwrap();
            assert_eq!(tasks(&after), expected, "{} run {}", id, run + 1);
            let at = expected.iter().position(|t| *t == "Mine").unwrap();
            assert_eq!(after[at].id, mine.id, "{} run {}", id, run + 1);
            assert_eq!(after[at].origin, ORIGIN_MANUAL);
            assert_eq!(
                positions(&pool, id).await,
                (0..expected.len() as i64).collect::<Vec<i64>>(),
                "{} run {}",
                id,
                run + 1
            );
        }
    }

    #[tokio::test]
    async fn my_item_after_the_notes_stays_after_them_with_no_ticked_line() {
        let notes = "- [ ] Alpha\n- [ ] Bravo";
        let list: &[&str] = &["Alpha", "Bravo", "Mine"];
        my_item_stays_put("p13-plain", false, notes, [notes; 3], [list; 3]).await;
    }

    #[tokio::test]
    async fn my_item_after_the_notes_stays_after_them_with_a_ticked_line() {
        let notes = "- [x] Alpha\n- [ ] Bravo";
        let list: &[&str] = &["Alpha", "Bravo", "Mine"];
        my_item_stays_put("p13-ticked", false, notes, [notes; 3], [list; 3]).await;
    }

    #[tokio::test]
    async fn my_item_after_the_notes_stays_after_them_when_a_line_is_reworded() {
        my_item_stays_put(
            "p13-reworded",
            false,
            "- [ ] Alpha\n- [ ] Bravo",
            [
                "- [ ] Alpha one\n- [ ] Bravo",
                "- [ ] Alpha two\n- [ ] Bravo",
                "- [ ] Alpha two\n- [ ] Bravo two",
            ],
            [
                &["Alpha one", "Bravo", "Mine"],
                &["Alpha two", "Bravo", "Mine"],
                &["Alpha two", "Bravo two", "Mine"],
            ],
        )
        .await;
    }

    #[tokio::test]
    async fn my_item_after_the_notes_stays_after_them_when_lines_come_and_go() {
        my_item_stays_put(
            "p13-come-and-go",
            false,
            "- [ ] Alpha\n- [ ] Bravo",
            [
                "- [ ] Alpha\n- [ ] Bravo\n- [ ] Charlie",
                "- [ ] Bravo\n- [x] Charlie",
                "- [ ] Zero\n- [x] Charlie\n- [ ] Delta",
            ],
            [
                &["Alpha", "Bravo", "Charlie", "Mine"],
                &["Bravo", "Charlie", "Mine"],
                &["Zero", "Charlie", "Delta", "Mine"],
            ],
        )
        .await;
    }

    #[tokio::test]
    async fn my_item_before_the_notes_stays_before_them() {
        // My item was there before the first extraction, so the notes went
        // after it; it stays first.
        my_item_stays_put(
            "p13-before",
            true,
            "- [ ] Alpha\n- [ ] Bravo",
            [
                "- [ ] Alpha\n- [ ] Bravo",
                "- [ ] Bravo\n- [x] Charlie",
                "- [ ] Zero\n- [ ] Charlie\n- [ ] Delta",
            ],
            [
                &["Mine", "Alpha", "Bravo"],
                &["Mine", "Bravo", "Charlie"],
                &["Mine", "Zero", "Charlie", "Delta"],
            ],
        )
        .await;
    }

    /// A model answer with `actions` (from the transcript, no notes line) and
    /// `decisions`.
    fn model_answer(actions: &[&str], decisions: &[&str]) -> String {
        let actions: Vec<String> = actions
            .iter()
            .map(|t| {
                format!(
                    r#"{{"task":"{}","owner":null,"owner_is_me":true,"due":null,"due_text":null,"at":null,"note":null}}"#,
                    t
                )
            })
            .collect();
        let decisions: Vec<String> = decisions
            .iter()
            .map(|d| format!(r#"{{"decision":"{}","at":null}}"#, d))
            .collect();
        format!(
            r#"{{"actions":[{}],"decisions":[{}]}}"#,
            actions.join(","),
            decisions.join(",")
        )
    }

    /// Every position of the table for the meeting, tombstones included.
    async fn all_positions(pool: &SqlitePool, table: &str, id: &str) -> Vec<i64> {
        sqlx::query_as::<_, (i64,)>(&format!(
            "SELECT position FROM {} WHERE meeting_id = ? ORDER BY position",
            table
        ))
        .bind(id)
        .fetch_all(pool)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.0)
        .collect()
    }

    #[tokio::test]
    async fn the_model_group_keeps_its_place_so_my_items_never_move() {
        // P-13, the model's actions and decisions as well as the notes group:
        // my items above everything, between the notes and the model's
        // actions, and below them stay where they were over runs whose answers
        // have more, fewer, no, then again some items. A model action I ticked
        // keeps its place; one I deleted never comes back.
        let pool = pool().await;
        let id = "p13-model";
        meeting(&pool, id).await;
        let add_mine = |task: &'static str| {
            let pool = &pool;
            async move {
                store::insert_action(pool, &sample_action(id, task, ORIGIN_MANUAL))
                    .await
                    .unwrap()
            }
        };
        let decisions = || async {
            store::decisions(&pool, id)
                .await
                .unwrap()
                .into_iter()
                .map(|d| d.decision)
                .collect::<Vec<String>>()
        };
        let run = |answer: String| {
            let pool = &pool;
            async move { go(pool, id, &Fake::new(&[Ok(answer.as_str())])).await }
        };

        let top = add_mine("Top").await;
        notes(&pool, id, "- [ ] Alpha\n- [ ] Bravo").await;
        assert_eq!(run(model_answer(&[], &[])).await, Outcome::Done);
        let middle = add_mine("Middle").await;
        let first = model_answer(&["Model one", "Model two", "Gone"], &["Decision one"]);
        assert_eq!(run(first).await, Outcome::Done);
        let stored = store::actions(&pool, id).await.unwrap();
        assert_eq!(
            tasks(&stored),
            [
                "Top",
                "Alpha",
                "Bravo",
                "Middle",
                "Model one",
                "Model two",
                "Gone"
            ]
        );
        let ticked = stored[5].clone();
        store::set_done(&pool, &ticked.id, true).await.unwrap();
        store::delete_action(&pool, &stored[6].id).await.unwrap();
        let bottom = add_mine("Bottom").await;
        let my_decision = store::insert_decision(
            &pool,
            &super::super::model::test_support::sample_decision(id, "My decision", ORIGIN_MANUAL),
        )
        .await
        .unwrap();

        let runs: [(&str, &[&str], &[&str], &[&str], &[&str]); 4] = [
            (
                "more",
                &[
                    "Model one",
                    "Model two",
                    "Model three",
                    "Model four",
                    "Gone",
                ],
                &["Decision one", "Decision two"],
                &[
                    "Top",
                    "Alpha",
                    "Bravo",
                    "Middle",
                    "Model one",
                    "Model three",
                    "Model four",
                    "Model two",
                    "Bottom",
                ],
                &["Decision one", "Decision two", "My decision"],
            ),
            (
                "fewer",
                &["Model three", "Gone"],
                &["Decision two"],
                &[
                    "Top",
                    "Alpha",
                    "Bravo",
                    "Middle",
                    "Model three",
                    "Model two",
                    "Bottom",
                ],
                &["Decision two", "My decision"],
            ),
            (
                "none",
                &[],
                &[],
                &["Top", "Alpha", "Bravo", "Middle", "Model two", "Bottom"],
                &["My decision"],
            ),
            // No replaceable model row is left to mark the place, so the new
            // ones go at the end, as on a first extraction.
            (
                "some again",
                &["Model five", "Model one"],
                &["Decision three"],
                &[
                    "Top",
                    "Alpha",
                    "Bravo",
                    "Middle",
                    "Model two",
                    "Bottom",
                    "Model five",
                    "Model one",
                ],
                &["My decision", "Decision three"],
            ),
        ];
        for (name, actions, decided, expected, expected_decisions) in runs {
            assert_eq!(
                run(model_answer(actions, decided)).await,
                Outcome::Done,
                "{}",
                name
            );
            let after = store::actions(&pool, id).await.unwrap();
            assert_eq!(tasks(&after), expected, "{}", name);
            for (mine, task) in [(&top, "Top"), (&middle, "Middle"), (&bottom, "Bottom")] {
                let at = expected.iter().position(|t| *t == task).unwrap();
                assert_eq!(after[at].id, mine.id, "{}: {}", name, task);
            }
            let kept = after.iter().find(|a| a.task == "Model two").unwrap();
            assert_eq!(
                kept,
                &store::action(&pool, &ticked.id).await.unwrap().unwrap()
            );
            assert!(kept.done && kept.id == ticked.id, "{}", name);
            assert_eq!(decisions().await, expected_decisions, "{}", name);
            let mine = store::decisions(&pool, id).await.unwrap();
            let mine = mine.iter().find(|d| d.decision == "My decision").unwrap();
            assert_eq!(mine.id, my_decision.id, "{}", name);

            // The deleted action stays deleted, once, and never comes back.
            let all = store::actions_including_deleted(&pool, id).await.unwrap();
            let gone: Vec<bool> = all
                .iter()
                .filter(|s| s.item.task == "Gone")
                .map(|s| s.deleted)
                .collect();
            assert_eq!(gone, [true], "{}", name);
            let count = all.len() as i64;
            assert_eq!(
                all_positions(&pool, "fork_actions", id).await,
                (0..count).collect::<Vec<i64>>(),
                "{}",
                name
            );
            let count = decisions().await.len() as i64;
            assert_eq!(
                all_positions(&pool, "fork_decisions", id).await,
                (0..count).collect::<Vec<i64>>(),
                "{}",
                name
            );
        }
    }

    /// The meeting's actions as `(task, id)`, in list order.
    async fn listed(pool: &SqlitePool, id: &str) -> Vec<(String, String)> {
        store::actions(pool, id)
            .await
            .unwrap()
            .into_iter()
            .map(|a| (a.task, a.id))
            .collect()
    }

    /// Positions of the meeting's actions, tombstones included, are 0..n.
    async fn numbered_from_zero(pool: &SqlitePool, id: &str) {
        let count = store::actions_including_deleted(pool, id)
            .await
            .unwrap()
            .len() as i64;
        assert_eq!(
            all_positions(pool, "fork_actions", id).await,
            (0..count).collect::<Vec<i64>>()
        );
    }

    #[tokio::test]
    async fn my_action_stays_last_on_a_meeting_with_no_notes_actions() {
        // SF-1 / P-13. Most meetings have no checkbox lines in the notes.
        // [Model A, Model B, Mine] and Extract again, three times with
        // different answers: Mine stays last, with its id.
        let pool = pool().await;
        let id = "sf1-no-notes";
        meeting(&pool, id).await;
        let run = |answer: String| {
            let pool = &pool;
            async move { go(pool, id, &Fake::new(&[Ok(answer.as_str())])).await }
        };
        assert_eq!(run(model_answer(&["A", "B"], &[])).await, Outcome::Done);
        let mine = store::insert_action(&pool, &sample_action(id, "Mine", ORIGIN_MANUAL))
            .await
            .unwrap();
        let answers: [&[&str]; 3] = [&["A", "B", "C"], &["D"], &["E", "F"]];
        for answer in answers {
            assert_eq!(run(model_answer(answer, &[])).await, Outcome::Done);
            let after = listed(&pool, id).await;
            let mut expected: Vec<&str> = answer.to_vec();
            expected.push("Mine");
            let got: Vec<&str> = after.iter().map(|(t, _)| t.as_str()).collect();
            assert_eq!(got, expected, "{:?}", answer);
            assert_eq!(after.last().unwrap().1, mine.id, "{:?}", answer);
            numbered_from_zero(&pool, id).await;
        }
    }

    #[tokio::test]
    async fn a_failed_extraction_on_a_meeting_with_no_notes_actions_moves_nothing() {
        // SF-1 / P-13. [Model A, Model B, Mine]; then Extract again fails: an
        // unreadable answer twice, a cancelled or timed-out call, a model
        // error, and the summary too long for the model (P-8). Nothing moves.
        let pool = pool().await;
        let id = "sf1-failed";
        meeting(&pool, id).await;
        let summary = "The team went through the pricing plan in detail. ".repeat(300);
        let result = serde_json::json!({ "markdown": summary }).to_string();
        insert_summary(&pool, id, "completed", Some(&result)).await;
        let first = Fake::new(&[Ok(model_answer(&["A", "B"], &[]).as_str())]);
        assert_eq!(go(&pool, id, &first).await, Outcome::Done);
        store::insert_action(&pool, &sample_action(id, "Mine", ORIGIN_MANUAL))
            .await
            .unwrap();
        let before = listed(&pool, id).await;
        let tasks_before: Vec<&str> = before.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(tasks_before, ["A", "B", "Mine"]);

        let (doc, _) = gather::load(&pool, id).await.unwrap().unwrap();
        let fixed = fixed_tokens(&context(&doc, "Stuart"), &[]);
        let mut too_small = Fake::new(&[]);
        too_small.threshold = smallest_limit(fixed) - 1;
        let failing = [
            ("unreadable", Fake::new(&[Ok("no"), Ok("still no")])),
            ("cancelled", Fake::new(&[Err(LlmError::Cancelled)])),
            ("timed out", Fake::new(&[Err(LlmError::TimedOut)])),
            ("model error", Fake::new(&[Err(LlmError::Failed)])),
            ("too long", too_small),
        ];
        for (name, fake) in failing {
            assert!(
                matches!(go(&pool, id, &fake).await, Outcome::Failed(_)),
                "{}",
                name
            );
            assert_eq!(listed(&pool, id).await, before, "{}", name);
            numbered_from_zero(&pool, id).await;
        }
    }

    #[tokio::test]
    async fn a_ticked_model_action_keeps_its_place_with_no_notes_actions() {
        // SF-1 / P-13. [Model A, Model B (ticked), Mine]: B stays above Mine,
        // and Mine stays last, over a run and a failed run.
        let pool = pool().await;
        let id = "sf1-ticked";
        meeting(&pool, id).await;
        let first = Fake::new(&[Ok(model_answer(&["A", "B"], &[]).as_str())]);
        assert_eq!(go(&pool, id, &first).await, Outcome::Done);
        let ticked = store::actions(&pool, id).await.unwrap()[1].clone();
        store::set_done(&pool, &ticked.id, true).await.unwrap();
        let mine = store::insert_action(&pool, &sample_action(id, "Mine", ORIGIN_MANUAL))
            .await
            .unwrap();

        let again = Fake::new(&[Ok(model_answer(&["A", "C"], &[]).as_str())]);
        assert_eq!(go(&pool, id, &again).await, Outcome::Done);
        let after = listed(&pool, id).await;
        let got: Vec<&str> = after.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(got, ["A", "C", "B", "Mine"]);
        assert_eq!(after[2].1, ticked.id);
        assert_eq!(after[3].1, mine.id);
        numbered_from_zero(&pool, id).await;

        let fails = Fake::new(&[Err(LlmError::Failed)]);
        assert!(matches!(go(&pool, id, &fails).await, Outcome::Failed(_)));
        assert_eq!(listed(&pool, id).await, after);
    }

    #[tokio::test]
    async fn my_actions_stay_put_with_no_notes_and_no_model_actions() {
        // SF-1 / P-13. Only my own actions: a run that finds nothing and a
        // failed run move nothing; the model's first actions go last.
        let pool = pool().await;
        let id = "sf1-only-mine";
        meeting(&pool, id).await;
        for task in ["Mine one", "Mine two"] {
            store::insert_action(&pool, &sample_action(id, task, ORIGIN_MANUAL))
                .await
                .unwrap();
        }
        let before = listed(&pool, id).await;
        let nothing = Fake::new(&[Ok(model_answer(&[], &[]).as_str())]);
        assert_eq!(go(&pool, id, &nothing).await, Outcome::Done);
        assert_eq!(listed(&pool, id).await, before);
        let fails = Fake::new(&[Err(LlmError::Failed)]);
        assert!(matches!(go(&pool, id, &fails).await, Outcome::Failed(_)));
        assert_eq!(listed(&pool, id).await, before);
        numbered_from_zero(&pool, id).await;

        let some = Fake::new(&[Ok(model_answer(&["A"], &[]).as_str())]);
        assert_eq!(go(&pool, id, &some).await, Outcome::Done);
        let after = listed(&pool, id).await;
        assert_eq!(&after[..2], &before[..]);
        assert_eq!(after[2].0, "A");
        numbered_from_zero(&pool, id).await;
    }

    #[tokio::test]
    async fn the_first_extraction_puts_notes_then_model_actions_after_mine() {
        // Unchanged by SF-1: on a meeting's first extraction my items stay
        // first, then my notes actions, then the model's.
        let pool = pool().await;
        let id = "sf1-first";
        meeting(&pool, id).await;
        let mine = store::insert_action(&pool, &sample_action(id, "Mine", ORIGIN_MANUAL))
            .await
            .unwrap();
        notes(&pool, id, "- [ ] Alpha\n- [ ] Bravo").await;
        let first = Fake::new(&[Ok(model_answer(&["Model one"], &[]).as_str())]);
        assert_eq!(go(&pool, id, &first).await, Outcome::Done);
        let after = listed(&pool, id).await;
        let got: Vec<&str> = after.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(got, ["Mine", "Alpha", "Bravo", "Model one"]);
        assert_eq!(after[0].1, mine.id);
        numbered_from_zero(&pool, id).await;
    }

    #[tokio::test]
    async fn re_extraction_keeps_my_changes_and_adds_only_new_items() {
        let pool = pool().await;
        meeting(&pool, "svc-again").await;
        let first = Fake::new(&[Ok(
            r#"{"actions":[{"task":"Edit me"},{"task":"Tick me"},{"task":"Delete me"},{"task":"Replace me"}],"decisions":[{"decision":"Old decision"}]}"#,
        )]);
        assert_eq!(go(&pool, "svc-again", &first).await, Outcome::Done);
        let stored = store::actions(&pool, "svc-again").await.unwrap();
        let mut edited = stored[0].clone();
        edited.task = "Edited by me".into();
        store::update_action(&pool, &edited).await.unwrap();
        store::set_done(&pool, &stored[1].id, true).await.unwrap();
        store::delete_action(&pool, &stored[2].id).await.unwrap();
        let manual = store::insert_action(
            &pool,
            &sample_action(
                "svc-again",
                "Added by me",
                super::super::model::ORIGIN_MANUAL,
            ),
        )
        .await
        .unwrap();

        let second = Fake::new(&[Ok(
            r#"{"actions":[{"task":"Edited by me"},{"task":"tick me"},{"task":"Delete me"},{"task":"Added by me"},{"task":"Brand new"}],"decisions":[{"decision":"New decision"}]}"#,
        )]);
        assert_eq!(go(&pool, "svc-again", &second).await, Outcome::Done);
        let after = store::actions(&pool, "svc-again").await.unwrap();
        assert_eq!(
            tasks(&after),
            ["Edited by me", "Tick me", "Brand new", "Added by me"],
            "kept rows stay; the new items go where \"Replace me\" was (P-13), so my item stays last"
        );
        assert!(after[0].edited && after[1].done);
        assert_eq!(after[3].id, manual.id);
        let tombstones = store::actions_including_deleted(&pool, "svc-again")
            .await
            .unwrap()
            .into_iter()
            .filter(|s| s.deleted)
            .count();
        assert_eq!(tombstones, 1, "the deleted item stays deleted");
        assert_eq!(
            store::decisions(&pool, "svc-again")
                .await
                .unwrap()
                .iter()
                .map(|d| d.decision.as_str())
                .collect::<Vec<_>>(),
            ["New decision"]
        );
    }

    #[tokio::test]
    async fn an_item_i_reworded_is_not_extracted_again_in_its_old_words() {
        let pool = pool().await;
        meeting(&pool, "svc-reworded").await;
        notes(&pool, "svc-reworded", "- [ ] Book room").await;
        let answer = r#"{"actions":[{"task":"Send the deck"},{"task":"Call Ana"}],"decisions":[{"decision":"Keep the price"}]}"#;
        assert_eq!(
            go(&pool, "svc-reworded", &Fake::new(&[Ok(answer)])).await,
            Outcome::Done
        );
        let stored = store::actions(&pool, "svc-reworded").await.unwrap();
        assert_eq!(tasks(&stored), ["Book room", "Send the deck", "Call Ana"]);
        for (row, text) in [
            (&stored[0], "Book the big room"),
            (&stored[1], "Send the pricing deck"),
        ] {
            let mut changed = row.clone();
            changed.task = text.into();
            store::update_action(&pool, &changed).await.unwrap();
        }
        let call = stored[2].clone();
        let mut changed = call.clone();
        changed.task = "Call Ana on Monday".into();
        store::update_action(&pool, &changed).await.unwrap();
        store::delete_action(&pool, &call.id).await.unwrap();
        let mut decision = store::decisions(&pool, "svc-reworded").await.unwrap()[0].clone();
        decision.decision = "Keep the annual price".into();
        store::update_decision(&pool, &decision).await.unwrap();

        assert_eq!(
            go(&pool, "svc-reworded", &Fake::new(&[Ok(answer)])).await,
            Outcome::Done
        );
        assert_eq!(
            tasks(&store::actions(&pool, "svc-reworded").await.unwrap()),
            ["Book the big room", "Send the pricing deck"],
            "no copy in the old words, and the deleted one stays deleted"
        );
        assert_eq!(
            store::decisions(&pool, "svc-reworded")
                .await
                .unwrap()
                .iter()
                .map(|d| d.decision.as_str())
                .collect::<Vec<_>>(),
            ["Keep the annual price"]
        );
    }

    #[tokio::test]
    async fn a_meeting_with_no_transcript_and_no_notes_finishes_with_nothing() {
        let pool = pool().await;
        insert_meeting(
            &pool,
            "svc-empty",
            "Empty",
            "2026-12-04T10:30:00+00:00",
            None,
        )
        .await;
        let fake = Fake::new(&[Ok(GOOD)]);
        assert_eq!(go(&pool, "svc-empty", &fake).await, Outcome::Done);
        assert!(fake.prompts().is_empty(), "no model call");
        assert!(store::actions(&pool, "svc-empty").await.unwrap().is_empty());
        let run = store::run(&pool, "svc-empty").await.unwrap().unwrap();
        assert_eq!((run.status.as_str(), run.model), (STATUS_DONE, None));
    }

    #[tokio::test]
    async fn preview_meetings_are_skipped() {
        let pool = pool().await;
        let id = "fork-preview-svc";
        insert_meeting(&pool, id, "Preview", "2026-12-04T10:30:00+00:00", None).await;
        let fake = Fake::new(&[Ok(GOOD)]);
        assert_eq!(go(&pool, id, &fake).await, Outcome::Skipped);
        assert!(fake.prompts().is_empty());
        assert_eq!(store::run(&pool, id).await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_second_request_for_the_same_meeting_is_ignored() {
        let pool = pool().await;
        meeting(&pool, "svc-twice").await;
        let gate = Arc::new(Notify::new());
        let mut fake = Fake::new(&[Ok(GOOD)]);
        fake.gate = Some(gate.clone());
        let first = go(&pool, "svc-twice", &fake);
        let second = async {
            // The first is waiting on the model by now.
            tokio::task::yield_now().await;
            let outcome = go(&pool, "svc-twice", &fake).await;
            gate.notify_one();
            outcome
        };
        let (first, second) = tokio::join!(first, second);
        assert_eq!((first, second), (Outcome::Done, Outcome::Busy));
        assert_eq!(fake.prompts().len(), 1);
        assert_eq!(
            go(&pool, "svc-twice", &Fake::new(&[Ok(GOOD)])).await,
            Outcome::Done,
            "a later request runs again"
        );
    }

    #[tokio::test]
    async fn an_action_i_change_during_an_extraction_is_kept() {
        let pool = pool().await;
        meeting(&pool, "svc-during").await;
        assert_eq!(
            go(&pool, "svc-during", &Fake::new(&[Ok(GOOD)])).await,
            Outcome::Done
        );
        let before = store::actions(&pool, "svc-during").await.unwrap();
        assert_eq!(tasks(&before), ["Send the pricing deck"]);

        let gate = Arc::new(Notify::new());
        let mut fake = Fake::new(&[Ok(GOOD)]);
        fake.gate = Some(gate.clone());
        let again = go(&pool, "svc-during", &fake);
        let edit = async {
            // The run has started; the model does not answer until the
            // change is saved, as a command saves it.
            tokio::task::yield_now().await;
            let mut changed = before[0].clone();
            changed.task = "Send the deck to Ed and Ana".into();
            {
                let _edits = edit_lock().await;
                store::update_action(&pool, &changed).await.unwrap();
            }
            gate.notify_one();
        };
        let (outcome, ()) = tokio::join!(again, edit);
        assert_eq!(outcome, Outcome::Done);
        let after = store::actions(&pool, "svc-during").await.unwrap();
        assert_eq!(
            tasks(&after),
            ["Send the deck to Ed and Ana"],
            "my change stays and the old wording is not added again"
        );
        assert!(after[0].edited);
        assert_eq!(after[0].id, before[0].id);
    }

    #[tokio::test]
    async fn a_long_transcript_is_sent_in_several_calls_and_merged() {
        let pool = pool().await;
        insert_meeting(&pool, "svc-long", "Long", "2026-12-04T10:30:00+00:00", None).await;
        for n in 0..40u32 {
            let text = format!("Line {} {}", n, "words ".repeat(40));
            insert_segment(&pool, "svc-long", n, &text, Some(n as f64 * 10.0), None).await;
        }
        let answer =
            r#"{"actions":[{"task":"Send the deck"}],"decisions":[{"decision":"Ship it"}]}"#;
        let mut fake = Fake::new(&[Ok(answer); 20]);
        fake.threshold = 2_000;
        assert_eq!(go(&pool, "svc-long", &fake).await, Outcome::Done);
        let prompts = fake.prompts();
        assert!(prompts.len() > 1, "{} call(s)", prompts.len());
        assert!(prompts[0].contains(&format!("<transcript part=\"1 of {}\">", prompts.len())));
        // 80% of the 2,000-token limit: a fifth stays free for the answer.
        let system = llm::estimate_tokens(&extract::system_prompt());
        for prompt in &prompts {
            let sent = system + llm::estimate_tokens(prompt);
            assert!(
                sent <= 1_600,
                "every call leaves room for the answer: {}",
                sent
            );
        }
        assert!(prompts.last().unwrap().contains("Line 39"));
        assert_eq!(store::actions(&pool, "svc-long").await.unwrap().len(), 1);
        assert_eq!(store::decisions(&pool, "svc-long").await.unwrap().len(), 1);
    }

    /// A meeting whose summary is long, and the prompt's tokens without its
    /// transcript, as the extraction counts them.
    async fn long_summary_meeting(pool: &SqlitePool, id: &str) -> usize {
        meeting(pool, id).await;
        notes(pool, id, "- [ ] Send the deck").await;
        let summary = "The team went through the pricing plan in detail. ".repeat(300);
        let result = serde_json::json!({ "markdown": summary }).to_string();
        insert_summary(pool, id, "completed", Some(&result)).await;
        let (doc, _) = gather::load(pool, id).await.unwrap().unwrap();
        let ctx = context(&doc, "Stuart");
        assert_eq!(ctx.summary.as_deref().map(str::trim), Some(summary.trim()));
        let boxes = extract::checkboxes(ctx.notes.as_ref().unwrap());
        fixed_tokens(&ctx, &boxes)
    }

    /// The smallest model limit that leaves room for a piece of transcript
    /// after `fixed` tokens.
    fn smallest_limit(fixed: usize) -> usize {
        (fixed..)
            .find(|limit| extract::transcript_budget(*limit, fixed).is_some())
            .unwrap()
    }

    #[tokio::test]
    async fn a_summary_too_long_for_the_model_fails_without_calling_it() {
        let pool = pool().await;
        let fixed = long_summary_meeting(&pool, "svc-too-long").await;
        assert!(fixed > 2_000, "the summary is long: {} tokens", fixed);
        let earlier = Fake::new(&[Ok(GOOD)]);
        assert_eq!(go(&pool, "svc-too-long", &earlier).await, Outcome::Done);
        let actions = store::actions(&pool, "svc-too-long").await.unwrap();
        let decisions = store::decisions(&pool, "svc-too-long").await.unwrap();
        assert_eq!(tasks(&actions), ["Send the deck", "Send the pricing deck"]);

        // A limit one token too small to leave room for any transcript.
        let mut fake = Fake::new(&[Ok(GOOD)]);
        fake.threshold = smallest_limit(fixed) - 1;
        assert_eq!(
            go(&pool, "svc-too-long", &fake).await,
            Outcome::Failed(extract::TOO_LONG.into())
        );
        assert!(fake.prompts().is_empty(), "the model is not called");
        let run = store::run(&pool, "svc-too-long").await.unwrap().unwrap();
        assert_eq!(run.status, STATUS_FAILED);
        assert_eq!(run.error.as_deref(), Some(TOO_LONG_TEXT));
        assert_eq!(run.model.as_deref(), Some("ollama:test"));
        assert_eq!(
            store::actions(&pool, "svc-too-long").await.unwrap(),
            actions,
            "existing items and my notes actions are kept as they were"
        );
        assert_eq!(
            store::decisions(&pool, "svc-too-long").await.unwrap(),
            decisions
        );

        // Try again with a model that has room: it runs.
        let roomy = Fake::new(&[Ok(GOOD)]);
        assert_eq!(go(&pool, "svc-too-long", &roomy).await, Outcome::Done);
        assert_eq!(roomy.prompts().len(), 1);
    }

    /// The too-long message (P-8). It names no meeting content and is true
    /// whether the summary or the notes are what is too long (N4).
    const TOO_LONG_TEXT: &str = "This meeting's summary and notes are too long for the selected model. Choose a model with a larger context in Settings, then try again.";

    #[tokio::test]
    async fn notes_too_long_for_the_model_fail_with_the_same_message() {
        // N4: a meeting with no summary and very long notes.
        let pool = pool().await;
        let id = "svc-notes-too-long";
        meeting(&pool, id).await;
        let long = format!(
            "- [ ] Send the deck\n\n{}",
            "We went through the pricing plan in detail. ".repeat(300)
        );
        notes(&pool, id, &long).await;
        let (doc, _) = gather::load(&pool, id).await.unwrap().unwrap();
        let ctx = context(&doc, "Stuart");
        assert!(ctx.summary.is_none(), "no summary");
        let boxes = extract::checkboxes(ctx.notes.as_ref().unwrap());
        let fixed = fixed_tokens(&ctx, &boxes);
        assert!(fixed > 2_000, "the notes are long: {} tokens", fixed);

        let mut fake = Fake::new(&[Ok(GOOD)]);
        fake.threshold = smallest_limit(fixed) - 1;
        assert_eq!(
            go(&pool, id, &fake).await,
            Outcome::Failed(TOO_LONG_TEXT.into())
        );
        assert!(fake.prompts().is_empty(), "the model is not called");
        let run = store::run(&pool, id).await.unwrap().unwrap();
        assert_eq!(run.status, STATUS_FAILED);
        assert_eq!(run.error.as_deref(), Some(TOO_LONG_TEXT));
        let actions = store::actions(&pool, id).await.unwrap();
        assert_eq!(
            tasks(&actions),
            ["Send the deck"],
            "my notes action is saved"
        );
    }

    #[tokio::test]
    async fn a_summary_just_inside_the_model_limit_is_extracted() {
        let pool = pool().await;
        let fixed = long_summary_meeting(&pool, "svc-just-fits").await;
        let mut fake = Fake::new(&[Ok(GOOD)]);
        fake.threshold = smallest_limit(fixed);
        assert_eq!(
            extract::transcript_budget(fake.threshold, fixed),
            Some(extract::MIN_PIECE_TOKENS)
        );
        assert_eq!(go(&pool, "svc-just-fits", &fake).await, Outcome::Done);
        let prompts = fake.prompts();
        assert_eq!(prompts.len(), 1);
        assert!(prompts[0].contains("The team went through the pricing plan"));
        let usable = extract::transcript_budget(fake.threshold, 0).unwrap();
        let sent =
            llm::estimate_tokens(&extract::system_prompt()) + llm::estimate_tokens(&prompts[0]);
        assert!(sent <= usable, "{} of {} tokens", sent, usable);
        assert_eq!(
            tasks(&store::actions(&pool, "svc-just-fits").await.unwrap()),
            ["Send the deck", "Send the pricing deck"]
        );
    }

    #[tokio::test]
    async fn a_meeting_deleted_during_the_run_is_left_quietly() {
        let pool = pool().await;
        meeting(&pool, "svc-gone").await;
        let fake = Fake::new(&[Ok(GOOD)]);
        let statuses = Mutex::new(Vec::new());
        let outcome = run(
            &pool,
            "svc-gone",
            "Stuart",
            || async {
                sqlx::query("DELETE FROM meetings WHERE id = 'svc-gone'")
                    .execute(&pool)
                    .await
                    .unwrap();
                Ok::<_, String>(&fake)
            },
            |s| statuses.lock().unwrap().push(s),
        )
        .await;
        assert_eq!(outcome, Outcome::Gone);
        assert_eq!(*statuses.lock().unwrap(), [STATUS_RUNNING]);
        assert_eq!(store::run(&pool, "svc-gone").await.unwrap(), None);
        assert!(store::actions_including_deleted(&pool, "svc-gone")
            .await
            .unwrap()
            .is_empty());

        assert_eq!(
            go(&pool, "svc-never", &Fake::new(&[Ok(GOOD)])).await,
            Outcome::Gone,
            "an unknown meeting records nothing"
        );
    }

    #[test]
    fn a_finished_run_asks_for_the_export_its_trigger_calls_for() {
        let failed = Outcome::Failed(extract::UNREADABLE.into());
        for outcome in [&Outcome::Done, &failed] {
            assert_eq!(
                export_after(Trigger::Summary { exports: true }, outcome),
                Some(ExportAfter::Now),
                "{:?}",
                outcome
            );
            assert_eq!(
                export_after(Trigger::Summary { exports: false }, outcome),
                None,
                "the summary's own export did not run: {:?}",
                outcome
            );
            assert_eq!(
                export_after(Trigger::User, outcome),
                Some(ExportAfter::Edited),
                "{:?}",
                outcome
            );
        }
        for outcome in [&Outcome::Skipped, &Outcome::Busy, &Outcome::Gone] {
            for trigger in [
                Trigger::Summary { exports: true },
                Trigger::Summary { exports: false },
                Trigger::User,
            ] {
                assert_eq!(export_after(trigger, outcome), None, "{:?}", outcome);
            }
        }
    }

    /// Export settings writing to `root`, with "Update files on edit" off.
    fn edits_not_exported(root: &std::path::Path) -> ExportSettings {
        let settings = ExportSettings {
            enabled: true,
            root: root.to_string_lossy().to_string(),
            re_export_on_edit: false,
            ..Default::default()
        };
        assert!(!settings.re_export_on_edit);
        settings
    }

    fn exported_dir(outcome: export::service::Outcome) -> std::path::PathBuf {
        match outcome {
            export::service::Outcome::Exported { written, .. } => written.meeting_dir,
            other => panic!("expected an export, got {:?}", other),
        }
    }

    fn exported_tasks(dir: &std::path::Path) -> Vec<String> {
        let json: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("raw").join("meeting.json")).unwrap(),
        )
        .unwrap();
        json["actions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["task"].as_str().unwrap().to_string())
            .collect()
    }

    #[tokio::test]
    async fn a_summary_triggered_run_updates_the_files_with_update_on_edit_off() {
        let pool = pool().await;
        meeting(&pool, "svc-export").await;
        insert_summary(
            &pool,
            "svc-export",
            "completed",
            Some(r#"{"markdown":"Summary text"}"#),
        )
        .await;
        let tmp = tempfile::tempdir().unwrap();
        let settings = edits_not_exported(tmp.path());
        // The summary's own export comes first, before any action exists.
        let dir =
            exported_dir(export::service::export_core(&pool, &settings, None, "svc-export").await);
        assert!(exported_tasks(&dir).is_empty());

        let outcome = go(&pool, "svc-export", &Fake::new(&[Ok(GOOD)])).await;
        assert_eq!(outcome, Outcome::Done);
        assert_eq!(
            export_after(Trigger::Summary { exports: true }, &outcome),
            Some(ExportAfter::Now),
            "the first summary's files get their actions"
        );
        // `Now` is `export_now`: export switched on, then this, never skipped
        // for "Update files on edit".
        let again = export::service::export_core(&pool, &settings, None, "svc-export").await;
        let dir = exported_dir(again);
        assert_eq!(exported_tasks(&dir), ["Send the pricing deck"]);
        let summary = std::fs::read_to_string(dir.join("summary.md")).unwrap();
        assert!(
            summary.contains("    task: \"Send the pricing deck\"\n"),
            "{}",
            summary
        );
    }

    #[tokio::test]
    async fn a_failed_summary_triggered_run_still_exports_my_notes_actions() {
        let pool = pool().await;
        meeting(&pool, "svc-export-failed").await;
        notes(&pool, "svc-export-failed", "- [ ] Send the deck").await;
        let tmp = tempfile::tempdir().unwrap();
        let settings = edits_not_exported(tmp.path());
        exported_dir(
            export::service::export_core(&pool, &settings, None, "svc-export-failed").await,
        );

        let outcome = go(
            &pool,
            "svc-export-failed",
            &Fake::new(&[Err(LlmError::Failed)]),
        )
        .await;
        assert!(matches!(outcome, Outcome::Failed(_)));
        assert_eq!(
            export_after(Trigger::Summary { exports: true }, &outcome),
            Some(ExportAfter::Now)
        );
        let dir = exported_dir(
            export::service::export_core(&pool, &settings, None, "svc-export-failed").await,
        );
        assert_eq!(exported_tasks(&dir), ["Send the deck"]);
    }

    #[tokio::test]
    async fn a_run_i_started_goes_through_meeting_edited() {
        let pool = pool().await;
        meeting(&pool, "svc-user").await;
        let outcome = go(&pool, "svc-user", &Fake::new(&[Ok(GOOD)])).await;
        assert_eq!(
            export_after(Trigger::User, &outcome),
            Some(ExportAfter::Edited)
        );
        let failed = go(&pool, "svc-user", &Fake::new(&[Err(LlmError::TimedOut)])).await;
        assert_eq!(
            export_after(Trigger::User, &failed),
            Some(ExportAfter::Edited)
        );
    }

    /// What the summary completion decides, read as `hooks::summary_completed`
    /// reads it: before the summary's own export runs.
    async fn completion_exports(pool: &SqlitePool, id: &str, update_on_edit: bool) -> bool {
        export::service::summary_completion_exports(pool, id, update_on_edit).await
    }

    #[tokio::test]
    async fn a_regenerated_summary_with_update_on_edit_off_does_not_update_the_files() {
        let pool = pool().await;
        meeting(&pool, "svc-regen").await;
        insert_summary(
            &pool,
            "svc-regen",
            "completed",
            Some(r#"{"markdown":"Summary text"}"#),
        )
        .await;
        // First summary: the files are updated whatever the switch says.
        for update_on_edit in [false, true] {
            let exports = completion_exports(&pool, "svc-regen", update_on_edit).await;
            assert!(exports, "first summary, switch {}", update_on_edit);
            assert_eq!(
                export_after(Trigger::Summary { exports }, &Outcome::Done),
                Some(ExportAfter::Now)
            );
        }
        let tmp = tempfile::tempdir().unwrap();
        let settings = edits_not_exported(tmp.path());
        exported_dir(export::service::export_core(&pool, &settings, None, "svc-regen").await);
        // Regenerated: only with "Update files on edit" on.
        let exports = completion_exports(&pool, "svc-regen", false).await;
        assert!(!exports, "regenerated, switch off");
        assert_eq!(
            export_after(Trigger::Summary { exports }, &Outcome::Done),
            None
        );
        let exports = completion_exports(&pool, "svc-regen", true).await;
        assert!(exports, "regenerated, switch on");
        assert_eq!(
            export_after(Trigger::Summary { exports }, &Outcome::Done),
            Some(ExportAfter::Now)
        );
    }

    /// Runs `run_and_export` as `spawn_run` does and records the exports it
    /// asks for; a `Now` is written with `settings`.
    async fn run_recording_exports(
        pool: &SqlitePool,
        id: &str,
        trigger: Trigger,
        fake: &Fake,
        settings: &ExportSettings,
    ) -> (Outcome, Vec<ExportAfter>) {
        let asked = Mutex::new(Vec::new());
        let outcome = run_and_export(
            pool,
            id,
            "Stuart",
            trigger,
            || async { Ok::<_, String>(fake) },
            |_| {},
            |after| {
                asked.lock().unwrap().push(after);
                async move {
                    if after == ExportAfter::Now {
                        export::service::export_core(pool, settings, None, id).await;
                    }
                }
            },
        )
        .await;
        (outcome, asked.into_inner().unwrap())
    }

    #[tokio::test]
    async fn after_a_regeneration_with_update_on_edit_off_the_run_exports_nothing() {
        let pool = pool().await;
        meeting(&pool, "svc-regen-run").await;
        insert_summary(
            &pool,
            "svc-regen-run",
            "completed",
            Some(r#"{"markdown":"Summary text"}"#),
        )
        .await;
        let tmp = tempfile::tempdir().unwrap();
        let settings = edits_not_exported(tmp.path());

        // First summary: its own export, then the run's, which adds the actions.
        let exports = completion_exports(&pool, "svc-regen-run", false).await;
        let dir = exported_dir(
            export::service::export_core(&pool, &settings, None, "svc-regen-run").await,
        );
        let (outcome, asked) = run_recording_exports(
            &pool,
            "svc-regen-run",
            Trigger::Summary { exports },
            &Fake::new(&[Ok(GOOD)]),
            &settings,
        )
        .await;
        assert_eq!(outcome, Outcome::Done);
        assert_eq!(asked, [ExportAfter::Now]);
        assert_eq!(exported_tasks(&dir), ["Send the pricing deck"]);

        // Regenerated with the switch off: neither the summary nor the run exports.
        let exports = completion_exports(&pool, "svc-regen-run", false).await;
        assert!(!exports);
        let (outcome, asked) = run_recording_exports(
            &pool,
            "svc-regen-run",
            Trigger::Summary { exports },
            &Fake::new(&[Ok(
                r#"{"actions":[{"task":"Book the room"}],"decisions":[]}"#,
            )]),
            &settings,
        )
        .await;
        assert_eq!(outcome, Outcome::Done);
        assert!(asked.is_empty(), "{:?}", asked);
        assert_eq!(
            exported_tasks(&dir),
            ["Send the pricing deck"],
            "the files are as the first summary's run left them"
        );

        // A run I start still counts as an edit.
        let (_, asked) = run_recording_exports(
            &pool,
            "svc-regen-run",
            Trigger::User,
            &Fake::new(&[Ok(GOOD)]),
            &settings,
        )
        .await;
        assert_eq!(asked, [ExportAfter::Edited]);
    }

    #[tokio::test]
    async fn runs_left_running_are_failed_at_launch() {
        let pool = pool().await;
        meeting(&pool, "svc-quit").await;
        store::set_run(&pool, "svc-quit", STATUS_RUNNING, None, None)
            .await
            .unwrap();
        assert_eq!(store::fail_running(&pool, INTERRUPTED).await.unwrap(), 1);
        let run = store::run(&pool, "svc-quit").await.unwrap().unwrap();
        assert_eq!(
            (run.status.as_str(), run.error.as_deref()),
            (STATUS_FAILED, Some(INTERRUPTED))
        );
    }

    // A save that finds the database busy is tried again (see `retry_busy`).

    /// A pool on the database that fails at once when another connection
    /// holds the write lock, so every busy try is quick.
    async fn impatient(db: &FileDb) -> SqlitePool {
        db.pool_with_busy_timeout(Duration::ZERO).await
    }

    fn one_notes_action(meeting_id: &str) -> Vec<Action> {
        vec![sample_action(meeting_id, "Ticket the bug", ORIGIN_NOTES)]
    }

    #[tokio::test]
    async fn a_busy_save_is_tried_again_and_succeeds_once_the_lock_is_free() {
        let db = FileDb::new().await;
        meeting(&db.pool, "svc-busy").await;
        let pool = impatient(&db).await;
        let holder = Mutex::new(Some(db.hold_write_lock("svc-busy").await));
        let tries = AtomicUsize::new(0);
        let new = one_notes_action("svc-busy");
        let saved = retry_busy("svc-busy", || async {
            let n = tries.fetch_add(1, Ordering::SeqCst) + 1;
            let result = store::replace_notes_actions(&pool, "svc-busy", &new, &[]).await;
            if n == 1 {
                // Hand-off: the other writer lets go before the next try.
                let holder = holder.lock().unwrap().take().unwrap();
                holder.release().await;
            }
            result
        })
        .await;
        assert!(saved.expect("the second try succeeds"));
        assert_eq!(tries.load(Ordering::SeqCst), 2);
        assert_eq!(
            tasks(&store::actions(&db.pool, "svc-busy").await.unwrap()),
            ["Ticket the bug"]
        );
    }

    #[tokio::test]
    async fn a_save_that_stays_busy_gives_up_after_three_tries() {
        let db = FileDb::new().await;
        meeting(&db.pool, "svc-stuck").await;
        let pool = impatient(&db).await;
        let holder = db.hold_write_lock("svc-stuck").await;
        let tries = AtomicUsize::new(0);
        let new = one_notes_action("svc-stuck");
        let error = retry_busy("svc-stuck", || async {
            tries.fetch_add(1, Ordering::SeqCst);
            store::replace_notes_actions(&pool, "svc-stuck", &new, &[]).await
        })
        .await
        .unwrap_err();
        assert_eq!(tries.load(Ordering::SeqCst), 3);
        assert_eq!(crate::fork::db_lock::sqlite_code(&error), Some(5));

        // The run's own save reports the usual failure, and saved nothing.
        let mine: Vec<(usize, Action)> = new.into_iter().map(|a| (0, a)).collect();
        match save_notes(&pool, "svc-stuck", &mine).await {
            Err(Step::Failed { error, model }) => {
                assert_eq!(error, NOT_SAVED);
                assert_eq!(model, None);
            }
            _ => panic!("expected the save to fail"),
        }
        holder.release().await;
        assert!(store::actions(&db.pool, "svc-stuck")
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn other_save_errors_are_not_tried_again() {
        let db = FileDb::new().await;
        meeting(&db.pool, "svc-wrong").await;
        let tries = AtomicUsize::new(0);
        // A model action handed to the notes step: refused, not busy.
        let wrong = vec![sample_action("svc-wrong", "Wrong", ORIGIN_MODEL)];
        let error = retry_busy("svc-wrong", || async {
            tries.fetch_add(1, Ordering::SeqCst);
            store::replace_notes_actions(&db.pool, "svc-wrong", &wrong, &[]).await
        })
        .await
        .unwrap_err();
        assert!(matches!(error, sqlx::Error::InvalidArgument(_)));
        assert_eq!(tries.load(Ordering::SeqCst), 1);
    }

    /// Answers once, and at that moment another connection takes the write
    /// lock for 200 ms: the save of the model's items finds it busy.
    struct LockingFake<'a> {
        db: &'a FileDb,
        calls: AtomicUsize,
        release: Mutex<Option<tokio::task::JoinHandle<()>>>,
    }

    impl Completer for &LockingFake<'_> {
        fn label(&self) -> String {
            "ollama:test".into()
        }

        fn token_threshold(&self) -> usize {
            100_000
        }

        async fn complete(&self, _system: &str, _user: &str) -> Result<String, LlmError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let holder = self.db.hold_write_lock("svc-locked").await;
            *self.release.lock().unwrap() = Some(holder.release_after(Duration::from_millis(200)));
            Ok(GOOD.into())
        }
    }

    #[tokio::test]
    async fn a_busy_save_after_the_model_answered_does_not_ask_the_model_again() {
        let db = FileDb::new().await;
        meeting(&db.pool, "svc-locked").await;
        let pool = impatient(&db).await;
        let fake = LockingFake {
            db: &db,
            calls: AtomicUsize::new(0),
            release: Mutex::new(None),
        };
        let outcome = run(
            &pool,
            "svc-locked",
            "Stuart",
            || async { Ok::<_, String>(&fake) },
            |_| {},
        )
        .await;
        let release = fake.release.lock().unwrap().take().unwrap();
        release.await.unwrap();
        assert_eq!(outcome, Outcome::Done);
        assert_eq!(fake.calls.load(Ordering::SeqCst), 1, "one model call");
        assert_eq!(
            tasks(&store::actions(&db.pool, "svc-locked").await.unwrap()),
            ["Send the pricing deck"]
        );
    }
}
