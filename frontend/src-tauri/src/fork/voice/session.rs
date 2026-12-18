//! FORK: RD-5, RD-7, RD-28 to RD-30 - one voice action at a time: the
//! microphone is opened, the "during the meeting" model shows the words as
//! I speak, the "after the meeting" model rewrites them when I stop, and the
//! actions are picked out into a preview I can edit before saving.
//!
//! The audio lives in memory only and is dropped when the preview is ready
//! (RD-14). Nothing I say is logged.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use once_cell::sync::Lazy;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tokio::sync::{mpsc, Notify};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use super::extract::{self, Draft, Known};
use super::{settings, transcribe, window};
use crate::audio::recording_state::{AudioChunk, DeviceType, RecordingState};
use crate::audio::stream::AudioStream;
use crate::fork::actions::model::{
    is_date, new_action_id, open_status, Action, ACTION_DONE, DUE_TEXT_MAX, OWNER_MAX,
    SOURCE_VOICE, TASK_MAX,
};
use crate::fork::cohere;
use crate::fork::llm::{self, LlmError};
use crate::fork::models::choice::{self, ModelRef};
use crate::fork::people;
use crate::state::AppState;

pub const EVENT: &str = "fork-voice";
pub const EVENT_LEVEL: &str = "fork-voice-level";

pub const IDLE: &str = "idle";
pub const LISTENING: &str = "listening";
pub const FINISHING: &str = "finishing";
pub const PREVIEW: &str = "preview";
pub const FAILED: &str = "failed";

pub const MAIN: &str = "main";
pub const PANEL: &str = "panel";

/// The origin written on an action I spoke.
const ORIGIN_VOICE: &str = "voice";

/// A capture stops by itself after this long.
const MAX_SECONDS: usize = 180;
/// With no sound at all from the microphone after this long, it is not working.
const SILENT_MIC: Duration = Duration::from_secs(4);
/// How often the live words are written again.
const LIVE_EVERY: Duration = Duration::from_millis(700);
/// Live words older than this are kept as they are.
const LIVE_WINDOW_SECONDS: usize = 20;
/// RD-29: how long the final pass waits behind a meeting's transcript.
const BUSY_WAIT: Duration = Duration::from_secs(20);
/// How long the summary model gets to pick out the actions.
const READ_LIMIT: Duration = Duration::from_secs(45);
/// A model a voice action loaded is freed this long after the last one.
const UNLOAD_AFTER: Duration = Duration::from_secs(120);

const NO_MODEL: &str =
    "No transcription model is downloaded. Download one in Settings → Transcription.";
const RECORDING: &str =
    "A meeting is being recorded, so voice actions are off until it stops. You can still type an action.";
const TRANSCRIPT_BUSY: &str =
    "A meeting's transcript is being written with the same model. Speak an action when it has finished, or type one now.";
const NO_MICROPHONE: &str =
    "The microphone could not be opened. Check it in Settings → Devices, and that Notewright is allowed in System Settings → Privacy & Security → Microphone.";
const NOTHING_HEARD: &str =
    "Nothing was heard. Check the microphone in Settings → Devices, then try again.";
const NOT_WRITTEN: &str =
    "No words could be made out. Try again, a little closer to the microphone.";
const LIVE_WORDS_MEETING: &str =
    "A meeting started, so these are the words as first heard, not the accurate rewrite.";
const LIVE_WORDS_BUSY: &str =
    "The accurate model is busy with a meeting's transcript, so these are the words as first heard.";
const LIVE_WORDS_FAILED: &str =
    "The accurate model could not be used, so these are the words as first heard.";
const READ_BY_RULES: &str =
    "The summary model could not be reached, so the built-in rules read this. Check the owner and date of each action.";
const READ_BY_RULES_NO_MODEL: &str =
    "No summary model is chosen, so the built-in rules read this. Check the owner and date of each action.";
const KEPT_WHOLE: &str =
    "No clear action was found, so your words are kept as one action. Edit it or cancel.";
const NOTHING_TO_ADD: &str = "There is nothing to add any more.";
const NO_TEXT: &str =
    "Each action needs some words. Remove the empty one or type what needs doing.";
const NOT_A_DATE: &str = "That is not a date.";
const NOT_SAVED: &str = "The actions could not be saved.";

