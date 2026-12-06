//! FORK: re-transcribing a recording whose audio has "me" on the left channel
//! and "them" on the right, keeping the labels. Called from
//! `audio/retranscription.rs`.

use anyhow::{anyhow, Result};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use super::cancel::Canceller;
use super::live::{self, deinterleave};
use super::{store, EVENT_CHANGED, MIC, SYSTEM};
use crate::audio::audio_processing::resample_audio;
use crate::audio::common::split_segment_at_silence;
use crate::audio::decoder::DecodedAudio;
use crate::audio::vad::{get_speech_chunks, SpeechSegment};
use crate::state::AppState;

const WHISPER_RATE: u32 = 16000;
/// Same limit as the upstream re-transcription loop (25 seconds at 16 kHz).
const MAX_SEGMENT_SAMPLES: usize = 25 * 16000;

/// The two sides of a recording, each 16 kHz mono.
pub struct Channels {
    mic: Vec<f32>,
    system: Vec<f32>,
}

/// If this meeting's audio is a left/right recording, takes the two channels
/// out and hands back an empty file so the mixed-down path has nothing to do.
pub async fn take_channels<R: Runtime>(
    app: &AppHandle<R>,
    meeting_id: &str,
    decoded: DecodedAudio,
) -> (DecodedAudio, Option<Channels>) {
    let split = match app.try_state::<AppState>() {
        Some(state) => store::is_split(state.db_manager.pool(), meeting_id).await,
        None => false,
    };
    if !split || decoded.channels != 2 || !live::current().enabled {
        return (decoded, None);
    }
    let rate = decoded.sample_rate;
    let samples = decoded.samples;
    let converted = tokio::task::spawn_blocking(move || {
        let (left, right) = deinterleave(&samples);
        // No loudness normalising: a silent side must stay silent.
        Channels {
            mic: resample_audio(&left, rate, WHISPER_RATE),
            system: resample_audio(&right, rate, WHISPER_RATE),
        }
    })
    .await;
    match converted {
        Ok(channels) => (
            DecodedAudio {
                samples: Vec::new(),
                sample_rate: rate,
                channels: 1,
                duration_seconds: decoded.duration_seconds,
            },
            Some(channels),
        ),
        Err(e) => {
            // The samples are gone with the failed task; the caller reports
            // "no speech" rather than transcribing nothing silently.
            log::error!("Speaker labels: could not separate the channels: {}", e);
            (
                DecodedAudio {
                    samples: Vec::new(),
                    sample_rate: rate,
                    channels: 1,
                    duration_seconds: decoded.duration_seconds,
                },
                None,
            )
        }
    }
}

fn split_long(segments: Vec<SpeechSegment>) -> Vec<SpeechSegment> {
    segments
        .into_iter()
        .flat_map(|segment| {
            if segment.samples.len() > MAX_SEGMENT_SAMPLES {
                split_segment_at_silence(&segment, MAX_SEGMENT_SAMPLES)
            } else {
                vec![segment]
            }
        })
        .collect()
}

/// Who said each speech piece of a left/right recording: one label per piece,
/// in the same order as the pieces (P-17: a label belongs to its piece, never
/// to a position worked out from a count).
#[derive(Debug, Clone, PartialEq)]
pub struct Sides {
    speakers: Vec<&'static str>,
    /// Whether speech was found on the system side at all.
    system_has_speech: bool,
}

impl Sides {
    /// Who said piece number `index`. Safety net (P-17): when the system
    /// side had no speech at all, every piece is mine.
    fn speaker(&self, index: usize) -> Option<&'static str> {
        if !self.system_has_speech {
            return Some(MIC);
        }
        self.speakers.get(index).copied()
    }
}

/// The microphone's pieces first, then the system audio's, each labelled.
fn label_sides(mic: Vec<SpeechSegment>, system: Vec<SpeechSegment>) -> (Vec<SpeechSegment>, Sides) {
    let mic = split_long(mic);
    let system = split_long(system);
    let system_has_speech = !system.is_empty();
    let mut speakers = vec![MIC; mic.len()];
    speakers.extend(vec![SYSTEM; system.len()]);
    let mut all = mic;
    all.extend(system);
    (
        all,
        Sides {
            speakers,
            system_has_speech,
        },
    )
}

