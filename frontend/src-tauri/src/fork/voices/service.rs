//! FORK: CT-4, CT-14, CT-15 - separating a meeting's speakers. Two steps so
//! the slow one can stop with the job it is part of: `listen` works out who
//! spoke when from the audio file (before the new transcript is saved), and
//! `apply` gives each saved line its speaker number.

use std::collections::HashMap;
use std::path::Path;

use tauri::{AppHandle, Emitter, Manager, Runtime};

use super::assign::{self, Spoken, Turn};
use super::{helper, models, store};
use crate::audio::audio_processing::resample_audio;
use crate::fork::speakers::live::{self, deinterleave};
use crate::fork::speakers::{self, EVENT_CHANGED};
use crate::state::AppState;

const RATE: u32 = 16_000;

/// What `listen` heard, for `apply`.
pub struct Heard {
    turns: Vec<Turn>,
    /// The turns are from the call's side of a left/right recording.
    call_side_only: bool,
    /// The meeting's numbered lines and names before this run.
    before: Vec<Spoken>,
    names: HashMap<i64, String>,
}

/// Which audio the speakers are looked for in.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Scope {
    /// The right channel of a left/right recording: "them".
    CallSide,
    /// Everything: an imported file has no sides.
    Whole,
}

fn scope(
    separate: bool,
    labelled: bool,
    split: bool,
    channels: u16,
    import: bool,
) -> Option<Scope> {
    if !separate {
        return None;
    }
    // The same test `speakers::retranscribe::take_channels` uses to decide
    // that the lines get a side.
    if split && channels == 2 && labelled {
        return Some(Scope::CallSide);
    }
    import.then_some(Scope::Whole)
}

async fn hear<R: Runtime>(
    _app: &AppHandle<R>,
    audio: &Path,
    pick: impl FnOnce(u16) -> Option<Scope> + Send + 'static,
    cancelled: impl Fn() -> bool,
    on_start: impl FnOnce(),
) -> Option<(Vec<Turn>, Scope)> {
    let (segmentation, embedding) = match models::installed() {
        Some(files) => files,
        None => {
            log::info!("Speaker separation: skipped, the models are not downloaded");
            return None;
        }
    };
    let binary = match crate::fork::cohere::helper::installed_binary() {
        Some(binary) => binary,
        None => {
            log::error!("Speaker separation: the helper program is missing from the app");
            return None;
        }
    };
    let path = audio.to_path_buf();
    let decoded = tokio::task::spawn_blocking(move || {
        let decoded = crate::audio::decoder::decode_audio_file(&path).ok()?;
        let scope = pick(decoded.channels)?;
        let samples = match scope {
            Scope::CallSide => {
                let (_, right) = deinterleave(&decoded.samples);
                resample_audio(&right, decoded.sample_rate, RATE)
            }
            Scope::Whole => decoded.to_whisper_format(),
        };
        Some((samples, scope))
    })
    .await
    .ok()
    .flatten();
    let (samples, scope) = decoded?;
    if samples.is_empty() || cancelled() {
        return None;
    }
    on_start();
    let started = std::time::Instant::now();
    match helper::turns(&binary, &segmentation, &embedding, &samples, cancelled).await {
        Ok(Some(turns)) => {
            log::info!(
                "Speaker separation: {} turn(s) in {:.0}s of audio, took {:.1}s",
                turns.len(),
                samples.len() as f64 / RATE as f64,
                started.elapsed().as_secs_f64()
            );
            Some((turns, scope))
        }
        Ok(None) => {
            log::info!("Speaker separation: stopped");
            None
        }
        Err(e) => {
            log::error!("Speaker separation failed: {}", e);
            None
        }
    }
}

