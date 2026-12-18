//! FORK: RD-17 - commands for series and for the sidebar's pins. Errors are
//! plain sentences; the log gets the technical cause only.

use std::collections::HashMap;

use chrono::Local;
use serde::Serialize;
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use super::store::{self, SeriesRow, NAME_MAX};
use super::{key_of, EVENT_DIRECTORY};
use crate::fork::actions::model::ListedAction;
use crate::fork::actions::store as actions;
use crate::fork::meetings_list::{self, ListedMeeting, ListedPerson};
use crate::fork::upcoming::store::past_meetings;
use crate::state::AppState;

const NOT_LOADED: &str = "The series could not be loaded.";
const NOT_SAVED: &str = "The change could not be saved.";
const NO_SERIES: &str = "This series no longer exists.";

fn pool<R: Runtime>(app: &AppHandle<R>) -> Result<SqlitePool, String> {
    app.try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
        .ok_or_else(|| "The database is not ready yet.".to_string())
}

fn logged(what: &str, e: sqlx::Error, message: &str) -> String {
    log::error!("Series: could not {}: {}", what, e);
    message.to_string()
}

/// People, a series or the pins changed: the sidebar and the pages read again.
pub fn announce<R: Runtime>(app: &AppHandle<R>) {
    let _ = app.emit(EVENT_DIRECTORY, serde_json::json!({}));
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SeriesDecision {
    pub decision: String,
    pub meeting_id: String,
    /// When its meeting started, RFC 3339.
    pub started_at: Option<String>,
}

/// What `fork_series_get` returns.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SeriesDetail {
    #[serde(flatten)]
    pub series: SeriesRow,
    /// "Tuesdays 09:00", when its meetings keep to one.
    pub schedule: Option<String>,
    /// The other people of its latest meeting.
    pub people: Vec<ListedPerson>,
    /// Its recorded meetings, newest first.
    pub recorded: Vec<ListedMeeting>,
    /// Open actions: its meetings', and mine put in it.
    pub actions: Vec<ListedAction>,
    /// Newest meeting first.
    pub decisions: Vec<SeriesDecision>,
}

pub async fn detail(
    pool: &SqlitePool,
    accounts: &[String],
    key: &str,
) -> Result<Option<SeriesDetail>, sqlx::Error> {
    store::sync(pool).await?;
    let Some(series) = store::get(pool, key).await? else {
        return Ok(None);
    };
    let meetings: Vec<ListedMeeting> = meetings_list::list(pool, accounts)
        .await?
        .into_iter()
        .filter(|m| m.series_id.as_deref() == Some(key))
        .collect();
    let mut starts: Vec<_> = past_meetings(pool)
        .await?
        .iter()
        .filter_map(|m| m.event.as_ref())
        .filter(|e| key_of(e).as_deref() == Some(key))
        .map(|e| e.start)
        .collect();
    starts.sort_by(|a, b| b.cmp(a));
    let local: Vec<_> = starts
        .iter()
        .map(|s| s.with_timezone(&Local).naive_local())
        .collect();
    let started: HashMap<&str, &str> = meetings
        .iter()
        .map(|m| (m.id.as_str(), m.started_at.as_str()))
        .collect();
    let mut decisions: Vec<SeriesDecision> = store::decisions(pool, key)
        .await?
        .into_iter()
        .map(|(decision, meeting_id)| SeriesDecision {
            started_at: started.get(meeting_id.as_str()).map(|s| s.to_string()),
            decision,
            meeting_id,
        })
        .collect();
    // Newest meeting first; a meeting's decisions keep their order (stable).
    decisions.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    Ok(Some(SeriesDetail {
        schedule: store::schedule(&local),
        people: meetings
            .first()
            .map(|m| m.people.clone())
            .unwrap_or_default(),
        actions: actions::series_actions(pool, key).await?,
        decisions,
        recorded: meetings,
        series,
    }))
}

/// Every series with a recorded meeting, and the pinned ones, by name.
#[tauri::command]
pub async fn fork_series_list<R: Runtime>(app: AppHandle<R>) -> Result<Vec<SeriesRow>, String> {
    let pool = pool(&app)?;
    if let Err(e) = store::sync(&pool).await {
        log::warn!("Series: could not bring the series up to date: {}", e);
    }
    store::list(&pool)
        .await
        .map_err(|e| logged("read the series", e, NOT_LOADED))
}

#[tauri::command]
pub async fn fork_series_get<R: Runtime>(
    app: AppHandle<R>,
    series_key: String,
) -> Result<SeriesDetail, String> {
    let accounts = crate::fork::people::my_accounts(&app);
    detail(&pool(&app)?, &accounts, &series_key)
        .await
        .map_err(|e| logged("read a series", e, NOT_LOADED))?
        .ok_or_else(|| NO_SERIES.to_string())
}

/// Renames a series (an empty name goes back to the calendar's title) and/or
/// pins it to the sidebar.
#[tauri::command]
pub async fn fork_series_update<R: Runtime>(
    app: AppHandle<R>,
    series_key: String,
    name: Option<String>,
    pinned: Option<bool>,
) -> Result<SeriesRow, String> {
    let pool = pool(&app)?;
    if let Some(name) = &name {
        let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.chars().count() > NAME_MAX {
            return Err("That name is too long.".to_string());
        }
        let found = store::rename(&pool, &series_key, (!name.is_empty()).then_some(&name))
            .await
            .map_err(|e| logged("rename a series", e, NOT_SAVED))?;
        if !found {
            return Err(NO_SERIES.to_string());
        }
    }
    if let Some(pinned) = pinned {
        let found = store::set_pinned(&pool, &series_key, pinned)
            .await
            .map_err(|e| logged("pin a series", e, NOT_SAVED))?;
        if !found {
            return Err(NO_SERIES.to_string());
        }
    }
    let row = store::get(&pool, &series_key)
        .await
        .map_err(|e| logged("read a series", e, NOT_SAVED))?
        .ok_or_else(|| NO_SERIES.to_string())?;
    announce(&app);
    // An action's series name is in `actions.json`.
    crate::fork::actions::service::changed(&app, None);
    Ok(row)
}

/// Saves the order I dragged the sidebar's pins into. `kind` is `series`
/// (ids are series keys) or `people` (person ids).
#[tauri::command]
pub async fn fork_pins_reorder<R: Runtime>(
    app: AppHandle<R>,
    kind: String,
    ids: Vec<String>,
) -> Result<(), String> {
    let pool = pool(&app)?;
    let saved = match kind.as_str() {
        "series" => store::reorder(&pool, &ids).await,
        "people" => crate::fork::people::store::reorder_pins(&pool, &ids).await,
        _ => return Err("That is not a list of pins.".to_string()),
    };
    saved.map_err(|e| logged("reorder the pins", e, NOT_SAVED))?;
    announce(&app);
    Ok(())
}
