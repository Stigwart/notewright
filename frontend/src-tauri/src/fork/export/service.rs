//! FORK: decides when a meeting's folder is written or updated, does it, and
//! looks after the retry queue, the "run after export" command, moving older
//! meetings into the current layout, and the Trash on delete.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::Local;
use serde::Serialize;
use serde_json::Value;
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_notification::NotificationExt;

use super::deletes;
use super::gather;
use super::settings::{self, ExportSettings};
use super::store::{self, STATUS_FAILED, STATUS_QUEUED, STATUS_SCHEDULED};
use super::writer::{self, Existing, ExportError, Written};
use crate::state::AppState;

/// Frontend event sent after every export attempt.
pub const EVENT_EXPORT: &str = "fork-export";
/// Frontend event sent while "Export all past meetings" runs.
pub const EVENT_BACKFILL: &str = "fork-export-backfill";

/// Several quick edits become one re-export.
const EDIT_DEBOUNCE: Duration = Duration::from_secs(5);
const WATCH_INTERVAL: Duration = Duration::from_secs(30);
const UNAVAILABLE_NOTICE_EVERY: Duration = Duration::from_secs(30 * 60);
const RUN_AFTER_TIMEOUT: Duration = Duration::from_secs(120);
/// The same export failure for the same meeting is told once in this time
/// (F10: the actions run exports again a few seconds after the summary).
const FAILED_NOTICE_REPEAT: Duration = Duration::from_secs(60);

/// Only one export writes at a time, so two triggers for the same meeting can
/// never interleave.
static EXPORT_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static BACKFILL_RUNNING: AtomicBool = AtomicBool::new(false);
static LAST_UNAVAILABLE_NOTICE: Mutex<Option<Instant>> = Mutex::new(None);
static EDIT_GENERATION: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);
/// Per meeting: the last export failure told, and when.
static LAST_FAILED_NOTICE: Mutex<Option<HashMap<String, (String, Instant)>>> = Mutex::new(None);

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Exported {
        written: Written,
        title: String,
    },
    /// Nothing to do (the meeting no longer exists).
    Skipped(String),
    /// Destination unavailable: kept in the queue and retried.
    Queued(String),
    Failed(String),
}

#[derive(Debug, Clone, Serialize)]
struct ExportEvent {
    meeting_id: String,
    /// exported | queued | failed
    status: &'static str,
    message: Option<String>,
    path: Option<String>,
}

/// The folder a meeting was put in by its last export, from its index line.
fn previous_dir(meta: &store::Meta, root: &Path) -> Option<PathBuf> {
    meta.exported_at.as_ref()?;
    let line = serde_json::from_str::<Value>(meta.export_index_line.as_deref()?).ok()?;
    let dir = line["paths"]["dir"].as_str()?;
    Some(root.join(dir))
}

/// Writes or updates one meeting's folder with the given settings and records
/// the result. `working_dir` is Notewright's own recordings folder: a recording
/// in it is moved into the meeting folder. Has no UI side effects, so it can
/// be tested without the app.
pub async fn export_core(
    pool: &SqlitePool,
    settings: &ExportSettings,
    working_dir: Option<&Path>,
    meeting_id: &str,
) -> Outcome {
    if crate::fork::templates::preview::is_preview(meeting_id) {
        return Outcome::Skipped("it is a template preview".to_string());
    }
    let _guard = EXPORT_LOCK.lock().await;

    let (doc, meta) = match gather::load(pool, meeting_id).await {
        Ok(Some(loaded)) => loaded,
        Ok(None) => return Outcome::Skipped("the meeting no longer exists".to_string()),
        Err(e) => {
            let _ = store::set_status(pool, meeting_id, STATUS_FAILED, Some(&e)).await;
            return Outcome::Failed(e);
        }
    };
    let title = doc.title.clone();
    let task_settings = settings.clone();
    let had_recording = doc.recording_dir.is_some();
    let existing = Existing {
        previous_dir: previous_dir(&meta, &settings.root_path()),
        working_dir: working_dir.map(Path::to_path_buf),
    };
    let result = tokio::task::spawn_blocking(move || {
        writer::check_destinations(&task_settings)?;
        // The folder is named after the title and follows it when it changes.
        let base_name =
            writer::choose_base_name(&doc, &task_settings, existing.previous_dir.as_deref());
        let written = writer::write_export(&doc, &task_settings, &base_name, &existing)?;
        writer::append_index(&task_settings.root_path(), &written.index_line)?;
        Ok::<Written, ExportError>(written)
    })
    .await
    .unwrap_or_else(|e| {
        Err(ExportError::Failed(format!(
            "The export task stopped unexpectedly: {}",
            e
        )))
    });

    match result {
        Ok(written) => {
            let line = written.index_line.to_string();
            // The app plays audio and re-transcribes from here from now on.
            if had_recording || written.audio.is_some() {
                let raw = written.raw_dir.to_string_lossy().to_string();
                if let Err(e) = store::set_folder_path(pool, meeting_id, &raw).await {
                    log::error!(
                        "Moved meeting {} but could not record where: {}",
                        meeting_id,
                        e
                    );
                }
            }
            if let Err(e) = store::set_exported(pool, meeting_id, &written.base_name, &line).await {
                log::error!(
                    "Exported meeting {} but could not record it: {}",
                    meeting_id,
                    e
                );
            }
            Outcome::Exported { written, title }
        }
        Err(ExportError::Unavailable(unavailable)) => {
            // The message can name the meeting's folder: only its kind is logged.
            log::warn!("{}", queued_log_line(meeting_id, &unavailable.kind));
            let message = unavailable.message;
            let _ = store::set_status(pool, meeting_id, STATUS_QUEUED, Some(&message)).await;
            Outcome::Queued(message)
        }
        Err(ExportError::Failed(message)) => {
            let _ = store::set_status(pool, meeting_id, STATUS_FAILED, Some(&message)).await;
            Outcome::Failed(message)
        }
    }
}

/// The log line for a queued export: the error kind, never the folder (N2).
fn queued_log_line(meeting_id: &str, kind: &str) -> String {
    format!(
        "Export of meeting {} queued: the meetings folder is unavailable ({})",
        meeting_id, kind
    )
}

fn app_pool<R: Runtime>(app: &AppHandle<R>) -> Option<SqlitePool> {
    app.try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
}

fn notify<R: Runtime>(app: &AppHandle<R>, title: &str, body: &str) {
    if let Err(e) = app.notification().builder().title(title).body(body).show() {
        log::warn!("Could not show export notification: {}", e);
    }
}

/// True when enough time has passed to tell the user again that the export folder is unavailable.
fn unavailable_notice_due(last: &mut Option<Instant>, now: Instant) -> bool {
    let due = last.map_or(true, |at| {
        now.duration_since(at) >= UNAVAILABLE_NOTICE_EVERY
    });
    if due {
        *last = Some(now);
    }
    due
}

/// True unless this meeting's same failure was told less than
/// `FAILED_NOTICE_REPEAT` ago. Forgets failures older than that.
fn failed_notice_due(
    last: &mut HashMap<String, (String, Instant)>,
    meeting_id: &str,
    message: &str,
    now: Instant,
) -> bool {
    last.retain(|_, (_, at)| now.duration_since(*at) < FAILED_NOTICE_REPEAT);
    if matches!(last.get(meeting_id), Some((told, _)) if told == message) {
        return false;
    }
    last.insert(meeting_id.to_string(), (message.to_string(), now));
    true
}

/// Exports one meeting if export is switched on, then tells the user and the
/// frontend what happened. `quiet` suppresses notifications (used by backfill).
pub async fn export_now<R: Runtime>(
    app: &AppHandle<R>,
    meeting_id: &str,
    quiet: bool,
) -> Option<Outcome> {
    let settings = settings::load(app);
    if !settings.enabled {
        return None;
    }
    let pool = app_pool(app)?;
    let working = crate::fork::recordings::working_folder();
    let outcome = export_core(&pool, &settings, working.as_deref(), meeting_id).await;
    let event = match &outcome {
        Outcome::Exported { written, title } => {
            // The folder is named after the title: not logged.
            log::info!("Exported meeting {}", meeting_id);
            // TR-5: while the final transcript is still to come, the command waits for it.
            if settings.run_after_enabled
                && !crate::fork::final_transcript::store::is_pending(&pool, meeting_id).await
            {
                run_after(&settings.run_after_command, meeting_id, title, written).await;
            }
            Some(ExportEvent {
                meeting_id: meeting_id.to_string(),
                status: "exported",
                message: None,
                path: Some(written.meeting_dir.to_string_lossy().to_string()),
            })
        }
        Outcome::Queued(message) => {
            // Logged with its kind by `export_core`; the message can name the folder.
            let due = LAST_UNAVAILABLE_NOTICE
                .lock()
                .map(|mut last| unavailable_notice_due(&mut last, Instant::now()))
                .unwrap_or(true);
            if !quiet && due {
                notify(
                    app,
                    "Meetings folder unavailable",
                    &format!("{} The meeting is safe in Notewright and will be moved there when the folder is back.", message),
                );
            }
            Some(ExportEvent {
                meeting_id: meeting_id.to_string(),
                status: "queued",
                message: Some(message.clone()),
                path: None,
            })
        }
        Outcome::Failed(message) => {
            log::error!("Export of meeting {} failed: {}", meeting_id, message);
            let due = || {
                LAST_FAILED_NOTICE
                    .lock()
                    .map(|mut last| {
                        let last = last.get_or_insert_with(HashMap::new);
                        failed_notice_due(last, meeting_id, message, Instant::now())
                    })
                    .unwrap_or(true)
            };
            if !quiet && due() {
                notify(
                    app,
                    "Meeting export failed",
                    &format!("{} The meeting is safe in Notewright; the export is retried at the next launch.", message),
                );
            }
            Some(ExportEvent {
                meeting_id: meeting_id.to_string(),
                status: "failed",
                message: Some(message.clone()),
                path: None,
            })
        }
        Outcome::Skipped(reason) => {
            log::info!("Export of meeting {} skipped: {}", meeting_id, reason);
            None
        }
    };
    // Quiet runs (backfill, queue delivery) report in bulk instead.
    if let (false, Some(event)) = (quiet, event) {
        let _ = app.emit(EVENT_EXPORT, event);
    }
    // P-15: the meetings folder is there, so finish any delete left pending.
    if matches!(outcome, Outcome::Exported { .. }) {
        finish_pending_deletes(app, false).await;
    }
    Some(outcome)
}

fn tail(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim();
    let count = text.chars().count();
    if count > 2000 {
        format!("...{}", text.chars().skip(count - 2000).collect::<String>())
    } else {
        text.to_string()
    }
}

