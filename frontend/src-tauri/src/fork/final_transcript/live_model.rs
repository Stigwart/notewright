//! FORK: which model writes the transcript while a meeting is recorded
//! (TR-1, then CT-9): the "During the meeting" choice, or the best installed
//! model when that one is not downloaded. The rules are in
//! `fork::models::choice`.

use tauri::{AppHandle, Runtime};

use crate::api::api::TranscriptConfig;
use crate::fork::models::choice;
use crate::state::AppState;

/// Stands in for `api_get_transcript_config` wherever the recorder asks which
/// model to use (same arguments, so the upstream call sites change by a name).
pub async fn live_config<R: Runtime>(
    app: AppHandle<R>,
    state: tauri::State<'_, AppState>,
    auth_token: Option<String>,
) -> Result<Option<TranscriptConfig>, String> {
    match choice::live(&app).await {
        Some(resolved) => Ok(Some(TranscriptConfig {
            provider: resolved.model.provider,
            model: resolved.model.model,
            api_key: None,
        })),
        // Nothing chosen at all: upstream's default.
        None => crate::api::api::api_get_transcript_config(app, state, auth_token).await,
    }
}

/// Tells the user when another model stands in for the chosen live model
/// (decision CT-12). Called as a recording starts.
pub async fn announce_stand_in<R: Runtime>(app: &AppHandle<R>) {
    if let Some(message) = choice::live(app)
        .await
        .and_then(|resolved| choice::stand_in_message(&resolved, "during this meeting"))
    {
        crate::fork::notices::info(app, "Using another transcription model", message);
    }
}
