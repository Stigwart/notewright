//! FORK: the queue that writes each recording's final transcript.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tokio::sync::Notify;

use super::compare::{compare, Line};
use super::store::{self, Job};
use crate::fork::export::document::MeetingDoc;
use crate::fork::export::gather;
use crate::state::AppState;

/// Frontend event: a meeting's final-transcript state changed.
pub const EVENT: &str = "fork-final-transcript";
/// The quick transcript, kept beside the audio.
pub const QUICK_FILE: &str = "transcript-quick.json";
/// What the final transcript changed.
pub const CHANGES_FILE: &str = "transcript-changes.json";

const IDLE_POLL: Duration = Duration::from_secs(5);
const RECORDING_POLL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Stop {
    /// A recording started: the job goes back in the queue (TR-3).
    Recording,
    /// The user pressed Cancel (TR-9).
    User,
}

struct Active {
    meeting_id: String,
    stop: Option<Stop>,
}

static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);
static WAKE: OnceLock<Notify> = OnceLock::new();

fn wake() -> &'static Notify {
    WAKE.get_or_init(Notify::new)
}

static MOVING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Held while a just-saved recording is being moved into the meetings folder.
/// The queue waits, so a job never reads the audio's old place mid-move.
pub struct FilesMoving;

pub fn files_moving() -> FilesMoving {
    MOVING.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    FilesMoving
}

impl Drop for FilesMoving {
    fn drop(&mut self) {
        MOVING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        wake().notify_one();
    }
}

fn files_are_moving() -> bool {
    MOVING.load(std::sync::atomic::Ordering::SeqCst) > 0
}

fn active() -> std::sync::MutexGuard<'static, Option<Active>> {
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// True while this service is re-transcribing the meeting. The re-transcribe
/// hook stands back then: the service exports and summarises once it is done.
pub fn owns(meeting_id: &str) -> bool {
    active()
        .as_ref()
        .map(|a| a.meeting_id == meeting_id)
        .unwrap_or(false)
}

fn request_stop(meeting_id: &str, stop: Stop) -> bool {
    let mut guard = active();
    match guard.as_mut() {
        Some(a) if a.meeting_id == meeting_id => {
            a.stop.get_or_insert(stop);
            true
        }
        _ => false,
    }
}

fn app_pool<R: Runtime>(app: &AppHandle<R>) -> Option<SqlitePool> {
    app.try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
}

/// What the meeting page shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Status {
    pub meeting_id: String,
    /// waiting | running | done | failed | cancelled
    pub status: String,
    pub error: Option<String>,
    pub quick_model: Option<String>,
    pub final_model: Option<String>,
    pub words_changed: Option<i64>,
    pub changed_percent: Option<f64>,
}

impl From<Job> for Status {
    fn from(job: Job) -> Self {
        let changed_percent = match (job.words_changed, job.words_final) {
            (Some(changed), Some(total)) if total > 0 => {
                Some((changed as f64 * 1000.0 / total as f64).round() / 10.0)
            }
            _ => None,
        };
        Status {
            meeting_id: job.meeting_id,
            status: job.status,
            error: job.error,
            quick_model: job.quick_model,
            final_model: job.final_model,
            words_changed: job.words_changed,
            changed_percent,
        }
    }
}

pub async fn status(pool: &SqlitePool, meeting_id: &str) -> Option<Status> {
    store::get(pool, meeting_id)
        .await
        .ok()
        .flatten()
        .map(Status::from)
}

async fn announce<R: Runtime>(app: &AppHandle<R>, pool: &SqlitePool, meeting_id: &str) {
    if let Some(status) = status(pool, meeting_id).await {
        let _ = app.emit(EVENT, status);
    }
}

/// Whether a recording that was just saved gets a final transcript (TR-8).
fn wanted(enabled: bool, doc: &MeetingDoc) -> Result<(), &'static str> {
    if !enabled {
        return Err("two-pass transcription is switched off");
    }
    if doc.source == "import" {
        return Err("imported audio is transcribed once");
    }
    if doc.duration_seconds.unwrap_or(0.0) < crate::fork::autosummary::MIN_SECONDS {
        return Err("it is shorter than 20 seconds");
    }
    if doc.audio_source.is_none() {
        return Err("it has no audio file");
    }
    Ok(())
}

