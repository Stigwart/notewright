//! FORK: RD-23 - calendar events I switched auto-record off for, one at a
//! time, from the prep page. Kept in the auto-record settings file (no
//! database table), each with the event's end so old entries drop out.

use std::collections::HashSet;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};
use tauri_plugin_store::StoreExt;

const STORE_FILE: &str = "autorecord_settings.json";
const STORE_KEY: &str = "skipped_events";
/// An entry is dropped this long after its event ended.
const KEEP_AFTER_END_HOURS: i64 = 24;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skip {
    /// `<account>|<event id>`.
    pub key: String,
    pub end: DateTime<Utc>,
}

/// The entries still worth keeping at `now`.
pub fn current(skips: Vec<Skip>, now: DateTime<Utc>) -> Vec<Skip> {
    skips
        .into_iter()
        .filter(|skip| skip.end + Duration::hours(KEEP_AFTER_END_HOURS) > now)
        .collect()
}

/// The list after switching one event's skip on or off.
pub fn changed(mut skips: Vec<Skip>, key: &str, end: DateTime<Utc>, skip: bool) -> Vec<Skip> {
    skips.retain(|entry| entry.key != key);
    if skip && !key.trim().is_empty() {
        skips.push(Skip {
            key: key.to_string(),
            end,
        });
    }
    skips
}

fn load<R: Runtime>(app: &AppHandle<R>, now: DateTime<Utc>) -> Vec<Skip> {
    let Ok(store) = app.store(STORE_FILE) else {
        return Vec::new();
    };
    let saved = store
        .get(STORE_KEY)
        .and_then(|value| serde_json::from_value::<Vec<Skip>>(value).ok())
        .unwrap_or_default();
    current(saved, now)
}

/// The keys of the events auto-record must leave alone.
pub fn keys<R: Runtime>(app: &AppHandle<R>, now: DateTime<Utc>) -> HashSet<String> {
    load(app, now).into_iter().map(|skip| skip.key).collect()
}

#[tauri::command]
pub fn fork_autorecord_skips<R: Runtime>(app: AppHandle<R>) -> Vec<String> {
    load(&app, Utc::now())
        .into_iter()
        .map(|skip| skip.key)
        .collect()
}

/// Switches auto-record off (`skip`) or back on for one calendar event.
#[tauri::command]
pub fn fork_autorecord_set_skip<R: Runtime>(
    app: AppHandle<R>,
    event_key: String,
    end: DateTime<Utc>,
    skip: bool,
) -> Result<Vec<String>, String> {
    let skips = changed(load(&app, Utc::now()), &event_key, end, skip);
    let store = app
        .store(STORE_FILE)
        .map_err(|e| format!("Could not open auto-record settings: {}", e))?;
    store.set(
        STORE_KEY,
        serde_json::to_value(&skips).map_err(|e| e.to_string())?,
    );
    store
        .save()
        .map_err(|e| format!("Could not save auto-record settings: {}", e))?;
    Ok(skips.into_iter().map(|skip| skip.key).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn a_skip_is_added_once_removed_and_forgotten_a_day_after_the_event() {
        let end = Utc.with_ymd_and_hms(2026, 12, 17, 10, 30, 0).unwrap();
        let on = changed(Vec::new(), "me@x|e1", end, true);
        let twice = changed(on.clone(), "me@x|e1", end, true);
        assert_eq!(twice.len(), 1);
        assert!(changed(twice.clone(), "me@x|e1", end, false).is_empty());
        assert!(changed(Vec::new(), " ", end, true).is_empty());
        assert_eq!(current(twice.clone(), end + Duration::hours(23)).len(), 1);
        assert!(current(twice, end + Duration::hours(25)).is_empty());
    }
}