/// What the dialog or the floating panel shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VoiceState {
    /// Counts up with every voice action, so late events can be told apart.
    pub id: u64,
    /// `idle` | `listening` | `finishing` | `preview` | `failed`
    pub phase: String,
    /// `main` (a dialog in the main window) | `panel` (the floating panel, RD-28)
    pub surface: String,
    /// Started with the shortcut: it stops when the keys are released.
    pub held: bool,
    /// While finishing: `writing` (the final pass) | `reading` (picking out actions)
    pub stage: Option<String>,
    pub text: String,
    /// `true` the accurate model rewrote the words, `false` the live words
    /// are shown (see `note`), `None` one model does both.
    pub final_pass: Option<bool>,
    pub note: Option<String>,
    /// `model` | `rules`
    pub read_by: Option<String>,
    pub drafts: Vec<Draft>,
    pub error: Option<String>,
    /// The shortcut as a Mac shows it, when it is on.
    pub shortcut: Option<String>,
}

impl VoiceState {
    fn idle(id: u64) -> Self {
        Self {
            id,
            phase: IDLE.to_string(),
            surface: MAIN.to_string(),
            held: false,
            stage: None,
            text: String::new(),
            final_pass: None,
            note: None,
            read_by: None,
            drafts: Vec::new(),
            error: None,
            shortcut: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
struct Level {
    id: u64,
    /// 0 to 1.
    level: f32,
}

/// How a voice action was started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The mic button in the main window.
    Button,
    /// The menu-bar menu.
    Menu,
    /// The global shortcut: hold to talk.
    Shortcut,
}

/// The audio so far, as the microphone gives it (mono).
#[derive(Default)]
struct Captured {
    data: Vec<f32>,
    rate: u32,
}

struct Running {
    id: u64,
    stream: AudioStream,
    recording: Arc<RecordingState>,
    captured: Arc<Mutex<Captured>>,
    live_text: Arc<Mutex<String>>,
    listening: Arc<AtomicBool>,
    wake: Arc<Notify>,
    pump: JoinHandle<()>,
    live: JoinHandle<()>,
    live_model: ModelRef,
}

static SEQ: AtomicU64 = AtomicU64::new(0);
static STATE: Lazy<Mutex<VoiceState>> = Lazy::new(|| Mutex::new(VoiceState::idle(0)));
static RUNNING: Lazy<tokio::sync::Mutex<Option<Running>>> =
    Lazy::new(|| tokio::sync::Mutex::new(None));
/// Cancels the work after the capture (final pass, reading) of the current action.
static CANCEL: Lazy<Mutex<CancellationToken>> = Lazy::new(|| Mutex::new(CancellationToken::new()));
/// Cohere models a voice action loaded itself, to free afterwards.
static LOADED_BY_VOICE: Lazy<Mutex<Vec<ModelRef>>> = Lazy::new(|| Mutex::new(Vec::new()));

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn state() -> VoiceState {
    lock(&STATE).clone()
}

/// The microphone is open for a voice action.
pub fn capturing() -> bool {
    lock(&STATE).phase == LISTENING
}

/// A voice action is using, or about to use, the transcription models.
pub fn engines_in_use() -> bool {
    let state = lock(&STATE);
    state.phase == LISTENING
        || (state.phase == FINISHING && state.stage.as_deref() == Some("writing"))
}

fn shortcut_label<R: Runtime>(app: &AppHandle<R>) -> Option<String> {
    let saved = settings::load(app);
    (saved.shortcut_enabled && super::shortcut::registered())
        .then(|| settings::label(&saved.shortcut))
}

/// Changes the state and tells every window.
fn set<R: Runtime>(app: &AppHandle<R>, change: impl FnOnce(&mut VoiceState)) -> VoiceState {
    let snapshot = {
        let mut state = lock(&STATE);
        change(&mut state);
        state.clone()
    };
    let _ = app.emit(EVENT, &snapshot);
    crate::tray::update_tray_menu(app);
    snapshot
}

/// Changes the state only if this voice action is still in one of `phases`.
fn set_if<R: Runtime>(
    app: &AppHandle<R>,
    id: u64,
    phases: &[&str],
    change: impl FnOnce(&mut VoiceState),
) -> bool {
    let snapshot = {
        let mut state = lock(&STATE);
        if state.id != id || !phases.contains(&state.phase.as_str()) {
            return false;
        }
        change(&mut state);
        state.clone()
    };
    let _ = app.emit(EVENT, &snapshot);
    if snapshot.phase != LISTENING && snapshot.phase != FINISHING {
        crate::tray::update_tray_menu(app);
    }
    true
}

fn pool<R: Runtime>(app: &AppHandle<R>) -> Result<sqlx::SqlitePool, String> {
    app.try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
        .ok_or_else(|| "The database is not ready yet.".to_string())
}

fn batch_running() -> bool {
    crate::audio::retranscription::is_retranscription_in_progress()
        || crate::audio::import::is_import_in_progress()
}

fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

fn to_16k(samples: &[f32], rate: u32) -> Vec<f32> {
    if rate == transcribe::RATE as u32 || samples.is_empty() {
        return samples.to_vec();
    }
    crate::audio::audio_processing::resample_audio(samples, rate, transcribe::RATE as u32)
}

/// The microphone chosen in Settings, else the Mac's default one.
fn microphones(preferred: Option<String>) -> Vec<Arc<crate::audio::AudioDevice>> {
    let mut devices = Vec::new();
    if let Some(id) = preferred.filter(|id| !id.trim().is_empty()) {
        if let Ok(device) =
            crate::audio::devices::device_from_id(&id, crate::audio::devices::DeviceType::Input)
        {
            devices.push(Arc::new(device));
        }
    }
    if let Ok(device) = crate::audio::devices::default_input_device() {
        if !devices.iter().any(|d| d.name == device.name) {
            devices.push(Arc::new(device));
        }
    }
    devices
}

fn fail<R: Runtime>(app: &AppHandle<R>, id: u64, surface: &str, message: &str) {
    let shortcut = shortcut_label(app);
    set(app, |state| {
        *state = VoiceState {
            phase: FAILED.to_string(),
            surface: surface.to_string(),
            error: Some(message.to_string()),
            shortcut,
            ..VoiceState::idle(id)
        };
    });
    if surface == PANEL {
        window::show(app, true);
    }
}

/// Remembers a Cohere model this voice action is about to load itself.
async fn note_load(model: &ModelRef) {
    if model.provider != cohere::PROVIDER {
        return;
    }
    let loaded = match cohere::engine::engine() {
        Ok(engine) => engine.is_loaded(&model.model).await,
        Err(_) => return,
    };
    let mut mine = lock(&LOADED_BY_VOICE);
    if !loaded && !mine.contains(model) {
        mine.push(model.clone());
    }
}

/// Frees the models voice actions loaded, once none has run for a while and
/// nothing else is using them.
fn unload_later(id: u64) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(UNLOAD_AFTER).await;
        if SEQ.load(Ordering::SeqCst) != id || engines_in_use() || batch_running() {
            return;
        }
        let models: Vec<ModelRef> = std::mem::take(&mut *lock(&LOADED_BY_VOICE));
        for model in models {
            transcribe::unload(&model).await;
        }
    });
}