/// A recording was saved. Returns true if its final transcript is now queued,
/// in which case the summary waits for it.
pub async fn recording_saved<R: Runtime>(app: &AppHandle<R>, meeting_id: &str) -> bool {
    let Some(pool) = app_pool(app) else {
        return false;
    };
    let doc = match gather::load(&pool, meeting_id).await {
        Ok(Some((doc, _))) => doc,
        _ => return false,
    };
    if let Err(reason) = wanted(super::settings::load(app).enabled, &doc) {
        log::info!(
            "Meeting {} keeps its live transcript: {}",
            meeting_id,
            reason
        );
        return false;
    }
    let quick_model = live_model_name(app).await;
    if let Err(e) = store::enqueue(&pool, meeting_id, quick_model.as_deref()).await {
        log::error!(
            "Could not queue the final transcript of meeting {}: {}",
            meeting_id,
            e
        );
        return false;
    }
    announce(app, &pool, meeting_id).await;
    true
}

async fn live_model_name<R: Runtime>(app: &AppHandle<R>) -> Option<String> {
    crate::fork::models::choice::live(app)
        .await
        .map(|resolved| resolved.model.model)
}

fn lines(doc: &MeetingDoc) -> Vec<Line> {
    doc.segments
        .iter()
        .filter(|s| !s.text.trim().is_empty())
        .map(|s| Line {
            start_s: s.start_s,
            end_s: s.end_s,
            speaker: s.speaker.clone(),
            text: s.text.trim().to_string(),
        })
        .collect()
}

#[derive(serde::Serialize, serde::Deserialize)]
struct QuickFile {
    meeting_id: String,
    model: Option<String>,
    saved_at: String,
    lines: Vec<Line>,
}

/// Keeps the quick transcript beside the audio. A job that is run again (after
/// a pause or a retry) reads back what was kept the first time.
fn keep_quick(
    folder: &Path,
    meeting_id: &str,
    model: Option<&str>,
    current: Vec<Line>,
) -> Vec<Line> {
    let path = folder.join(QUICK_FILE);
    if let Some(kept) = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str::<QuickFile>(&text).ok())
        .filter(|kept| kept.meeting_id == meeting_id)
    {
        return kept.lines;
    }
    let file = QuickFile {
        meeting_id: meeting_id.to_string(),
        model: model.map(str::to_string),
        saved_at: chrono::Utc::now().to_rfc3339(),
        lines: current,
    };
    match serde_json::to_string_pretty(&file) {
        Ok(json) => {
            if let Err(e) = std::fs::write(&path, json) {
                log::warn!("Could not keep the quick transcript: {}", e);
            }
        }
        Err(e) => log::warn!("Could not keep the quick transcript: {}", e),
    }
    file.lines
}

fn write_changes(
    folder: &Path,
    meeting_id: &str,
    quick_model: Option<&str>,
    final_model: &str,
    comparison: &super::compare::Comparison,
) {
    let mut value = serde_json::json!({
        "meeting_id": meeting_id,
        "quick_model": quick_model,
        "final_model": final_model,
        "compared_at": chrono::Utc::now().to_rfc3339(),
    });
    if let (Some(map), Ok(serde_json::Value::Object(rest))) =
        (value.as_object_mut(), serde_json::to_value(comparison))
    {
        map.extend(rest);
    }
    match serde_json::to_string_pretty(&value) {
        Ok(json) => {
            if let Err(e) = std::fs::write(folder.join(CHANGES_FILE), json) {
                log::warn!("Could not write the transcript comparison: {}", e);
            }
        }
        Err(e) => log::warn!("Could not write the transcript comparison: {}", e),
    }
}

/// The language setting the live transcript used (Whisper understands "auto"
/// and "auto-translate"; Parakeet detects the language itself; Cohere takes
/// a language or detects it).
fn language(provider: &str) -> Option<String> {
    let preference = crate::get_language_preference_internal().filter(|l| !l.is_empty());
    match provider {
        "parakeet" => None,
        crate::fork::cohere::PROVIDER => crate::fork::cohere::provider::language_hint(preference),
        _ => preference,
    }
}

