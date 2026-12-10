//! Tauri commands for the Cohere model files.

use tauri::{AppHandle, Runtime};

use super::engine::engine;

#[tauri::command]
pub async fn fork_cohere_download_model<R: Runtime>(
    app: AppHandle<R>,
    model_name: String,
) -> Result<(), String> {
    engine()?.start_download(app, &model_name)
}

#[tauri::command]
pub async fn fork_cohere_cancel_download(model_name: String) -> Result<bool, String> {
    Ok(engine()?.cancel_download(&model_name))
}

/// True when the model's file is downloaded and complete.
#[tauri::command]
pub async fn fork_cohere_is_installed(model_name: String) -> Result<bool, String> {
    Ok(engine()?.is_installed(&model_name))
}