/// Opens the microphone and starts showing the words. Problems are shown in
/// the dialog or panel, not returned.
pub async fn start<R: Runtime>(app: &AppHandle<R>, origin: Origin) {
    let guard = crate::audio::common::acquire_engine_lifecycle_lock().await;
    let mut running = RUNNING.lock().await;
    let current = state();
    if current.phase != IDLE {
        // One at a time: bring the open one into view instead.
        if current.surface == PANEL {
            window::show(app, current.phase != LISTENING);
        }
        return;
    }
    let surface = match origin {
        Origin::Button => MAIN,
        _ if window::main_in_front(app) => MAIN,
        _ => PANEL,
    };
    let id = SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    *lock(&CANCEL) = CancellationToken::new();

    if crate::audio::recording_commands::is_recording().await {
        return fail(app, id, surface, RECORDING);
    }
    if let Err(e) = crate::ensure_onnx_runtime_available() {
        log::error!(
            "Voice action: the transcription runtime is not available: {}",
            e
        );
        return fail(app, id, surface, NO_MODEL);
    }
    let Some(live) = choice::live(app).await.map(|resolved| resolved.model) else {
        return fail(app, id, surface, NO_MODEL);
    };
    let after = choice::after(app).await.map(|resolved| resolved.model);
    // RD-29: the built-in engines hold one model each.
    if batch_running()
        && after
            .as_ref()
            .is_some_and(|after| transcribe::same_engine(&live, after))
    {
        return fail(app, id, surface, TRANSCRIPT_BUSY);
    }

    let preferred = crate::audio::recording_preferences::load_recording_preferences(app)
        .await
        .ok()
        .and_then(|prefs| prefs.preferred_mic_device);
    let recording = RecordingState::new();
    let (sender, receiver) = mpsc::unbounded_channel::<AudioChunk>();
    recording.set_audio_sender(sender);
    let _ = recording.start_recording();
    let mut stream = None;
    for device in microphones(preferred) {
        match AudioStream::create(device, recording.clone(), DeviceType::Microphone, None).await {
            Ok(opened) => {
                stream = Some(opened);
                break;
            }
            Err(e) => log::warn!("Voice action: a microphone could not be opened: {}", e),
        }
    }
    let Some(stream) = stream else {
        recording.stop_recording();
        return fail(app, id, surface, NO_MICROPHONE);
    };

    let held = origin == Origin::Shortcut;
    let shortcut = shortcut_label(app);
    set(app, |state| {
        *state = VoiceState {
            phase: LISTENING.to_string(),
            surface: surface.to_string(),
            held,
            shortcut,
            ..VoiceState::idle(id)
        };
    });
    if surface == PANEL {
        window::show(app, false);
    }
    note_load(&live).await;

    let captured = Arc::new(Mutex::new(Captured::default()));
    let live_text = Arc::new(Mutex::new(String::new()));
    let listening = Arc::new(AtomicBool::new(true));
    let wake = Arc::new(Notify::new());
    let pump = tokio::spawn(pump(app.clone(), id, receiver, captured.clone()));
    let live_task = tokio::spawn(live_words(
        app.clone(),
        id,
        live.clone(),
        captured.clone(),
        live_text.clone(),
        listening.clone(),
        wake.clone(),
    ));
    *running = Some(Running {
        id,
        stream,
        recording,
        captured,
        live_text,
        listening,
        wake,
        pump,
        live: live_task,
        live_model: live,
    });
    drop(running);
    drop(guard);
    log::info!(
        "Voice action {} started ({:?}, shown in the {})",
        id,
        origin,
        surface
    );

    // A quiet Bluetooth headset can take a long time to give sound unless
    // its output is woken too, as a meeting recording does.
    #[cfg(target_os = "macos")]
    tauri::async_runtime::spawn(async {
        use cpal::traits::{DeviceTrait, HostTrait};
        let output = cpal::default_host()
            .default_output_device()
            .and_then(|device| device.name().ok());
        if let Some(name) = output {
            let _ = crate::audio::recording_manager::wake_audio_connection_for_swap(&name).await;
        }
    });

    // The keys were let go while the microphone was still opening.
    if held && !super::shortcut::key_down() {
        end_listening(app, false).await;
    }
}

