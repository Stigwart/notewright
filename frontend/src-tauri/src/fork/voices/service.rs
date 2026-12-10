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
use crate::audio::vad::SpeechSegment;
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

/// Cuts below this are searched for the quietest moment this far either side.
const QUIET_SEARCH_SECONDS: f64 = 0.4;
const QUIET_WINDOW_SAMPLES: usize = 800; // 50 ms

/// The sample at which to cut near `wanted`: the middle of the quietest 50 ms
/// close by, so a word is not cut in two.
fn quiet_point(samples: &[f32], wanted: usize) -> usize {
    let reach = (QUIET_SEARCH_SECONDS * RATE as f64) as usize;
    let from = wanted.saturating_sub(reach);
    let to = (wanted + reach).min(samples.len());
    if to <= from + QUIET_WINDOW_SAMPLES {
        return wanted.min(samples.len());
    }
    let energy = |at: usize| -> f32 {
        samples[at..at + QUIET_WINDOW_SAMPLES]
            .iter()
            .map(|s| s * s)
            .sum()
    };
    let mut best = (f32::MAX, wanted);
    let mut at = from;
    while at + QUIET_WINDOW_SAMPLES <= to {
        let e = energy(at);
        if e < best.0 {
            best = (e, at + QUIET_WINDOW_SAMPLES / 2);
        }
        at += QUIET_WINDOW_SAMPLES / 4;
    }
    best.1
}

/// One piece of speech cut into one piece per speaker (CT-13).
fn cut_segment(segment: SpeechSegment, turns: &[Turn]) -> Vec<SpeechSegment> {
    let start = segment.start_timestamp_ms / 1000.0;
    let end = segment.end_timestamp_ms / 1000.0;
    let mut at: Vec<usize> = assign::cut_points(start, end, turns)
        .into_iter()
        .map(|cut| quiet_point(&segment.samples, ((cut - start) * RATE as f64) as usize))
        .filter(|at| *at > 0 && *at < segment.samples.len())
        .collect();
    at.dedup();
    if at.is_empty() {
        return vec![segment];
    }
    let time = |index: usize| segment.start_timestamp_ms + index as f64 * 1000.0 / RATE as f64;
    let mut pieces = Vec::with_capacity(at.len() + 1);
    let mut from = 0;
    for to in at.into_iter().chain([segment.samples.len()]) {
        if to <= from {
            continue;
        }
        pieces.push(SpeechSegment {
            samples: segment.samples[from..to].to_vec(),
            start_timestamp_ms: time(from),
            end_timestamp_ms: if to == segment.samples.len() {
                segment.end_timestamp_ms
            } else {
                time(to)
            },
            confidence: segment.confidence,
        });
        from = to;
    }
    pieces
}

/// Before transcription: cuts the pieces of speech where the speaker changes,
/// so every transcript line has one speaker. `speakers` says which side each
/// piece is from (all `None` for audio without sides) and is kept in step.
pub fn cut(
    heard: Option<&Heard>,
    segments: Vec<SpeechSegment>,
    speakers: Vec<Option<&'static str>>,
) -> (Vec<SpeechSegment>, Vec<Option<&'static str>>) {
    let Some(heard) = heard else {
        return (segments, speakers);
    };
    let mut cut_segments = Vec::with_capacity(segments.len());
    let mut cut_speakers = Vec::with_capacity(speakers.len());
    for (index, segment) in segments.into_iter().enumerate() {
        let speaker = speakers.get(index).copied().flatten();
        if heard.call_side_only && speaker != Some(speakers::SYSTEM) {
            cut_segments.push(segment);
            cut_speakers.push(speaker);
            continue;
        }
        for piece in cut_segment(segment, &heard.turns) {
            cut_segments.push(piece);
            cut_speakers.push(speaker);
        }
    }
    (cut_segments, cut_speakers)
}

