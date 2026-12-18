//! FORK: AM-1, RD-11 - keeps a meeting's stored actions and decisions in
//! step with its summary. Whenever the summary is written (generated,
//! regenerated, edited by hand, replaced or put back) it is read again. The
//! decisions are replaced. The actions are replaced when nothing I see
//! would change; otherwise the new list waits for "Replace with new" or
//! "Keep current" (see `store::read_summary`). No model is asked: the
//! summary is the one source. It never fails or delays the summary: reading
//! runs in the background.
//!
//! Logs carry meeting ids, counts and statuses only: never any action or
//! decision text.

use serde::Serialize;
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use super::model::{STATUS_DONE, STATUS_FAILED};
use super::summary::{self, Found};
use super::{store, EVENT_ACTIONS};
use crate::fork::export::gather;
use crate::fork::templates::preview;
use crate::state::AppState;

/// Event status after I ticked an action (a read's own statuses are `done`
/// and `failed`).
pub const STATUS_CHANGED: &str = "changed";
/// A run of the old extraction that was going when the app quit.
pub const INTERRUPTED: &str = "Stopped when the app quit.";
/// The meeting's data could not be read.
const UNREADABLE_MEETING: &str = "The meeting could not be read.";
/// Writing the result failed.
const NOT_SAVED: &str = "The actions could not be saved.";

/// `fork-actions` payload.
#[derive(Debug, Clone, Serialize)]
pub struct ActionsEvent {
    /// `None` for an action that belongs to no meeting.
    pub meeting_id: Option<String>,
    /// `done` | `failed` | `changed`
    pub status: &'static str,
}

/// One read at a time, so two writes of a summary in quick succession end
/// with the rows of the later one.
static READ_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// How a read ended.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Outcome {
    /// A template-preview meeting, or a meeting with no summary: nothing is
    /// read and nothing changes.
    Skipped,
    /// The meeting was deleted; nothing is recorded.
    Gone,
    /// The summary was read: the rows match it, or its list of actions
    /// waits for my choice.
    Done,
    /// With the plain-English reason stored on the run. When the summary
    /// could not be read the meeting has no decisions and keeps its actions.
    Failed(String),
}

impl Outcome {
    /// The `fork-actions` status to announce, if any.
    fn status(&self) -> Option<&'static str> {
        match self {
            Outcome::Done => Some(STATUS_DONE),
            Outcome::Failed(_) => Some(STATUS_FAILED),
            Outcome::Skipped | Outcome::Gone => None,
        }
    }
}

/// Reads the meeting's summary and makes its stored actions and decisions
/// match it, then records how that went. `my_name` marks my own actions.
pub(crate) async fn read_summary(pool: &SqlitePool, meeting_id: &str, my_name: &str) -> Outcome {
    if preview::is_preview(meeting_id) {
        return Outcome::Skipped;
    }
    let _turn = READ_LOCK.lock().await;
    let doc = match gather::load(pool, meeting_id).await {
        Ok(Some((doc, _))) => doc,
        Ok(None) => return Outcome::Gone,
        Err(e) => {
            log::error!(
                "Could not read meeting {} for its actions: {}",
                meeting_id,
                e
            );
            return finish(pool, meeting_id, Some(UNREADABLE_MEETING)).await;
        }
    };
    let Some(markdown) = doc.summary_markdown.as_deref() else {
        return Outcome::Skipped;
    };
    let (found, error) = match summary::read(markdown, my_name, doc.duration_seconds) {
        Ok(found) => (found, None),
        Err(summary::Unreadable) => (Found::default(), Some(summary::UNREADABLE)),
    };
    let saved = match error {
        None => store::read_summary(pool, meeting_id, &found)
            .await
            .map(|read| read != store::SummaryRead::Gone),
        // The stored actions hold my ticks and notes: they stay.
        Some(_) => store::summary_unreadable(pool, meeting_id).await,
    };
    match saved {
        Ok(true) => {}
        Ok(false) => return Outcome::Gone,
        Err(e) => {
            log::error!(
                "Could not save the actions of meeting {}: {}",
                meeting_id,
                e
            );
            return finish(pool, meeting_id, Some(NOT_SAVED)).await;
        }
    }
    log::info!(
        "Summary of meeting {} read: {} action(s), {} decision(s){}",
        meeting_id,
        found.actions.len(),
        found.decisions.len(),
        if error.is_some() {
            " (not readable)"
        } else {
            ""
        }
    );
    finish(pool, meeting_id, error).await
}

