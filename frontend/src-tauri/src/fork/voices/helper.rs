//! FORK: CT-4 - asks the helper program who spoke when. One helper per
//! request: it is started, given one stretch of audio, and stopped.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

use super::assign::Turn;
use crate::fork::cohere::helper::{request_line, sample_bytes};

const READY_TIMEOUT: Duration = Duration::from_secs(60);
const CANCEL_POLL: Duration = Duration::from_millis(300);
const SAMPLE_RATE: f64 = 16_000.0;

#[derive(Debug, Deserialize)]
struct Ready {
    ready: bool,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Reply {
    #[serde(default)]
    segments: Option<Vec<Turn>>,
    #[serde(default)]
    error: Option<String>,
}

impl<'de> Deserialize<'de> for Turn {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            start: f64,
            end: f64,
            speaker: i32,
        }
        let raw = Raw::deserialize(deserializer)?;
        Ok(Turn {
            start: raw.start,
            end: raw.end,
            speaker: raw.speaker,
        })
    }
}

/// Measured at about a seventh of the audio's length on an M4; allow the
/// audio's own length plus two minutes on slower Macs.
pub fn run_timeout(samples: usize) -> Duration {
    Duration::from_secs_f64(120.0 + samples as f64 / SAMPLE_RATE)
}

fn read_reply(line: &str) -> Result<Vec<Turn>, String> {
    let reply: Reply = serde_json::from_str(line.trim())
        .map_err(|e| format!("The helper sent an unreadable reply: {}", e))?;
    match (reply.segments, reply.error) {
        (Some(turns), _) => Ok(turns),
        (None, Some(error)) => Err(error),
        (None, None) => Err("The helper sent an empty reply.".to_string()),
    }
}

/// Who spoke when in 16 kHz mono audio. `Ok(None)` when `cancelled` became
/// true first; the helper is stopped either way.
pub async fn turns(
    binary: &Path,
    segmentation: &Path,
    embedding: &Path,
    samples: &[f32],
    cancelled: impl Fn() -> bool,
) -> Result<Option<Vec<Turn>>, String> {
    let mut child = Command::new(binary)
        .arg("--speakers")
        .arg(segmentation)
        .arg(embedding)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Could not start the helper: {}", e))?;
    let mut stdin = child.stdin.take().ok_or("The helper has no input")?;
    let mut stdout = BufReader::new(child.stdout.take().ok_or("The helper has no output")?);

    let mut line = String::new();
    match tokio::time::timeout(READY_TIMEOUT, stdout.read_line(&mut line)).await {
        Err(_) => return Err("The speaker models took too long to load.".to_string()),
        Ok(Err(e)) => return Err(format!("The helper stopped: {}", e)),
        Ok(Ok(0)) => return Err("The helper stopped while loading.".to_string()),
        Ok(Ok(_)) => {}
    }
    let ready: Ready = serde_json::from_str(line.trim())
        .map_err(|e| format!("The helper sent an unreadable greeting: {}", e))?;
    if !ready.ready {
        return Err(ready
            .error
            .unwrap_or_else(|| "The speaker models could not be loaded.".to_string()));
    }

    let header = request_line(1, samples.len(), None);
    let body = sample_bytes(samples);
    let conversation = async {
        stdin
            .write_all(header.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        stdin.write_all(&body).await.map_err(|e| e.to_string())?;
        stdin.flush().await.map_err(|e| e.to_string())?;
        let mut line = String::new();
        match stdout.read_line(&mut line).await {
            Ok(0) => Err("it stopped".to_string()),
            Ok(_) => Ok(line),
            Err(e) => Err(e.to_string()),
        }
    };
    tokio::pin!(conversation);
    let deadline = tokio::time::sleep(run_timeout(samples.len()));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            result = &mut conversation => {
                let line = result.map_err(|e| format!("The helper failed: {}", e))?;
                return read_reply(&line).map(Some);
            }
            _ = &mut deadline => return Err("Separating the speakers took too long.".to_string()),
            _ = tokio::time::sleep(CANCEL_POLL) => {
                if cancelled() {
                    return Ok(None);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_is_turns_or_an_error() {
        let turns = read_reply(
            r#"{"id":1,"segments":[{"start":0.5,"end":3.25,"speaker":1},{"start":4,"end":5,"speaker":0}]}"#,
        )
        .unwrap();
        assert_eq!(
            turns,
            vec![
                Turn {
                    start: 0.5,
                    end: 3.25,
                    speaker: 1
                },
                Turn {
                    start: 4.0,
                    end: 5.0,
                    speaker: 0
                }
            ]
        );
        assert_eq!(read_reply(r#"{"id":1,"segments":[]}"#).unwrap(), vec![]);
        assert_eq!(
            read_reply(r#"{"id":1,"error":"no"}"#).unwrap_err(),
            "no".to_string()
        );
        assert!(read_reply(r#"{"id":1}"#).is_err());
        assert!(read_reply("not json").is_err());
    }

    #[test]
    fn longer_audio_is_given_longer() {
        assert_eq!(run_timeout(0), Duration::from_secs(120));
        assert_eq!(run_timeout(16_000 * 3600), Duration::from_secs(3720));
    }

    fn staged_helper() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("binaries")
            .join(format!(
                "{}-aarch64-apple-darwin",
                crate::fork::cohere::helper::BINARY
            ))
    }

    #[tokio::test]
    async fn missing_model_files_are_an_error_not_a_hang() {
        let dir = tempfile::tempdir().unwrap();
        let error = turns(
            &staged_helper(),
            &dir.path().join("a.onnx"),
            &dir.path().join("b.onnx"),
            &[0.0; 1600],
            || false,
        )
        .await
        .unwrap_err();
        assert!(error.contains("missing"), "{}", error);
    }

    /// Needs the real model files: run with
    /// `NOTEWRIGHT_SPEAKER_MODELS=<folder> NOTEWRIGHT_SPEAKER_WAV=<16 kHz mono wav with several voices> cargo test ... -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn real_models_find_more_than_one_speaker_and_stop_when_cancelled() {
        let dir = std::path::PathBuf::from(std::env::var("NOTEWRIGHT_SPEAKER_MODELS").unwrap());
        let wav = std::env::var("NOTEWRIGHT_SPEAKER_WAV").unwrap();
        let decoded = crate::audio::decoder::decode_audio_file(std::path::Path::new(&wav)).unwrap();
        let samples = decoded.to_whisper_format();
        let segmentation = dir.join(crate::fork::voices::models::SEGMENTATION.filename);
        let embedding = dir.join(crate::fork::voices::models::EMBEDDING.filename);
        let found = turns(
            &staged_helper(),
            &segmentation,
            &embedding,
            &samples,
            || false,
        )
        .await
        .unwrap()
        .unwrap();
        let speakers: std::collections::HashSet<i32> = found.iter().map(|t| t.speaker).collect();
        assert!(speakers.len() >= 2, "{:?}", speakers);
        assert!(found.windows(2).all(|w| w[0].start <= w[1].start));

        let started = std::time::Instant::now();
        let stopped = turns(
            &staged_helper(),
            &segmentation,
            &embedding,
            &samples,
            || true,
        )
        .await
        .unwrap();
        assert_eq!(stopped, None);
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
