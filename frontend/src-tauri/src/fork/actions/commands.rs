//! FORK: F10 - commands for the meeting page's "Actions & decisions" section
//! and the Open actions page. Every change re-exports the meeting and emits
//! `fork-actions` with status `changed`. Errors are plain sentences; the log
//! gets the id and the technical cause, never the text.

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager, Runtime};

use super::model::{
    new_action_id, new_decision_id, Action, Decision, OpenAction, Run, ORIGIN_MANUAL,
};
use super::service::{self, edit_lock};
use super::store;
use crate::fork::templates::preview;
use crate::state::AppState;

const PREVIEW: &str = "A template preview has no actions or decisions.";
const NO_MEETING: &str = "This meeting no longer exists.";
const NO_ACTION: &str = "This action no longer exists.";
const NO_DECISION: &str = "This decision no longer exists.";
const NOT_SAVED: &str = "The change could not be saved.";
const NOT_LOADED: &str = "The actions could not be loaded.";

fn pool<R: Runtime>(app: &AppHandle<R>) -> Result<SqlitePool, String> {
    app.try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
        .ok_or_else(|| "The database is not ready yet.".to_string())
}

/// A meeting's actions, decisions and last extraction.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ActionsView {
    pub actions: Vec<Action>,
    pub decisions: Vec<Decision>,
    pub run: Option<Run>,
}

/// An action as I typed it. No `id` adds a new one.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ActionInput {
    pub id: Option<String>,
    pub task: String,
    pub owner: Option<String>,
    pub owner_is_me: bool,
    pub due: Option<String>,
    pub due_text: Option<String>,
}

/// A decision as I typed it. No `id` adds a new one.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct DecisionInput {
    pub id: Option<String>,
    pub decision: String,
}

fn logged(what: &str, id: &str, e: sqlx::Error, message: &str) -> String {
    log::error!("Could not {} ({}): {}", what, id, e);
    message.to_string()
}

pub(crate) async fn get(pool: &SqlitePool, meeting_id: &str) -> Result<ActionsView, String> {
    if preview::is_preview(meeting_id) {
        return Ok(ActionsView::default());
    }
    let read = async {
        Ok::<_, sqlx::Error>(ActionsView {
            actions: store::actions(pool, meeting_id).await?,
            decisions: store::decisions(pool, meeting_id).await?,
            run: store::run(pool, meeting_id).await?,
        })
    };
    read.await
        .map_err(|e| logged("read the actions of meeting", meeting_id, e, NOT_LOADED))
}

/// Adds or changes an action. Marking it mine without an owner names me.
pub(crate) async fn save_action(
    pool: &SqlitePool,
    meeting_id: &str,
    input: ActionInput,
    my_name: &str,
) -> Result<Action, String> {
    if preview::is_preview(meeting_id) {
        return Err(PREVIEW.into());
    }
    let existing = match input.id.as_deref() {
        Some(id) => match store::action(pool, id).await {
            Ok(Some(a)) if a.meeting_id == meeting_id => Some(a),
            Ok(_) => return Err(NO_ACTION.into()),
            Err(e) => return Err(logged("read action", id, e, NOT_SAVED)),
        },
        None => None,
    };
    let base = existing.clone().unwrap_or_else(|| Action {
        id: new_action_id(),
        meeting_id: meeting_id.to_string(),
        task: String::new(),
        owner: None,
        owner_is_me: false,
        due: None,
        due_text: None,
        at_seconds: None,
        done: false,
        done_at: None,
        origin: ORIGIN_MANUAL.to_string(),
        edited: false,
    });
    let mut action = Action {
        task: input.task,
        owner: input.owner,
        owner_is_me: input.owner_is_me,
        due: input.due,
        due_text: input.due_text,
        ..base
    }
    .normalised();
    if action.owner_is_me && action.owner.is_none() {
        action.owner = Some(my_name.to_string());
    }
    action.validate()?;
    if existing.is_some() {
        return match store::update_action(pool, &action).await {
            Ok(Some(saved)) => Ok(saved),
            Ok(None) => Err(NO_ACTION.into()),
            Err(e) => Err(logged("update action", &action.id, e, NOT_SAVED)),
        };
    }
    match store::insert_action(pool, &action).await {
        Ok(saved) => Ok(saved),
        Err(e) => Err(insert_failed(pool, meeting_id, e).await),
    }
}

/// A failed insert: the meeting was deleted (foreign key), or something else.
async fn insert_failed(pool: &SqlitePool, meeting_id: &str, e: sqlx::Error) -> String {
    let exists = sqlx::query_as::<_, (i64,)>("SELECT 1 FROM meetings WHERE id = ?")
        .bind(meeting_id)
        .fetch_optional(pool)
        .await
        .map(|row| row.is_some())
        .unwrap_or(true);
    if exists {
        logged("add an item to meeting", meeting_id, e, NOT_SAVED)
    } else {
        NO_MEETING.into()
    }
}