enum Outcome {
    Done,
    /// A recording started; the job is back in the queue.
    Paused,
    Cancelled,
    Failed(String),
}

async fn transcribe<R: Runtime>(app: &AppHandle<R>, pool: &SqlitePool, job: &Job) -> Outcome {
    let meeting_id = job.meeting_id.as_str();
    let doc = match gather::load(pool, meeting_id).await {
        Ok(Some((doc, _))) => doc,
        Ok(None) => return Outcome::Failed("The meeting no longer exists.".into()),
        Err(e) => return Outcome::Failed(e),
    };
    let Some(folder): Option<PathBuf> = doc.recording_dir.clone() else {
        return Outcome::Failed("The meeting's audio could not be found.".into());
    };
    // CT-12: the chosen model, or the best installed one if it is not downloaded.
    let Some(resolved) = crate::fork::models::choice::after(app).await else {
        return Outcome::Failed("No transcription model is chosen in Settings.".into());
    };
    if let Some(message) =
        crate::fork::models::choice::stand_in_message(&resolved, "after this meeting")
    {
        crate::fork::notices::info(app, "Using another transcription model", message);
    }
    let config = resolved.model;
    let quick = keep_quick(&folder, meeting_id, job.quick_model.as_deref(), lines(&doc));

    let result = crate::audio::retranscription::start_retranscription(
        app.clone(),
        meeting_id.to_string(),
        folder.to_string_lossy().to_string(),
        language(&config.provider),
        Some(config.model.clone()),
        Some(config.provider.clone()),
    )
    .await;

    let stop = active().as_ref().and_then(|a| a.stop);
    if let Err(e) = result {
        return match stop {
            Some(Stop::Recording) => Outcome::Paused,
            Some(Stop::User) => Outcome::Cancelled,
            None => Outcome::Failed(e.to_string()),
        };
    }

    // F5: the same corrections the quick transcript had, before comparing.
    crate::fork::vocabulary::service::transcript_written(app, meeting_id).await;
    let comparison = match gather::load(pool, meeting_id).await {
        Ok(Some((after, _))) => {
            let folder = after.recording_dir.clone().unwrap_or(folder);
            let comparison = compare(&quick, &lines(&after));
            write_changes(
                &folder,
                meeting_id,
                job.quick_model.as_deref(),
                &config.model,
                &comparison,
            );
            Some(comparison)
        }
        _ => None,
    };
    let words = comparison
        .as_ref()
        .map(|c| (c.words_quick, c.words_final, c.words_changed));
    if let Err(e) = store::set_result(pool, meeting_id, &config.model, words).await {
        log::warn!("Could not store the transcript comparison: {}", e);
    }
    Outcome::Done
}

/// Stops the job if a recording starts while it runs: recording comes first.
fn watch_for_recording(meeting_id: String) {
    tauri::async_runtime::spawn(async move {
        while owns(&meeting_id) {
            if crate::audio::recording_commands::is_recording().await {
                if request_stop(&meeting_id, Stop::Recording) {
                    log::info!("A recording started: the final transcript will resume afterwards");
                    crate::audio::retranscription::cancel_retranscription();
                }
                return;
            }
            tokio::time::sleep(RECORDING_POLL).await;
        }
    });
}

/// The final transcript is settled one way or the other: update the meeting's
/// files (this is when "run after export" runs, TR-5) and write the summary.
async fn settle<R: Runtime>(app: &AppHandle<R>, pool: &SqlitePool, meeting_id: &str) {
    announce(app, pool, meeting_id).await;
    crate::fork::export::service::export_now(app, meeting_id, false).await;
    crate::fork::autosummary::meeting_saved(app, meeting_id).await;
}

