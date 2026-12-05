//! FORK: the two-pass switch (Settings -> Transcription), stored with the Tauri store.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};
use tauri_plugin_store::StoreExt;

const STORE_FILE: &str = "final_transcript_settings.json";
const STORE_KEY: &str = "settings";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FinalTranscriptSettings {
    /// Off = one pass: the model chosen in Settings is used while recording.
    pub enabled: bool,
}

impl Default for FinalTranscriptSettings {
    fn default() -> Self {
        Self { enabled: true } // decision TR-8
    }
}

pub fn load<R: Runtime>(app: &AppHandle<R>) -> FinalTranscriptSettings {
    let Ok(store) = app.store(STORE_FILE) else {
        return FinalTranscriptSettings::default();
    };
    store
        .get(STORE_KEY)
        .and_then(|value| serde_json::from_value::<FinalTranscriptSettings>(value).ok())
        .unwrap_or_default()
}

pub fn save<R: Runtime>(
    app: &AppHandle<R>,
    settings: &FinalTranscriptSettings,
) -> Result<(), String> {
    let store = app
        .store(STORE_FILE)
        .map_err(|e| format!("Could not open the transcription settings: {}", e))?;
    let value = serde_json::to_value(settings).map_err(|e| e.to_string())?;
    store.set(STORE_KEY, value);
    store
        .save()
        .map_err(|e| format!("Could not save the transcription settings: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_passes_are_on_by_default() {
        assert!(FinalTranscriptSettings::default().enabled);
        let stored: FinalTranscriptSettings = serde_json::from_str("{}").unwrap();
        assert!(stored.enabled);
    }
}