/// Adds or changes a decision.
pub(crate) async fn save_decision(
    pool: &SqlitePool,
    meeting_id: &str,
    input: DecisionInput,
) -> Result<Decision, String> {
    if preview::is_preview(meeting_id) {
        return Err(PREVIEW.into());
    }
    let existing = match input.id.as_deref() {
        Some(id) => match store::decision(pool, id).await {
            Ok(Some(d)) if d.meeting_id == meeting_id => Some(d),
            Ok(_) => return Err(NO_DECISION.into()),
            Err(e) => return Err(logged("read decision", id, e, NOT_SAVED)),
        },
        None => None,
    };
    let decision = Decision {
        decision: input.decision,
        ..existing.clone().unwrap_or_else(|| Decision {
            id: new_decision_id(),
            meeting_id: meeting_id.to_string(),
            decision: String::new(),
            at_seconds: None,
            origin: ORIGIN_MANUAL.to_string(),
            edited: false,
        })
    }
    .normalised();
    decision.validate()?;
    if existing.is_some() {
        return match store::update_decision(pool, &decision).await {
            Ok(Some(saved)) => Ok(saved),
            Ok(None) => Err(NO_DECISION.into()),
            Err(e) => Err(logged("update decision", &decision.id, e, NOT_SAVED)),
        };
    }
    match store::insert_decision(pool, &decision).await {
        Ok(saved) => Ok(saved),
        Err(e) => Err(insert_failed(pool, meeting_id, e).await),
    }
}

/// Deletes an action and returns the meeting it belonged to; an error
/// sentence if it no longer exists.
pub(crate) async fn delete_action(pool: &SqlitePool, id: &str) -> Result<String, String> {
    store::delete_action(pool, id)
        .await
        .map_err(|e| logged("delete action", id, e, NOT_SAVED))?
        .ok_or_else(|| NO_ACTION.to_string())
}

/// Deletes a decision, as [`delete_action`] does.
pub(crate) async fn delete_decision(pool: &SqlitePool, id: &str) -> Result<String, String> {
    store::delete_decision(pool, id)
        .await
        .map_err(|e| logged("delete decision", id, e, NOT_SAVED))?
        .ok_or_else(|| NO_DECISION.to_string())
}

#[tauri::command]
pub async fn fork_actions_get<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
) -> Result<ActionsView, String> {
    get(&pool(&app)?, &meeting_id).await
}

/// Starts an extraction ("Extract", "Try again", "Extract again"). Progress
/// comes as `fork-actions` events.
#[tauri::command]
pub async fn fork_actions_extract<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
) -> Result<(), String> {
    pool(&app)?;
    service::extract(&app, &meeting_id);
    Ok(())
}

#[tauri::command]
pub async fn fork_actions_save_action<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
    action: ActionInput,
) -> Result<Action, String> {
    let pool = pool(&app)?;
    let my_name = crate::fork::speakers::settings::load(&app).my_name;
    let saved = {
        let _edits = edit_lock().await;
        save_action(&pool, &meeting_id, action, &my_name).await?
    };
    service::changed(&app, &meeting_id);
    Ok(saved)
}

#[tauri::command]
pub async fn fork_actions_set_done<R: Runtime>(
    app: AppHandle<R>,
    id: String,
    done: bool,
) -> Result<Action, String> {
    let pool = pool(&app)?;
    let saved = {
        let _edits = edit_lock().await;
        store::set_done(&pool, &id, done)
            .await
            .map_err(|e| logged("tick action", &id, e, NOT_SAVED))?
            .ok_or_else(|| NO_ACTION.to_string())?
    };
    service::changed(&app, &saved.meeting_id);
    Ok(saved)
}

#[tauri::command]
pub async fn fork_actions_delete_action<R: Runtime>(
    app: AppHandle<R>,
    id: String,
) -> Result<(), String> {
    let pool = pool(&app)?;
    let meeting_id = {
        let _edits = edit_lock().await;
        delete_action(&pool, &id).await?
    };
    service::changed(&app, &meeting_id);
    Ok(())
}

/// Undo for deleting an extracted action.
#[tauri::command]
pub async fn fork_actions_restore_action<R: Runtime>(
    app: AppHandle<R>,
    id: String,
) -> Result<Action, String> {
    let pool = pool(&app)?;
    let restored = {
        let _edits = edit_lock().await;
        store::restore_action(&pool, &id)
            .await
            .map_err(|e| logged("restore action", &id, e, NOT_SAVED))?
            .ok_or_else(|| NO_ACTION.to_string())?
    };
    service::changed(&app, &restored.meeting_id);
    Ok(restored)
}