async fn run<R: Runtime>(app: &AppHandle<R>, pool: &SqlitePool, job: Job) {
    let meeting_id = job.meeting_id.clone();
    if let Err(e) = store::set_status(pool, &meeting_id, store::RUNNING, None).await {
        log::error!("Could not start the final transcript: {}", e);
        return;
    }
    *active() = Some(Active {
        meeting_id: meeting_id.clone(),
        stop: None,
    });
    announce(app, pool, &meeting_id).await;
    watch_for_recording(meeting_id.clone());

    let outcome = transcribe(app, pool, &job).await;
    *active() = None;

    let (status, error) = match &outcome {
        Outcome::Done => (store::DONE, None),
        Outcome::Paused => (store::WAITING, None),
        Outcome::Cancelled => (store::CANCELLED, None),
        Outcome::Failed(e) => (store::FAILED, Some(e.as_str())),
    };
    if let Err(e) = store::set_status(pool, &meeting_id, status, error).await {
        log::error!("Could not record the final transcript's state: {}", e);
    }
    match outcome {
        Outcome::Paused => announce(app, pool, &meeting_id).await,
        Outcome::Done => {
            log::info!("Final transcript written for meeting {}", meeting_id);
            settle(app, pool, &meeting_id).await;
        }
        Outcome::Cancelled => {
            log::info!("Final transcript of meeting {} cancelled", meeting_id);
            settle(app, pool, &meeting_id).await;
        }
        Outcome::Failed(e) => {
            log::error!("Final transcript of meeting {} failed: {}", meeting_id, e);
            settle(app, pool, &meeting_id).await;
        }
    }
}

async fn busy() -> bool {
    files_are_moving()
        || crate::audio::recording_commands::is_recording().await
        || crate::audio::retranscription::is_retranscription_in_progress()
        || crate::audio::import::is_import_in_progress()
        // A voice action is short: the job waits for the microphone to close.
        || crate::fork::voice::capturing()
}

/// Starts the queue. Jobs interrupted by the app closing start again (TR-7).
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(pool) = app_pool(&app) else { return };
        match store::requeue_interrupted(&pool).await {
            Ok(0) => {}
            Ok(n) => log::info!("{} final transcript(s) resume after the last close", n),
            Err(e) => log::warn!("Could not check for unfinished final transcripts: {}", e),
        }
        loop {
            if !busy().await {
                match store::next_waiting(&pool).await {
                    Ok(Some(job)) => {
                        run(&app, &pool, job).await;
                        continue;
                    }
                    Ok(None) => {}
                    Err(e) => log::warn!("Could not read the final-transcript queue: {}", e),
                }
            }
            let _ = tokio::time::timeout(IDLE_POLL, wake().notified()).await;
        }
    });
}