/// Takes the audio from the microphone into memory and reports its level.
async fn pump<R: Runtime>(
    app: AppHandle<R>,
    id: u64,
    mut receiver: mpsc::UnboundedReceiver<AudioChunk>,
    captured: Arc<Mutex<Captured>>,
) {
    let mut heard = false;
    let mut last_level = Instant::now();
    loop {
        let chunk = match tokio::time::timeout(SILENT_MIC, receiver.recv()).await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(_) if heard => continue,
            Err(_) => {
                log::warn!("Voice action {}: the microphone gave no sound", id);
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    if release(id).await {
                        let surface = state().surface;
                        fail(&app, id, &surface, NO_MICROPHONE);
                    }
                });
                break;
            }
        };
        heard = true;
        let level = rms(&chunk.data);
        let seconds = {
            let mut captured = lock(&captured);
            if captured.rate == 0 {
                captured.rate = chunk.sample_rate;
            }
            if chunk.sample_rate == captured.rate {
                captured.data.extend_from_slice(&chunk.data);
            } else {
                let rate = captured.rate;
                captured
                    .data
                    .extend(crate::audio::audio_processing::resample_audio(
                        &chunk.data,
                        chunk.sample_rate,
                        rate,
                    ));
            }
            captured.data.len() / captured.rate.max(1) as usize
        };
        if last_level.elapsed() >= Duration::from_millis(80) {
            last_level = Instant::now();
            // Speech sits well below full scale: lift it so the bars move.
            let level = (level * 6.0).min(1.0);
            let _ = app.emit(EVENT_LEVEL, Level { id, level });
        }
        if seconds >= MAX_SECONDS {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { end_listening(&app, false).await });
            break;
        }
    }
}

fn joined(before: &str, text: &str) -> String {
    match (before.trim(), text.trim()) {
        ("", text) => text.to_string(),
        (before, "") => before.to_string(),
        (before, text) => format!("{} {}", before, text),
    }
}

/// Writes the words down again and again while I speak, with the "during
/// the meeting" model. One last pass after I stop covers everything said.
async fn live_words<R: Runtime>(
    app: AppHandle<R>,
    id: u64,
    model: ModelRef,
    captured: Arc<Mutex<Captured>>,
    live_text: Arc<Mutex<String>>,
    listening: Arc<AtomicBool>,
    wake: Arc<Notify>,
) {
    let mut kept = String::new();
    let mut from = 0usize;
    let mut seen = 0usize;
    let mut failures = 0;
    loop {
        let still_listening = listening.load(Ordering::SeqCst);
        let (tail, rate, len) = {
            let captured = lock(&captured);
            (
                captured.data[from.min(captured.data.len())..].to_vec(),
                captured.rate,
                captured.data.len(),
            )
        };
        if len > seen && rate > 0 && tail.len() >= rate as usize / 2 {
            seen = len;
            let tail_seconds = tail.len() / rate as usize;
            let pieces = transcribe::speech(to_16k(&tail, rate), 500).await;
            if !pieces.is_empty() {
                match transcribe::all(&app, &model, pieces).await {
                    Ok(text) => {
                        failures = 0;
                        let shown = joined(&kept, &text);
                        *lock(&live_text) = shown.clone();
                        set_if(&app, id, &[LISTENING, FINISHING], |state| {
                            if state.final_pass.is_none()
                                && state.stage.as_deref() != Some("reading")
                            {
                                state.text = shown.clone();
                            }
                        });
                        if tail_seconds >= LIVE_WINDOW_SECONDS {
                            kept = shown;
                            from = len;
                        }
                    }
                    Err(e) => {
                        failures += 1;
                        log::warn!("Voice action {}: the live words failed: {}", id, e);
                        if failures >= 3 {
                            break;
                        }
                    }
                }
            }
        }
        if !still_listening {
            break;
        }
        tokio::select! {
            _ = tokio::time::sleep(LIVE_EVERY) => {}
            _ = wake.notified() => {}
        }
    }
}

