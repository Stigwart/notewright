//! Downloads one model file: resumable, exact size, SHA-256 checked before
//! the file gets its real name, so a half-written or altered file is never
//! loaded.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

use super::catalog::Spec;

#[derive(Debug, PartialEq)]
pub enum Failure {
    Cancelled,
    Failed(String),
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Failure::Failed(message)
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct Progress {
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: u8,
    pub speed_mbps: f64,
}

pub fn part_path(dir: &Path, spec: &Spec) -> PathBuf {
    dir.join(format!("{}.part", spec.filename))
}

/// 99 at most until the checksum has passed.
pub fn percent(downloaded: u64, total: u64) -> u8 {
    if total == 0 {
        return 0;
    }
    ((downloaded as f64 / total as f64) * 100.0).min(99.0) as u8
}

fn sha256_of(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).map_err(|e| e.to_string())?;
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{:02x}", byte))
        .collect())
}

/// Checks the finished part file and gives it its real name. A file that
/// fails either check is removed, so the next try starts clean.
pub fn finish(dir: &Path, spec: &Spec) -> Result<(), String> {
    let part = part_path(dir, spec);
    let size = std::fs::metadata(&part).map_err(|e| e.to_string())?.len();
    if size != spec.bytes {
        let _ = std::fs::remove_file(&part);
        return Err(format!(
            "The download is {} bytes, expected {}. Please try again.",
            size, spec.bytes
        ));
    }
    let sum = sha256_of(&part)?;
    if !sum.eq_ignore_ascii_case(spec.sha256) {
        let _ = std::fs::remove_file(&part);
        return Err(
            "The downloaded file failed its integrity check. Please try again.".to_string(),
        );
    }
    std::fs::rename(&part, dir.join(spec.filename)).map_err(|e| e.to_string())
}

pub async fn fetch(
    dir: &Path,
    spec: &'static Spec,
    cancel: &CancellationToken,
    on_progress: impl Fn(Progress),
) -> Result<(), Failure> {
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(|e| format!("Could not create the models folder: {}", e))?;
    let part = part_path(dir, spec);
    let mut have = tokio::fs::metadata(&part)
        .await
        .map(|m| m.len())
        .unwrap_or(0);
    if have > spec.bytes {
        let _ = tokio::fs::remove_file(&part).await;
        have = 0;
    }

    if have < spec.bytes {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string())?;
        let mut request = client.get(spec.url);
        if have > 0 {
            request = request.header(reqwest::header::RANGE, format!("bytes={}-", have));
        }
        let response = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(Failure::Cancelled),
            response = request.send() => response.map_err(|e| format!("Could not start the download: {}", e))?,
        };
        let resumed = response.status() == reqwest::StatusCode::PARTIAL_CONTENT;
        if !resumed && response.status() != reqwest::StatusCode::OK {
            return Err(Failure::Failed(format!(
                "The download server answered {}.",
                response.status()
            )));
        }
        if !resumed {
            have = 0; // the server sent the whole file again
        }
        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(resumed)
            .truncate(!resumed)
            .open(&part)
            .await
            .map_err(|e| format!("Could not write the model file: {}", e))?;

        let mut stream = response.bytes_stream();
        let (mut last, mut last_bytes) = (Instant::now(), have);
        loop {
            let chunk = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    let _ = file.flush().await;
                    return Err(Failure::Cancelled);
                }
                chunk = tokio::time::timeout(Duration::from_secs(60), stream.next()) => chunk,
            };
            let chunk = match chunk {
                Err(_) => return Err(Failure::Failed("The download stalled. Try again to carry on from where it stopped.".into())),
                Ok(None) => break,
                Ok(Some(Err(e))) => return Err(Failure::Failed(format!("The download was interrupted: {}. Try again to carry on from where it stopped.", e))),
                Ok(Some(Ok(chunk))) => chunk,
            };
            file.write_all(&chunk)
                .await
                .map_err(|e| format!("Could not write the model file: {}", e))?;
            have += chunk.len() as u64;
            if have > spec.bytes {
                drop(file);
                let _ = tokio::fs::remove_file(&part).await;
                return Err(Failure::Failed(
                    "The download was larger than expected. Please try again.".into(),
                ));
            }
            let elapsed = last.elapsed();
            if elapsed >= Duration::from_millis(400) {
                let speed = (have - last_bytes) as f64 / 1_048_576.0 / elapsed.as_secs_f64();
                on_progress(Progress {
                    downloaded_bytes: have,
                    total_bytes: spec.bytes,
                    percent: percent(have, spec.bytes),
                    speed_mbps: speed,
                });
                (last, last_bytes) = (Instant::now(), have);
            }
        }
        file.flush()
            .await
            .map_err(|e| format!("Could not write the model file: {}", e))?;
    }

    if cancel.is_cancelled() {
        return Err(Failure::Cancelled);
    }
    // The file's own spec, not one looked up by name: the speaker models
    // (fork/voices) are downloaded with this too and are not in the catalog.
    let dir = dir.to_path_buf();
    tokio::task::spawn_blocking(move || finish(&dir, spec))
        .await
        .map_err(|e| e.to_string())?
        .map_err(Failure::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    // SHA-256 of the five bytes "hello".
    const HELLO: Spec = Spec {
        name: "test",
        filename: "hello.gguf",
        url: "https://example.invalid/hello.gguf",
        bytes: 5,
        sha256: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824",
    };

    #[test]
    fn a_complete_correct_file_gets_its_real_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(part_path(dir.path(), &HELLO), b"hello").unwrap();
        finish(dir.path(), &HELLO).unwrap();
        assert!(dir.path().join("hello.gguf").is_file());
        assert!(!part_path(dir.path(), &HELLO).exists());
    }

    #[test]
    fn a_short_or_altered_file_is_removed_and_never_named() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(part_path(dir.path(), &HELLO), b"hell").unwrap();
        assert!(finish(dir.path(), &HELLO)
            .unwrap_err()
            .contains("expected 5"));
        assert!(!part_path(dir.path(), &HELLO).exists());

        std::fs::write(part_path(dir.path(), &HELLO), b"jello").unwrap();
        assert!(finish(dir.path(), &HELLO)
            .unwrap_err()
            .contains("integrity"));
        assert!(!part_path(dir.path(), &HELLO).exists());
        assert!(!dir.path().join("hello.gguf").exists());
    }

    #[test]
    fn progress_stays_below_100_until_checked() {
        assert_eq!(percent(0, 0), 0);
        assert_eq!(percent(50, 200), 25);
        assert_eq!(percent(200, 200), 99);
    }
}
