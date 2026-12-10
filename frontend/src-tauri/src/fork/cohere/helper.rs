//! One running `notewright-transcribe` process and the conversation with it
//! (described at the top of `notewright-transcribe/src/main.rs`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

pub const BINARY: &str = "notewright-transcribe";
/// Debug builds only (dev mode, Notewright Dev): another helper to run.
pub const ENV_OVERRIDE: &str = "NOTEWRIGHT_TRANSCRIBE";

/// Loading a 2 GB model from a cold disk and building its Metal pipelines.
const READY_TIMEOUT: Duration = Duration::from_secs(180);
const SAMPLE_RATE: f64 = 16_000.0;

/// The helper: the override if it names a file (debug builds), else the one
/// bundled next to the app's executable.
pub fn find_binary(env_override: Option<OsString>, exe_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = env_override.filter(|p| !p.is_empty()).map(PathBuf::from) {
        if path.is_file() {
            return Some(path);
        }
    }
    let bundled = exe_dir?.join(BINARY);
    bundled.is_file().then_some(bundled)
}

pub fn installed_binary() -> Option<PathBuf> {
    let env_override = std::env::var_os(ENV_OVERRIDE).filter(|_| cfg!(debug_assertions));
    let exe = std::env::current_exe().ok();
    find_binary(env_override, exe.as_deref().and_then(Path::parent))
}