/// For a left/right recording: the speech on each side, microphone first,
/// with who said each piece. For any other recording, returns the upstream
/// segments untouched and no labels.
pub async fn segments(
    channels: Option<Channels>,
    upstream: Vec<SpeechSegment>,
    redemption_time_ms: u32,
) -> Result<(Vec<SpeechSegment>, Option<Sides>)> {
    let Some(channels) = channels else {
        return Ok((upstream, None));
    };
    tokio::task::spawn_blocking(move || {
        // P6-4: take the speakers' sound out of the microphone side first.
        let mic = Canceller::clean_all(WHISPER_RATE, &channels.mic, &channels.system);
        let mic = get_speech_chunks(&mic, redemption_time_ms)
            .map_err(|e| anyhow!("VAD failed on the microphone channel: {}", e))?;
        let system = get_speech_chunks(&channels.system, redemption_time_ms)
            .map_err(|e| anyhow!("VAD failed on the system audio channel: {}", e))?;
        let (all, sides) = label_sides(mic, system);
        Ok((all, Some(sides)))
    })
    .await
    .map_err(|e| anyhow!("VAD task panicked: {}", e))?
}

/// Upstream's split of very long segments before transcription, moved here
/// from `audio/retranscription.rs` unchanged except that every sub-piece
/// takes the label of the piece it was cut from (P-17). Returns the pieces to
/// transcribe and who said each one (`None` throughout when unlabelled).
pub fn split_for_transcription(
    speech_segments: &[SpeechSegment],
    sides: Option<&Sides>,
    max_samples: usize,
) -> (Vec<SpeechSegment>, Vec<Option<&'static str>>) {
    let mut processable_segments: Vec<SpeechSegment> = Vec::new();
    let mut speakers: Vec<Option<&'static str>> = Vec::new();
    for (index, segment) in speech_segments.iter().enumerate() {
        let speaker = sides.and_then(|s| s.speaker(index));
        if segment.samples.len() > max_samples {
            log::debug!(
                "Splitting large segment ({:.0}ms, {} samples) at silence boundaries",
                segment.end_timestamp_ms - segment.start_timestamp_ms,
                segment.samples.len()
            );

            let sub_segments = split_segment_at_silence(segment, max_samples);
            log::debug!("Split into {} sub-segments", sub_segments.len());
            speakers.extend(vec![speaker; sub_segments.len()]);
            processable_segments.extend(sub_segments);
        } else {
            processable_segments.push(segment.clone());
            speakers.push(speaker);
        }
    }
    (processable_segments, speakers)
}