/// The user pressed Cancel: the quick transcript stays and is summarised (TR-4, TR-9).
pub async fn cancel<R: Runtime>(app: &AppHandle<R>, meeting_id: &str) -> Result<(), String> {
    let pool = app_pool(app).ok_or("The database is not ready")?;
    if request_stop(meeting_id, Stop::User) {
        crate::audio::retranscription::cancel_retranscription();
        return Ok(());
    }
    match store::get(&pool, meeting_id).await {
        Ok(Some(job)) if job.status == store::WAITING => {
            store::set_status(&pool, meeting_id, store::CANCELLED, None)
                .await
                .map_err(|e| e.to_string())?;
            let (app, meeting_id) = (app.clone(), meeting_id.to_string());
            tauri::async_runtime::spawn(async move { settle(&app, &pool, &meeting_id).await });
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Tries again after a failure or a cancel.
pub async fn retry<R: Runtime>(app: &AppHandle<R>, meeting_id: &str) -> Result<(), String> {
    let pool = app_pool(app).ok_or("The database is not ready")?;
    match store::get(&pool, meeting_id).await {
        Ok(Some(job)) if job.status == store::FAILED || job.status == store::CANCELLED => {}
        _ => return Ok(()),
    }
    store::enqueue(&pool, meeting_id, None)
        .await
        .map_err(|e| e.to_string())?;
    announce(app, &pool, meeting_id).await;
    wake().notify_one();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork::export::document::test_support::sample_doc;

    fn recording() -> MeetingDoc {
        let mut doc = sample_doc();
        doc.source = "zoom".into();
        doc.duration_seconds = Some(1800.0);
        doc.audio_source = Some(PathBuf::from("/tmp/audio.mp4"));
        doc
    }

    #[test]
    fn recordings_of_twenty_seconds_or_more_get_a_final_transcript() {
        assert_eq!(wanted(true, &recording()), Ok(()));
        let mut short = recording();
        short.duration_seconds = Some(19.0);
        assert!(wanted(true, &short).is_err());
        short.duration_seconds = Some(20.0);
        assert_eq!(wanted(true, &short), Ok(()));
    }

    #[test]
    fn imports_switched_off_and_audio_less_meetings_are_left_alone() {
        assert!(wanted(false, &recording()).is_err());
        let mut import = recording();
        import.source = "import".into();
        assert!(wanted(true, &import).is_err());
        let mut silent = recording();
        silent.audio_source = None;
        assert!(wanted(true, &silent).is_err());
    }

    #[test]
    fn the_quick_transcript_is_kept_once_and_read_back_afterwards() {
        let dir = tempfile::tempdir().unwrap();
        let first = vec![Line {
            start_s: Some(1.0),
            end_s: Some(2.0),
            speaker: "Me".into(),
            text: "quick words".into(),
        }];
        assert_eq!(
            keep_quick(dir.path(), "m1", Some("parakeet"), first.clone()),
            first
        );
        // Run again after the final transcript replaced the lines.
        let later = vec![Line {
            start_s: Some(1.0),
            end_s: Some(2.5),
            speaker: "Me".into(),
            text: "final words".into(),
        }];
        assert_eq!(keep_quick(dir.path(), "m1", None, later.clone()), first);
        // A file left by another meeting is not trusted.
        assert_eq!(keep_quick(dir.path(), "m2", None, later.clone()), later);
    }

    #[test]
    fn the_comparison_file_carries_the_models_and_the_changes() {
        let dir = tempfile::tempdir().unwrap();
        let quick = [Line {
            start_s: Some(0.0),
            end_s: None,
            speaker: "Me".into(),
            text: "note right".into(),
        }];
        let fin = [Line {
            start_s: Some(0.0),
            end_s: None,
            speaker: "Me".into(),
            text: "Notewright".into(),
        }];
        write_changes(
            dir.path(),
            "m1",
            Some("parakeet"),
            "large-v3-turbo",
            &compare(&quick, &fin),
        );
        let value: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.path().join(CHANGES_FILE)).unwrap())
                .unwrap();
        assert_eq!(value["quick_model"], "parakeet");
        assert_eq!(value["final_model"], "large-v3-turbo");
        assert_eq!(value["words_changed"], 2);
        assert_eq!(value["changes"][0]["final"], "Notewright");
    }

    #[test]
    fn only_the_meeting_being_transcribed_can_be_stopped_and_the_first_reason_wins() {
        *active() = Some(Active {
            meeting_id: "m1".into(),
            stop: None,
        });
        assert!(owns("m1"));
        assert!(!owns("m2"));
        assert!(!request_stop("m2", Stop::User));
        assert!(request_stop("m1", Stop::Recording));
        assert!(request_stop("m1", Stop::User));
        assert_eq!(active().as_ref().unwrap().stop, Some(Stop::Recording));
        *active() = None;
        assert!(!owns("m1"));
    }

    #[test]
    fn the_changed_share_is_worked_out_from_the_stored_counts() {
        let job = Job {
            meeting_id: "m1".into(),
            status: store::DONE.into(),
            error: None,
            quick_model: None,
            final_model: None,
            words_quick: Some(100),
            words_final: Some(200),
            words_changed: Some(13),
        };
        assert_eq!(Status::from(job).changed_percent, Some(6.5));
    }

    #[test]
    fn the_queue_waits_while_a_recording_is_being_moved() {
        assert!(!files_are_moving());
        let first = files_moving();
        let second = files_moving();
        assert!(files_are_moving());
        drop(first);
        assert!(files_are_moving());
        drop(second);
        assert!(!files_are_moving());
    }
}