/// Runs the user's "run after export" command. Returns the exit code, or an
/// error text if it could not run or timed out.
async fn run_command(
    command: &str,
    meeting_id: &str,
    title: &str,
    written: &Written,
    timeout: Duration,
) -> Result<(Option<i32>, String, String), String> {
    let metadata = written
        .metadata
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let child = tokio::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(command)
        .env("MEETING_DIR", &written.meeting_dir)
        .env("MEETING_JSON", metadata)
        .env("MEETING_ID", meeting_id)
        .env("MEETING_TITLE", title)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    match tokio::time::timeout(timeout, child).await {
        Ok(Ok(output)) => Ok((
            output.status.code(),
            tail(&output.stdout),
            tail(&output.stderr),
        )),
        Ok(Err(e)) => Err(format!("could not start: {}", e)),
        Err(_) => Err(format!("stopped after {} seconds", timeout.as_secs())),
    }
}

async fn run_after(command: &str, meeting_id: &str, title: &str, written: &Written) {
    match run_command(command, meeting_id, title, written, RUN_AFTER_TIMEOUT).await {
        Ok((code, stdout, stderr)) => {
            log::info!(
                "Run-after-export command for meeting {} finished with exit code {:?}",
                meeting_id,
                code
            );
            if !stdout.is_empty() {
                log::info!("Run-after-export output: {}", stdout);
            }
            if !stderr.is_empty() {
                log::warn!("Run-after-export errors: {}", stderr);
            }
        }
        Err(e) => log::error!("Run-after-export command for meeting {} {}", meeting_id, e),
    }
}

/// Remembers that auto-record made this meeting, and from which kind of call.
pub async fn label_auto_recorded<R: Runtime>(app: &AppHandle<R>, meeting_id: &str, source: String) {
    {
        let Some(pool) = app_pool(app) else { return };
        let facts = store::Facts {
            source: Some(source),
            auto_recorded: Some(true),
            ..Default::default()
        };
        if let Err(e) = store::set_facts(&pool, meeting_id, &facts).await {
            log::error!(
                "Could not label auto-recorded meeting {}: {}",
                meeting_id,
                e
            );
        }
    }
}

/// A meeting was saved (recording finished or audio imported): its folder is
/// written straight away. `before` runs first (labelling, calendar match) so
/// the folder gets its final name where possible. The summary is added to the
/// folder when it completes. A recording (`recorded`) may first have its
/// transcript written again with the chosen model; the summary then waits.
pub fn meeting_saved<R, F, Fut>(app: &AppHandle<R>, meeting_id: &str, recorded: bool, before: F)
where
    R: Runtime,
    F: FnOnce(AppHandle<R>, String) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()> + Send,
{
    let app = app.clone();
    let meeting_id = meeting_id.to_string();
    tauri::async_runtime::spawn(async move {
        let Some(pool) = app_pool(&app) else { return };
        if let Err(e) = store::schedule_if_new(&pool, &meeting_id).await {
            log::error!("Could not schedule export of meeting {}: {}", meeting_id, e);
        }
        before(app.clone(), meeting_id.clone()).await;
        // F5: fix known mis-hearings before anything reads the transcript.
        crate::fork::vocabulary::service::transcript_written(&app, &meeting_id).await;
        // The first export moves the recording; the final transcript must not start until it has.
        let files_moving = crate::fork::final_transcript::service::files_moving();
        let final_transcript_queued = recorded
            && crate::fork::final_transcript::service::recording_saved(&app, &meeting_id).await;
        export_now(&app, &meeting_id, false).await;
        drop(files_moving);
        if !final_transcript_queued {
            crate::fork::autosummary::meeting_saved(&app, &meeting_id).await;
        }
    });
}

/// A summary finished generating. First summary: always export. A regenerated
/// summary counts as an edit and follows the "re-export on edit" switch.
/// `then` is told that decision, taken before this export runs (F10: the
/// actions run exports by the same rule).
pub fn summary_completed<R, T>(app: &AppHandle<R>, meeting_id: &str, then: T)
where
    R: Runtime,
    T: FnOnce(&AppHandle<R>, &str, bool) + Send + 'static,
{
    let app = app.clone();
    let meeting_id = meeting_id.to_string();
    tauri::async_runtime::spawn(async move {
        let Some(pool) = app_pool(&app) else { return };
        let re_export_on_edit = settings::load(&app).re_export_on_edit;
        let exports = summary_completion(&pool, &meeting_id, re_export_on_edit).await;
        then(&app, &meeting_id, exports);
        if exports {
            export_now(&app, &meeting_id, false).await;
        }
    });
}

/// The first steps after a summary completed, in order: F11's "Undo replace"
/// ends (it must never bring back something older than the new summary),
/// then whether the completion updates the meeting's files
/// ([`summary_completion_exports`]), which it returns.
pub(crate) async fn summary_completion(
    pool: &SqlitePool,
    meeting_id: &str,
    re_export_on_edit: bool,
) -> bool {
    crate::fork::quick_actions::service::forget_undo_after_new_summary(pool, meeting_id).await;
    summary_completion_exports(pool, meeting_id, re_export_on_edit).await
}

/// Whether a completed summary updates the meeting's files: the first summary
/// always, a regenerated one only with "Update files on edit" on. Ask before
/// the summary's own export runs: that export records the summary as exported.
pub(crate) async fn summary_completion_exports(
    pool: &SqlitePool,
    meeting_id: &str,
    re_export_on_edit: bool,
) -> bool {
    let meta = store::get(pool, meeting_id).await.ok().flatten();
    !had_summary_export(meta.as_ref()) || re_export_on_edit
}

/// True if the meeting's last successful export already included a summary.
fn had_summary_export(meta: Option<&store::Meta>) -> bool {
    meta.filter(|m| m.exported_at.is_some())
        .and_then(|m| m.export_index_line.as_deref())
        .and_then(|line| serde_json::from_str::<Value>(line).ok())
        .map(|line| line["summary_status"] == "generated")
        .unwrap_or(false)
}

fn bump_edit_generation(meeting_id: &str) -> u64 {
    let mut guard = EDIT_GENERATION.lock().unwrap_or_else(|e| e.into_inner());
    let generation = guard
        .get_or_insert_with(HashMap::new)
        .entry(meeting_id.to_string())
        .or_insert(0);
    *generation += 1;
    *generation
}

fn is_latest_edit(meeting_id: &str, generation: u64) -> bool {
    let mut guard = EDIT_GENERATION.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    if map.get(meeting_id) == Some(&generation) {
        map.remove(meeting_id);
        true
    } else {
        false
    }
}

/// The title, summary or transcript of a meeting was edited. Re-exports an
/// already exported meeting in place, if "re-export on edit" is on.
pub fn meeting_edited<R: Runtime>(app: &AppHandle<R>, meeting_id: &str) {
    let app = app.clone();
    let meeting_id = meeting_id.to_string();
    let generation = bump_edit_generation(&meeting_id);
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(EDIT_DEBOUNCE).await;
        if !is_latest_edit(&meeting_id, generation) {
            return;
        }
        if !settings::load(&app).re_export_on_edit {
            return;
        }
        let Some(pool) = app_pool(&app) else { return };
        match store::get(&pool, &meeting_id).await {
            Ok(Some(meta)) if meta.exported_at.is_some() => {}
            _ => return, // not exported yet: the first export will pick the edit up
        }
        export_now(&app, &meeting_id, false).await;
    });
}

/// The index line that marks an exported meeting as deleted in the app.
pub(super) fn deleted_line(last_line: &str) -> Option<Value> {
    let mut line = serde_json::from_str::<Value>(last_line).ok()?;
    let object = line.as_object_mut()?;
    object.insert("deleted".to_string(), Value::Bool(true));
    object.insert(
        "updated".to_string(),
        Value::String(Local::now().format("%Y-%m-%dT%H:%M:%S%:z").to_string()),
    );
    Some(line)
}

/// Which folder to put in the Trash when a meeting is deleted: its meeting
/// folder, or its recording if that is still in the working folder. Folders
/// made by older versions (outside both) are left alone.
fn folder_to_trash(folder_path: Option<&str>, working_dir: Option<&Path>) -> Option<PathBuf> {
    let folder = PathBuf::from(folder_path.filter(|p| !p.trim().is_empty())?);
    if folder
        .file_name()
        .map(|n| n == writer::RAW_DIR)
        .unwrap_or(false)
    {
        return folder.parent().map(Path::to_path_buf);
    }
    let inside_working = working_dir
        .map(|w| folder.starts_with(w) && folder != w)
        .unwrap_or(false);
    inside_working.then_some(folder)
}

/// Moves `folder` (or a file) to the Trash. The error says what went wrong
/// without the path: meeting folders and files are named after the meeting's
/// title, and callers log it. Something already gone is not an error; but
/// when the folder that held it is missing too (an unplugged drive), that is
/// reported, never taken as moved (P-15).
pub(crate) fn move_to_trash(folder: &Path) -> Result<(), String> {
    if !folder.exists() {
        return match folder.parent().map(Path::is_dir) {
            Some(true) => Ok(()),
            _ => Err(NOT_AVAILABLE.to_string()),
        };
    }
    #[allow(unused_mut)]
    let mut context = trash::TrashContext::default();
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        // The default asks Finder, which needs an Automation permission.
        context.set_delete_method(DeleteMethod::NsFileManager);
    }
    context.delete(folder).map_err(|e| trash_failure(&e))
}

/// What went wrong moving something to the Trash, without any path or
/// system text that may hold one.
fn trash_failure(error: &trash::Error) -> String {
    match error {
        trash::Error::Os { code, .. } => format!("system error {}", code),
        trash::Error::Unknown { .. } => "unknown error".to_string(),
        trash::Error::TargetedRoot => "it is a root folder".to_string(),
        trash::Error::CouldNotAccess { .. } => "it could not be accessed".to_string(),
        trash::Error::CanonicalizePath { .. } => "its path could not be resolved".to_string(),
        trash::Error::ConvertOsString { .. } => "its name could not be read".to_string(),
        _ => "other error".to_string(),
    }
}

/// Title of the notice when a deleted meeting's folder stays where it is.
const FOLDER_NOT_REMOVED: &str = "Meeting folder not removed";

/// The "Meeting folder not removed" notice when the Trash refused it.
fn folder_not_trashed_message(folder: &Path) -> String {
    format!(
        "The meeting was deleted, but its folder could not be moved to the Trash: {}",
        folder.display()
    )
}

/// Title of the notice when a deleted meeting's `"deleted": true` line could
/// not be written though the meetings folder is there.
const INDEX_NOT_UPDATED: &str = "Meeting index not updated";

/// The body of that notice: the error kind, no path or meeting content.
fn index_not_updated_message(kind: &str) -> String {
    format!(
        "The meeting was deleted from Notewright, but the meetings index (meetings.jsonl) could not be updated: {}. AI tools may still list the meeting.",
        kind
    )
}

/// Why a folder could not be moved to the Trash when the folder that held it
/// is missing too.
const NOT_AVAILABLE: &str = "its folder is not available";

/// P-15: the notice shown when a meeting is deleted while the meetings
/// folder is unavailable. Names no meeting, folder or path.
pub const DELETE_PENDING_TITLE: &str = "Meeting deleted";
pub const DELETE_PENDING_NOTICE: &str = "The meeting was deleted from Notewright, but its exported files could not be removed because the meetings folder is not available. Notewright will finish removing them when the folder is back.";