#[derive(Debug, Deserialize)]
struct Ready {
    ready: bool,
    #[serde(default)]
    backend: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Reply {
    id: u64,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

/// The request line that goes before the samples.
pub fn request_line(id: u64, samples: usize, language: Option<&str>) -> String {
    let mut line = serde_json::json!({ "id": id, "samples": samples });
    if let Some(language) = language.filter(|l| !l.is_empty()) {
        line["language"] = serde_json::Value::String(language.to_string());
    }
    format!("{}\n", line)
}

pub fn sample_bytes(samples: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(samples.len() * 4);
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}

/// How long one piece of audio may take: generous, because the first run
/// after loading is slower and the Mac may be busy with a call.
pub fn run_timeout(samples: usize) -> Duration {
    Duration::from_secs_f64(60.0 + 4.0 * samples as f64 / SAMPLE_RATE)
}

fn read_reply(line: &str, id: u64) -> Result<String, String> {
    let reply: Reply = serde_json::from_str(line.trim())
        .map_err(|e| format!("The transcription helper sent an unreadable reply: {}", e))?;
    if reply.id != id {
        return Err("The transcription helper answered out of turn.".to_string());
    }
    match (reply.text, reply.error) {
        (Some(text), None) => Ok(text),
        (_, Some(error)) => Err(error),
        (None, None) => Err("The transcription helper sent an empty reply.".to_string()),
    }
}

struct Pipes {
    // Dropped with the pipes: `kill_on_drop` then stops the process.
    _child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

pub struct Helper {
    pipes: Mutex<Pipes>,
    next_id: AtomicU64,
    /// Set after a failed conversation: the stream may be out of step.
    broken: AtomicBool,
    pub backend: String,
}

impl Helper {
    /// Starts the helper and waits until the model is loaded.
    pub async fn start(binary: &Path, model: &Path) -> Result<Helper, String> {
        let mut child = Command::new(binary)
            .arg("--model")
            .arg(model)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("Could not start the transcription helper: {}", e))?;
        let stdin = child.stdin.take().ok_or("The helper has no input")?;
        let mut stdout = BufReader::new(child.stdout.take().ok_or("The helper has no output")?);

        let mut line = String::new();
        let read = tokio::time::timeout(READY_TIMEOUT, stdout.read_line(&mut line)).await;
        match read {
            Err(_) => return Err("The transcription model took too long to load.".to_string()),
            Ok(Err(e)) => return Err(format!("The transcription helper stopped: {}", e)),
            Ok(Ok(0)) => return Err("The transcription helper stopped while loading.".to_string()),
            Ok(Ok(_)) => {}
        }
        let ready: Ready = serde_json::from_str(line.trim()).map_err(|e| {
            format!(
                "The transcription helper sent an unreadable greeting: {}",
                e
            )
        })?;
        if !ready.ready {
            return Err(ready
                .error
                .unwrap_or_else(|| "The transcription model could not be loaded.".to_string()));
        }
        Ok(Helper {
            pipes: Mutex::new(Pipes {
                _child: child,
                stdin,
                stdout,
            }),
            next_id: AtomicU64::new(1),
            broken: AtomicBool::new(false),
            backend: ready.backend.unwrap_or_default(),
        })
    }

    pub fn is_broken(&self) -> bool {
        self.broken.load(Ordering::SeqCst)
    }

    /// One piece of 16 kHz mono audio to text. Requests take turns.
    pub async fn transcribe(
        &self,
        samples: &[f32],
        language: Option<&str>,
    ) -> Result<String, String> {
        if self.is_broken() {
            return Err("The transcription helper has stopped.".to_string());
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let header = request_line(id, samples.len(), language);
        let body = sample_bytes(samples);
        let limit = run_timeout(samples.len());

        let mut pipes = self.pipes.lock().await;
        let conversation = async {
            pipes
                .stdin
                .write_all(header.as_bytes())
                .await
                .map_err(|e| e.to_string())?;
            pipes
                .stdin
                .write_all(&body)
                .await
                .map_err(|e| e.to_string())?;
            pipes.stdin.flush().await.map_err(|e| e.to_string())?;
            let mut line = String::new();
            match pipes.stdout.read_line(&mut line).await {
                Ok(0) => Err("it stopped".to_string()),
                Ok(_) => Ok(line),
                Err(e) => Err(e.to_string()),
            }
        };
        let line = match tokio::time::timeout(limit, conversation).await {
            Ok(Ok(line)) => line,
            Ok(Err(e)) => {
                self.broken.store(true, Ordering::SeqCst);
                return Err(format!("The transcription helper failed: {}", e));
            }
            Err(_) => {
                self.broken.store(true, Ordering::SeqCst);
                return Err("The transcription helper took too long.".to_string());
            }
        };
        // An error for this one piece of audio leaves the helper usable; a
        // reply that cannot be matched to the request does not.
        let reply = read_reply(&line, id);
        let matched = serde_json::from_str::<Reply>(line.trim()).is_ok_and(|r| r.id == id);
        if !matched {
            self.broken.store(true, Ordering::SeqCst);
        }
        reply
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helper_is_found_by_override_or_next_to_the_app() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(find_binary(None, Some(dir.path())), None);
        let bundled = dir.path().join(BINARY);
        std::fs::write(&bundled, b"x").unwrap();
        assert_eq!(find_binary(None, Some(dir.path())), Some(bundled.clone()));
        let other = dir.path().join("other");
        std::fs::write(&other, b"x").unwrap();
        assert_eq!(
            find_binary(Some(other.clone().into()), Some(dir.path())),
            Some(other)
        );
        // An override that names nothing falls back to the bundled helper.
        assert_eq!(
            find_binary(Some("/nowhere/helper".into()), Some(dir.path())),
            Some(bundled)
        );
        assert_eq!(find_binary(Some("".into()), None), None);
    }

    #[test]
    fn a_request_is_one_json_line_then_little_endian_samples() {
        assert_eq!(
            request_line(3, 16000, Some("en")),
            "{\"id\":3,\"language\":\"en\",\"samples\":16000}\n"
        );
        assert_eq!(request_line(4, 0, None), "{\"id\":4,\"samples\":0}\n");
        assert_eq!(request_line(4, 0, Some("")), "{\"id\":4,\"samples\":0}\n");
        assert_eq!(sample_bytes(&[1.0, -0.5]), [0, 0, 128, 63, 0, 0, 0, 191]);
    }

    #[test]
    fn replies_are_matched_to_their_request() {
        assert_eq!(
            read_reply(r#"{"id":1,"text":"hello"}"#, 1).unwrap(),
            "hello"
        );
        assert_eq!(read_reply(r#"{"id":1,"text":""}"#, 1).unwrap(), "");
        assert_eq!(
            read_reply(r#"{"id":1,"error":"too short"}"#, 1).unwrap_err(),
            "too short"
        );
        assert!(read_reply(r#"{"id":2,"text":"hello"}"#, 1).is_err());
        assert!(read_reply("not json", 1).is_err());
        assert!(read_reply(r#"{"id":1}"#, 1).is_err());
    }

    #[test]
    fn longer_audio_is_given_longer() {
        assert_eq!(run_timeout(0), Duration::from_secs(60));
        assert_eq!(run_timeout(16_000 * 30), Duration::from_secs(180));
    }

    /// The staged helper (Tauri needs it to build this crate at all).
    fn staged_helper() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("binaries")
            .join(format!("{}-{}", BINARY, env!("TAURI_ENV_TARGET_TRIPLE")))
    }

    #[tokio::test]
    async fn a_model_that_cannot_be_loaded_is_an_error_not_a_hang() {
        let dir = tempfile::tempdir().unwrap();
        let not_a_model = dir.path().join("empty.gguf");
        std::fs::write(&not_a_model, b"not a model").unwrap();
        let error = Helper::start(&staged_helper(), &not_a_model)
            .await
            .err()
            .expect("a file that is not a model must not load");
        assert!(error.contains("Could not load the model"), "{}", error);
    }

    /// The real thing. Needs a model and a 16 kHz mono 16-bit WAV:
    /// COHERE_TEST_MODEL=... COHERE_TEST_WAV=... cargo test --lib helper -- --ignored
    #[tokio::test]
    #[ignore]
    async fn a_real_model_transcribes_a_file_twice() {
        let model = PathBuf::from(std::env::var("COHERE_TEST_MODEL").unwrap());
        let bytes = std::fs::read(std::env::var("COHERE_TEST_WAV").unwrap()).unwrap();
        let data = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
        let samples: Vec<f32> = bytes[data..]
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
            .collect();
        let helper = Helper::start(&staged_helper(), &model).await.unwrap();
        for _ in 0..2 {
            let text = helper.transcribe(&samples, Some("en")).await.unwrap();
            assert!(
                text.to_lowercase().contains("quarterly planning"),
                "{}",
                text
            );
        }
        // Half a second of silence is an empty line or an error, never a hang.
        let _ = helper.transcribe(&vec![0.0; 8000], Some("en")).await;
        assert!(!helper.is_broken());
    }
}