/// Closes the microphone of voice action `id`, if it is still open, without
/// going on to a preview. True when it was open.
async fn release(id: u64) -> bool {
    let run = {
        let mut running = RUNNING.lock().await;
        match running.as_ref() {
            Some(run) if run.id == id => running.take(),
            _ => None,
        }
    };
    match run {
        Some(run) => {
            close(run).await;
            true
        }
        None => false,
    }
}

/// Stops the microphone and waits for the last live words.
async fn close(run: Running) -> (Captured, String, ModelRef) {
    let Running {
        stream,
        recording,
        captured,
        live_text,
        listening,
        wake,
        pump,
        live,
        live_model,
        ..
    } = run;
    listening.store(false, Ordering::SeqCst);
    recording.stop_recording();
    if let Err(e) = stream.stop().await {
        log::warn!("Voice action: the microphone did not stop cleanly: {}", e);
    }
    let _ = tokio::time::timeout(Duration::from_secs(2), pump).await;
    wake.notify_one();
    // Never cut a model off mid-sentence: wait, within reason.
    let _ = tokio::time::timeout(Duration::from_secs(30), live).await;
    let captured = std::mem::take(&mut *lock(&captured));
    let text = lock(&live_text).clone();
    (captured, text, live_model)
}

/// I stopped speaking: close the microphone and work out the preview.
pub async fn stop<R: Runtime>(app: &AppHandle<R>) {
    end_listening(app, false).await;
}

async fn end_listening<R: Runtime>(app: &AppHandle<R>, meeting_started: bool) {
    let Some(run) = RUNNING.lock().await.take() else {
        return;
    };
    let id = run.id;
    let still_wanted = set_if(app, id, &[LISTENING], |state| {
        state.phase = FINISHING.to_string();
        state.stage = Some("writing".to_string());
        state.held = false;
    });
    let (captured, live_text, live_model) = close(run).await;
    if !still_wanted {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        finish(app, id, captured, live_text, live_model, meeting_started).await;
    });
}

/// RD-30: a meeting recording is starting. It wins: the capture stops and
/// what was said goes to the preview. Called with the engine lock held.
pub async fn yield_to_meeting<R: Runtime>(app: &AppHandle<R>) {
    if capturing() {
        log::info!("A recording is starting: the voice action stops and goes to its preview");
        end_listening(app, true).await;
    }
}

/// The final pass (RD-5, RD-29): the text, whether the accurate model wrote
/// it, and what to tell me when it did not.
async fn final_pass<R: Runtime>(
    app: &AppHandle<R>,
    pieces: Vec<Vec<f32>>,
    seconds: f32,
    live_text: &str,
    live_model: &ModelRef,
    meeting_started: bool,
) -> (String, Option<bool>, Option<String>) {
    let live = |note: &str| (live_text.to_string(), Some(false), Some(note.to_string()));
    let Some(after) = choice::after(app).await.map(|resolved| resolved.model) else {
        return (live_text.to_string(), None, None);
    };
    if &after == live_model && !live_text.trim().is_empty() {
        // One model does both: the live words already are its words.
        return (live_text.to_string(), None, None);
    }
    if meeting_started || crate::audio::recording_commands::is_recording().await {
        return live(LIVE_WORDS_MEETING);
    }
    let busy = batch_running();
    if busy && transcribe::shares_an_engine(&after) {
        return live(LIVE_WORDS_BUSY);
    }
    note_load(&after).await;
    let limit = if busy {
        BUSY_WAIT
    } else {
        Duration::from_secs(90 + (seconds * 4.0) as u64)
    };
    // The work is not dropped at the time limit: a model is never cut off
    // mid-sentence. Its late answer is simply not used.
    let work = {
        let app = app.clone();
        let after = after.clone();
        tokio::spawn(async move { transcribe::all(&app, &after, pieces).await })
    };
    match tokio::time::timeout(limit, work).await {
        Ok(Ok(Ok(text))) if !text.trim().is_empty() => (text, Some(true), None),
        Ok(Ok(Ok(_))) => (live_text.to_string(), None, None),
        Ok(Ok(Err(e))) => {
            log::warn!("Voice action: the final pass failed: {}", e);
            live(LIVE_WORDS_FAILED)
        }
        Ok(Err(e)) => {
            log::warn!("Voice action: the final pass stopped: {}", e);
            live(LIVE_WORDS_FAILED)
        }
        Err(_) if busy => live(LIVE_WORDS_BUSY),
        Err(_) => live(LIVE_WORDS_FAILED),
    }
}

