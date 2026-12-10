//! FORK: Tauri commands for speaker separation.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use super::{clean_name, models, store};
use crate::fork::speakers::live;
use crate::fork::speakers::settings;
use crate::fork::speakers::EVENT_CHANGED;
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct VoicesView {
    /// The switch in Settings (CT-14).
    pub enabled: bool,
    pub models: models::Status,
}

fn view() -> VoicesView {
    VoicesView {
        enabled: live::current().separate,
        models: models::status(),
    }
}

#[tauri::command]
pub fn fork_voices_status() -> VoicesView {
    view()
}

/// Takes effect from the next final transcript, re-transcription or import.
/// Switching it on downloads the models if they are not there yet.
#[tauri::command]
pub fn fork_voices_set_enabled<R: Runtime>(
    app: AppHandle<R>,
    enabled: bool,
) -> Result<VoicesView, String> {
    let mut current = settings::load(&app);
    current.separate = enabled;
    settings::save(&app, &current)?;
    live::remember(settings::load(&app));
    if enabled {
        models::ensure(&app);
    }
    Ok(view())
}

#[tauri::command]
pub fn fork_voices_download<R: Runtime>(app: AppHandle<R>) -> VoicesView {
    models::ensure(&app);
    view()
}

/// Names one of a meeting's speakers ("Speaker 2" -> "Priya"); an empty name
/// goes back to the number. The meeting's files are written again.
#[tauri::command]
pub async fn fork_voices_rename<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
    voice: i64,
    name: String,
) -> Result<(), String> {
    let state = app
        .try_state::<AppState>()
        .ok_or("The database is not ready yet.")?;
    let name = clean_name(&name);
    let found = store::rename(state.db_manager.pool(), &meeting_id, voice, name.as_deref())
        .await
        .map_err(|e| format!("Could not save the name: {}", e))?;
    if !found {
        return Err("This meeting has no such speaker.".to_string());
    }
    let _ = app.emit(EVENT_CHANGED, &meeting_id);
    crate::fork::export::hooks::meeting_edited(&app, &meeting_id);
    Ok(())
}
