//! FORK: redesign phase 4 - commands for voice actions and their settings.

use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

use super::extract::{self, Draft, Known, Suggestion};
use super::session::{self, Origin, VoiceState};
use super::settings::{self, VoiceSettings};
use super::shortcut;
use crate::fork::people;
use crate::state::AppState;

#[tauri::command]
pub fn fork_voice_state() -> VoiceState {
    session::state()
}

/// The mic button: listens until `fork_voice_stop`.
#[tauri::command]
pub async fn fork_voice_start<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    session::start(&app, Origin::Button).await;
    Ok(())
}

#[tauri::command]
pub async fn fork_voice_stop<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    session::stop(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn fork_voice_cancel<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    session::cancel(&app).await;
    Ok(())
}

/// Saves the preview as I left it. Returns how many actions were added.
#[tauri::command]
pub async fn fork_voice_save<R: Runtime>(
    app: AppHandle<R>,
    drafts: Vec<Draft>,
) -> Result<usize, String> {
    session::save(&app, drafts).await
}

/// The shortcut setting and whether macOS has given us the shortcut.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SettingsView {
    pub settings: VoiceSettings,
    /// The shortcut as a Mac shows it ("⌃⌥Space").
    pub label: String,
    pub registered: bool,
    /// Why the shortcut is not working, when it is on but could not be set.
    pub error: Option<String>,
}

fn view(settings: VoiceSettings, error: Option<String>) -> SettingsView {
    SettingsView {
        label: settings::label(&settings.shortcut),
        registered: shortcut::registered(),
        error,
        settings,
    }
}

#[tauri::command]
pub fn fork_voice_get_settings<R: Runtime>(app: AppHandle<R>) -> SettingsView {
    let saved = settings::load(&app);
    let error = (saved.shortcut_enabled && !shortcut::registered()).then(|| {
        format!(
            "{} could not be set. Another app may be using it: choose a different shortcut.",
            settings::label(&saved.shortcut)
        )
    });
    view(saved, error)
}

/// Saves the setting and takes the shortcut. A shortcut that cannot be used
/// at all (no modifier) is refused; one macOS will not give us is saved and
/// reported.
#[tauri::command]
pub fn fork_voice_set_settings<R: Runtime>(
    app: AppHandle<R>,
    settings: VoiceSettings,
) -> Result<SettingsView, String> {
    let cleaned = VoiceSettings {
        shortcut: settings.shortcut.trim().to_string(),
        ..settings
    };
    if !settings::is_usable(&cleaned.shortcut) {
        return Err("A shortcut needs Control, Option or Command and one other key.".to_string());
    }
    let error = shortcut::apply(&app, &cleaned).err();
    settings::save(&app, &cleaned)?;
    Ok(view(cleaned, error))
}

/// RD-31 for a typed action: someone in an upcoming calendar event whose
/// name starts the sentence and who is not in People yet.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TypedSuggestion {
    /// The name as typed.
    pub name: String,
    /// The task without the name and the date.
    pub task: String,
    pub suggestion: Suggestion,
}

#[tauri::command]
pub async fn fork_voice_typed_suggestion<R: Runtime>(
    app: AppHandle<R>,
    text: String,
) -> Result<Option<TypedSuggestion>, String> {
    let Some(pool) = app
        .try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
    else {
        return Ok(None);
    };
    let known_people = people::store::list(&pool).await.unwrap_or_default();
    let events = crate::fork::upcoming::store::cache(&pool)
        .await
        .ok()
        .flatten()
        .map(|cached| cached.events)
        .unwrap_or_default();
    let accounts = people::my_accounts(&app);
    let my_name = crate::fork::speakers::settings::load(&app).my_name;
    let known = Known {
        today: chrono::Local::now().date_naive(),
        my_name: &my_name,
        people: &known_people,
        events: &events,
        accounts: &accounts,
        now: chrono::Utc::now(),
    };
    Ok(
        extract::typed_suggestion(&text, &known).map(|(name, task, suggestion)| TypedSuggestion {
            name,
            task,
            suggestion,
        }),
    )
}