/// Picks the actions out of the words: the summary model, else the rules.
async fn read<R: Runtime>(
    app: &AppHandle<R>,
    text: &str,
    cancel: &CancellationToken,
) -> (Vec<Draft>, &'static str, Option<String>) {
    let today = chrono::Local::now().date_naive();
    let my_name = crate::fork::speakers::settings::load(app).my_name;
    let accounts = people::my_accounts(app);
    let pool = pool(app).ok();
    let (known_people, events) = match &pool {
        Some(pool) => (
            people::store::list(pool).await.unwrap_or_default(),
            crate::fork::upcoming::store::cache(pool)
                .await
                .ok()
                .flatten()
                .map(|cached| cached.events)
                .unwrap_or_default(),
        ),
        None => (Vec::new(), Vec::new()),
    };
    let known = Known {
        today,
        my_name: &my_name,
        people: &known_people,
        events: &events,
        accounts: &accounts,
        now: chrono::Utc::now(),
    };
    let whole = |note: &str| {
        let (owner_is_me, owner) = (
            true,
            Some(my_name.trim().to_string()).filter(|n| !n.is_empty()),
        );
        let draft = Draft {
            task: text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(TASK_MAX)
                .collect(),
            owner_is_me,
            owner,
            ..Draft::default()
        };
        (vec![draft], Some(note.to_string()))
    };
    let by_rules = |note: &str| {
        let drafts = extract::from_rules(text, &known);
        if drafts.is_empty() {
            let (drafts, _) = whole(KEPT_WHOLE);
            (drafts, "rules", Some(note.to_string()))
        } else {
            (drafts, "rules", Some(note.to_string()))
        }
    };
    let model = match &pool {
        Some(pool) => llm::resolve(app, pool).await.ok(),
        None => None,
    };
    let Some(model) = model else {
        return by_rules(READ_BY_RULES_NO_MODEL);
    };
    let started = Instant::now();
    let call_cancel = cancel.child_token();
    let prompt = extract::user_prompt(text, today, &my_name);
    let answer = tokio::time::timeout(
        READ_LIMIT,
        llm::complete(&model, extract::SYSTEM_PROMPT, &prompt, &call_cancel),
    )
    .await;
    call_cancel.cancel();
    match answer {
        Ok(Ok(answer)) => match extract::from_model(&answer, &known) {
            Some(drafts) if !drafts.is_empty() => {
                log::info!(
                    "Voice action: the summary model found {} action(s) in {:.1}s",
                    drafts.len(),
                    started.elapsed().as_secs_f64()
                );
                (drafts, "model", None)
            }
            Some(_) => {
                let (drafts, note) = whole(KEPT_WHOLE);
                (drafts, "model", note)
            }
            None => {
                log::warn!("Voice action: the summary model's answer was not the list asked for");
                by_rules(READ_BY_RULES)
            }
        },
        Ok(Err(LlmError::Cancelled)) => (Vec::new(), "rules", None),
        Ok(Err(e)) => {
            log::warn!(
                "Voice action: the summary model could not be asked: {:?}",
                e
            );
            by_rules(READ_BY_RULES)
        }
        Err(_) => {
            log::warn!("Voice action: the summary model took too long");
            by_rules(READ_BY_RULES)
        }
    }
}