/// Records the read's status and gives its outcome.
async fn finish(pool: &SqlitePool, meeting_id: &str, error: Option<&str>) -> Outcome {
    let status = if error.is_some() {
        STATUS_FAILED
    } else {
        STATUS_DONE
    };
    if let Err(e) = store::set_run(pool, meeting_id, status, error, None).await {
        // The meeting's rows went with it if it was deleted meanwhile.
        log::warn!(
            "Could not record the actions status of meeting {}: {}",
            meeting_id,
            e
        );
    }
    match error {
        None => Outcome::Done,
        Some(error) => Outcome::Failed(error.to_string()),
    }
}

/// The rules added to the summary's instructions for this meeting (see
/// [`summary::prompt_rules`]).
pub async fn summary_rules(pool: &SqlitePool, meeting_id: &str) -> String {
    let day = store::meeting_day(pool, meeting_id).await;
    summary::prompt_rules(day.as_deref())
}

// ------------------------------------------------------------- the app

fn app_pool<R: Runtime>(app: &AppHandle<R>) -> Option<SqlitePool> {
    app.try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
}

fn emit<R: Runtime>(app: &AppHandle<R>, meeting_id: Option<&str>, status: &'static str) {
    let _ = app.emit(
        EVENT_ACTIONS,
        ActionsEvent {
            meeting_id: meeting_id.map(str::to_string),
            status,
        },
    );
}

/// I changed an action (`meeting_id`: its meeting, if it has one): tell the
/// screens, re-export the meeting, and write `actions.json` again.
pub(crate) fn changed<R: Runtime>(app: &AppHandle<R>, meeting_id: Option<&str>) {
    emit(app, meeting_id, STATUS_CHANGED);
    if let Some(meeting_id) = meeting_id {
        crate::fork::export::hooks::meeting_edited(app, meeting_id);
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        crate::fork::export::actions_file::write(&app).await;
    });
}

/// Brings People up to date with the calendar and links owners to people
/// (RD-3), for one meeting or all.
async fn link_people<R: Runtime>(app: &AppHandle<R>, pool: &SqlitePool, meeting_id: Option<&str>) {
    let accounts = crate::fork::people::my_accounts(app);
    if let Err(e) = crate::fork::people::store::sync(pool, &accounts, meeting_id).await {
        log::warn!("Could not link action owners to people: {}", e);
    }
    if let Err(e) = crate::fork::series::store::sync(pool).await {
        log::warn!("Could not bring the series up to date: {}", e);
    }
    // RD-33: then every action the summary named no owner for gets one.
    super::assign::run(app, pool, meeting_id).await;
}

/// After "Replace with new": fills in the owners the summary left out, then
/// tells the screens and the actions file.
pub(super) async fn fill_owners<R: Runtime>(
    app: &AppHandle<R>,
    pool: &SqlitePool,
    meeting_id: &str,
) {
    if super::assign::run(app, pool, Some(meeting_id)).await {
        changed(app, Some(meeting_id));
    }
}

