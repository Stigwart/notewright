//! FORK: Tauri commands for Settings -> Vocabulary.

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use super::service::{self, ApplyReport};
use super::settings::{self, Vocabulary};

#[derive(Debug, Serialize)]
pub struct VocabularyView {
    pub vocabulary: Vocabulary,
}

#[tauri::command]
pub async fn fork_vocabulary_get<R: Runtime>(app: AppHandle<R>) -> Result<VocabularyView, String> {
    Ok(VocabularyView {
        vocabulary: settings::load(&app),
    })
}

#[tauri::command]
pub fn fork_vocabulary_set<R: Runtime>(
    app: AppHandle<R>,
    vocabulary: Vocabulary,
) -> Result<Vocabulary, String> {
    settings::save(&app, &vocabulary)?;
    let saved = settings::load(&app);
    service::remember(saved.clone());
    Ok(saved)
}

/// Applies the correction pairs to every past meeting (database backed up first).
#[tauri::command]
pub async fn fork_vocabulary_apply_to_past<R: Runtime>(
    app: AppHandle<R>,
) -> Result<ApplyReport, String> {
    service::apply_to_past(&app).await
}