/// The `fork-export` event behind the P-15 notice.
fn delete_pending_event(meeting_id: &str) -> ExportEvent {
    ExportEvent {
        meeting_id: meeting_id.to_string(),
        status: "delete_pending",
        message: Some(DELETE_PENDING_NOTICE.to_string()),
        path: None,
    }
}

/// A meeting was deleted in the app. Its folder goes to the Trash and, if it
/// was ever exported, the index gets a line saying it was deleted (P-14).
/// `folder_path` is the meeting's recording folder as it was just before the
/// deletion. If the meetings folder is unavailable, the user is told and the
/// rest is done when it is back (P-15).
pub fn meeting_deleted<R: Runtime>(
    app: &AppHandle<R>,
    meeting_id: &str,
    folder_path: Option<String>,
) {
    let app = app.clone();
    let meeting_id = meeting_id.to_string();
    tauri::async_runtime::spawn(async move {
        let Some(pool) = app_pool(&app) else { return };
        let _guard = EXPORT_LOCK.lock().await;
        let working = crate::fork::recordings::working_folder();
        let settings = settings::load(&app);
        let deleted = record_deleted(
            &pool,
            &meeting_id,
            folder_path,
            working,
            &settings,
            move_to_trash,
        )
        .await;
        if deleted.pending {
            let _ = app.emit(EVENT_EXPORT, delete_pending_event(&meeting_id));
        }
        if let Some(folder) = deleted.not_trashed {
            notify(
                &app,
                FOLDER_NOT_REMOVED,
                &folder_not_trashed_message(&folder),
            );
        }
        if let Some(kind) = deleted.index_failed {
            notify(&app, INDEX_NOT_UPDATED, &index_not_updated_message(&kind));
        }
    });
}

/// What [`record_deleted`] did.
#[derive(Debug, Clone, Default, PartialEq)]
struct Deleted {
    /// The folder that could not be moved to the Trash, to tell the user.
    not_trashed: Option<PathBuf>,
    /// P-15: the meetings folder was unavailable; the delete is finished
    /// when it is back.
    pending: bool,
    /// The `"deleted": true` line could not be written though the meetings
    /// folder is there (the kind, no path): told once, not retried (SF-2).
    index_failed: Option<String>,
}

/// What happened to the folder a delete moves to the Trash.
enum Trashed {
    Moved,
    Gone,
    Unavailable(PathBuf),
    Failed(PathBuf, String),
}

/// The work of [`meeting_deleted`]: puts the meeting's folder in the Trash
/// with `trash`, then records the deletion and, for a meeting that was ever
/// exported (it has an index line), appends its `"deleted": true` line to the
/// index in `settings`' meetings folder. P-14: that line is written whether
/// or not exporting is switched on, and also when the move to the Trash
/// failed, so the read-only MCP server never lists the meeting again. It is
/// only added to an index that lists the meeting (N4). P-15: if the meetings
/// folder is unavailable, the row is marked as a pending delete, finished by
/// [`deletes::finish_pending`] when the folder is back.
async fn record_deleted(
    pool: &SqlitePool,
    meeting_id: &str,
    folder_path: Option<String>,
    working: Option<PathBuf>,
    settings: &ExportSettings,
    trash: deletes::Trash,
) -> Deleted {
    let root = settings.root_path();
    let mut not_trashed = None;
    let mut unavailable = None;
    if let Some(folder) = folder_to_trash(folder_path.as_deref(), working.as_deref()) {
        let task_root = root.clone();
        let result =
            tokio::task::spawn_blocking(move || match deletes::folder_state(&folder, &task_root) {
                deletes::FolderState::Gone => Trashed::Gone,
                deletes::FolderState::Unavailable => Trashed::Unavailable(folder),
                deletes::FolderState::Present => match trash(&folder) {
                    Ok(()) => Trashed::Moved,
                    Err(e) => Trashed::Failed(folder, e),
                },
            })
            .await
            .unwrap_or_else(|e| Trashed::Failed(PathBuf::new(), e.to_string()));
        match result {
            Trashed::Moved => log::info!("Moved the folder of meeting {} to the Trash", meeting_id),
            Trashed::Gone => log::info!("The folder of meeting {} was already gone", meeting_id),
            Trashed::Unavailable(folder) => unavailable = Some(folder),
            Trashed::Failed(folder, e) => {
                log::error!(
                    "Could not move the folder of meeting {} to the Trash: {}",
                    meeting_id,
                    e
                );
                not_trashed = Some(folder).filter(|f| !f.as_os_str().is_empty());
            }
        }
    }
    let Ok(Some(meta)) = store::get(pool, meeting_id).await else {
        // Never exported: nothing to finish later, so the user is told now.
        return Deleted {
            not_trashed: not_trashed.or(unavailable),
            ..Deleted::default()
        };
    };
    if let Err(e) = store::mark_deleted(pool, meeting_id).await {
        log::error!("Could not record deletion of meeting {}: {}", meeting_id, e);
    }
    let last_line = meta.exported_at.and(meta.export_index_line);
    let mut line_pending = false;
    let mut index_failed = None;
    if let Some(line) = last_line.clone() {
        let (task_root, id) = (root.clone(), meeting_id.to_string());
        let result =
            tokio::task::spawn_blocking(move || deletes::mark_in_index(&task_root, &id, &line))
                .await
                .unwrap_or_else(|_| {
                    Err(deletes::MarkError::Failed(
                        "the task stopped unexpectedly".to_string(),
                    ))
                });
        match result {
            Ok(_) => {}
            // SF-2: only an unavailable meetings folder is waited out.
            Err(deletes::MarkError::Unavailable) => line_pending = true,
            Err(deletes::MarkError::Failed(kind)) => {
                log::warn!(
                    "Could not note the deletion of meeting {} in the index ({})",
                    meeting_id,
                    kind
                );
                if let Err(e) = store::end_delete(pool, meeting_id, Some(&kind)).await {
                    log::error!("Could not record meeting {}: {}", meeting_id, e);
                }
                index_failed = Some(kind);
            }
        }
    }
    // The folder can be finished later only where the retry will look for it.
    let folder_pending = match unavailable {
        Some(folder) => {
            let later = last_line
                .as_deref()
                .and_then(deletes::export_dir)
                .map(|rel| root.join(rel));
            if later.as_ref() == Some(&folder) {
                true
            } else {
                not_trashed = Some(folder);
                false
            }
        }
        None => false,
    };
    let pending = line_pending || folder_pending;
    if pending {
        log::warn!(
            "Delete of meeting {} not finished: the meetings folder is unavailable; finished when it is back",
            meeting_id
        );
        if let Err(e) = store::set_delete_pending(pool, meeting_id, folder_pending).await {
            log::error!(
                "Could not record the pending delete of meeting {}: {}",
                meeting_id,
                e
            );
        }
    }
    Deleted {
        not_trashed,
        pending,
        index_failed,
    }
}

/// P-15: finishes deletes left pending because the meetings folder was
/// unavailable (with `all`, also writes any `"deleted": true` line still
/// owed from before). Whether or not exporting is switched on: a deleted
/// meeting must not stay visible to AI tools (P-14).
pub async fn finish_pending_deletes<R: Runtime>(app: &AppHandle<R>, all: bool) -> usize {
    let Some(pool) = app_pool(app) else { return 0 };
    let settings = settings::load(app);
    // Takes the export lock itself, only once there is work to do.
    let report = deletes::finish_pending(&pool, &settings, all, move_to_trash, &EXPORT_LOCK).await;
    // Each is told once: the delete it belongs to has ended.
    for notice in &report.notices {
        let (title, body) = retry_notice(notice);
        notify(app, title, &body);
    }
    report.finished
}

/// The notice for something a pending delete could not do. Follows the
/// normal delete's "Meeting folder not removed" notice.
fn retry_notice(notice: &deletes::Notice) -> (&'static str, String) {
    match notice {
        deletes::Notice::FolderLeft { folder, why } => (
            FOLDER_NOT_REMOVED,
            format!(
                "The meeting was deleted, but its folder was left in place because {}: {}",
                why,
                folder.display()
            ),
        ),
        deletes::Notice::TrashFailed { folder, .. } => {
            (FOLDER_NOT_REMOVED, folder_not_trashed_message(folder))
        }
        deletes::Notice::IndexNotUpdated { kind } => {
            (INDEX_NOT_UPDATED, index_not_updated_message(kind))
        }
        deletes::Notice::FolderChanged => (
            FOLDER_NOT_REMOVED,
            "The meeting was deleted, but its files were not found in the current meetings folder, which was changed after the delete. Anything left in the earlier meetings folder was not removed.".to_string(),
        ),
    }
}

/// Exports every meeting whose export is in one of the given states. Stops at
/// the first "destination unavailable". Returns how many were exported.
pub async fn flush<R: Runtime>(app: &AppHandle<R>, statuses: &[&str], quiet: bool) -> usize {
    let Some(pool) = app_pool(app) else { return 0 };
    let ids = match store::ids_with_status(&pool, statuses).await {
        Ok(ids) => ids,
        Err(e) => {
            log::error!("Could not read the export queue: {}", e);
            return 0;
        }
    };
    let mut exported = 0;
    for id in ids {
        match export_now(app, &id, quiet).await {
            Some(Outcome::Exported { .. }) => exported += 1,
            Some(Outcome::Queued(_)) | None => break,
            _ => {}
        }
    }
    exported
}

/// Background task: delivers anything left over from the last run shortly
/// after launch, then delivers queued exports when the folder comes back.
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(15)).await;
        let mut startup_done = false;
        loop {
            if let Some(pool) = app_pool(&app) {
                let settings = settings::load(&app);
                let startup = !startup_done;
                if startup {
                    startup_done = true;
                    crate::fork::templates::preview::clear(&pool).await;
                    let n = flush(
                        &app,
                        &[STATUS_SCHEDULED, STATUS_QUEUED, STATUS_FAILED],
                        false,
                    )
                    .await;
                    if n > 0 {
                        log::info!("Exported {} meeting(s) left over from the last run", n);
                    }
                    let moved = migrate_old_layout(&app).await;
                    if moved > 0 {
                        log::info!("Moved {} meeting(s) into the one-folder layout", moved);
                    }
                    // P-15 (and P-14 lines owed from before), exporting on or off.
                    let finished = finish_pending_deletes(&app, true).await;
                    if finished > 0 {
                        log::info!("Finished {} pending meeting delete(s)", finished);
                    }
                    // F6: index anything the search does not know about yet.
                    match crate::fork::search::index::sync(&pool).await {
                        Ok(0) => {}
                        Ok(n) => log::info!("Search: indexed {} meeting(s)", n),
                        Err(e) => log::error!("Search: startup indexing failed: {}", e),
                    }
                } else {
                    // P-15: finish deletes as soon as the folder is back,
                    // exporting on or off. Only reads the database while none
                    // is pending.
                    finish_pending_deletes(&app, false).await;
                }
                if !startup && settings.enabled {
                    let queued = store::ids_with_status(&pool, &[STATUS_QUEUED])
                        .await
                        .unwrap_or_default();
                    let check = settings.clone();
                    let available = !queued.is_empty()
                        && tokio::task::spawn_blocking(move || {
                            writer::check_destinations(&check).is_ok()
                        })
                        .await
                        .unwrap_or(false);
                    if available {
                        let n = flush(&app, &[STATUS_QUEUED], true).await;
                        if n > 0 {
                            notify(
                                &app,
                                "Export folder is back",
                                &format!(
                                    "{} queued meeting{} exported.",
                                    n,
                                    if n == 1 { "" } else { "s" }
                                ),
                            );
                        }
                    }
                }
            }
            tokio::time::sleep(WATCH_INTERVAL).await;
        }
    });
}