/// At launch: a run of the old extraction still marked running (left by a
/// version before AM-1) was stopped by the app quitting.
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(pool) = app_pool(&app) else { return };
        match store::fail_running(&pool, INTERRUPTED).await {
            Ok(0) => {}
            Ok(n) => log::info!("{} extraction(s) were stopped when the app quit", n),
            Err(e) => log::warn!("Could not check for unfinished extractions: {}", e),
        }
        // RD-2, RD-9: People and `actions.json` exist from the first launch on.
        link_people(&app, &pool, None).await;
        crate::fork::export::actions_file::write(&app).await;
    });
}

async fn read_and_tell<R: Runtime>(app: &AppHandle<R>, meeting_id: &str) {
    let Some(pool) = app_pool(app) else { return };
    let my_name = crate::fork::speakers::settings::load(app).my_name;
    if let Some(status) = read_summary(&pool, meeting_id, &my_name).await.status() {
        link_people(app, &pool, Some(meeting_id)).await;
        emit(app, Some(meeting_id), status);
        crate::fork::export::actions_file::write(app).await;
    }
}

/// "Rebuild actions": reads the meeting's summary again, as if it had just
/// been written.
pub async fn reread<R: Runtime>(app: &AppHandle<R>, meeting_id: &str) {
    read_and_tell(app, meeting_id).await;
    crate::fork::export::hooks::meeting_edited(app, meeting_id);
}

/// A summary really completed (called from `export::hooks::summary_completed`).
/// `exports`: whether that completion updates the meeting's files; if so they
/// are written again once the actions are read, so they carry them.
pub fn summary_completed<R: Runtime>(app: &AppHandle<R>, meeting_id: &str, exports: bool) {
    let app = app.clone();
    let meeting_id = meeting_id.to_string();
    tauri::async_runtime::spawn(async move {
        read_and_tell(&app, &meeting_id).await;
        if exports {
            crate::fork::export::service::export_now(&app, &meeting_id, false).await;
        }
    });
}

