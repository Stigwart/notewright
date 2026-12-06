//! FORK: F9 - Tauri commands for my notes, during and after a recording.

use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

use super::store;
use super::text::Notes;
use crate::state::AppState;

fn pool<R: Runtime>(app: &AppHandle<R>) -> Result<sqlx::SqlitePool, String> {
    app.try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
        .ok_or_else(|| "The database is not ready yet.".to_string())
}

/// The recording `folder_path` names, or the one running now.
async fn recording_folder(folder_path: Option<String>) -> Option<String> {
    match folder_path.filter(|f| !f.trim().is_empty()) {
        Some(folder) => Some(folder),
        None => crate::audio::recording_commands::get_meeting_folder_path()
            .await
            .ok()
            .flatten()
            .filter(|f| !f.trim().is_empty()),
    }
}

#[tauri::command]
pub async fn fork_notes_get<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
) -> Result<Option<Notes>, String> {
    store::get(&pool(&app)?, &meeting_id).await.map_err(|e| {
        log::error!("Could not read the notes of meeting {}: {}", meeting_id, e);
        "Your notes could not be loaded.".to_string()
    })
}

#[tauri::command]
pub async fn fork_notes_save<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
    notes: Notes,
) -> Result<(), String> {
    store::save(&pool(&app)?, &meeting_id, &notes)
        .await
        .map_err(|e| {
            log::error!("Could not save the notes of meeting {}: {}", meeting_id, e);
            "Your notes could not be saved.".to_string()
        })?;
    // notes.md and meeting.json follow, like any other edit.
    crate::fork::export::hooks::meeting_edited(&app, &meeting_id);
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct LiveNotes {
    /// The recording the notes belong to; pass it back when saving.
    pub folder_path: String,
    pub notes: Option<Notes>,
}

/// The notes of the recording in `folder_path` (or the one running now).
/// `None` when no recording is running and no folder was given.
#[tauri::command]
pub async fn fork_live_notes_get<R: Runtime>(
    app: AppHandle<R>,
    folder_path: Option<String>,
) -> Result<Option<LiveNotes>, String> {
    let Some(folder) = recording_folder(folder_path).await else {
        return Ok(None);
    };
    let notes = store::live_get(&pool(&app)?, &folder).await.map_err(|e| {
        log::error!("Could not read the live notes: {}", e);
        "Your notes could not be loaded.".to_string()
    })?;
    Ok(Some(LiveNotes {
        folder_path: folder,
        notes,
    }))
}

/// Saves the notes of the recording in `folder_path` (or the one running
/// now). They become the meeting's notes when the recording is saved.
#[tauri::command]
pub async fn fork_live_notes_save<R: Runtime>(
    app: AppHandle<R>,
    folder_path: Option<String>,
    notes: Notes,
) -> Result<String, String> {
    let folder = recording_folder(folder_path)
        .await
        .ok_or("No recording is running, so your notes could not be saved.")?;
    store::live_save(&pool(&app)?, &folder, &notes)
        .await
        .map_err(|e| {
            log::error!("Could not save the live notes: {}", e);
            "Your notes could not be saved.".to_string()
        })?;
    Ok(folder)
}