/// Stores the labels of the freshly written transcript lines and removes echo.
pub async fn label<R: Runtime>(
    app: &AppHandle<R>,
    meeting_id: &str,
    ids: Vec<String>,
    speakers: &[Option<&'static str>],
) {
    let labels: Vec<(String, &'static str)> = ids
        .into_iter()
        .zip(speakers.iter())
        .filter_map(|(id, speaker)| Some((id, (*speaker)?)))
        .collect();
    if labels.is_empty() {
        return;
    }
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let pool = state.db_manager.pool();
    if let Err(e) = store::label_ids(pool, &labels).await {
        log::error!(
            "Speaker labels: could not label meeting {}: {}",
            meeting_id,
            e
        );
        return;
    }
    match store::remove_echoes(pool, meeting_id).await {
        Ok(0) => {}
        Ok(n) => log::info!(
            "Speaker labels: removed {} echoed line(s) from meeting {}",
            n,
            meeting_id
        ),
        Err(e) => log::error!(
            "Speaker labels: echo check failed for meeting {}: {}",
            meeting_id,
            e
        ),
    }
    let _ = app.emit(EVENT_CHANGED, meeting_id);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole point of the left/right file: what goes in on one side must
    /// come back out on that side after AAC encoding and decoding.
    #[test]
    fn a_left_right_recording_keeps_its_sides_through_the_audio_file() {
        let rate = 48000u32;
        let tone: Vec<f32> = (0..rate)
            .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.5)
            .collect();
        let silence = vec![0.0f32; rate as usize];
        // Microphone speaks for the first second, system audio for the second.
        let mic: Vec<f32> = tone.iter().chain(silence.iter()).copied().collect();
        let system: Vec<f32> = silence.iter().chain(tone.iter()).copied().collect();
        let stereo = live::interleave(&mic, &system);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("audio.mp4");
        crate::audio::encode::encode_single_audio(bytemuck::cast_slice(&stereo), rate, 2, &path)
            .unwrap();
        let decoded = crate::audio::decoder::decode_audio_file(&path).unwrap();
        assert_eq!(decoded.channels, 2);
        assert!(
            (decoded.duration_seconds - 2.0).abs() < 0.2,
            "{}",
            decoded.duration_seconds
        );

        let (left, right) = deinterleave(&decoded.samples);
        let energy = |samples: &[f32]| {
            samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32
        };
        let half = left.len() / 2;
        let margin = decoded.sample_rate as usize / 10;
        assert!(
            energy(&left[margin..half - margin]) > 0.05,
            "microphone tone is on the left"
        );
        assert!(
            energy(&right[margin..half - margin]) < 0.001,
            "and not on the right"
        );
        assert!(
            energy(&right[half + margin..right.len() - margin]) > 0.05,
            "system tone is on the right"
        );
        assert!(
            energy(&left[half + margin..left.len() - margin]) < 0.001,
            "and not on the left"
        );
    }

    /// A speech run of `seconds` starting at `start_s`: steady sound loud
    /// enough never to count as silence, except short quiet gaps at `quiet_at`
    /// (seconds from the run's start).
    fn run(start_s: f64, seconds: f64, quiet_at: &[f64]) -> SpeechSegment {
        let n = (seconds * 16000.0) as usize;
        let mut samples: Vec<f32> = (0..n)
            .map(|i| (i as f32 * 220.0 * std::f32::consts::TAU / 16000.0).sin() * 0.3)
            .collect();
        for at in quiet_at {
            let from = (at * 16000.0) as usize;
            for s in samples.iter_mut().skip(from).take(3200) {
                *s = 0.0;
            }
        }
        SpeechSegment {
            samples,
            start_timestamp_ms: start_s * 1000.0,
            end_timestamp_ms: (start_s + seconds) * 1000.0,
            confidence: 0.9,
        }
    }

    /// Runs the fork's labelling and upstream's 25 s re-split, as a
    /// left/right re-transcription does.
    fn transcribed(
        mic: Vec<SpeechSegment>,
        system: Vec<SpeechSegment>,
    ) -> (Vec<SpeechSegment>, Vec<Option<&'static str>>) {
        let (all, sides) = label_sides(mic, system);
        split_for_transcription(&all, Some(&sides), MAX_SEGMENT_SAMPLES)
    }

    /// The meeting of 6 December: one unbroken 68 s microphone run, silent
    /// system side. The fork's split gives pieces of 27.6 s, 25.4 s and the
    /// rest; upstream's 25 s re-split then cuts the first two again.
    #[test]
    fn a_long_microphone_run_stays_mine_after_the_second_split() {
        let mic = vec![run(0.18, 68.41, &[27.6, 53.0])];
        let first = split_long(mic.clone());
        assert_eq!(first.len(), 3);
        assert!(first[0].samples.len() > MAX_SEGMENT_SAMPLES, "27.6 s piece");
        assert!(first[1].samples.len() > MAX_SEGMENT_SAMPLES, "25.4 s piece");

        let (pieces, labels) = transcribed(mic, Vec::new());
        assert_eq!(pieces.len(), labels.len());
        assert_eq!(pieces.len(), 5, "both long pieces were cut again");
        assert!(labels.iter().all(|l| *l == Some(MIC)), "{:?}", labels);
        // The system side is silent here, so the safety net alone would give
        // this result; the next test proves the per-piece labels on their own.
    }

    /// Review N1: the same solo run, with the safety net out of the way. The
    /// per-piece labels alone keep every piece mine after the second split.
    #[test]
    fn a_long_microphone_run_stays_mine_without_the_safety_net() {
        let mic = vec![run(0.18, 68.41, &[27.6, 53.0])];
        let (all, sides) = label_sides(mic.clone(), Vec::new());
        assert_eq!(sides.speakers, vec![MIC; 3]);
        let no_net = Sides {
            system_has_speech: true,
            ..sides
        };
        let (pieces, labels) = split_for_transcription(&all, Some(&no_net), MAX_SEGMENT_SAMPLES);
        assert_eq!(pieces.len(), 5, "both long pieces were cut again");
        assert_eq!(labels, vec![Some(MIC); 5]);

        // And with one short line from the other side, so the net is off for
        // real: five pieces mine, then theirs.
        let (pieces, labels) = transcribed(mic, vec![run(80.0, 1.0, &[])]);
        assert_eq!(pieces.len(), 6);
        let mut expected = vec![Some(MIC); 5];
        expected.push(Some(SYSTEM));
        assert_eq!(labels, expected);
    }

    /// Review N3: no microphone pieces at all (only the other side spoke):
    /// every piece is theirs, including those cut a second time.
    #[test]
    fn with_only_system_speech_every_line_is_theirs() {
        let (pieces, labels) = transcribed(Vec::new(), vec![run(0.0, 1.0, &[])]);
        assert_eq!(pieces.len(), 1);
        assert_eq!(labels, vec![Some(SYSTEM)]);

        let (pieces, labels) = transcribed(Vec::new(), vec![run(0.18, 68.41, &[27.6, 53.0])]);
        assert_eq!(pieces.len(), 5);
        assert_eq!(labels, vec![Some(SYSTEM); 5]);
    }

    /// Both sides talk at length: every piece keeps its own side, microphone
    /// pieces first, each side in time order.
    #[test]
    fn long_runs_on_both_sides_keep_their_side_and_order() {
        let mic = vec![run(0.0, 40.0, &[27.6]), run(90.0, 10.0, &[])];
        let system = vec![run(40.0, 45.0, &[27.6]), run(100.0, 5.0, &[])];
        let (pieces, labels) = transcribed(mic, system);
        assert_eq!(pieces.len(), labels.len());
        let side = |p: &SpeechSegment| {
            let start = p.start_timestamp_ms / 1000.0;
            if start < 40.0 || (90.0..100.0).contains(&start) {
                MIC
            } else {
                SYSTEM
            }
        };
        for (piece, label) in pieces.iter().zip(&labels) {
            assert_eq!(
                *label,
                Some(side(piece)),
                "piece at {}",
                piece.start_timestamp_ms
            );
        }
        let mic_pieces = labels.iter().filter(|l| **l == Some(MIC)).count();
        assert!(mic_pieces > 2, "the 27.6 s microphone piece was cut again");
        assert!(labels[..mic_pieces].iter().all(|l| *l == Some(MIC)));
        assert!(labels[mic_pieces..].iter().all(|l| *l == Some(SYSTEM)));
        for side in [&pieces[..mic_pieces], &pieces[mic_pieces..]] {
            assert!(side
                .windows(2)
                .all(|w| w[0].start_timestamp_ms <= w[1].start_timestamp_ms));
        }
    }

    /// P-17 safety net: when the system side had no speech at all, every
    /// line is mine, whatever label a piece carries.
    #[test]
    fn with_a_silent_system_side_every_line_is_mine() {
        let pieces = vec![run(0.0, 1.0, &[]), run(2.0, 1.0, &[])];
        let wrong = Sides {
            speakers: vec![MIC, SYSTEM],
            system_has_speech: false,
        };
        let (_, labels) = split_for_transcription(&pieces, Some(&wrong), MAX_SEGMENT_SAMPLES);
        assert_eq!(labels, vec![Some(MIC), Some(MIC)]);

        let (_, sides) = label_sides(vec![run(0.0, 1.0, &[])], Vec::new());
        assert!(!sides.system_has_speech);
        let (_, sides) = label_sides(Vec::new(), vec![run(0.0, 1.0, &[])]);
        assert!(sides.system_has_speech);
    }

    /// The safety net never relabels anything when the system side spoke.
    #[test]
    fn with_system_speech_labels_are_left_alone() {
        let pieces = vec![run(0.0, 1.0, &[]), run(2.0, 1.0, &[])];
        let sides = Sides {
            speakers: vec![MIC, SYSTEM],
            system_has_speech: true,
        };
        let (_, labels) = split_for_transcription(&pieces, Some(&sides), MAX_SEGMENT_SAMPLES);
        assert_eq!(labels, vec![Some(MIC), Some(SYSTEM)]);
    }

    #[test]
    fn microphone_segments_come_first() {
        let (all, sides) = label_sides(vec![run(5.0, 1.0, &[])], vec![run(0.0, 1.0, &[])]);
        assert_eq!(all[0].start_timestamp_ms, 5000.0);
        assert_eq!(sides.speakers, vec![MIC, SYSTEM]);
        let (_, labels) = split_for_transcription(&all, Some(&sides), MAX_SEGMENT_SAMPLES);
        assert_eq!(labels, vec![Some(MIC), Some(SYSTEM)]);
        // Not a left/right recording: no labels.
        let (_, labels) = split_for_transcription(&all, None, MAX_SEGMENT_SAMPLES);
        assert_eq!(labels, vec![None, None]);
    }
}
