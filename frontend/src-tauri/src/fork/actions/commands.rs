//! FORK: F10 - commands for the meeting page's "Actions & decisions" list
//! and the Open actions page. AM-1: the items come from the summary; the only
//! change made here is ticking an action, which re-exports the meeting and
//! emits `fork-actions` with status `changed`. Errors are plain sentences;
//! the log gets the id and the technical cause, never the text.

use serde::Serialize;
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager, Runtime};

use super::model::{Action, Decision, OpenAction, Run};
use super::{service, store};
use crate::fork::templates::preview;
use crate::state::AppState;

const NO_ACTION: &str = "This action no longer exists.";
const NOT_SAVED: &str = "The change could not be saved.";
const NOT_LOADED: &str = "The actions could not be loaded.";

fn pool<R: Runtime>(app: &AppHandle<R>) -> Result<SqlitePool, String> {
    app.try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
        .ok_or_else(|| "The database is not ready yet.".to_string())
}

/// A meeting's actions and decisions, and how the last read of its summary
/// went.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ActionsView {
    pub actions: Vec<Action>,
    pub decisions: Vec<Decision>,
    pub run: Option<Run>,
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

/// Ticks or unticks an action.
pub(crate) async fn set_done(pool: &SqlitePool, id: &str, done: bool) -> Result<Action, String> {
    store::set_done(pool, id, done)
        .await
        .map_err(|e| logged("tick action", id, e, NOT_SAVED))?
        .ok_or_else(|| NO_ACTION.to_string())
}

#[tauri::command]
pub async fn fork_actions_get<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
) -> Result<ActionsView, String> {
    get(&pool(&app)?, &meeting_id).await
}

#[tauri::command]
pub async fn fork_actions_set_done<R: Runtime>(
    app: AppHandle<R>,
    id: String,
    done: bool,
) -> Result<Action, String> {
    let saved = set_done(&pool(&app)?, &id, done).await?;
    service::changed(&app, &saved.meeting_id);
    Ok(saved)
}

/// Every open action across meetings, for the Open actions page.
#[tauri::command]
pub async fn fork_actions_open<R: Runtime>(app: AppHandle<R>) -> Result<Vec<OpenAction>, String> {
    store::open_actions(&pool(&app)?)
        .await
        .map_err(|e| logged("read open actions", "all meetings", e, NOT_LOADED))
}

#[cfg(test)]
mod tests {
    use super::super::model::test_support::sample_action;
    use super::super::model::{ORIGIN_SUMMARY, STATUS_DONE};
    use super::*;
    use crate::fork::export::store::test_support::{insert_meeting, pool};

    #[tokio::test]
    async fn the_view_carries_the_last_run_and_a_preview_has_none() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04T10:00:00+00:00", None).await;
        assert_eq!(get(&pool, "m1").await.unwrap(), ActionsView::default());
        store::set_run(&pool, "m1", STATUS_DONE, None, None)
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
    async fn ticking_is_saved_and_a_missing_action_says_so() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04T10:00:00+00:00", None).await;
        let action = store::insert_action(&pool, &sample_action("m1", "Send it", ORIGIN_SUMMARY))
            .await
            .unwrap();
        let ticked = set_done(&pool, &action.id, true).await.unwrap();
        assert!(ticked.done && ticked.done_at.is_some());
        assert_eq!(get(&pool, "m1").await.unwrap().actions, vec![ticked]);
        let unticked = set_done(&pool, &action.id, false).await.unwrap();
        assert!(!unticked.done && unticked.done_at.is_none());
        assert_eq!(
            set_done(&pool, "action-missing", true).await.unwrap_err(),
            NO_ACTION
        );
    }
}