async fn finish<R: Runtime>(
    app: AppHandle<R>,
    id: u64,
    captured: Captured,
    live_text: String,
    live_model: ModelRef,
    meeting_started: bool,
) {
    let cancel = lock(&CANCEL).clone();
    let surface = state().surface;
    let seconds = captured.data.len() as f32 / captured.rate.max(1) as f32;
    let pieces = transcribe::speech(to_16k(&captured.data, captured.rate), 2000).await;
    // The audio is not needed again (RD-14).
    drop(captured);
    unload_later(id);
    if pieces.is_empty() && live_text.trim().is_empty() {
        if seconds < 1.0 {
            // The keys were only tapped.
            if set_if(&app, id, &[FINISHING], |state| {
                *state = VoiceState::idle(id)
            }) {
                window::hide(&app);
            }
        } else if state().id == id && state().phase == FINISHING {
            fail(&app, id, &surface, NOTHING_HEARD);
        }
        return;
    }
    let (text, final_pass, note) = final_pass(
        &app,
        pieces,
        seconds,
        &live_text,
        &live_model,
        meeting_started,
    )
    .await;
    if text.trim().is_empty() {
        if state().id == id && state().phase == FINISHING {
            fail(&app, id, &surface, NOT_WRITTEN);
        }
        return;
    }
    let still_wanted = set_if(&app, id, &[FINISHING], |state| {
        state.text = text.clone();
        state.final_pass = final_pass;
        state.note = note.clone();
        state.stage = Some("reading".to_string());
    });
    if !still_wanted || cancel.is_cancelled() {
        return;
    }
    let (drafts, read_by, read_note) = read(&app, &text, &cancel).await;
    if cancel.is_cancelled() {
        return;
    }
    let shown = set_if(&app, id, &[FINISHING], |state| {
        state.phase = PREVIEW.to_string();
        state.stage = None;
        state.drafts = drafts;
        state.read_by = Some(read_by.to_string());
        state.note = match (note, read_note) {
            (Some(a), Some(b)) => Some(format!("{} {}", a, b)),
            (a, b) => a.or(b),
        };
    });
    if shown {
        log::info!(
            "Voice action {} is ready to check ({:.0}s of audio)",
            id,
            seconds
        );
        if surface == PANEL {
            window::show(&app, true);
        }
    }
}

/// Throws the voice action away, whatever it was doing.
pub async fn cancel<R: Runtime>(app: &AppHandle<R>) {
    let run = RUNNING.lock().await.take();
    lock(&CANCEL).cancel();
    let id = state().id;
    set(app, |state| *state = VoiceState::idle(id));
    window::hide(app);
    if let Some(run) = run {
        close(run).await;
    }
    unload_later(id);
}

/// Saves the drafts, as I left them in the preview, as standalone actions
/// with source Voice (RD-1). Returns how many were added.
pub async fn save<R: Runtime>(app: &AppHandle<R>, drafts: Vec<Draft>) -> Result<usize, String> {
    let current = state();
    if current.phase != PREVIEW {
        return Err(NOTHING_TO_ADD.to_string());
    }
    let pool = pool(app)?;
    let my_name = crate::fork::speakers::settings::load(app).my_name;
    let actions = to_actions(&pool, drafts, &my_name).await?;
    if actions.is_empty() {
        return Err(NOTHING_TO_ADD.to_string());
    }
    for action in &actions {
        crate::fork::actions::store::insert_action(&pool, action)
            .await
            .map_err(|e| {
                log::error!("Could not save a voice action ({}): {}", action.id, e);
                NOT_SAVED.to_string()
            })?;
    }
    crate::fork::actions::service::changed(app, None);
    let id = current.id;
    set(app, |state| *state = VoiceState::idle(id));
    window::hide(app);
    log::info!("Voice action {}: {} action(s) added", id, actions.len());
    Ok(actions.len())
}

