//! FORK: F12 - commands for the Upcoming section, the prep page, the People
//! pages and the Upcoming settings. Errors are plain sentences; the log gets
//! the technical cause only, never calendar or meeting text.

use chrono::{Local, Utc};
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use super::people::PersonRow;
use super::service::{self, Context, PersonDetail, Upcoming, UpcomingDetail};
use super::settings::{self, UpcomingSettings};
use super::EVENT_UPCOMING;
use crate::fork::calendar::service as calendar;
use crate::state::AppState;

const NOT_LOADED: &str = "Your upcoming meetings could not be loaded.";
const NO_EVENT: &str = "This event is no longer in your calendar.";
const NO_PERSON: &str = "This person is not in any of your recorded meetings.";
const PEOPLE_NOT_LOADED: &str = "The people you have met could not be loaded.";

fn pool<R: Runtime>(app: &AppHandle<R>) -> Result<SqlitePool, String> {
    app.try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
        .ok_or_else(|| "The database is not ready yet.".to_string())
}

fn accounts<R: Runtime>(app: &AppHandle<R>) -> Vec<String> {
    calendar::accounts(app)
        .into_iter()
        .map(|account| account.email)
        .collect()
}

fn logged(what: &str, e: sqlx::Error, message: &str) -> String {
    log::error!("Upcoming: could not {}: {}", what, e);
    message.to_string()
}

fn announce<R: Runtime>(app: &AppHandle<R>) {
    let _ = app.emit(EVENT_UPCOMING, serde_json::json!({}));
}

/// The next 7 days. `refresh` asks for a new fetch now (still at most one a
/// minute); otherwise the calendar is read when the cache is 5 minutes old.
#[tauri::command]
pub async fn fork_upcoming_list<R: Runtime>(
    app: AppHandle<R>,
    refresh: bool,
) -> Result<Upcoming, String> {
    let pool = pool(&app)?;
    let local = Local::now();
    let context = Context {
        accounts: accounts(&app),
        hide_internal: settings::load(&app).hide_internal,
        now: local.with_timezone(&Utc),
        range_end: service::range_end(&local),
    };
    let fetcher = app.clone();
    let listed = service::list(
        &pool,
        &service::THROTTLE,
        &context,
        refresh,
        |from, to| async move {
            let fetched = calendar::fetch(&fetcher, from, to).await;
            let complete = fetched.complete();
            (fetched.events, complete)
        },
    )
    .await
    .map_err(|e| logged("read the upcoming meetings", e, NOT_LOADED))?;
    if listed.refreshed {
        announce(&app);
    }
    Ok(listed.upcoming)
}

/// The prep page for one event, from the last fetch (works offline).
#[tauri::command]
pub async fn fork_upcoming_get<R: Runtime>(
    app: AppHandle<R>,
    event_key: String,
) -> Result<UpcomingDetail, String> {
    service::detail(&pool(&app)?, &accounts(&app), &event_key)
        .await
        .map_err(|e| logged("read an upcoming meeting", e, NOT_LOADED))?
        .ok_or_else(|| NO_EVENT.to_string())
}

#[tauri::command]
pub async fn fork_upcoming_get_settings<R: Runtime>(app: AppHandle<R>) -> UpcomingSettings {
    settings::load(&app)
}

#[tauri::command]
pub async fn fork_upcoming_set_settings<R: Runtime>(
    app: AppHandle<R>,
    settings: UpcomingSettings,
) -> Result<UpcomingSettings, String> {
    settings::save(&app, &settings).map_err(|e| {
        log::error!("Upcoming: {}", e);
        "The setting could not be saved.".to_string()
    })?;
    announce(&app);
    Ok(settings::load(&app))
}

#[tauri::command]
pub async fn fork_people_list<R: Runtime>(app: AppHandle<R>) -> Result<Vec<PersonRow>, String> {
    service::people_list(&pool(&app)?, &accounts(&app))
        .await
        .map_err(|e| logged("read the people list", e, PEOPLE_NOT_LOADED))
}

#[tauri::command]
pub async fn fork_people_get<R: Runtime>(
    app: AppHandle<R>,
    person_key: String,
) -> Result<PersonDetail, String> {
    service::person_detail(&pool(&app)?, &accounts(&app), &person_key)
        .await
        .map_err(|e| logged("read a person", e, PEOPLE_NOT_LOADED))?
        .ok_or_else(|| NO_PERSON.to_string())
}
