//! FORK: F11 - Tauri commands for quick actions: the menu and panel on the
//! meeting page, the saved outputs, "Replace summary" and its undo, and the
//! saved prompts in Settings -> Templates.

use tauri::{AppHandle, Emitter, Manager, Runtime};

use super::settings::{self, ImportReport, IMPORT_MAX_BYTES};
use super::store::{self, NewOutput};
use super::{service, Output, OutputsEvent, QuickAction, QuickResult, EVENT_OUTPUTS};
use crate::fork::templates::preview::is_preview;
use crate::state::AppState;

fn pool<R: Runtime>(app: &AppHandle<R>) -> Result<sqlx::SqlitePool, String> {
    app.try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
        .ok_or_else(|| "The database is not ready yet.".to_string())
}

fn not_for_previews(meeting_id: &str) -> Result<(), String> {
    if is_preview(meeting_id) {
        Err(service::NOT_FOR_PREVIEWS.to_string())
    } else {
        Ok(())
    }
}

/// Built-ins first, then my saved prompts.
#[tauri::command]
pub fn fork_quick_actions_list<R: Runtime>(app: AppHandle<R>) -> Vec<QuickAction> {
    settings::load(&app).list()
}

/// Saves a new prompt (empty `id`) or changes a saved one. Returns the list.
#[tauri::command]
pub fn fork_quick_actions_save_prompt<R: Runtime>(
    app: AppHandle<R>,
    prompt: QuickAction,
) -> Result<Vec<QuickAction>, String> {
    let next = settings::load(&app).upsert(&prompt)?;
    settings::save(&app, &next)?;
    Ok(next.list())
}

/// Deletes a saved prompt. Outputs saved with it stay. Returns the list.
#[tauri::command]
pub fn fork_quick_actions_delete_prompt<R: Runtime>(
    app: AppHandle<R>,
    id: String,
) -> Result<Vec<QuickAction>, String> {
    let next = settings::load(&app).remove(&id)?;
    settings::save(&app, &next)?;
    Ok(next.list())
}

/// Lets me pick an exported quick actions file and adds its prompts.
/// Returns what happened, or null if cancelled.
#[tauri::command]
pub async fn fork_quick_actions_import<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Option<ImportReport>, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Import quick actions")
        .add_filter("Quick actions (JSON)", &["json"])
        .pick_file(move |file| {
            let _ = tx.send(file);
        });
    let Some(file) = rx.await.map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let path = file
        .into_path()
        .map_err(|e| format!("Unsupported file: {}", e))?;
    let size = std::fs::metadata(&path)
        .map_err(|e| format!("Could not read {}: {}", path.display(), e))?
        .len();
    if size > IMPORT_MAX_BYTES {
        return Err(
            "The file is too large to be a quick actions file (over 1 MB). Nothing was imported."
                .to_string(),
        );
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("Could not read {}: {}", path.display(), e))?;
    let (next, report) = settings::load(&app).import(&text)?;
    settings::save(&app, &next)?;
    Ok(Some(report))
}

/// Lets me choose where to save my prompts as a JSON file. Returns the path
/// written, or null if cancelled.
#[tauri::command]
pub async fn fork_quick_actions_export<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let json = settings::load(&app).export()?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Export quick actions")
        .set_file_name("Notewright quick actions.json")
        .add_filter("Quick actions (JSON)", &["json"])
        .save_file(move |file| {
            let _ = tx.send(file);
        });
    let Some(file) = rx.await.map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let path = file
        .into_path()
        .map_err(|e| format!("Unsupported location: {}", e))?;
    std::fs::write(&path, json)
        .map_err(|e| format!("Could not write {}: {}", path.display(), e))?;
    Ok(Some(path.to_string_lossy().to_string()))
}

/// Runs a quick action on a meeting. Nothing is stored.
#[tauri::command]
pub async fn fork_quick_actions_run<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
    action_id: String,
) -> Result<QuickResult, String> {
    not_for_previews(&meeting_id)?;
    let action = settings::load(&app)
        .list()
        .into_iter()
        .find(|a| a.id == action_id)
        .ok_or_else(|| "This quick action no longer exists.".to_string())?;
    let pool = pool(&app)?;
    service::run(&app, &pool, &meeting_id, &action).await
}

