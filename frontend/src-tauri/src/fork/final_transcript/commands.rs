//! FORK: Tauri commands for two-pass transcription.

use tauri::{AppHandle, Manager, Runtime};

use super::service::{self, Status};
use super::settings::{self, FinalTranscriptSettings};
use crate::state::AppState;

#[derive(Debug, serde::Serialize)]
pub struct SettingsView {
    pub enabled: bool,
    /// True when the fast live model is installed, so the two passes differ.
    pub live_model_ready: bool,
    pub live_model: &'static str,
}

fn view<R: Runtime>(app: &AppHandle<R>) -> SettingsView {
    SettingsView {
        enabled: settings::load(app).enabled,
        live_model_ready: super::live_model::would_be_separate(app),
        live_model: crate::config::DEFAULT_PARAKEET_MODEL,
    }
}

#[tauri::command]
pub async fn fork_final_transcript_get_settings<R: Runtime>(app: AppHandle<R>) -> SettingsView {
    view(&app)
}

#[tauri::command]
pub async fn fork_final_transcript_set_enabled<R: Runtime>(
    app: AppHandle<R>,
    enabled: bool,
) -> Result<SettingsView, String> {
    settings::save(&app, &FinalTranscriptSettings { enabled })?;
    Ok(view(&app))
}

#[tauri::command]
pub async fn fork_final_transcript_status<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
) -> Result<Option<Status>, String> {
    let state = app
        .try_state::<AppState>()
        .ok_or("The database is not ready")?;
    Ok(service::status(state.db_manager.pool(), &meeting_id).await)
}

#[tauri::command]
pub async fn fork_final_transcript_cancel<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
) -> Result<(), String> {
    service::cancel(&app, &meeting_id).await
}

#[tauri::command]
pub async fn fork_final_transcript_retry<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
) -> Result<(), String> {
    service::retry(&app, &meeting_id).await
}

/// Called when a recording stops, before it is saved. True = it was under two
/// seconds or had no speech, has been removed, and must not be saved.
#[tauri::command]
pub async fn fork_discard_empty_recording<R: Runtime>(
    app: AppHandle<R>,
    folder_path: Option<String>,
    has_text: bool,
) -> bool {
    super::discard::discard_if_empty(&app, folder_path, has_text).await
}
