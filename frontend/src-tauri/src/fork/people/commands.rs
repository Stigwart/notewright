//! FORK: RD-2 - commands for People as saved in `fork_people`.

use sqlx::SqlitePool;
use tauri::{AppHandle, Manager, Runtime};

use super::store::{self, Person};
use crate::state::AppState;

fn pool<R: Runtime>(app: &AppHandle<R>) -> Result<SqlitePool, String> {
    app.try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
        .ok_or_else(|| "The database is not ready yet.".to_string())
}

/// Everyone I can give an action to, by name.
#[tauri::command]
pub async fn fork_people_saved<R: Runtime>(app: AppHandle<R>) -> Result<Vec<Person>, String> {
    let pool = pool(&app)?;
    let accounts = crate::fork::people::my_accounts(&app);
    if let Err(e) = store::sync(&pool, &accounts, None).await {
        log::warn!("Could not bring People up to date: {}", e);
    }
    store::list(&pool).await.map_err(|e| {
        log::error!("Could not read People: {}", e);
        "People could not be loaded.".to_string()
    })
}