/// Brings meetings saved by older versions into the one-folder-per-meeting
/// layout. Their old recording folders are copied, not removed. Stops at the
/// first "destination unavailable"; whatever is left is tried at next launch.
pub async fn migrate_old_layout<R: Runtime>(app: &AppHandle<R>) -> usize {
    let Some(pool) = app_pool(app) else { return 0 };
    let ids = store::ids_in_old_layout(&pool).await.unwrap_or_default();
    let mut moved = 0;
    for id in ids {
        match export_now(app, &id, true).await {
            Some(Outcome::Exported { .. }) => moved += 1,
            Some(Outcome::Queued(_)) | None => break,
            _ => {}
        }
    }
    moved
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct BackfillReport {
    pub total: usize,
    pub done: usize,
    pub exported: usize,
    pub failed: usize,
    /// Set if the run stopped early (export folder became unavailable).
    pub stopped: Option<String>,
}

/// "Export all past meetings". With `include_exported` false, meetings that
/// are already exported are left as they are.
pub async fn backfill<R: Runtime>(
    app: &AppHandle<R>,
    include_exported: bool,
) -> Result<BackfillReport, String> {
    let settings = settings::load(app);
    if !settings.enabled {
        return Err("Turn on export first.".to_string());
    }
    let pool = app_pool(app).ok_or("The database is not ready yet.")?;
    if BACKFILL_RUNNING.swap(true, Ordering::SeqCst) {
        return Err("An export of past meetings is already running.".to_string());
    }
    let result = async {
        let check = settings.clone();
        tokio::task::spawn_blocking(move || writer::check_destinations(&check))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let mut ids = store::all_meeting_ids(&pool)
            .await
            .map_err(|e| e.to_string())?;
        if !include_exported {
            let mut remaining = Vec::new();
            for id in ids {
                let exported = matches!(
                    store::get(&pool, &id).await,
                    Ok(Some(meta)) if meta.export_status == store::STATUS_EXPORTED
                );
                if !exported {
                    remaining.push(id);
                }
            }
            ids = remaining;
        }
        let mut report = BackfillReport {
            total: ids.len(),
            ..Default::default()
        };
        let _ = app.emit(EVENT_BACKFILL, report.clone());
        for id in ids {
            match export_now(app, &id, true).await {
                Some(Outcome::Exported { .. }) => report.exported += 1,
                Some(Outcome::Failed(_)) => report.failed += 1,
                Some(Outcome::Queued(message)) => {
                    report.stopped = Some(message);
                    break;
                }
                Some(Outcome::Skipped(_)) => {}
                None => {
                    report.stopped = Some("Export was turned off.".to_string());
                    break;
                }
            }
            report.done += 1;
            let _ = app.emit(EVENT_BACKFILL, report.clone());
        }
        Ok(report)
    }
    .await;
    BACKFILL_RUNNING.store(false, Ordering::SeqCst);
    result
}

#[cfg(test)]
mod tests {
    use super::super::store::test_support::*;
    use super::super::writer::INDEX_FILE;
    use super::*;

    fn settings_for(root: &std::path::Path) -> ExportSettings {
        ExportSettings {
            enabled: true,
            root: root.to_string_lossy().to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn a_trash_failure_is_described_without_its_path() {
        // F11 N1: a meeting's folder and files are named after its title, so
        // what is logged about a failed move to the Trash names no path.
        let secret = "/Users/me/Meetings/2026-12-05 Secret title";
        let failures = [
            trash::Error::Unknown {
                description: format!("could not trash {}", secret),
            },
            trash::Error::Os {
                code: 13,
                description: format!("permission denied: {}", secret),
            },
            trash::Error::TargetedRoot,
            trash::Error::CouldNotAccess {
                target: secret.to_string(),
            },
            trash::Error::CanonicalizePath {
                original: secret.into(),
            },
            trash::Error::ConvertOsString {
                original: secret.into(),
            },
        ];
        for failure in &failures {
            let text = trash_failure(failure);
            assert!(!text.contains("Secret") && !text.contains('/'), "{}", text);
            assert!(!text.is_empty());
        }
        assert_eq!(trash_failure(&failures[1]), "system error 13");
    }

    async fn meeting(pool: &SqlitePool, id: &str, title: &str) {
        insert_meeting(pool, id, title, "2026-12-03T14:35:00+00:00", None).await;
        insert_segment(pool, id, 1, "Hello there", Some(0.0), Some(1800.0)).await;
    }

    fn index_lines(root: &std::path::Path) -> Vec<Value> {
        std::fs::read_to_string(root.join(INDEX_FILE))
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn exported(outcome: Outcome) -> Written {
        match outcome {
            Outcome::Exported { written, .. } => written,
            other => panic!("expected an export, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn the_folder_follows_the_title_and_the_recording_moves_in() {
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        let working = tmp.path().join("working");
        let recording = working.join("Meeting 1");
        std::fs::create_dir_all(&recording).unwrap();
        std::fs::write(recording.join("audio.mp4"), b"audio").unwrap();
        let settings = settings_for(&root);
        insert_meeting(
            &pool,
            "m1",
            "Weekly sync",
            "2026-12-03T14:35:00+00:00",
            Some(recording.to_string_lossy().as_ref()),
        )
        .await;
        insert_segment(&pool, "m1", 1, "Hello there", Some(0.0), Some(1800.0)).await;

        let first = exported(export_core(&pool, &settings, Some(&working), "m1").await);
        assert!(
            first.base_name.ends_with(" Weekly sync"),
            "{}",
            first.base_name
        );
        assert!(first.meeting_dir.ends_with(&first.base_name));
        assert!(first.summary.is_none(), "no summary yet");
        assert!(first.raw_dir.join("audio.mp4").is_file());
        assert!(!recording.exists(), "moved out of the working folder");
        let folder: (Option<String>,) =
            sqlx::query_as("SELECT folder_path FROM meetings WHERE id = 'm1'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(
            folder.0.as_deref(),
            Some(first.raw_dir.to_string_lossy().as_ref()),
            "the app now reads the recording from raw/"
        );
        let meta = store::get(&pool, "m1").await.unwrap().unwrap();
        assert_eq!(meta.export_status, store::STATUS_EXPORTED);
        assert!(!had_summary_export(Some(&meta)));
        assert!(store::ids_in_old_layout(&pool).await.unwrap().is_empty());

        // The summary arrives and the title changes.
        insert_summary(
            &pool,
            "m1",
            "completed",
            Some(r#"{"markdown":"Decisions made"}"#),
        )
        .await;
        sqlx::query("UPDATE meetings SET title = 'Renamed' WHERE id = 'm1'")
            .execute(&pool)
            .await
            .unwrap();
        let second = exported(export_core(&pool, &settings, Some(&working), "m1").await);

        assert!(second.base_name.ends_with(" Renamed"));
        assert!(!first.meeting_dir.exists(), "the folder was renamed");
        assert!(second.raw_dir.join("audio.mp4").is_file());
        let summary = std::fs::read_to_string(second.summary.unwrap()).unwrap();
        assert!(summary.contains("Decisions made"));
        assert!(summary.contains("Renamed"));
        let folder: (Option<String>,) =
            sqlx::query_as("SELECT folder_path FROM meetings WHERE id = 'm1'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(
            folder.0.as_deref(),
            Some(second.raw_dir.to_string_lossy().as_ref())
        );
        let lines = index_lines(&root);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1]["title"], "Renamed");
        assert_ne!(lines[1]["paths"]["dir"], lines[0]["paths"]["dir"]);
        let meta = store::get(&pool, "m1").await.unwrap().unwrap();
        assert!(had_summary_export(Some(&meta)));
        // Only one meeting folder (plus the index) exists.
        let entries: Vec<_> = std::fs::read_dir(&root).unwrap().flatten().collect();
        assert_eq!(entries.len(), 2);
    }

    #[tokio::test]
    async fn meetings_from_older_versions_are_listed_for_the_move() {
        let pool = pool().await;
        let root = tempfile::tempdir().unwrap();
        meeting(&pool, "old", "Old one").await;
        assert_eq!(store::ids_in_old_layout(&pool).await.unwrap(), vec!["old"]);
        exported(export_core(&pool, &settings_for(root.path()), None, "old").await);
        assert!(store::ids_in_old_layout(&pool).await.unwrap().is_empty());
    }

    fn trash_fails(_: &Path) -> Result<(), String> {
        Err("system error 1".to_string())
    }

    fn trash_works(_: &Path) -> Result<(), String> {
        Ok(())
    }

    /// The meeting row goes first, as in the app; the hook runs after.
    async fn delete_row(pool: &SqlitePool, id: &str) {
        sqlx::query("DELETE FROM meetings WHERE id = ?")
            .bind(id)
            .execute(pool)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn an_exported_meeting_is_marked_deleted_with_exporting_switched_off() {
        // P-14 (a): the read-only MCP server must never list it again.
        let pool = pool().await;
        let root = tempfile::tempdir().unwrap();
        meeting(&pool, "m1", "Weekly sync").await;
        exported(export_core(&pool, &settings_for(root.path()), None, "m1").await);
        assert_eq!(index_lines(root.path()).len(), 1);
        let mut off = settings_for(root.path());
        off.enabled = false;
        delete_row(&pool, "m1").await;
        let failed = record_deleted(&pool, "m1", None, None, &off, trash_works).await;
        assert_eq!(failed.not_trashed, None);
        assert!(!failed.pending);
        let lines = index_lines(root.path());
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1]["id"], "m1");
        assert_eq!(lines[1]["deleted"], true);
        let meta = store::get(&pool, "m1").await.unwrap().unwrap();
        assert!(meta.deleted_at.is_some());
    }

    #[tokio::test]
    async fn an_exported_meeting_is_marked_deleted_when_its_folder_stays() {
        // P-14 (b): the move to the Trash fails; the index line is written.
        let pool = pool().await;
        let root = tempfile::tempdir().unwrap();
        meeting(&pool, "m1", "Weekly sync").await;
        let written = exported(export_core(&pool, &settings_for(root.path()), None, "m1").await);
        let folder = written.raw_dir.to_string_lossy().to_string();
        delete_row(&pool, "m1").await;
        let failed = record_deleted(
            &pool,
            "m1",
            Some(folder),
            None,
            &settings_for(root.path()),
            trash_fails,
        )
        .await;
        assert_eq!(failed.not_trashed, Some(written.meeting_dir.clone()));
        assert!(!failed.pending);
        assert!(written.meeting_dir.is_dir(), "nothing else is removed");
        let lines = index_lines(root.path());
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1]["deleted"], true);
    }

    #[tokio::test]
    async fn a_meeting_never_exported_writes_no_index_line() {
        // P-14 (c).
        let pool = pool().await;
        let root = tempfile::tempdir().unwrap();
        meeting(&pool, "m1", "Weekly sync").await;
        meeting(&pool, "m2", "Never exported").await;
        exported(export_core(&pool, &settings_for(root.path()), None, "m1").await);
        delete_row(&pool, "m2").await;
        for enabled in [true, false] {
            let mut settings = settings_for(root.path());
            settings.enabled = enabled;
            record_deleted(&pool, "m2", None, None, &settings, trash_works).await;
        }
        let lines = index_lines(root.path());
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0]["id"], "m1");
    }

    #[tokio::test]
    async fn with_the_meetings_folder_unavailable_nothing_is_written() {
        // P-14: nothing is written at delete time and no folder is made for
        // it (P-15 finishes it when the folder is back, tested below).
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Meetings");
        meeting(&pool, "m1", "Weekly sync").await;
        exported(export_core(&pool, &settings_for(&root), None, "m1").await);
        let moved = tmp.path().join("Elsewhere");
        std::fs::rename(&root, &moved).unwrap();
        delete_row(&pool, "m1").await;
        record_deleted(&pool, "m1", None, None, &settings_for(&root), trash_works).await;
        assert!(!root.exists());
        assert_eq!(index_lines(&moved).len(), 1);
    }

    // ---- P-15: a delete while the meetings folder is unavailable ----

    /// Folders the fake Trash was given. It removes them from the test's
    /// own temporary folder; nothing goes to the real Trash.
    static TRASHED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    fn trash_into_list(path: &Path) -> Result<(), String> {
        TRASHED.lock().unwrap().push(path.to_path_buf());
        std::fs::remove_dir_all(path).map_err(|e| e.kind().to_string())
    }

    fn was_trashed(path: &Path) -> bool {
        TRASHED.lock().unwrap().iter().any(|p| p == path)
    }

    fn trash_must_not_run(_: &Path) -> Result<(), String> {
        panic!("nothing may be moved to the Trash here");
    }

    async fn status_of(pool: &SqlitePool, id: &str) -> String {
        store::get(pool, id).await.unwrap().unwrap().export_status
    }

    /// An exported meeting whose recording was moved into `<root>/<meeting>/raw`,
    /// with the meetings folder on a "drive" (`<tmp>/Drive`). Returns the
    /// written folders and the recording folder the app had for it.
    async fn exported_on_a_drive(
        pool: &SqlitePool,
        tmp: &Path,
        id: &str,
        title: &str,
    ) -> (Written, String) {
        exported_on_a_drive_with(pool, tmp, id, title, true).await
    }

    /// As [`exported_on_a_drive`], with "Export metadata" (`meeting.json`)
    /// on or off.
    async fn exported_on_a_drive_with(
        pool: &SqlitePool,
        tmp: &Path,
        id: &str,
        title: &str,
        metadata: bool,
    ) -> (Written, String) {
        let root = tmp.join("Drive").join("Meetings");
        std::fs::create_dir_all(&root).unwrap();
        let working = tmp.join("working");
        let recording = working.join(id);
        std::fs::create_dir_all(&recording).unwrap();
        std::fs::write(recording.join("audio.mp4"), b"audio").unwrap();
        insert_meeting(
            pool,
            id,
            title,
            "2026-12-03T14:35:00+00:00",
            Some(recording.to_string_lossy().as_ref()),
        )
        .await;
        insert_segment(pool, id, 1, "Hello there", Some(0.0), Some(1800.0)).await;
        let mut settings = settings_for(&root);
        settings.export_metadata = metadata;
        let written = exported(export_core(pool, &settings, Some(&working), id).await);
        let folder = written.raw_dir.to_string_lossy().to_string();
        (written, folder)
    }

    /// Exported with "Export metadata" off (no `meeting.json`), then deleted
    /// while the drive was unplugged, and the drive plugged back.
    async fn pending_without_metadata(pool: &SqlitePool, tmp: &Path, id: &str) -> Written {
        let (written, folder) = exported_on_a_drive_with(pool, tmp, id, "Standup", false).await;
        assert!(!written.raw_dir.join("meeting.json").exists());
        assert!(!written.meeting_dir.join("meeting.json").exists());
        let root = tmp.join("Drive").join("Meetings");
        unplug(tmp);
        delete_row(pool, id).await;
        let deleted = record_deleted(
            pool,
            id,
            Some(folder),
            Some(tmp.join("working")),
            &settings_for(&root),
            trash_must_not_run,
        )
        .await;
        assert!(deleted.pending);
        plug_back(tmp);
        written
    }

    #[tokio::test]
    async fn a_pending_delete_with_no_meeting_json_trashes_the_folder_the_index_names() {
        // Final review 2, SF-1: "Export metadata" off writes no meeting.json;
        // the index and the live meetings decide instead.
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let written = pending_without_metadata(&pool, tmp.path(), "m1").await;
        let root = tmp.path().join("Drive").join("Meetings");
        let report = finish_pending(&pool, &settings_for(&root), false, trash_into_list).await;
        assert!(was_trashed(&written.meeting_dir));
        assert!(!written.meeting_dir.exists());
        assert_eq!(index_lines(&root).last().unwrap()["deleted"], true);
        assert_eq!(status_of(&pool, "m1").await, store::STATUS_NONE);
        assert_eq!(
            report,
            deletes::Report {
                finished: 1,
                notices: vec![]
            }
        );
    }

    #[tokio::test]
    async fn a_pending_delete_with_no_meeting_json_leaves_a_folder_the_index_gives_to_another() {
        // SF-1 variant: the index's last line for the folder is another
        // meeting's (one no longer in the app, so not "live").
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let written = pending_without_metadata(&pool, tmp.path(), "m1").await;
        let root = tmp.path().join("Drive").join("Meetings");
        let line = store::get(&pool, "m1")
            .await
            .unwrap()
            .unwrap()
            .export_index_line
            .unwrap()
            .replace("\"m1\"", "\"m2\"");
        writer::append_index(&root, &serde_json::from_str(&line).unwrap()).unwrap();

        let report = finish_pending(&pool, &settings_for(&root), false, trash_must_not_run).await;
        assert!(written.meeting_dir.is_dir(), "left in place");
        assert_eq!(
            report.notices,
            vec![deletes::Notice::FolderLeft {
                folder: written.meeting_dir.clone(),
                why: deletes::LEFT_INDEX_OTHER
            }],
            "the user is told once"
        );
        assert_eq!(status_of(&pool, "m1").await, store::STATUS_NONE, "ended");
        let again = finish_pending(&pool, &settings_for(&root), false, trash_must_not_run).await;
        assert_eq!(again, deletes::Report::default(), "not told twice");
    }

    #[tokio::test]
    async fn a_pending_delete_with_no_meeting_json_and_no_index_line_for_it_is_left() {
        // SF-1: with no meeting.json, the index must positively name it.
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let written = pending_without_metadata(&pool, tmp.path(), "m1").await;
        let root = tmp.path().join("Drive").join("Meetings");
        // The index lists the meeting, but not under that folder any more.
        let line = store::get(&pool, "m1")
            .await
            .unwrap()
            .unwrap()
            .export_index_line
            .unwrap();
        let mut moved: Value = serde_json::from_str(&line).unwrap();
        moved["paths"]["dir"] = Value::String("Elsewhere".to_string());
        std::fs::write(
            root.join(INDEX_FILE),
            format!("{}\n", serde_json::to_string(&moved).unwrap()),
        )
        .unwrap();
        let report = finish_pending(&pool, &settings_for(&root), false, trash_must_not_run).await;
        assert!(written.meeting_dir.is_dir());
        assert_eq!(
            report.notices,
            vec![deletes::Notice::FolderLeft {
                folder: written.meeting_dir.clone(),
                why: deletes::LEFT_UNCONFIRMED
            }]
        );
    }

    #[test]
    fn the_folder_left_notice_follows_the_folder_not_removed_notice() {
        let (title, body) = retry_notice(&deletes::Notice::FolderLeft {
            folder: PathBuf::from("/x/Meeting"),
            why: deletes::LEFT_IN_USE,
        });
        assert_eq!(title, FOLDER_NOT_REMOVED);
        assert!(
            body.starts_with("The meeting was deleted, but its folder"),
            "{}",
            body
        );
        assert!(body.ends_with(": /x/Meeting"), "{}", body);
    }

    fn unplug(tmp: &Path) {
        std::fs::rename(tmp.join("Drive"), tmp.join("Unplugged")).unwrap();
    }

    fn plug_back(tmp: &Path) {
        std::fs::rename(tmp.join("Unplugged"), tmp.join("Drive")).unwrap();
    }

    #[tokio::test]
    async fn a_delete_with_the_folder_unavailable_is_pending_then_finished_when_it_is_back() {
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let (written, folder) = exported_on_a_drive(&pool, tmp.path(), "m1", "Secret title").await;
        let root = tmp.path().join("Drive").join("Meetings");
        let settings = settings_for(&root);
        unplug(tmp.path());
        delete_row(&pool, "m1").await;

        // Not taken as moved to the Trash; pending; the user is told.
        let deleted = record_deleted(
            &pool,
            "m1",
            Some(folder),
            Some(tmp.path().join("working")),
            &settings,
            trash_must_not_run,
        )
        .await;
        assert_eq!(
            deleted,
            Deleted {
                not_trashed: None,
                pending: true,
                index_failed: None
            }
        );
        assert_eq!(
            status_of(&pool, "m1").await,
            store::STATUS_DELETE_PENDING_FOLDER
        );
        assert!(!root.exists(), "nothing is created while it is unplugged");

        // While still unplugged the retry does nothing and stays pending.
        assert_eq!(
            finish_pending(&pool, &settings, true, trash_must_not_run)
                .await
                .finished,
            0
        );
        assert_eq!(
            status_of(&pool, "m1").await,
            store::STATUS_DELETE_PENDING_FOLDER
        );

        // The drive is back: the line is written and the folder trashed.
        plug_back(tmp.path());
        assert_eq!(
            finish_pending(&pool, &settings, false, trash_into_list)
                .await
                .finished,
            1
        );
        let lines = index_lines(&root);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1]["id"], "m1");
        assert_eq!(lines[1]["deleted"], true);
        assert!(was_trashed(&written.meeting_dir));
        assert!(!written.meeting_dir.exists());
        assert_eq!(status_of(&pool, "m1").await, store::STATUS_NONE);

        // Twice: nothing more happens.
        for all in [false, true] {
            assert_eq!(
                finish_pending(&pool, &settings, all, trash_must_not_run)
                    .await
                    .finished,
                0
            );
        }
        assert_eq!(index_lines(&root).len(), 2);
    }

    // ---- Final review 2, SF-2: only an unavailable folder is retried ----

    fn read_only(path: &Path) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o444)).unwrap();
    }

    /// A delete made pending while the drive was unplugged; the drive is back.
    async fn pending_on_a_drive(pool: &SqlitePool, tmp: &Path, id: &str) -> Written {
        let (written, folder) = exported_on_a_drive(pool, tmp, id, "Standup").await;
        let root = tmp.join("Drive").join("Meetings");
        unplug(tmp);
        delete_row(pool, id).await;
        let deleted = record_deleted(
            pool,
            id,
            Some(folder),
            Some(tmp.join("working")),
            &settings_for(&root),
            trash_must_not_run,
        )
        .await;
        assert!(deleted.pending);
        plug_back(tmp);
        written
    }

    #[tokio::test]
    async fn a_trash_refusal_on_retry_is_told_once_and_ends_the_delete() {
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let written = pending_on_a_drive(&pool, tmp.path(), "m1").await;
        let settings = settings_for(&tmp.path().join("Drive").join("Meetings"));

        let report = finish_pending(&pool, &settings, false, trash_fails).await;
        assert_eq!(
            report.notices,
            vec![deletes::Notice::TrashFailed {
                folder: written.meeting_dir.clone(),
                kind: "system error 1".to_string()
            }]
        );
        assert_eq!(status_of(&pool, "m1").await, store::STATUS_NONE);
        let meta = store::get(&pool, "m1").await.unwrap().unwrap();
        assert_eq!(
            meta.export_error.as_deref(),
            Some("system error 1"),
            "recorded"
        );
        assert!(written.meeting_dir.is_dir());

        // Later passes try nothing and tell nothing.
        for all in [false, false, true] {
            let again = finish_pending(&pool, &settings, all, trash_must_not_run).await;
            assert!(again.notices.is_empty());
            assert_eq!(again.finished, 0);
        }
    }

    #[tokio::test]
    async fn a_read_only_index_on_retry_is_told_once_and_ends_the_delete() {
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let written = pending_on_a_drive(&pool, tmp.path(), "m1").await;
        let root = tmp.path().join("Drive").join("Meetings");
        read_only(&root.join(INDEX_FILE));

        let report = finish_pending(&pool, &settings_for(&root), false, trash_into_list).await;
        assert_eq!(report.notices.len(), 1, "{:?}", report.notices);
        assert!(matches!(
            &report.notices[0],
            deletes::Notice::IndexNotUpdated { kind } if !kind.contains('/')
        ));
        assert!(
            was_trashed(&written.meeting_dir),
            "the folder is still done"
        );
        assert_eq!(status_of(&pool, "m1").await, store::STATUS_NONE);
        let again = finish_pending(&pool, &settings_for(&root), false, trash_must_not_run).await;
        assert_eq!(again, deletes::Report::default());
    }

    #[tokio::test]
    async fn an_unreadable_stored_index_line_on_retry_is_told_once_and_ends_the_delete() {
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        pending_on_a_drive(&pool, tmp.path(), "m1").await;
        let root = tmp.path().join("Drive").join("Meetings");
        sqlx::query(
            "UPDATE fork_meeting_meta SET export_index_line = 'not json' WHERE meeting_id = 'm1'",
        )
        .execute(&pool)
        .await
        .unwrap();
        let report = finish_pending(&pool, &settings_for(&root), false, trash_must_not_run).await;
        assert_eq!(report.notices.len(), 1, "{:?}", report.notices);
        assert!(matches!(
            &report.notices[0],
            deletes::Notice::IndexNotUpdated { .. }
        ));
        assert_eq!(status_of(&pool, "m1").await, store::STATUS_NONE);
        let again = finish_pending(&pool, &settings_for(&root), false, trash_must_not_run).await;
        assert_eq!(again, deletes::Report::default());
    }

    #[tokio::test]
    async fn a_read_only_index_at_delete_is_told_and_not_pending() {
        let pool = pool().await;
        let root = tempfile::tempdir().unwrap();
        meeting(&pool, "m1", "Weekly sync").await;
        exported(export_core(&pool, &settings_for(root.path()), None, "m1").await);
        read_only(&root.path().join(INDEX_FILE));
        delete_row(&pool, "m1").await;
        let deleted = record_deleted(
            &pool,
            "m1",
            None,
            None,
            &settings_for(root.path()),
            trash_works,
        )
        .await;
        assert!(
            !deleted.pending,
            "the meetings folder is there: not pending"
        );
        let kind = deleted.index_failed.expect("the user is told");
        assert!(!kind.contains('/'), "{}", kind);
        assert_eq!(status_of(&pool, "m1").await, store::STATUS_NONE);
        let meta = store::get(&pool, "m1").await.unwrap().unwrap();
        assert_eq!(
            meta.export_error.as_deref(),
            Some(kind.as_str()),
            "recorded"
        );
        let again =
            finish_pending(&pool, &settings_for(root.path()), false, trash_must_not_run).await;
        assert_eq!(again, deletes::Report::default());
    }

    #[tokio::test]
    async fn a_launch_pass_line_that_fails_is_not_made_pending() {
        // P-16 rows: a failure is logged for this launch, never retried
        // every 30 seconds.
        let pool = pool().await;
        let root = tempfile::tempdir().unwrap();
        meeting(&pool, "m1", "Weekly sync").await;
        exported(export_core(&pool, &settings_for(root.path()), None, "m1").await);
        delete_row(&pool, "m1").await;
        store::mark_deleted(&pool, "m1").await.unwrap();
        read_only(&root.path().join(INDEX_FILE));
        let settings = settings_for(root.path());
        let report = finish_pending(&pool, &settings, true, trash_must_not_run).await;
        assert_eq!(report, deletes::Report::default(), "nothing to tell");
        assert_eq!(status_of(&pool, "m1").await, store::STATUS_NONE);
    }

    #[tokio::test]
    async fn with_the_drive_unplugged_a_pending_delete_tells_nothing_more() {
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let written = pending_on_a_drive(&pool, tmp.path(), "m1").await;
        let settings = settings_for(&tmp.path().join("Drive").join("Meetings"));
        unplug(tmp.path());
        for all in [true, false, false] {
            let report = finish_pending(&pool, &settings, all, trash_must_not_run).await;
            assert_eq!(report, deletes::Report::default());
            assert_eq!(
                status_of(&pool, "m1").await,
                store::STATUS_DELETE_PENDING_FOLDER
            );
        }
        plug_back(tmp.path());
        let report = finish_pending(&pool, &settings, false, trash_into_list).await;
        assert_eq!(report.finished, 1);
        assert!(report.notices.is_empty());
        assert!(was_trashed(&written.meeting_dir));
    }

    #[tokio::test]
    async fn a_meetings_folder_change_while_a_delete_is_pending_is_told_once_and_ends_it() {
        // Final review 2, N-A: the retry looks only in the current meetings
        // folder; the earlier one is never touched.
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let written = pending_on_a_drive(&pool, tmp.path(), "m1").await;
        let old_root = tmp.path().join("Drive").join("Meetings");
        let new_root = tmp.path().join("New Meetings");
        std::fs::create_dir_all(&new_root).unwrap();
        for with_index in [false, true] {
            if with_index {
                // Another meeting's index there: it still does not list m1.
                std::fs::write(new_root.join(INDEX_FILE), "{\"id\":\"other\"}\n").unwrap();
            }
            let report =
                finish_pending(&pool, &settings_for(&new_root), false, trash_must_not_run).await;
            if !with_index {
                assert_eq!(report.notices, vec![deletes::Notice::FolderChanged]);
                assert_eq!(report.finished, 1);
            } else {
                assert_eq!(report, deletes::Report::default(), "told once");
            }
        }
        assert_eq!(status_of(&pool, "m1").await, store::STATUS_NONE);
        assert!(
            written.meeting_dir.is_dir(),
            "the earlier folder is untouched"
        );
        assert_eq!(index_lines(&old_root).len(), 1);
        assert_eq!(index_lines(&new_root).len(), 1, "nothing written there");
        let (title, body) = retry_notice(&deletes::Notice::FolderChanged);
        assert_eq!(title, FOLDER_NOT_REMOVED);
        assert!(body.contains("earlier meetings folder"), "{}", body);
        assert!(!body.contains('/'), "{}", body);
    }

    #[tokio::test]
    async fn a_pending_folder_that_resolves_outside_the_meetings_folder_is_never_trashed() {
        // Final review 2, N-C: symlinks are resolved before the check.
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let written = pending_on_a_drive(&pool, tmp.path(), "m1").await;
        let root = tmp.path().join("Drive").join("Meetings");
        let outside = tmp.path().join("Outside");
        std::fs::rename(&written.meeting_dir, &outside).unwrap();
        std::os::unix::fs::symlink(&outside, &written.meeting_dir).unwrap();

        let report = finish_pending(&pool, &settings_for(&root), false, trash_must_not_run).await;
        assert_eq!(
            report.notices,
            vec![deletes::Notice::FolderLeft {
                folder: written.meeting_dir.clone(),
                why: deletes::LEFT_OUTSIDE
            }]
        );
        assert!(
            outside.join("raw").join("meeting.json").exists(),
            "untouched"
        );
        assert_eq!(status_of(&pool, "m1").await, store::STATUS_NONE);
    }

    #[test]
    fn the_retry_notices_give_their_true_reason() {
        let (title, body) = retry_notice(&deletes::Notice::TrashFailed {
            folder: PathBuf::from("/x/Meeting"),
            kind: "system error 1".to_string(),
        });
        assert_eq!(title, FOLDER_NOT_REMOVED);
        assert_eq!(body, folder_not_trashed_message(Path::new("/x/Meeting")));
        let (title, body) = retry_notice(&deletes::Notice::IndexNotUpdated {
            kind: "permission denied".to_string(),
        });
        assert_eq!(title, INDEX_NOT_UPDATED);
        assert!(body.contains("permission denied"), "{}", body);
        assert!(!body.contains("not available"), "{}", body);
        assert!(!body.contains('/'), "{}", body);
    }

    #[test]
    fn the_delete_notice_names_no_meeting() {
        let event = serde_json::to_string(&delete_pending_event("m1")).unwrap();
        assert!(event.contains("\"status\":\"delete_pending\""), "{}", event);
        assert!(event.contains("\"path\":null"), "{}", event);
        assert!(!event.contains('/'), "{}", event);
        assert!(DELETE_PENDING_NOTICE.contains("deleted from Notewright"));
        assert!(DELETE_PENDING_NOTICE.contains("meetings folder is not available"));
        assert!(DELETE_PENDING_NOTICE.contains("when the folder is back"));
    }

    #[tokio::test]
    async fn a_pending_delete_never_trashes_a_folder_a_live_meeting_uses() {
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let (written, folder) = exported_on_a_drive(&pool, tmp.path(), "m1", "Standup").await;
        let root = tmp.path().join("Drive").join("Meetings");
        let settings = settings_for(&root);
        unplug(tmp.path());
        delete_row(&pool, "m1").await;
        let working = Some(tmp.path().join("working"));
        let deleted = record_deleted(
            &pool,
            "m1",
            Some(folder),
            working,
            &settings,
            trash_must_not_run,
        )
        .await;
        assert!(deleted.pending);
        plug_back(tmp.path());

        // Another meeting now has that folder as its export folder.
        meeting(&pool, "m2", "Standup").await;
        let line = store::get(&pool, "m1")
            .await
            .unwrap()
            .unwrap()
            .export_index_line
            .unwrap()
            .replace("\"m1\"", "\"m2\"");
        store::set_exported(&pool, "m2", &written.base_name, &line)
            .await
            .unwrap();

        let report = finish_pending(&pool, &settings, false, trash_must_not_run).await;
        assert_eq!(report.finished, 1);
        assert_eq!(
            report.notices,
            vec![deletes::Notice::FolderLeft {
                folder: written.meeting_dir.clone(),
                why: deletes::LEFT_IN_USE
            }],
            "the user is told once"
        );
        assert!(written.meeting_dir.is_dir(), "left alone");
        let lines = index_lines(&root);
        assert_eq!(lines.last().unwrap()["id"], "m1");
        assert_eq!(lines.last().unwrap()["deleted"], true);
        assert_eq!(status_of(&pool, "m1").await, store::STATUS_NONE);
    }

    #[tokio::test]
    async fn a_pending_delete_never_trashes_a_folder_holding_another_meeting() {
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let (written, folder) = exported_on_a_drive(&pool, tmp.path(), "m1", "Standup").await;
        let root = tmp.path().join("Drive").join("Meetings");
        let settings = settings_for(&root);
        unplug(tmp.path());
        delete_row(&pool, "m1").await;
        let working = Some(tmp.path().join("working"));
        record_deleted(
            &pool,
            "m1",
            Some(folder),
            working,
            &settings,
            trash_must_not_run,
        )
        .await;
        plug_back(tmp.path());
        // The folder now holds another meeting's files.
        let json = written.raw_dir.join("meeting.json");
        let text = std::fs::read_to_string(&json).unwrap();
        std::fs::write(&json, text.replace("\"m1\"", "\"other\"")).unwrap();

        let report = finish_pending(&pool, &settings, false, trash_must_not_run).await;
        assert!(written.meeting_dir.is_dir());
        assert_eq!(index_lines(&root).last().unwrap()["deleted"], true);
        assert_eq!(
            report.notices,
            vec![deletes::Notice::FolderLeft {
                folder: written.meeting_dir.clone(),
                why: deletes::LEFT_OTHER_MEETING
            }]
        );
        assert_eq!(status_of(&pool, "m1").await, store::STATUS_NONE);
    }

    #[tokio::test]
    async fn a_meeting_imported_again_is_neither_marked_nor_trashed() {
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let (written, folder) = exported_on_a_drive(&pool, tmp.path(), "m1", "Standup").await;
        let root = tmp.path().join("Drive").join("Meetings");
        let settings = settings_for(&root);
        unplug(tmp.path());
        delete_row(&pool, "m1").await;
        let working = Some(tmp.path().join("working"));
        record_deleted(
            &pool,
            "m1",
            Some(folder),
            working,
            &settings,
            trash_must_not_run,
        )
        .await;
        plug_back(tmp.path());
        meeting(&pool, "m1", "Standup").await;

        let report = finish_pending(&pool, &settings, true, trash_must_not_run).await;
        assert_eq!(report.finished, 0, "N-D: not counted as finished");
        assert_eq!(
            report.notices,
            vec![deletes::Notice::FolderLeft {
                folder: written.meeting_dir.clone(),
                why: deletes::LEFT_BACK
            }],
            "the folder is left in place: told once"
        );
        assert!(written.meeting_dir.is_dir());
        assert_eq!(index_lines(&root).len(), 1, "no deleted line");
        assert_eq!(status_of(&pool, "m1").await, store::STATUS_NONE);
    }

    #[tokio::test]
    async fn an_older_layout_folder_is_left_but_the_line_is_written() {
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Drive").join("Meetings");
        std::fs::create_dir_all(&root).unwrap();
        // Recorded by an older version: its folder is outside both the
        // working folder and the meetings folder, and is copied, not moved.
        let old = tmp
            .path()
            .join("Movies")
            .join("Notewright")
            .join("Meeting 1");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("audio.mp4"), b"audio").unwrap();
        insert_meeting(
            &pool,
            "m1",
            "Weekly sync",
            "2026-12-03T14:35:00+00:00",
            Some(old.to_string_lossy().as_ref()),
        )
        .await;
        insert_segment(&pool, "m1", 1, "Hello", Some(0.0), Some(10.0)).await;
        let settings = settings_for(&root);
        let working = tmp.path().join("working");
        let written = exported(export_core(&pool, &settings, Some(&working), "m1").await);
        unplug(tmp.path());
        delete_row(&pool, "m1").await;
        let deleted = record_deleted(
            &pool,
            "m1",
            Some(old.to_string_lossy().to_string()),
            Some(working),
            &settings,
            trash_must_not_run,
        )
        .await;
        assert!(deleted.pending);
        assert_eq!(status_of(&pool, "m1").await, store::STATUS_DELETE_PENDING);
        plug_back(tmp.path());

        assert_eq!(
            finish_pending(&pool, &settings, false, trash_must_not_run)
                .await
                .finished,
            1
        );
        assert_eq!(index_lines(&root).last().unwrap()["deleted"], true);
        assert!(old.is_dir(), "older versions' folders are left alone");
        assert!(written.meeting_dir.is_dir(), "as a normal delete leaves it");
    }

    #[tokio::test]
    async fn a_pending_delete_is_finished_with_exporting_switched_off() {
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let (written, folder) = exported_on_a_drive(&pool, tmp.path(), "m1", "Standup").await;
        let root = tmp.path().join("Drive").join("Meetings");
        let mut off = settings_for(&root);
        off.enabled = false;
        unplug(tmp.path());
        delete_row(&pool, "m1").await;
        let working = Some(tmp.path().join("working"));
        let deleted =
            record_deleted(&pool, "m1", Some(folder), working, &off, trash_must_not_run).await;
        assert!(deleted.pending);
        plug_back(tmp.path());
        assert_eq!(
            finish_pending(&pool, &off, false, trash_into_list)
                .await
                .finished,
            1
        );
        assert_eq!(index_lines(&root).last().unwrap()["deleted"], true);
        assert!(was_trashed(&written.meeting_dir));
    }

    #[tokio::test]
    async fn a_folder_with_no_index_gets_none() {
        // N4: the meetings folder was changed after the export.
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let first = tmp.path().join("First");
        let now = tmp.path().join("Now");
        std::fs::create_dir_all(&now).unwrap();
        meeting(&pool, "m1", "Weekly sync").await;
        exported(export_core(&pool, &settings_for(&first), None, "m1").await);
        delete_row(&pool, "m1").await;
        let deleted =
            record_deleted(&pool, "m1", None, None, &settings_for(&now), trash_works).await;
        assert_eq!(deleted, Deleted::default());
        assert!(!now.join(INDEX_FILE).exists());
        assert_eq!(
            finish_pending(&pool, &settings_for(&now), true, trash_must_not_run)
                .await
                .finished,
            0
        );
        assert!(!now.join(INDEX_FILE).exists());
        assert_eq!(
            index_lines(&first).len(),
            1,
            "the old folder is not touched"
        );
    }

    #[tokio::test]
    async fn a_never_exported_meeting_leaves_nothing_pending() {
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Drive").join("Meetings");
        meeting(&pool, "m1", "Weekly sync").await;
        store::schedule_if_new(&pool, "m1").await.unwrap();
        delete_row(&pool, "m1").await;
        let deleted =
            record_deleted(&pool, "m1", None, None, &settings_for(&root), trash_works).await;
        assert_eq!(deleted, Deleted::default());
        assert_eq!(status_of(&pool, "m1").await, store::STATUS_NONE);
        std::fs::create_dir_all(&root).unwrap();
        assert_eq!(
            finish_pending(&pool, &settings_for(&root), true, trash_must_not_run)
                .await
                .finished,
            0
        );
        assert!(!root.join(INDEX_FILE).exists());
    }

    /// One pass of [`deletes::finish_pending`], with its own export lock.
    async fn finish_pending(
        pool: &SqlitePool,
        settings: &ExportSettings,
        all: bool,
        trash: deletes::Trash,
    ) -> deletes::Report {
        let lock = tokio::sync::Mutex::new(());
        deletes::finish_pending(pool, settings, all, trash, &lock).await
    }

    // ---- P-16: the launch pass, made cheap (final review 2, SF-3) ----

    #[tokio::test]
    async fn the_launch_pass_reads_the_index_once_for_any_number_of_deleted_meetings() {
        let pool = pool().await;
        let root = tempfile::tempdir().unwrap();
        let settings = settings_for(root.path());
        // Nothing owed: the database answers, and no file is read.
        assert_eq!(
            finish_pending(&pool, &settings, true, trash_must_not_run).await,
            deletes::Report::default()
        );
        assert_eq!(deletes::index_reads(root.path()), 0);

        // 50 meetings deleted by an earlier version that wrote no line.
        for n in 0..50 {
            let id = format!("m{}", n);
            meeting(&pool, &id, &format!("Meeting {}", n)).await;
            exported(export_core(&pool, &settings, None, &id).await);
            delete_row(&pool, &id).await;
            store::mark_deleted(&pool, &id).await.unwrap();
        }
        assert_eq!(index_lines(root.path()).len(), 50);
        let before = deletes::index_reads(root.path());
        finish_pending(&pool, &settings, true, trash_must_not_run).await;
        assert_eq!(
            deletes::index_reads(root.path()) - before,
            1,
            "one read per pass"
        );
        let lines = index_lines(root.path());
        assert_eq!(lines.len(), 100);
        assert!(lines[50..].iter().all(|l| l["deleted"] == true));

        // Again: still one read, nothing more written.
        finish_pending(&pool, &settings, true, trash_must_not_run).await;
        assert_eq!(deletes::index_reads(root.path()) - before, 2);
        assert_eq!(index_lines(root.path()).len(), 100);

        // The 30-second pass never reads it: none of these is pending.
        finish_pending(&pool, &settings, false, trash_must_not_run).await;
        assert_eq!(deletes::index_reads(root.path()) - before, 2);
    }

    #[tokio::test]
    async fn the_launch_pass_never_marks_a_meeting_that_exists() {
        let pool = pool().await;
        let root = tempfile::tempdir().unwrap();
        let settings = settings_for(root.path());
        for id in ["live", "gone", "back"] {
            meeting(&pool, id, "Weekly sync").await;
            exported(export_core(&pool, &settings, None, id).await);
        }
        delete_row(&pool, "gone").await;
        store::mark_deleted(&pool, "gone").await.unwrap();
        // Marked deleted, but the meeting is in the app (imported again).
        store::mark_deleted(&pool, "back").await.unwrap();

        finish_pending(&pool, &settings, true, trash_must_not_run).await;
        let lines = index_lines(root.path());
        let last = |id: &str| lines.iter().rev().find(|l| l["id"] == id).unwrap().clone();
        assert_eq!(last("gone")["deleted"], true);
        assert!(
            last("live").get("deleted").is_none(),
            "a live meeting is never marked"
        );
        assert!(
            last("back").get("deleted").is_none(),
            "nor one that exists again"
        );
        assert_eq!(lines.len(), 4);
    }

    #[tokio::test]
    async fn with_the_drive_unplugged_a_pass_reads_no_index() {
        let pool = pool().await;
        let tmp = tempfile::tempdir().unwrap();
        pending_on_a_drive(&pool, tmp.path(), "m1").await;
        let root = tmp.path().join("Drive").join("Meetings");
        unplug(tmp.path());
        let before = deletes::index_reads(&root);
        for all in [true, false] {
            finish_pending(&pool, &settings_for(&root), all, trash_must_not_run).await;
        }
        assert_eq!(deletes::index_reads(&root), before);
    }

    #[tokio::test]
    async fn an_older_unwritten_deleted_line_is_written_at_launch() {
        // P-14: a meeting deleted by an earlier version with no line written.
        let pool = pool().await;
        let root = tempfile::tempdir().unwrap();
        meeting(&pool, "m1", "Weekly sync").await;
        exported(export_core(&pool, &settings_for(root.path()), None, "m1").await);
        delete_row(&pool, "m1").await;
        store::mark_deleted(&pool, "m1").await.unwrap();
        let settings = settings_for(root.path());
        assert_eq!(
            finish_pending(&pool, &settings, false, trash_must_not_run)
                .await
                .finished,
            0,
            "not pending: only the launch pass looks at it"
        );
        assert_eq!(index_lines(root.path()).len(), 1);
        finish_pending(&pool, &settings, true, trash_must_not_run).await;
        let lines = index_lines(root.path());
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1]["deleted"], true);
        finish_pending(&pool, &settings, true, trash_must_not_run).await;
        assert_eq!(index_lines(root.path()).len(), 2);
    }

    #[test]
    fn a_missing_folder_on_a_missing_drive_is_not_taken_as_trashed() {
        let tmp = tempfile::tempdir().unwrap();
        let gone = tmp.path().join("Meeting 1");
        assert_eq!(move_to_trash(&gone), Ok(()), "already gone");
        let unplugged = tmp.path().join("Drive").join("Meeting 1");
        let err = move_to_trash(&unplugged).unwrap_err();
        assert!(!err.contains('/'), "{}", err);
        let root = tmp.path().join("Drive");
        assert_eq!(
            deletes::folder_state(&unplugged, &root),
            deletes::FolderState::Unavailable
        );
        assert_eq!(
            deletes::folder_state(&gone, tmp.path()),
            deletes::FolderState::Gone
        );
        assert_eq!(
            deletes::folder_state(tmp.path(), tmp.path()),
            deletes::FolderState::Present
        );
    }

    #[test]
    fn a_pending_delete_only_ever_looks_inside_the_meetings_folder() {
        let line = |dir: &str| format!(r#"{{"id":"m1","paths":{{"dir":"{}"}}}}"#, dir);
        assert_eq!(
            deletes::export_dir(&line("2026/12/031226 1405 Sync")),
            Some(PathBuf::from("2026/12/031226 1405 Sync"))
        );
        for bad in ["../Elsewhere", "/Users/me", "", ".", "a/../../b"] {
            assert_eq!(deletes::export_dir(&line(bad)), None, "{}", bad);
        }
        assert_eq!(deletes::export_dir("not json"), None);
    }

    #[test]
    fn the_queued_log_line_keeps_the_kind_and_no_path() {
        // N2.
        let text = queued_log_line("m1", "permission denied");
        assert!(text.contains("m1") && text.contains("permission denied"));
        assert!(!text.contains('/'));
    }

    #[test]
    fn only_notewrights_own_folders_go_to_the_trash() {
        let working = Path::new("/data/recordings");
        assert_eq!(
            folder_to_trash(Some("/Meetings/031226 1405 Sync/raw"), Some(working)),
            Some(PathBuf::from("/Meetings/031226 1405 Sync"))
        );
        assert_eq!(
            folder_to_trash(Some("/data/recordings/Meeting 1"), Some(working)),
            Some(PathBuf::from("/data/recordings/Meeting 1"))
        );
        assert_eq!(
            folder_to_trash(Some("/data/recordings"), Some(working)),
            None
        );
        assert_eq!(
            folder_to_trash(Some("/Users/me/Movies/Notewright/Meeting 1"), Some(working)),
            None,
            "older versions' folders are left alone"
        );
        assert_eq!(folder_to_trash(Some(" "), Some(working)), None);
        assert_eq!(folder_to_trash(None, Some(working)), None);
    }

    #[tokio::test]
    async fn unavailable_destination_queues_and_delivers_when_it_returns() {
        let pool = pool().await;
        let parent = tempfile::tempdir().unwrap();
        // Like an unplugged drive: neither the folder nor its parent exists.
        let root = parent.path().join("Drive").join("Meetings");
        let settings = settings_for(&root);
        meeting(&pool, "m1", "Weekly sync").await;

        let outcome = export_core(&pool, &settings, None, "m1").await;
        assert!(matches!(outcome, Outcome::Queued(_)), "got {:?}", outcome);
        assert_eq!(
            store::ids_with_status(&pool, &[STATUS_QUEUED])
                .await
                .unwrap(),
            vec!["m1"]
        );
        assert!(
            !parent.path().join("Drive").exists(),
            "must not create phantom folders"
        );

        std::fs::create_dir_all(&root).unwrap();
        let written = exported(export_core(&pool, &settings, None, "m1").await);
        assert!(written.transcript.unwrap().is_file());
        assert!(store::ids_with_status(&pool, &[STATUS_QUEUED])
            .await
            .unwrap()
            .is_empty());
        assert_eq!(index_lines(&root).len(), 1);
    }

    #[tokio::test]
    async fn two_meetings_with_the_same_name_get_separate_folders() {
        let pool = pool().await;
        let root = tempfile::tempdir().unwrap();
        let settings = settings_for(root.path());
        meeting(&pool, "m1", "Standup").await;
        meeting(&pool, "m2", "Standup").await;

        let a = exported(export_core(&pool, &settings, None, "m1").await);
        let b = exported(export_core(&pool, &settings, None, "m2").await);
        assert_ne!(a.meeting_dir, b.meeting_dir);
        assert!(b.base_name.ends_with("(2)"));
        // Re-exporting the first keeps its own folder.
        let again = exported(export_core(&pool, &settings, None, "m1").await);
        assert_eq!(again.meeting_dir, a.meeting_dir);
    }

    #[tokio::test]
    async fn missing_meeting_is_skipped() {
        let pool = pool().await;
        let root = tempfile::tempdir().unwrap();
        let outcome = export_core(&pool, &settings_for(root.path()), None, "gone").await;
        assert!(matches!(outcome, Outcome::Skipped(_)));
        assert!(index_lines(root.path()).is_empty());
    }

    #[test]
    fn deleted_line_keeps_paths_and_adds_the_flag() {
        let line = deleted_line(r#"{"id":"m1","paths":{"dir":"2026-12-03 1435 - A"},"updated":"2026-12-03T15:00:00+00:00"}"#).unwrap();
        assert_eq!(line["deleted"], true);
        assert_eq!(line["id"], "m1");
        assert_eq!(line["paths"]["dir"], "2026-12-03 1435 - A");
        assert_ne!(line["updated"], "2026-12-03T15:00:00+00:00");
        assert_eq!(deleted_line("not json"), None);
    }

    #[test]
    fn rapid_edits_collapse_into_the_last_one() {
        let first = bump_edit_generation("edit-test");
        let second = bump_edit_generation("edit-test");
        assert!(!is_latest_edit("edit-test", first));
        assert!(is_latest_edit("edit-test", second));
        assert!(
            !is_latest_edit("edit-test", second),
            "an edit is only acted on once"
        );
    }

    #[test]
    fn unavailable_notice_is_throttled() {
        let mut last = None;
        let t0 = Instant::now();
        assert!(unavailable_notice_due(&mut last, t0));
        assert!(!unavailable_notice_due(
            &mut last,
            t0 + Duration::from_secs(60)
        ));
        assert!(unavailable_notice_due(
            &mut last,
            t0 + UNAVAILABLE_NOTICE_EVERY
        ));
    }

    #[test]
    fn the_same_failure_is_notified_once_a_minute_per_meeting() {
        let mut last = HashMap::new();
        let t0 = Instant::now();
        assert!(failed_notice_due(&mut last, "m1", "Disk full.", t0));
        // The actions' export a few seconds after the summary's.
        assert!(!failed_notice_due(
            &mut last,
            "m1",
            "Disk full.",
            t0 + Duration::from_secs(5)
        ));
        assert!(failed_notice_due(&mut last, "m2", "Disk full.", t0));
        assert!(failed_notice_due(
            &mut last,
            "m1",
            "Permission denied.",
            t0 + Duration::from_secs(6)
        ));
        assert!(failed_notice_due(
            &mut last,
            "m1",
            "Disk full.",
            t0 + FAILED_NOTICE_REPEAT
        ));
        // Old entries do not pile up.
        assert!(failed_notice_due(
            &mut last,
            "m3",
            "Disk full.",
            t0 + FAILED_NOTICE_REPEAT * 3
        ));
        assert_eq!(last.len(), 1);
    }

    #[tokio::test]
    async fn run_after_command_gets_the_meeting_variables() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("ran.log");
        let written = Written {
            base_name: "2026-12-03 1435 - A".to_string(),
            meeting_dir: dir.path().join("2026-12-03 1435 - A"),
            raw_dir: dir.path().join("2026-12-03 1435 - A").join("raw"),
            summary: None,
            transcript: None,
            metadata: Some(dir.path().join("2026-12-03 1435 - A").join("meeting.json")),
            audio: None,
            notes: None,
            index_line: Value::Null,
        };
        let command = format!(
            "echo \"$MEETING_ID|$MEETING_TITLE|$MEETING_DIR|$MEETING_JSON\" >> '{}'; echo out; echo err >&2; exit 3",
            log.display()
        );
        let (code, stdout, stderr) = run_command(
            &command,
            "m1",
            "Quote \" & $HOME",
            &written,
            Duration::from_secs(10),
        )
        .await
        .unwrap();
        assert_eq!(
            (code, stdout.as_str(), stderr.as_str()),
            (Some(3), "out", "err")
        );
        let line = std::fs::read_to_string(&log).unwrap();
        assert_eq!(
            line.trim(),
            format!(
                "m1|Quote \" & $HOME|{}|{}",
                written.meeting_dir.display(),
                written.metadata.as_ref().unwrap().display()
            )
        );
    }

    #[tokio::test]
    async fn run_after_command_is_stopped_at_the_timeout() {
        let written = Written {
            base_name: String::new(),
            meeting_dir: std::env::temp_dir(),
            raw_dir: std::env::temp_dir(),
            summary: None,
            transcript: None,
            metadata: None,
            audio: None,
            notes: None,
            index_line: Value::Null,
        };
        let result = run_command("sleep 30", "m1", "A", &written, Duration::from_millis(200)).await;
        assert!(result.unwrap_err().contains("stopped after"));
    }
}