/// The actions the drafts make. A person who is no longer in People leaves
/// the name as text.
pub(crate) async fn to_actions(
    pool: &sqlx::SqlitePool,
    drafts: Vec<Draft>,
    my_name: &str,
) -> Result<Vec<Action>, String> {
    let mut actions = Vec::new();
    for draft in drafts.into_iter().take(extract::MAX_DRAFTS) {
        let task: String = draft
            .task
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(TASK_MAX)
            .collect();
        if task.is_empty() {
            return Err(NO_TEXT.to_string());
        }
        let due = draft
            .due
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty());
        if due.as_deref().is_some_and(|d| !is_date(d)) {
            return Err(NOT_A_DATE.to_string());
        }
        let me = Some(my_name.trim().to_string()).filter(|n| !n.is_empty());
        let (owner, owner_is_me, person_id) = if draft.owner_is_me {
            (me, true, None)
        } else {
            let person = match draft.person_id.as_deref() {
                Some(id) => people::store::get(pool, id).await.ok().flatten(),
                None => None,
            };
            let text_owner = draft
                .owner
                .map(|o| o.trim().chars().take(OWNER_MAX).collect::<String>())
                .filter(|o| !o.is_empty());
            match person {
                Some(person) => (
                    person.name.clone().or(person.email.clone()).or(text_owner),
                    false,
                    Some(person.id),
                ),
                None => match text_owner {
                    Some(owner) => (Some(owner), false, None),
                    None => (me, true, None),
                },
            }
        };
        let status = open_status(owner.as_deref(), owner_is_me);
        actions.push(Action {
            id: new_action_id(),
            meeting_id: None,
            task,
            owner,
            owner_is_me,
            person_id,
            due_text: due
                .as_ref()
                .and(draft.due_text)
                .map(|t| t.trim().chars().take(DUE_TEXT_MAX).collect::<String>())
                .filter(|t| !t.is_empty()),
            due,
            at_seconds: None,
            done: status == ACTION_DONE,
            done_at: None,
            status: status.to_string(),
            notes: None,
            source: SOURCE_VOICE.to_string(),
            origin: ORIGIN_VOICE.to_string(),
            edited: false,
            owner_check: false,
            created_at: String::new(),
        });
    }
    Ok(actions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_words_join_what_was_kept() {
        assert_eq!(joined("", " send the deck "), "send the deck");
        assert_eq!(joined("Send the deck.", ""), "Send the deck.");
        assert_eq!(
            joined("Send the deck.", "Book the room"),
            "Send the deck. Book the room"
        );
    }

    #[test]
    fn the_level_of_silence_is_zero() {
        assert_eq!(rms(&[]), 0.0);
        assert_eq!(rms(&[0.0; 100]), 0.0);
        assert!((rms(&[0.5, -0.5, 0.5, -0.5]) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn audio_already_at_16k_is_left_alone() {
        assert_eq!(to_16k(&[0.1, 0.2], 16_000), vec![0.1, 0.2]);
        assert!(to_16k(&[], 48_000).is_empty());
        let down = to_16k(&vec![0.0; 48_000], 48_000);
        assert!((15_000..=17_000).contains(&down.len()));
    }

    #[tokio::test]
    async fn drafts_become_standalone_voice_actions() {
        use crate::fork::export::store::test_support::pool;
        let pool = pool().await;
        let kim = people::store::add(&pool, "Kim Patel", Some("kim@example.com"))
            .await
            .unwrap()
            .unwrap();
        let drafts = vec![
            Draft {
                task: "  Send   the deck ".into(),
                owner: Some("Kim".into()),
                person_id: Some(kim.id.clone()),
                due: Some("2026-12-18".into()),
                due_text: Some("Friday".into()),
                ..Draft::default()
            },
            Draft {
                task: "Book the room".into(),
                owner_is_me: true,
                owner: Some("someone else".into()),
                due_text: Some("ignored without a date".into()),
                ..Draft::default()
            },
            Draft {
                task: "Share the notes".into(),
                owner: Some("Jo".into()),
                person_id: Some("person-gone".into()),
                ..Draft::default()
            },
            Draft {
                task: "Chase the invoice".into(),
                ..Draft::default()
            },
        ];
        let actions = to_actions(&pool, drafts, " Stuart ").await.unwrap();
        assert_eq!(actions.len(), 4);
        for action in &actions {
            assert_eq!(action.meeting_id, None);
            assert_eq!(action.source, SOURCE_VOICE);
            assert_eq!(action.origin, "voice");
            crate::fork::actions::store::insert_action(&pool, action)
                .await
                .unwrap();
        }
        assert_eq!(actions[0].task, "Send the deck");
        assert_eq!(actions[0].owner.as_deref(), Some("Kim Patel"));
        assert_eq!(actions[0].person_id.as_deref(), Some(kim.id.as_str()));
        assert_eq!(actions[0].status, "waiting");
        assert_eq!(actions[0].due.as_deref(), Some("2026-12-18"));
        assert_eq!(actions[0].due_text.as_deref(), Some("Friday"));
        assert!(actions[1].owner_is_me);
        assert_eq!(actions[1].owner.as_deref(), Some("Stuart"));
        assert_eq!(actions[1].status, "todo");
        assert_eq!(actions[1].due_text, None);
        // A person who has gone leaves the name as text; no owner at all is me.
        assert_eq!(actions[2].owner.as_deref(), Some("Jo"));
        assert_eq!(actions[2].person_id, None);
        assert_eq!(actions[2].status, "waiting");
        assert!(actions[3].owner_is_me);
        let listed = crate::fork::actions::store::all_actions(&pool)
            .await
            .unwrap();
        assert_eq!(listed.len(), 4);

        let empty = vec![Draft {
            task: "  ".into(),
            ..Draft::default()
        }];
        assert_eq!(to_actions(&pool, empty, "").await.unwrap_err(), NO_TEXT);
        let bad_date = vec![Draft {
            task: "x".into(),
            due: Some("Friday".into()),
            ..Draft::default()
        }];
        assert_eq!(
            to_actions(&pool, bad_date, "").await.unwrap_err(),
            NOT_A_DATE
        );
    }
}