#[tauri::command]
pub async fn fork_actions_save_decision<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
    decision: DecisionInput,
) -> Result<Decision, String> {
    let pool = pool(&app)?;
    let saved = {
        let _edits = edit_lock().await;
        save_decision(&pool, &meeting_id, decision).await?
    };
    service::changed(&app, &meeting_id);
    Ok(saved)
}

#[tauri::command]
pub async fn fork_actions_delete_decision<R: Runtime>(
    app: AppHandle<R>,
    id: String,
) -> Result<(), String> {
    let pool = pool(&app)?;
    let meeting_id = {
        let _edits = edit_lock().await;
        delete_decision(&pool, &id).await?
    };
    service::changed(&app, &meeting_id);
    Ok(())
}

/// Undo for deleting an extracted decision.
#[tauri::command]
pub async fn fork_actions_restore_decision<R: Runtime>(
    app: AppHandle<R>,
    id: String,
) -> Result<Decision, String> {
    let pool = pool(&app)?;
    let restored = {
        let _edits = edit_lock().await;
        store::restore_decision(&pool, &id)
            .await
            .map_err(|e| logged("restore decision", &id, e, NOT_SAVED))?
            .ok_or_else(|| NO_DECISION.to_string())?
    };
    service::changed(&app, &restored.meeting_id);
    Ok(restored)
}

/// Every open action across meetings (Open actions page).
#[tauri::command]
pub async fn fork_actions_open<R: Runtime>(app: AppHandle<R>) -> Result<Vec<OpenAction>, String> {
    store::open_actions(&pool(&app)?)
        .await
        .map_err(|e| logged("read open actions", "all meetings", e, NOT_LOADED))
}

#[cfg(test)]
mod tests {
    use super::super::model::{ORIGIN_MODEL, STATUS_DONE};
    use super::*;
    use crate::fork::export::store::test_support::{insert_meeting, pool};

    fn input(task: &str) -> ActionInput {
        ActionInput {
            task: task.into(),
            ..ActionInput::default()
        }
    }

    #[tokio::test]
    async fn adding_and_changing_an_action_by_hand() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04T10:00:00+00:00", None).await;
        let mut mine = input("  Send the deck ");
        mine.owner_is_me = true;
        let added = save_action(&pool, "m1", mine, "Stuart").await.unwrap();
        assert_eq!(added.task, "Send the deck");
        assert_eq!(
            added.owner.as_deref(),
            Some("Stuart"),
            "mine without a name is me"
        );
        assert_eq!(added.origin, ORIGIN_MANUAL);

