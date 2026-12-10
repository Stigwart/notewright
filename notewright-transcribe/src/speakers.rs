//! FORK: CT-4 - who spoke when, with sherpa-onnx (a pyannote segmentation
//! model, a speaker-embedding model, then clustering). Runs on the processor.

use std::io::{self, BufRead, Read, Write};

use serde::Serialize;
use sherpa_onnx::{
    FastClusteringConfig, OfflineSpeakerDiarization, OfflineSpeakerDiarizationConfig,
    OfflineSpeakerSegmentationModelConfig, OfflineSpeakerSegmentationPyannoteModelConfig,
    SpeakerEmbeddingExtractorConfig,
};

use crate::protocol::{samples_from_bytes, Request, MAX_SPEAKER_SAMPLES};

/// Voices closer than this are the same person. Higher finds fewer speakers.
/// Measured on 10 December 2026 with the WeSpeaker CAM++ voice model: 0.75,
/// 0.8 and 0.85 all found the four made-up voices and the single voice on a
/// real call; 0.9 merged two made-up voices. On a real 39-minute call with
/// four people, as the app prepares the audio, 0.8 left a stray 56-second
/// "speaker"; at 0.85 the largest stray was 22 seconds.
const SAME_VOICE: f32 = 0.85;
const THREADS: i32 = 4;

#[derive(Serialize)]
struct Ready<'a> {
    ready: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<&'a str>,
}

#[derive(Serialize)]
struct Segment {
    start: f32,
    end: f32,
    speaker: i32,
}

/// Sent while the speakers are being separated: how far it has got.
#[derive(Serialize)]
struct Progress {
    id: u64,
    progress: i32,
    total: i32,
}

#[derive(Serialize)]
struct Reply {
    id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    segments: Option<Vec<Segment>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

fn send<T: Serialize>(out: &mut impl Write, value: &T) -> io::Result<()> {
    serde_json::to_writer(&mut *out, value)?;
    out.write_all(b"\n")?;
    out.flush()
}

fn config(segmentation: &str, embedding: &str) -> OfflineSpeakerDiarizationConfig {
    OfflineSpeakerDiarizationConfig {
        segmentation: OfflineSpeakerSegmentationModelConfig {
            pyannote: OfflineSpeakerSegmentationPyannoteModelConfig {
                model: Some(segmentation.to_string()),
                ..Default::default()
            },
            num_threads: THREADS,
            ..Default::default()
        },
        embedding: SpeakerEmbeddingExtractorConfig {
            model: Some(embedding.to_string()),
            num_threads: THREADS,
            ..Default::default()
        },
        clustering: FastClusteringConfig {
            num_clusters: -1,
            threshold: SAME_VOICE,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Returns the process's exit code.
pub fn run(segmentation: &str, embedding: &str) -> i32 {
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for path in [segmentation, embedding] {
        if !std::path::Path::new(path).is_file() {
            let message = format!("The speaker model file is missing: {}", path);
            let _ = send(
                &mut out,
                &Ready {
                    ready: false,
                    mode: None,
                    error: Some(&message),
                },
            );
            return 1;
        }
    }
    let Some(diarizer) = OfflineSpeakerDiarization::create(&config(segmentation, embedding)) else {
        let _ = send(
            &mut out,
            &Ready {
                ready: false,
                mode: None,
                error: Some("Could not load the speaker models."),
            },
        );
        return 1;
    };
    if send(
        &mut out,
        &Ready {
            ready: true,
            mode: Some("speakers"),
            error: None,
        },
    )
    .is_err()
    {
        return 0;
    }

    let stdin = io::stdin();
    let mut input = stdin.lock();
    let mut line = String::new();
    let mut bytes = Vec::new();
    loop {
        line.clear();
        match input.read_line(&mut line) {
            Ok(0) | Err(_) => return 0, // the app closed the pipe
            Ok(_) => {}
        }
        if line.trim().is_empty() {
            continue;
        }
        // A header that cannot be read leaves the stream out of step: stop.
        let request: Request = match serde_json::from_str(&line) {
            Ok(request) => request,
            Err(_) => return 2,
        };
        if request.samples > MAX_SPEAKER_SAMPLES {
            return 2;
        }
        bytes.resize(request.samples * 4, 0);
        if input.read_exact(&mut bytes).is_err() {
            return 0;
        }
        let samples = samples_from_bytes(&bytes);
        // One line each time the whole-number percentage moves on.
        let mut last_percent = -1;
        let id = request.id;
        let result = diarizer.process_with_callback(&samples, |done, total| {
            let percent = if total > 0 { done * 100 / total } else { 100 };
            if percent != last_percent {
                last_percent = percent;
                let _ = send(
                    &mut out,
                    &Progress {
                        id,
                        progress: done,
                        total,
                    },
                );
            }
        });
        let reply = match result {
            Some(result) => Reply {
                id: request.id,
                segments: Some(
                    result
                        .sort_by_start_time()
                        .into_iter()
                        .map(|s| Segment {
                            start: s.start,
                            end: s.end,
                            speaker: s.speaker,
                        })
                        .collect(),
                ),
                error: None,
            },
            None => Reply {
                id: request.id,
                segments: None,
                error: Some("The speakers could not be separated.".into()),
            },
        };
        if send(&mut out, &reply).is_err() {
            return 0;
        }
    }
}