/// Stops the meeting's running quick action; the run returns "Cancelled.".
#[tauri::command]
pub fn fork_quick_actions_cancel(meeting_id: String) {
    service::cancel(&meeting_id);
}

#[tauri::command]
pub async fn fork_quick_actions_outputs<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
) -> Result<Vec<Output>, String> {
    if is_preview(&meeting_id) {
        return Ok(Vec::new());
    }
    store::outputs(&pool(&app)?, &meeting_id)
        .await
        .map_err(|e| {
            log::error!(
                "Could not read the saved outputs of meeting {}: {}",
                meeting_id,
                e
            );
            "The saved quick-action results could not be loaded.".to_string()
        })
}

/// After a change to a meeting's outputs: its files follow, and open pages update.
fn outputs_changed<R: Runtime>(app: &AppHandle<R>, meeting_id: &str) {
    crate::fork::export::hooks::meeting_edited(app, meeting_id);
    let _ = app.emit(
        EVENT_OUTPUTS,
        OutputsEvent {
            meeting_id: meeting_id.to_string(),
        },
    );
}

/// Saves a result to the meeting; the same name (ignoring case) replaces the
/// earlier one. Returns the meeting's outputs.
#[tauri::command]
pub async fn fork_quick_actions_save_output<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
    action_id: String,
    name: String,
    markdown: String,
    model: Option<String>,
) -> Result<Vec<Output>, String> {
    not_for_previews(&meeting_id)?;
    settings::validate_name(&name)?;
    let markdown = markdown.trim();
    if markdown.is_empty() {
        return Err("There is nothing to save.".to_string());
    }
    if markdown.chars().count() > service::MAX_ANSWER_CHARS {
        return Err("This result is too long to save.".to_string());
    }
    let pool = pool(&app)?;
    let saved = store::save_output(
        &pool,
        &meeting_id,
        &NewOutput {
            action_id: &action_id,
            name: name.trim(),
            markdown,
            model: model.as_deref(),
        },
    )
    .await
    .map_err(|e| {
        log::error!(
            "Could not save a quick-action result to meeting {}: {}",
            meeting_id,
            e
        );
        "The result could not be saved.".to_string()
    })?;
    if saved.is_none() {
        return Err(service::NO_MEETING.to_string());
    }
    outputs_changed(&app, &meeting_id);
    fork_quick_actions_outputs(app, meeting_id).await
}

/// Deletes a saved output. Returns its meeting's remaining outputs.
#[tauri::command]
pub async fn fork_quick_actions_delete_output<R: Runtime>(
    app: AppHandle<R>,
    id: String,
) -> Result<Vec<Output>, String> {
    let pool = pool(&app)?;
    let meeting_id = store::delete_output(&pool, &id)
        .await
        .map_err(|e| {
            log::error!("Could not delete quick-action output {}: {}", id, e);
            "The result could not be deleted.".to_string()
        })?
        .ok_or_else(|| "This result was already deleted.".to_string())?;
    outputs_changed(&app, &meeting_id);
    fork_quick_actions_outputs(app, meeting_id).await
}

/// Replaces the meeting's summary with a quick action's result. The summary
/// as it was can be put back once with `fork_quick_actions_undo_replace`.
#[tauri::command]
pub async fn fork_quick_actions_replace_summary<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
    markdown: String,
) -> Result<(), String> {
    not_for_previews(&meeting_id)?;
    let markdown = markdown.trim();
    if markdown.is_empty() {
        return Err("The new summary is empty.".to_string());
    }
    let pool = pool(&app)?;
    store::replace_summary(&pool, &meeting_id, markdown)
        .await
        .map_err(|e| {
            log::error!(
                "Could not replace the summary of meeting {}: {}",
                meeting_id,
                e
            );
            "The summary could not be replaced.".to_string()
        })?
        .map_err(|refused| refused.message().to_string())?;
    log::info!("Replaced the summary of meeting {} (undo kept)", meeting_id);
    crate::fork::export::hooks::meeting_edited(&app, &meeting_id);
    Ok(())
}