        let change = ActionInput {
            id: Some(added.id.clone()),
            task: "Send the pricing deck".into(),
            owner: Some("Ed".into()),
            owner_is_me: false,
            due: Some("2026-12-11".into()),
            due_text: None,
        };
        let changed = save_action(&pool, "m1", change, "Stuart").await.unwrap();
        assert_eq!(changed.id, added.id);
        assert_eq!(
            (changed.owner.as_deref(), changed.due.as_deref()),
            (Some("Ed"), Some("2026-12-11"))
        );
        assert!(changed.edited);
        let view = get(&pool, "m1").await.unwrap();
        assert_eq!(view.actions, vec![changed]);
    }

    #[tokio::test]
    async fn changing_an_extracted_action_keeps_its_origin_and_transcript_time() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04T10:00:00+00:00", None).await;
        let mut extracted =
            super::super::model::test_support::sample_action("m1", "Book", ORIGIN_MODEL);
        extracted.at_seconds = Some(75.0);
        store::insert_action(&pool, &extracted).await.unwrap();
        let mut change = input("Book the room");
        change.id = Some(extracted.id.clone());
        let saved = save_action(&pool, "m1", change, "Stuart").await.unwrap();
        assert_eq!(saved.origin, ORIGIN_MODEL);
        assert_eq!(saved.at_seconds, Some(75.0));
        assert!(saved.edited);
    }

    #[tokio::test]
    async fn validation_errors_are_plain_sentences() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04T10:00:00+00:00", None).await;
        let check = |result: Result<Action, String>, expected: &str| {
            assert_eq!(result.unwrap_err(), expected);
        };
        check(
            save_action(&pool, "m1", input("   "), "Me").await,
            "The action needs some text.",
        );
        check(
            save_action(&pool, "m1", input(&"x".repeat(501)), "Me").await,
            "An action can be at most 500 characters long.",
        );
        let mut bad_date = input("Send");
        bad_date.due = Some("31/12/2026".into());
        check(
            save_action(&pool, "m1", bad_date, "Me").await,
            "The due date is not a real date.",
        );
        let mut long_owner = input("Send");
        long_owner.owner = Some("o".repeat(101));
        check(
            save_action(&pool, "m1", long_owner, "Me").await,
            "The owner's name can be at most 100 characters long.",
        );
        let mut unknown = input("Send");
        unknown.id = Some("action-unknown".into());
        check(
            save_action(&pool, "m1", unknown, "Me").await,
            "This action no longer exists.",
        );
        check(
            save_action(&pool, "gone", input("Send"), "Me").await,
            "This meeting no longer exists.",
        );
        check(
            save_action(&pool, "fork-preview-1", input("Send"), "Me").await,
            PREVIEW,
        );
        let blank = DecisionInput {
            id: None,
            decision: " ".into(),
        };
        assert_eq!(
            save_decision(&pool, "m1", blank).await.unwrap_err(),
            "The decision needs some text."
        );
        assert!(store::actions(&pool, "m1").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn decisions_are_added_and_changed() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04T10:00:00+00:00", None).await;
        let added = save_decision(
            &pool,
            "m1",
            DecisionInput {
                id: None,
                decision: "Keep the price".into(),
            },
        )
        .await
        .unwrap();
        assert_eq!(added.origin, ORIGIN_MANUAL);
        let changed = save_decision(
            &pool,
            "m1",
            DecisionInput {
                id: Some(added.id.clone()),
                decision: "Keep the annual price".into(),
            },
        )
        .await
        .unwrap();
        assert_eq!(changed.id, added.id);
        assert_eq!(get(&pool, "m1").await.unwrap().decisions, vec![changed]);
        let other = save_decision(
            &pool,
            "m2",
            DecisionInput {
                id: Some(added.id),
                decision: "x".into(),
            },
        )
        .await;
        assert_eq!(other.unwrap_err(), "This decision no longer exists.");
    }

    #[tokio::test]
    async fn deleting_something_already_gone_says_so() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04T10:00:00+00:00", None).await;
        let action = save_action(&pool, "m1", input("Send"), "Me").await.unwrap();
        assert_eq!(delete_action(&pool, &action.id).await.unwrap(), "m1");
        assert_eq!(
            delete_action(&pool, &action.id).await.unwrap_err(),
            "This action no longer exists."
        );
        assert_eq!(
            delete_action(&pool, "action-unknown").await.unwrap_err(),
            "This action no longer exists."
        );
        let decision = save_decision(
            &pool,
            "m1",
            DecisionInput {
                id: None,
                decision: "Keep".into(),
            },
        )
        .await
        .unwrap();
        assert_eq!(delete_decision(&pool, &decision.id).await.unwrap(), "m1");
        assert_eq!(
            delete_decision(&pool, &decision.id).await.unwrap_err(),
            "This decision no longer exists."
        );
    }

    #[tokio::test]
    async fn the_view_carries_the_last_run_and_a_preview_has_none() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04T10:00:00+00:00", None).await;
        assert_eq!(get(&pool, "m1").await.unwrap(), ActionsView::default());
        store::set_run(&pool, "m1", STATUS_DONE, None, Some("ollama:x"))
            .await
            .unwrap();
        assert_eq!(
            get(&pool, "m1").await.unwrap().run.unwrap().status,
            STATUS_DONE
        );
        assert_eq!(
            get(&pool, "fork-preview-1").await.unwrap(),
            ActionsView::default()
        );
    }

    #[tokio::test]
    async fn deleting_a_meeting_deletes_its_actions_decisions_and_run() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04T10:00:00+00:00", None).await;
        save_action(&pool, "m1", input("Send"), "Me").await.unwrap();
        let extracted =
            super::super::model::test_support::sample_action("m1", "Book", ORIGIN_MODEL);
        store::insert_action(&pool, &extracted).await.unwrap();
        store::delete_action(&pool, &extracted.id).await.unwrap();
        save_decision(
            &pool,
            "m1",
            DecisionInput {
                id: None,
                decision: "Keep".into(),
            },
        )
        .await
        .unwrap();
        store::set_run(&pool, "m1", STATUS_DONE, None, None)
            .await
            .unwrap();
        sqlx::query("DELETE FROM meetings WHERE id = 'm1'")
            .execute(&pool)
            .await
            .unwrap();
        for table in ["fork_actions", "fork_decisions", "fork_action_runs"] {
            let (n,): (i64,) = sqlx::query_as(&format!("SELECT COUNT(*) FROM {}", table))
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(n, 0, "{}", table);
        }
    }
}
