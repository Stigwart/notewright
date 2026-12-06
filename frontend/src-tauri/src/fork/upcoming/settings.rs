//! FORK: F12 - Upcoming options (Settings -> Calendar), stored with the
//! Tauri store in `upcoming_settings.json`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Runtime};
use tauri_plugin_store::StoreExt;

const STORE_FILE: &str = "upcoming_settings.json";
const STORE_KEY: &str = "settings";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpcomingSettings {
    /// Leave out meetings where everyone is on my own email domain.
    pub hide_internal: bool,
}

/// Reads a stored value leniently: anything unreadable gives the defaults.
pub fn parse(value: Option<Value>) -> UpcomingSettings {
    value
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}

pub fn load<R: Runtime>(app: &AppHandle<R>) -> UpcomingSettings {
    match app.store(STORE_FILE) {
        Ok(store) => parse(store.get(STORE_KEY)),
        Err(_) => UpcomingSettings::default(),
    }
}

pub fn save<R: Runtime>(app: &AppHandle<R>, settings: &UpcomingSettings) -> Result<(), String> {
    let store = app
        .store(STORE_FILE)
        .map_err(|e| format!("Could not open the Upcoming settings: {}", e))?;
    let value = serde_json::to_value(settings).map_err(|e| e.to_string())?;
    store.set(STORE_KEY, value);
    store
        .save()
        .map_err(|e| format!("Could not save the Upcoming settings: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn internal_meetings_are_shown_by_default() {
        assert_eq!(
            UpcomingSettings::default(),
            UpcomingSettings {
                hide_internal: false
            }
        );
        assert_eq!(parse(None), UpcomingSettings::default());
    }

    #[test]
    fn stored_settings_are_read_leniently() {
        assert!(parse(Some(json!({ "hide_internal": true }))).hide_internal);
        assert!(parse(Some(json!({ "hide_internal": true, "later_option": 3 }))).hide_internal);
        assert!(!parse(Some(json!({}))).hide_internal);
        assert!(!parse(Some(json!({ "hide_internal": "yes" }))).hide_internal);
        assert!(!parse(Some(json!("damaged"))).hide_internal);
    }
}