/// The summary's text was changed without generating it: edited by hand,
/// replaced by a quick action's result, or put back. The actions are read
/// again, then the meeting's files follow like any edit.
pub fn summary_changed<R: Runtime>(app: &AppHandle<R>, meeting_id: &str) {
    let app = app.clone();
    let meeting_id = meeting_id.to_string();
    tauri::async_runtime::spawn(async move {
        read_and_tell(&app, &meeting_id).await;
        crate::fork::export::hooks::meeting_edited(&app, &meeting_id);
    });
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::fork::actions::model::test_support::sample_action;
    use crate::fork::actions::model::{ORIGIN_MANUAL, ORIGIN_SUMMARY};
    use crate::fork::export::store::test_support::*;

    const SUMMARY: &str = "# Sync\n\n**Summary**\n\nA short call.\n\n**Key Decisions**\n\n- Ship on Friday.\n\n**Action Items**\n\n| **Owner** | Task | Due | Reference Transcript Segment | Segment Time stamp |\n| --- | --- | --- | --- | --- |\n| **Stu** | Send the proposal | 2026-12-18 (next Friday) | \"I will\" | 00:32 |\n| Claire | Review it | | \"ok\" | 00:40 |\n";

    async fn set_summary(pool: &SqlitePool, meeting_id: &str, result: serde_json::Value) {
        sqlx::query(
            "INSERT INTO summary_processes (meeting_id, status, created_at, updated_at, result)
             VALUES (?, 'completed', 'x', 'x', ?)
             ON CONFLICT(meeting_id) DO UPDATE SET result = excluded.result",
        )
        .bind(meeting_id)
        .bind(result.to_string())
        .execute(pool)
        .await
        .unwrap();
    }

    async fn meeting_with(pool: &SqlitePool, markdown: &str) {
        insert_meeting(pool, "m1", "Sync", "2026-12-10T10:00:00+00:00", None).await;
        set_summary(pool, "m1", json!({ "markdown": markdown })).await;
    }

    #[tokio::test]
    async fn the_stored_items_are_the_summarys_items_one_for_one() {
        let pool = pool().await;
        meeting_with(&pool, SUMMARY).await;
        assert_eq!(read_summary(&pool, "m1", "Stu").await, Outcome::Done);

        let actions = store::actions(&pool, "m1").await.unwrap();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].task, "Send the proposal");
        assert_eq!(actions[0].owner.as_deref(), Some("Stu"));
        assert!(actions[0].owner_is_me);
        assert_eq!(actions[0].due.as_deref(), Some("2026-12-18"));
        assert_eq!(actions[0].due_text.as_deref(), Some("next Friday"));
        assert_eq!(actions[0].at_seconds, Some(32.0));
        assert_eq!(actions[0].origin, ORIGIN_SUMMARY);
        assert_eq!(actions[1].task, "Review it");
        assert!(!actions[1].owner_is_me);
        let decisions = store::decisions(&pool, "m1").await.unwrap();
        assert_eq!(decisions.len(), 1);
        assert_eq!(decisions[0].decision, "Ship on Friday.");
        let run = store::run(&pool, "m1").await.unwrap().unwrap();
        assert_eq!((run.status.as_str(), run.error), (STATUS_DONE, None));
    }

    #[tokio::test]
    async fn a_regenerated_summary_with_other_actions_waits_for_my_choice() {
        let pool = pool().await;
        meeting_with(&pool, SUMMARY).await;
        read_summary(&pool, "m1", "Stu").await;
        let first = store::actions(&pool, "m1").await.unwrap();
        assert_eq!(first[0].status, "todo");
        assert_eq!(first[1].status, "waiting", "Claire's: waiting on her");
        store::set_done(&pool, &first[0].id, true).await.unwrap();
        store::set_done(&pool, &first[1].id, true).await.unwrap();

        // Regenerated: one action reworded, one the same, one new; no decisions.
        let again = "**Key Decisions**\n\nNone noted\n\n**Action Items**\n\n| Owner | Task | Due |\n|---|---|---|\n| Stu | Send the proposal | |\n| Claire | Review the draft | |\n| Dave | Book a room | |\n";
        set_summary(&pool, "m1", json!({ "markdown": again })).await;
        assert_eq!(read_summary(&pool, "m1", "Stu").await, Outcome::Done);

        // The decisions follow the summary at once; the actions wait (RD-11).
        assert!(store::decisions(&pool, "m1").await.unwrap().is_empty());
        assert_eq!(
            store::actions(&pool, "m1").await.unwrap(),
            first_ticked(&pool).await
        );
        let waiting = store::pending_changes(&pool, "m1").await.unwrap().unwrap();
        assert_eq!(waiting.added, vec!["Book a room"]);
        assert!(waiting.removed.is_empty());
        assert_eq!(waiting.reworded.len(), 1);
        assert_eq!(waiting.reworded[0].from, "Review it");
        assert_eq!(waiting.reworded[0].to, "Review the draft");

        // "Replace with new": ticks carry over to the actions that match.
        assert!(store::resolve_pending(&pool, "m1", true).await.unwrap());
        let actions = store::actions(&pool, "m1").await.unwrap();
        let state: Vec<(&str, bool)> = actions.iter().map(|a| (a.task.as_str(), a.done)).collect();
        assert_eq!(
            state,
            vec![
                ("Send the proposal", true),
                ("Review the draft", true),
                ("Book a room", false)
            ]
        );
        assert_eq!(actions[0].id, first[0].id);
        assert_eq!(actions[1].id, first[1].id);
        assert_eq!(actions[2].status, "waiting");
        assert_eq!(store::pending_changes(&pool, "m1").await.unwrap(), None);
        assert!(!store::resolve_pending(&pool, "m1", true).await.unwrap());
    }

    /// RD-33: an action that "Replace with new" brings in without an owner
    /// is one the owner fill picks up, and filling it leaves the others alone.
    #[tokio::test]
    async fn an_action_replace_brings_in_without_an_owner_is_given_one() {
        use crate::fork::actions::assign::{decide, me_owner, Pick};
        use crate::fork::actions::model::GUESS_DEFAULT;

        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04 10:00:00", None).await;
        set_summary(&pool, "m1", json!({ "markdown": SUMMARY })).await;
        assert_eq!(read_summary(&pool, "m1", "Stu").await, Outcome::Done);
        assert!(store::unowned(&pool, Some("m1")).await.unwrap().is_empty());

        // Regenerated: the same two, plus two the summary names nobody for.
        let again = "**Action Items**\n\n| Owner | Task | Due |\n|---|---|---|\n| Stu | Send the proposal | |\n| Claire | Review it | |\n| | Book a room | |\n| | Chase the invoice | |\n";
        set_summary(&pool, "m1", json!({ "markdown": again })).await;
        assert_eq!(read_summary(&pool, "m1", "Stu").await, Outcome::Done);
        assert!(
            store::unowned(&pool, Some("m1")).await.unwrap().is_empty(),
            "nothing changes until I answer the banner"
        );

        assert!(store::resolve_pending(&pool, "m1", true).await.unwrap());
        let unowned = store::unowned(&pool, Some("m1")).await.unwrap();
        let tasks: Vec<&str> = unowned.iter().map(|r| r.2.as_str()).collect();
        assert_eq!(tasks, vec!["Book a room", "Chase the invoice"]);

        // The model picks me for the first and cannot tell for the second.
        let ids: Vec<&str> = unowned.iter().map(|r| r.0.as_str()).collect();
        let given = decide(
            &ids,
            Some(&[Pick::Me, Pick::Unknown]),
            &me_owner("Stu"),
            None,
        );
        store::assign(&pool, &given).await.unwrap();

        assert!(store::unowned(&pool, None).await.unwrap().is_empty());
        let actions = store::actions(&pool, "m1").await.unwrap();
        let state: Vec<(&str, bool, bool)> = actions
            .iter()
            .map(|a| (a.task.as_str(), a.owner_is_me, a.owner_check))
            .collect();
        assert_eq!(
            state,
            vec![
                ("Send the proposal", true, false),
                ("Review it", false, false),
                ("Book a room", true, false),
                ("Chase the invoice", true, true),
            ]
        );
        assert_eq!(actions[1].owner.as_deref(), Some("Claire"));
        assert_eq!(given[1].guess, GUESS_DEFAULT);
    }

    async fn first_ticked(pool: &SqlitePool) -> Vec<crate::fork::actions::model::Action> {
        let list = store::actions(pool, "m1").await.unwrap();
        assert!(list.iter().all(|a| a.done), "nothing was replaced");
        list
    }

    #[tokio::test]
    async fn keep_current_holds_until_the_summary_states_another_list() {
        let pool = pool().await;
        meeting_with(&pool, SUMMARY).await;
        read_summary(&pool, "m1", "Stu").await;
        let first = store::actions(&pool, "m1").await.unwrap();
        let other = "**Action Items**\n\n| Owner | Task | Due |\n|---|---|---|\n| Stu | Send the proposal | |\n| Dave | Book a room | |\n";
        set_summary(&pool, "m1", json!({ "markdown": other })).await;
        read_summary(&pool, "m1", "Stu").await;
        assert!(store::pending_changes(&pool, "m1").await.unwrap().is_some());

        assert!(store::resolve_pending(&pool, "m1", false).await.unwrap());
        assert_eq!(store::actions(&pool, "m1").await.unwrap(), first);
        assert_eq!(store::pending_changes(&pool, "m1").await.unwrap(), None);
        // The same list again (say, after an edit elsewhere in the summary): no question.
        read_summary(&pool, "m1", "Stu").await;
        assert_eq!(store::pending_changes(&pool, "m1").await.unwrap(), None);
        assert_eq!(store::actions(&pool, "m1").await.unwrap(), first);
        // A different list asks again.
        let third = "**Action Items**\n\n| Owner | Task | Due |\n|---|---|---|\n| Dave | Order the cake | |\n";
        set_summary(&pool, "m1", json!({ "markdown": third })).await;
        read_summary(&pool, "m1", "Stu").await;
        let waiting = store::pending_changes(&pool, "m1").await.unwrap().unwrap();
        assert_eq!(waiting.added, vec!["Order the cake"]);
        assert_eq!(waiting.removed, vec!["Send the proposal", "Review it"]);
        // Back to the first summary: nothing would change, so nothing waits.
        set_summary(&pool, "m1", json!({ "markdown": SUMMARY })).await;
        read_summary(&pool, "m1", "Stu").await;
        assert_eq!(store::pending_changes(&pool, "m1").await.unwrap(), None);
        assert_eq!(store::actions(&pool, "m1").await.unwrap(), first);
    }

    #[tokio::test]
    async fn what_i_set_on_an_action_survives_the_summary() {
        let pool = pool().await;
        meeting_with(&pool, SUMMARY).await;
        read_summary(&pool, "m1", "Stu").await;
        let first = store::actions(&pool, "m1").await.unwrap();
        let mine = store::Edit {
            owner: Some(store::Owner {
                name: Some("Stu".into()),
                is_me: true,
                person_id: None,
            }),
            due: Some(Some("2026-12-24".into())),
            notes: Some(Some("Ask for the long version".into())),
            ..Default::default()
        };
        store::edit(&pool, &first[1].id, &mine).await.unwrap();
        store::set_status(&pool, &first[0].id, "doing")
            .await
            .unwrap();
        store::delete(&pool, &first[0].id).await.unwrap();

        // The same summary, written again with another owner and date for "Review it".
        let again = SUMMARY.replace(
            "| Claire | Review it | |",
            "| Dave | Review it | 2026-12-19 |",
        );
        assert_ne!(again, SUMMARY);
        set_summary(&pool, "m1", json!({ "markdown": again })).await;
        assert_eq!(read_summary(&pool, "m1", "Stu").await, Outcome::Done);
        assert_eq!(store::pending_changes(&pool, "m1").await.unwrap(), None);

        let actions = store::actions(&pool, "m1").await.unwrap();
        assert_eq!(actions.len(), 1, "the one I deleted stays hidden (RD-27)");
        let kept = &actions[0];
        assert_eq!(kept.id, first[1].id);
        assert_eq!(kept.owner.as_deref(), Some("Stu"));
        assert!(kept.owner_is_me);
        assert_eq!(kept.due.as_deref(), Some("2026-12-24"));
        assert_eq!(kept.notes.as_deref(), Some("Ask for the long version"));
        assert_eq!(kept.status, "todo", "mine now, so no longer waiting");
    }

    #[tokio::test]
    async fn a_summary_edited_by_hand_is_read_from_its_blocks() {
        // Once edited in the app the summary is stored as editor blocks.
        let pool = pool().await;
        meeting_with(&pool, SUMMARY).await;
        read_summary(&pool, "m1", "Stu").await;
        let text = |t: &str| json!([{ "type": "text", "text": t, "styles": {} }]);
        let bold = |t: &str| json!([{ "type": "text", "text": t, "styles": { "bold": true } }]);
        let blocks = json!([
            { "type": "paragraph", "content": bold("Key Decisions") },
            { "type": "bulletListItem", "content": text("Ship on Monday instead") },
            { "type": "paragraph", "content": bold("Action Items") },
            { "type": "table", "content": { "type": "tableContent", "rows": [
                { "cells": [bold("Owner"), text("Task"), text("Due")] },
                { "cells": [text("Stu"), text("Send the proposal"), text("")] },
                { "cells": [text("Stu"), text("Call Dave"), text("Monday")] }
            ] } }
        ]);
        set_summary(&pool, "m1", json!({ "summary_json": blocks })).await;
        assert_eq!(read_summary(&pool, "m1", "Stu").await, Outcome::Done);
        // One action went and one came: the edit waits for my choice.
        assert!(store::resolve_pending(&pool, "m1", true).await.unwrap());

        let actions = store::actions(&pool, "m1").await.unwrap();
        let tasks: Vec<&str> = actions.iter().map(|a| a.task.as_str()).collect();
        assert_eq!(tasks, vec!["Send the proposal", "Call Dave"]);
        assert_eq!(actions[1].due_text.as_deref(), Some("Monday"));
        let decisions = store::decisions(&pool, "m1").await.unwrap();
        assert_eq!(decisions[0].decision, "Ship on Monday instead");
    }

    #[tokio::test]
    async fn a_summary_that_cannot_be_read_fails_and_keeps_the_actions() {
        let pool = pool().await;
        meeting_with(&pool, SUMMARY).await;
        read_summary(&pool, "m1", "Stu").await;
        let prose = "**Action Items**\n\nStu will send the proposal and Claire will review it.\n";
        set_summary(&pool, "m1", json!({ "markdown": prose })).await;

        assert_eq!(
            read_summary(&pool, "m1", "Stu").await,
            Outcome::Failed(summary::UNREADABLE.to_string())
        );
        // The decisions go; the actions, which hold my ticks and notes, stay.
        assert_eq!(store::actions(&pool, "m1").await.unwrap().len(), 2);
        assert!(store::decisions(&pool, "m1").await.unwrap().is_empty());
        let run = store::run(&pool, "m1").await.unwrap().unwrap();
        assert_eq!(run.status, STATUS_FAILED);
        assert_eq!(run.error.as_deref(), Some(summary::UNREADABLE));

        // Regenerating into a readable summary recovers.
        set_summary(&pool, "m1", json!({ "markdown": SUMMARY })).await;
        assert_eq!(read_summary(&pool, "m1", "Stu").await, Outcome::Done);
        assert_eq!(store::run(&pool, "m1").await.unwrap().unwrap().error, None);
        assert_eq!(store::actions(&pool, "m1").await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_template_without_the_sections_gives_empty_lists() {
        let pool = pool().await;
        meeting_with(
            &pool,
            "**Yesterday**\n\n- Did things\n\n**Blockers**\n\nNone",
        )
        .await;
        assert_eq!(read_summary(&pool, "m1", "Stu").await, Outcome::Done);
        assert!(store::actions(&pool, "m1").await.unwrap().is_empty());
        assert_eq!(
            store::run(&pool, "m1").await.unwrap().unwrap().status,
            STATUS_DONE
        );
    }

    #[tokio::test]
    async fn no_summary_a_preview_or_a_deleted_meeting_changes_nothing() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-10T10:00:00+00:00", None).await;
        // Items from a version before AM-1 stay until there is a summary to read.
        store::insert_action(&pool, &sample_action("m1", "Added by hand", ORIGIN_MANUAL))
            .await
            .unwrap();
        assert_eq!(read_summary(&pool, "m1", "Stu").await, Outcome::Skipped);
        assert_eq!(store::actions(&pool, "m1").await.unwrap().len(), 1);
        assert_eq!(store::run(&pool, "m1").await.unwrap(), None);

        assert_eq!(
            read_summary(&pool, "fork-preview-1", "Stu").await,
            Outcome::Skipped
        );
        assert_eq!(read_summary(&pool, "gone", "Stu").await, Outcome::Gone);
        assert_eq!(store::run(&pool, "gone").await.unwrap(), None);
    }

    #[test]
    fn only_a_finished_read_is_announced() {
        assert_eq!(Outcome::Done.status(), Some(STATUS_DONE));
        assert_eq!(Outcome::Failed("x".into()).status(), Some(STATUS_FAILED));
        assert_eq!(Outcome::Skipped.status(), None);
        assert_eq!(Outcome::Gone.status(), None);
    }
}