/// Puts back the summary as it was before the last "Replace summary".
#[tauri::command]
pub async fn fork_quick_actions_undo_replace<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
) -> Result<(), String> {
    not_for_previews(&meeting_id)?;
    let pool = pool(&app)?;
    store::undo_replace(&pool, &meeting_id)
        .await
        .map_err(|e| {
            log::error!(
                "Could not undo the summary replacement of meeting {}: {}",
                meeting_id,
                e
            );
            "The summary could not be put back.".to_string()
        })?
        .map_err(|refused| refused.message().to_string())?;
    log::info!("Put back the replaced summary of meeting {}", meeting_id);
    crate::fork::export::hooks::meeting_edited(&app, &meeting_id);
    Ok(())
}

#[tauri::command]
pub async fn fork_quick_actions_can_undo<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
) -> Result<bool, String> {
    if is_preview(&meeting_id) {
        return Ok(false);
    }
    store::can_undo(&pool(&app)?, &meeting_id)
        .await
        .map_err(|e| {
            log::error!(
                "Could not read the summary undo of meeting {}: {}",
                meeting_id,
                e
            );
            "Could not check whether the summary can be put back.".to_string()
        })
}

/// Opens a `mailto:` draft in my mail app. Nothing is sent. Only `mailto:`
/// addresses are accepted.
#[tauri::command]
pub async fn fork_quick_actions_open_mail(url: String) -> Result<(), String> {
    if !is_mailto(&url) {
        return Err("Only an email draft can be opened here.".to_string());
    }
    let opened = tauri::async_runtime::spawn_blocking(move || open::that(url.as_str()))
        .await
        .map_err(|_| {
            log::error!("Could not open the mail app: the task stopped");
            MAIL_NOT_OPENED.to_string()
        })?;
    opened.map_err(|e| {
        log::error!("{}", mail_open_failure(&e));
        MAIL_NOT_OPENED.to_string()
    })
}

const MAIL_NOT_OPENED: &str = "Your mail app could not be opened.";

/// The log line for a mail app that could not be opened. Only the kind of
/// error: the `open` crate's message includes the whole `mailto:` URL, with
/// the addresses, the subject and the body.
fn mail_open_failure(error: &std::io::Error) -> String {
    format!("Could not open the mail app: {:?}", error.kind())
}

/// A `mailto:` URL as the meeting page builds it: no line breaks or other
/// control characters (everything is percent-encoded) and a sane length.
fn is_mailto(url: &str) -> bool {
    url.len() <= 10_000
        && url
            .get(..7)
            .is_some_and(|s| s.eq_ignore_ascii_case("mailto:"))
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_encoded_mailto_urls_are_opened() {
        assert!(is_mailto(
            "mailto:ed%40example.com?subject=Hi&body=Line%0D%0Atwo"
        ));
        assert!(is_mailto("MAILTO:?subject=Hi"));
        for bad in [
            "https://example.com",
            "file:///etc/passwd",
            "mailto:ed@example.com?body=raw line\nbreak",
            "mailto:ed@example.com?subject=two words",
            "mail",
            "",
        ] {
            assert!(!is_mailto(bad), "{}", bad);
        }
        assert!(!is_mailto(&format!("mailto:?body={}", "a".repeat(10_000))));
    }

    #[test]
    fn a_mail_app_failure_is_logged_without_the_draft() {
        // What `open` 5 reports when the launcher fails: the command with its argument.
        let error = std::io::Error::other(
            "Launcher \"/usr/bin/open\" \"mailto:ed%40example.com?subject=Secretword&body=Secretword\" failed",
        );
        let line = mail_open_failure(&error);
        assert_eq!(line, "Could not open the mail app: Other");
        assert!(!line.to_lowercase().contains("secretword"));
        assert!(!line.contains("mailto"));
    }
}