/// One channel at the helper's 16 kHz. Recordings are 48 kHz, a whole
/// multiple: those are filtered and thinned directly, which takes a moment
/// where the app's general-purpose resampler took about 6 seconds per minute
/// of audio. Any other rate goes through that resampler.
fn to_helper_rate(samples: &[f32], rate: u32) -> Vec<f32> {
    if rate == RATE {
        return samples.to_vec();
    }
    if rate == 0 || rate % RATE != 0 {
        return resample_audio(samples, rate, RATE);
    }
    let step = (rate / RATE) as usize;
    // Low-pass at 0.45 of the new rate (a Hann-windowed sinc), so nothing
    // above 8 kHz folds back into the speech.
    let half = 16 * step as isize;
    let cutoff = 0.45 / step as f64;
    let mut taps: Vec<f32> = (-half..=half)
        .map(|n| {
            let x = n as f64;
            let sinc = if n == 0 {
                2.0 * cutoff
            } else {
                (2.0 * std::f64::consts::PI * cutoff * x).sin() / (std::f64::consts::PI * x)
            };
            let window = 0.5 + 0.5 * (std::f64::consts::PI * x / half as f64).cos();
            (sinc * window) as f32
        })
        .collect();
    let gain: f32 = taps.iter().sum();
    taps.iter_mut().for_each(|tap| *tap /= gain);
    let last = samples.len() as isize - 1;
    (0..samples.len() / step)
        .map(|out| {
            let centre = (out * step) as isize;
            let from = (centre - half).max(0);
            let to = (centre + half).min(last);
            let first_tap = (from - (centre - half)) as usize;
            samples[from as usize..=to as usize]
                .iter()
                .zip(&taps[first_tap..])
                .map(|(sample, tap)| sample * tap)
                .sum()
        })
        .collect()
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

/// Reads the audio file and gets the part the speakers are looked for in
/// ready for the helper (16 kHz mono).
async fn prepare(
    audio: &Path,
    pick: impl FnOnce(u16) -> Option<Scope> + Send + 'static,
) -> Option<(Vec<f32>, Scope)> {
    let path = audio.to_path_buf();
    let preparing = std::time::Instant::now();
    let prepared = tokio::task::spawn_blocking(move || {
        let decoded = crate::audio::decoder::decode_audio_file(&path).ok()?;
        let scope = pick(decoded.channels)?;
        let samples = match scope {
            Scope::CallSide => {
                let (_, right) = deinterleave(&decoded.samples);
                to_helper_rate(&right, decoded.sample_rate)
            }
            Scope::Whole if decoded.channels == 2 => {
                let (left, right) = deinterleave(&decoded.samples);
                let mixed: Vec<f32> = left
                    .iter()
                    .zip(&right)
                    .map(|(l, r)| (l + r) / 2.0)
                    .collect();
                to_helper_rate(&mixed, decoded.sample_rate)
            }
            Scope::Whole if decoded.channels == 1 => {
                to_helper_rate(&decoded.samples, decoded.sample_rate)
            }
            Scope::Whole => decoded.to_whisper_format(),
        };
        Some((samples, scope))
    })
    .await
    .ok()
    .flatten()?;
    log::info!(
        "Speaker separation: audio ready in {:.1}s",
        preparing.elapsed().as_secs_f64()
    );
    Some(prepared)
}

/// The speaker models and the helper program, when both are there.
fn tools() -> Option<(std::path::PathBuf, std::path::PathBuf, std::path::PathBuf)> {
    let Some((segmentation, embedding)) = models::installed() else {
        log::info!("Speaker separation: skipped, the models are not downloaded");
        return None;
    };
    let Some(binary) = crate::fork::cohere::helper::installed_binary() else {
        log::error!("Speaker separation: the helper program is missing from the app");
        return None;
    };
    Some((binary, segmentation, embedding))
}

/// Who spoke when in 16 kHz mono audio. `progress` is told how far it has
/// got, 0 to 100, starting with 0 as the slow part begins.
async fn hear(
    (binary, segmentation, embedding): (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf),
    samples: &[f32],
    cancelled: impl Fn() -> bool,
    progress: impl Fn(u8),
) -> Option<Vec<Turn>> {
    if samples.is_empty() || cancelled() {
        return None;
    }
    progress(0);
    let started = std::time::Instant::now();
    match helper::turns(
        &binary,
        &segmentation,
        &embedding,
        samples,
        cancelled,
        progress,
    )
    .await
    {
        Ok(Some(turns)) => {
            log::info!(
                "Speaker separation: {} turn(s) in {:.0}s of audio, took {:.1}s",
                turns.len(),
                samples.len() as f64 / RATE as f64,
                started.elapsed().as_secs_f64()
            );
            Some(turns)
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
/// or `cancelled` became true. `progress` is told how far the slow part has
/// got, 0 to 100.
pub async fn listen<R: Runtime>(
    app: &AppHandle<R>,
    meeting_id: &str,
    audio: &Path,
    cancelled: impl Fn() -> bool,
    progress: impl Fn(u8),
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
    let tools = tools()?;
    let (samples, scope) = prepare(audio, pick).await?;
    let turns = hear(tools, &samples, cancelled, progress).await?;
    Some(Heard {
        turns,
        call_side_only: scope == Scope::CallSide,
        before: store::spoken(pool, meeting_id).await.unwrap_or_default(),
        names: store::names(pool, meeting_id).await.unwrap_or_default(),
    })
}

/// The same for an audio file that is being imported: there is no meeting
/// yet. `samples` is the whole file as the import already prepared it for
/// transcription (16 kHz mono), so the file is not read a second time.
pub async fn listen_import(
    samples: &[f32],
    cancelled: impl Fn() -> bool,
    progress: impl Fn(u8),
) -> Option<Heard> {
    if !live::current().separate {
        return None;
    }
    let turns = hear(tools()?, samples, cancelled, progress).await?;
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

    fn heard(call_side_only: bool) -> Heard {
        Heard {
            turns: vec![
                Turn {
                    start: 0.0,
                    end: 5.0,
                    speaker: 0,
                },
                Turn {
                    start: 5.0,
                    end: 10.0,
                    speaker: 1,
                },
            ],
            call_side_only,
            before: Vec::new(),
            names: HashMap::new(),
        }
    }

    /// Ten seconds of tone with 100 ms of silence starting at 5.2 s.
    fn speech(start_ms: f64) -> SpeechSegment {
        let samples: Vec<f32> = (0..160_000)
            .map(|i| {
                if (83_200..84_800).contains(&i) {
                    0.0
                } else {
                    (i as f32 * 0.05).sin() * 0.5
                }
            })
            .collect();
        SpeechSegment {
            samples,
            start_timestamp_ms: start_ms,
            end_timestamp_ms: start_ms + 10_000.0,
            confidence: 0.9,
        }
    }

    #[test]
    fn a_piece_of_speech_is_cut_at_the_quiet_moment_near_the_change_of_speaker() {
        let (pieces, sides) = cut(
            Some(&heard(true)),
            vec![speech(0.0), speech(0.0)],
            vec![Some(speakers::MIC), Some(speakers::SYSTEM)],
        );
        // My own side is left whole; the call's side is cut in two.
        assert_eq!(
            sides,
            vec![
                Some(speakers::MIC),
                Some(speakers::SYSTEM),
                Some(speakers::SYSTEM)
            ]
        );
        assert_eq!(pieces[0].samples.len(), 160_000);
        let cut_at = pieces[1].samples.len();
        assert!((83_200..=84_800).contains(&cut_at), "{}", cut_at);
        assert_eq!(cut_at + pieces[2].samples.len(), 160_000);
        assert_eq!(pieces[1].start_timestamp_ms, 0.0);
        assert_eq!(pieces[1].end_timestamp_ms, pieces[2].start_timestamp_ms);
        assert_eq!(pieces[2].end_timestamp_ms, 10_000.0);

        // Audio without sides (an import): every piece is cut.
        let (pieces, sides) = cut(Some(&heard(false)), vec![speech(0.0)], vec![None]);
        assert_eq!((pieces.len(), sides), (2, vec![None, None]));
        // Speech somewhere else in the recording, or nothing heard: untouched.
        let (pieces, _) = cut(
            Some(&heard(true)),
            vec![speech(60_000.0)],
            vec![Some(speakers::SYSTEM)],
        );
        assert_eq!(pieces.len(), 1);
        let (pieces, _) = cut(None, vec![speech(0.0)], vec![Some(speakers::SYSTEM)]);
        assert_eq!(pieces.len(), 1);
    }

    #[test]
    fn recordings_are_brought_to_16_khz_keeping_speech_and_dropping_what_is_above_it() {
        let tone = |hz: f32| -> Vec<f32> {
            (0..48_000)
                .map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / 48_000.0).sin())
                .collect()
        };
        let loudness = |samples: &[f32]| -> f32 {
            let middle = &samples[1_000..samples.len() - 1_000];
            (middle.iter().map(|s| s * s).sum::<f32>() / middle.len() as f32).sqrt()
        };
        let speech = to_helper_rate(&tone(1_000.0), 48_000);
        assert_eq!(speech.len(), 16_000);
        assert!(
            (loudness(&speech) - 0.707).abs() < 0.02,
            "{}",
            loudness(&speech)
        );
        // 12 kHz cannot be carried at 16 kHz: it must be gone, not folded back.
        assert!(loudness(&to_helper_rate(&tone(12_000.0), 48_000)) < 0.01);
        assert_eq!(to_helper_rate(&[0.5; 10], 16_000), vec![0.5; 10]);
        // Not a whole multiple: the app's resampler does it (it drops a short tail).
        let other = to_helper_rate(&tone(1_000.0)[..44_100], 44_100).len();
        assert!((15_800..=16_000).contains(&other), "{}", other);
        assert!(to_helper_rate(&[], 48_000).is_empty());
    }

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
    /// Writes the audio exactly as the speaker step is given it, as raw
    /// 32-bit floats, to compare settings outside the app. Run with
    /// `NOTEWRIGHT_PREP_IN=<audio file> NOTEWRIGHT_PREP_OUT=<file> cargo test ... -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn writes_the_prepared_audio_of_a_file() {
        let input = std::path::PathBuf::from(std::env::var("NOTEWRIGHT_PREP_IN").unwrap());
        let (samples, scope) = prepare(&input, |_| Some(Scope::Whole)).await.unwrap();
        assert_eq!(scope, Scope::Whole);
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        std::fs::write(std::env::var("NOTEWRIGHT_PREP_OUT").unwrap(), bytes).unwrap();
    }
}