/// Works out who spoke when in a meeting that is being transcribed again.
/// `None` when there is nothing to do, it failed (the lines then stay "Them")
/// or `cancelled` became true. `on_start` runs once the slow part begins.
pub async fn listen<R: Runtime>(
    app: &AppHandle<R>,
    meeting_id: &str,
    audio: &Path,
    cancelled: impl Fn() -> bool,
    on_start: impl FnOnce(),
) -> Option<Heard> {
    let settings = live::current();
    if !settings.separate {
        return None;
    }
    let state = app.try_state::<AppState>()?;
    let pool = state.db_manager.pool();
    let split = speakers::store::is_split(pool, meeting_id).await;
    let import = store::is_import(pool, meeting_id).await;
    let labelled = settings.enabled;
    let pick = move |channels: u16| scope(true, labelled, split, channels, import);
    let (turns, scope) = hear(app, audio, pick, cancelled, on_start).await?;
    Some(Heard {
        turns,
        call_side_only: scope == Scope::CallSide,
        before: store::spoken(pool, meeting_id).await.unwrap_or_default(),
        names: store::names(pool, meeting_id).await.unwrap_or_default(),
    })
}

/// The same for an audio file that is being imported: there is no meeting yet.
pub async fn listen_import<R: Runtime>(
    app: &AppHandle<R>,
    audio: &Path,
    cancelled: impl Fn() -> bool,
    on_start: impl FnOnce(),
) -> Option<Heard> {
    if !live::current().separate {
        return None;
    }
    let pick = |_channels: u16| Some(Scope::Whole);
    let (turns, _) = hear(app, audio, pick, cancelled, on_start).await?;
    Some(Heard {
        turns,
        call_side_only: false,
        before: Vec::new(),
        names: HashMap::new(),
    })
}

/// Gives the meeting's freshly saved lines their speaker numbers. Returns how
/// many speakers were found (0 when the lines are left as they are).
pub async fn apply<R: Runtime>(
    app: &AppHandle<R>,
    meeting_id: &str,
    heard: Option<Heard>,
) -> usize {
    let Some(heard) = heard else { return 0 };
    let Some(state) = app.try_state::<AppState>() else {
        return 0;
    };
    let pool = state.db_manager.pool();
    let lines = match store::lines(pool, meeting_id, heard.call_side_only).await {
        Ok(lines) => lines,
        Err(e) => {
            log::error!(
                "Speaker separation: could not read meeting {}: {}",
                meeting_id,
                e
            );
            return 0;
        }
    };
    let assigned = assign::assign(&lines, &heard.turns);
    let after: Vec<Spoken> = assigned
        .iter()
        .filter_map(|(id, voice)| {
            let line = lines.iter().find(|line| &line.id == id)?;
            Some(Spoken {
                start: line.start,
                end: line.end,
                voice: *voice,
            })
        })
        .collect();
    let names = assign::carry_names(&heard.before, &heard.names, &after);
    if let Err(e) = store::replace(pool, meeting_id, &assigned, &names).await {
        log::error!(
            "Speaker separation: could not label meeting {}: {}",
            meeting_id,
            e
        );
        return 0;
    }
    let speakers = assigned.iter().map(|(_, voice)| *voice).max().unwrap_or(0) as usize;
    log::info!(
        "Speaker separation: {} speaker(s) on {} line(s) of meeting {}",
        speakers,
        assigned.len(),
        meeting_id
    );
    let _ = app.emit(EVENT_CHANGED, meeting_id);
    speakers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_call_side_of_a_recording_or_the_whole_of_an_import_is_used() {
        // A left/right recording with labels on.
        assert_eq!(scope(true, true, true, 2, false), Some(Scope::CallSide));
        // An imported file, one or two channels.
        assert_eq!(scope(true, true, false, 1, true), Some(Scope::Whole));
        assert_eq!(scope(true, false, false, 2, true), Some(Scope::Whole));
        // A mixed recording (labels were off): my own voice is in it, so leave it.
        assert_eq!(scope(true, true, false, 1, false), None);
        assert_eq!(scope(true, false, true, 2, false), None);
        assert_eq!(scope(true, true, true, 1, false), None);
        // Switched off (CT-14).
        assert_eq!(scope(false, true, true, 2, false), None);
        assert_eq!(scope(false, true, false, 1, true), None);
    }
}
