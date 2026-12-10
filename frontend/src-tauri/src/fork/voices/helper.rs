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
const SEND_TIMEOUT: Duration = Duration::from_secs(120);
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
    /// Set on the lines sent while it works: `progress` of `total` done.
    #[serde(default)]
    progress: Option<i64>,
    #[serde(default)]
    total: Option<i64>,
}

/// What one line from the helper says.
#[derive(Debug, PartialEq)]
enum Line {
    /// How far it has got, 0 to 100.
    Percent(u8),
    Turns(Vec<Turn>),
}

fn read_line(line: &str) -> Result<Line, String> {
    let reply: Reply = serde_json::from_str(line.trim())
        .map_err(|e| format!("The helper sent an unreadable reply: {}", e))?;
    match (reply.segments, reply.error, reply.progress, reply.total) {
        (Some(turns), _, _, _) => Ok(Line::Turns(turns)),
        (None, Some(error), _, _) => Err(error),
        (None, None, Some(done), Some(total)) if total > 0 => {
            Ok(Line::Percent((done * 100 / total).clamp(0, 100) as u8))
        }
        (None, None, Some(_), _) => Ok(Line::Percent(100)),
        (None, None, None, _) => Err("The helper sent an empty reply.".to_string()),
    }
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

/// Measured at about a twentieth of the audio's length on an M4; allow the
/// audio's own length plus two minutes on slower Macs.
pub fn run_timeout(samples: usize) -> Duration {
    Duration::from_secs_f64(120.0 + samples as f64 / SAMPLE_RATE)
}

/// Who spoke when in 16 kHz mono audio. `Ok(None)` when `cancelled` became
/// true first; the helper is stopped either way. `progress` is told how far
/// it has got, 0 to 100.
pub async fn turns(
    binary: &Path,
    segmentation: &Path,
    embedding: &Path,
    samples: &[f32],
    cancelled: impl Fn() -> bool,
    progress: impl Fn(u8),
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
    let sending = async {
        stdin
            .write_all(header.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        stdin.write_all(&body).await.map_err(|e| e.to_string())?;
        stdin.flush().await.map_err(|e| e.to_string())
    };
    tokio::select! {
        sent = sending => sent.map_err(|e| format!("The helper failed: {}", e))?,
        _ = tokio::time::sleep(SEND_TIMEOUT) => {
            return Err("The helper did not take the audio.".to_string());
        }
    }
    let deadline = tokio::time::sleep(run_timeout(samples.len()));
    tokio::pin!(deadline);
    let mut line = String::new();
    loop {
        // `read_line` is not safe to drop part-way, so the same call is kept
        // going across the cancel checks.
        let reading = stdout.read_line(&mut line);
        tokio::pin!(reading);
        let read = loop {
            tokio::select! {
                read = &mut reading => break read,
                _ = &mut deadline => return Err("Separating the speakers took too long.".to_string()),
                _ = tokio::time::sleep(CANCEL_POLL) => {
                    if cancelled() {
                        return Ok(None);
                    }
                }
            }
        };
        match read {
            Ok(0) => return Err("The helper failed: it stopped".to_string()),
            Err(e) => return Err(format!("The helper failed: {}", e)),
            Ok(_) => {}
        }
        match read_line(&line)? {
            Line::Percent(percent) => progress(percent),
            Line::Turns(turns) => return Ok(Some(turns)),
        }
        line.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_is_turns_or_an_error() {
        let turns = read_line(
            r#"{"id":1,"segments":[{"start":0.5,"end":3.25,"speaker":1},{"start":4,"end":5,"speaker":0}]}"#,
        )
        .unwrap();
        assert_eq!(
            turns,
            Line::Turns(vec![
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
            ])
        );
        assert_eq!(
            read_line(r#"{"id":1,"segments":[]}"#).unwrap(),
            Line::Turns(vec![])
        );
        assert_eq!(
            read_line(r#"{"id":1,"error":"no"}"#).unwrap_err(),
            "no".to_string()
        );
        assert!(read_line(r#"{"id":1}"#).is_err());
        assert!(read_line("not json").is_err());
    }

    #[test]
    fn a_line_sent_while_it_works_says_how_far_it_has_got() {
        let percent = |line: &str| read_line(line).unwrap();
        assert_eq!(
            percent(r#"{"id":1,"progress":0,"total":40}"#),
            Line::Percent(0)
        );
        assert_eq!(
            percent(r#"{"id":1,"progress":13,"total":40}"#),
            Line::Percent(32)
        );
        assert_eq!(
            percent(r#"{"id":1,"progress":40,"total":40}"#),
            Line::Percent(100)
        );
        // Nothing to count: treated as done, never a division by zero.
        assert_eq!(
            percent(r#"{"id":1,"progress":1,"total":0}"#),
            Line::Percent(100)
        );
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
            |_| {},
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
        let seen = std::sync::Mutex::new(Vec::new());
        let found = turns(
            &staged_helper(),
            &segmentation,
            &embedding,
            &samples,
            || false,
            |percent| seen.lock().unwrap().push(percent),
        )
        .await
        .unwrap()
        .unwrap();
        let speakers: std::collections::HashSet<i32> = found.iter().map(|t| t.speaker).collect();
        assert!(speakers.len() >= 2, "{:?}", speakers);
        assert!(found.windows(2).all(|w| w[0].start <= w[1].start));
        let seen = seen.into_inner().unwrap();
        assert_eq!(seen.last(), Some(&100), "{:?}", seen);
        assert!(seen.windows(2).all(|w| w[0] < w[1]), "{:?}", seen);

        let started = std::time::Instant::now();
        let stopped = turns(
            &staged_helper(),
            &segmentation,
            &embedding,
            &samples,
            || true,
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(stopped, None);
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
