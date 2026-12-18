//! FORK: RD-9 - `actions.json` at the top of the meetings folder: every
//! action I can see, from meetings and standalone, with its source. Written
//! again whenever an action changes. See `docs/fork/EXPORT-FORMAT.md`.
//! Action text is private: never logged.

use chrono::{SecondsFormat, Utc};
use serde_json::{json, Value};
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager, Runtime};

use super::{settings, writer, EXPORT_VERSION};
use crate::fork::actions::model::ListedAction;
use crate::fork::actions::store;
use crate::state::AppState;

pub const ACTIONS_FILE: &str = "actions.json";

fn entry(a: &ListedAction) -> Value {
    let meeting = a.action.meeting_id.as_ref().map(|id| {
        json!({
            "id": id,
            "title": a.meeting_title,
            "started_at": a.meeting_started_at,
        })
    });
    json!({
        "id": a.action.id,
        "task": a.action.task,
        "owner": a.action.owner,
        "owner_is_me": a.action.owner_is_me,
        "owner_to_check": a.action.owner_check,
        "due": a.action.due,
        "due_text": a.action.due_text,
        "status": a.action.status,
        "done": a.action.done,
        "done_at": a.action.done_at,
        "notes": a.action.notes,
        "source": a.action.source,
        "series": a.series_name,
        "created_at": a.action.created_at,
        "meeting": meeting,
    })
}

/// The file's contents for these actions.
pub fn document(actions: &[ListedAction], generated_at: &str) -> Value {
    json!({
        "export_version": EXPORT_VERSION,
        "generated_at": generated_at,
        "actions": actions.iter().map(entry).collect::<Vec<_>>(),
    })
}

/// Writes `actions.json` if exporting is switched on. Failures are logged
/// and left: the next change to any action writes the file again.
pub async fn write<R: Runtime>(app: &AppHandle<R>) {
    let settings = settings::load(app);
    if !settings.enabled {
        return;
    }
    let Some(pool): Option<SqlitePool> = app
        .try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
    else {
        return;
    };
    let actions = match store::all_actions(&pool).await {
        Ok(actions) => actions,
        Err(e) => {
            log::warn!("Could not read the actions for {}: {}", ACTIONS_FILE, e);
            return;
        }
    };
    let stamp = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    let text = match serde_json::to_string_pretty(&document(&actions, &stamp)) {
        Ok(text) => text + "\n",
        Err(e) => {
            log::warn!("Could not build {}: {}", ACTIONS_FILE, e);
            return;
        }
    };
    let count = actions.len();
    let written = tauri::async_runtime::spawn_blocking(move || {
        writer::check_destinations(&settings)?;
        writer::write_file_atomically(&settings.root_path().join(ACTIONS_FILE), text.as_bytes())
    })
    .await;
    match written {
        Ok(Ok(())) => log::info!("Wrote {} with {} action(s)", ACTIONS_FILE, count),
        // The message can name the folder: only its kind is logged.
        Ok(Err(writer::ExportError::Unavailable(why))) => {
            log::warn!("Could not write {} ({})", ACTIONS_FILE, why.kind)
        }
        Ok(Err(writer::ExportError::Failed(_))) => log::warn!("Could not write {}", ACTIONS_FILE),
        Err(e) => log::warn!("Could not write {}: {}", ACTIONS_FILE, e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork::actions::model::test_support::sample_action;
    use crate::fork::actions::model::{ORIGIN_MANUAL, ORIGIN_SUMMARY, SOURCE_ADDED};

    #[test]
    fn a_meeting_action_names_its_meeting_and_a_standalone_one_has_none() {
        let mut from_meeting = ListedAction {
            action: sample_action("m1", "Send the deck", ORIGIN_SUMMARY),
            meeting_title: Some("Sync".into()),
            meeting_started_at: Some("2026-12-05T10:00:00Z".into()),
            person_name: None,
            series_key: None,
            series_name: None,
        };
        from_meeting.action.notes = Some("Ask Ana".into());
        let mut alone = sample_action("x", "Call the venue", ORIGIN_MANUAL);
        alone.meeting_id = None;
        alone.source = SOURCE_ADDED.into();
        let alone = ListedAction {
            action: alone,
            meeting_title: None,
            meeting_started_at: None,
            person_name: None,
            series_key: None,
            series_name: None,
        };
        let doc = document(&[from_meeting, alone], "2026-12-17T09:00:00Z");
        assert_eq!(doc["export_version"], 1);
        let list = doc["actions"].as_array().unwrap();
        assert_eq!(list[0]["meeting"]["id"], "m1");
        assert_eq!(list[0]["meeting"]["title"], "Sync");
        assert_eq!(list[0]["status"], "todo");
        assert_eq!(list[0]["notes"], "Ask Ana");
        assert_eq!(list[0]["source"], "meeting");
        assert!(list[1]["meeting"].is_null());
        assert_eq!(list[1]["source"], "added");
    }
}
