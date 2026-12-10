//! FORK: CT-4 - the two small model files speaker separation needs, each
//! pinned by its exact size and SHA-256, and their download.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tokio_util::sync::CancellationToken;

use crate::fork::cohere::catalog::Spec;
use crate::fork::cohere::download::{self, Failure};

/// Sent to the windows whenever the download's state changes.
pub const EVENT_STATUS: &str = "fork-voices-status";

/// Finds where speech is and when the speaker changes. pyannote
/// segmentation 3.0 (MIT), converted to ONNX by the sherpa-onnx project.
pub const SEGMENTATION: Spec = Spec {
    name: "pyannote-segmentation-3.0",
    filename: "pyannote-segmentation-3.0.onnx",
    url: "https://huggingface.co/csukuangfj/sherpa-onnx-pyannote-segmentation-3-0/resolve/9403a6902bb58e3d5ae8c7e77c3422de279db2e0/model.onnx",
    bytes: 5_992_913,
    sha256: "220ad67ca923bef2fa91f2390c786097bf305bceb5e261d4af67b38e938e1079",
};

/// Tells one voice from another. WeSpeaker CAM++ trained on English-language
/// speech (VoxCeleb; Apache 2.0), from the sherpa-onnx project's release
/// files. CT-18: it replaced a model trained on Chinese speech that split one
/// English speaker into several and took three and a half times as long.
pub const EMBEDDING: Spec = Spec {
    name: "wespeaker-en-voxceleb-campplus",
    filename: "wespeaker-en-voxceleb-campplus.onnx",
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/wespeaker_en_voxceleb_CAM%2B%2B.onnx",
    bytes: 29_281_675,
    sha256: "00eddc01af58afef93d870df1138e41711619b4b7c1c505b48106ee003daa833",
};

pub const SPECS: [&Spec; 2] = [&SEGMENTATION, &EMBEDDING];

static DIR: OnceLock<PathBuf> = OnceLock::new();
static DOWNLOADING: AtomicBool = AtomicBool::new(false);
static PERCENT: AtomicU8 = AtomicU8::new(0);
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);

/// Called once at startup, beside the other model folders.
pub fn init<R: Runtime>(app: &AppHandle<R>) {
    if let Ok(data) = app.path().app_data_dir() {
        let _ = DIR.set(data.join("models").join("speakers"));
    }
}

fn on_disk(dir: &Path, spec: &Spec) -> bool {
    std::fs::metadata(dir.join(spec.filename))
        .map(|meta| meta.is_file() && meta.len() == spec.bytes)
        .unwrap_or(false)
}

pub fn installed_in(dir: &Path) -> bool {
    SPECS.iter().all(|spec| on_disk(dir, spec))
}

/// The segmentation and embedding files, when both are downloaded.
pub fn installed() -> Option<(PathBuf, PathBuf)> {
    let dir = DIR.get()?;
    installed_in(dir).then(|| {
        (
            dir.join(SEGMENTATION.filename),
            dir.join(EMBEDDING.filename),
        )
    })
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Status {
    /// ready | downloading | missing | failed
    pub state: &'static str,
    pub percent: u8,
    pub error: Option<String>,
    pub download_mb: u64,
}

pub fn status() -> Status {
    let error = LAST_ERROR.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let state = if installed().is_some() {
        "ready"
    } else if DOWNLOADING.load(Ordering::SeqCst) {
        "downloading"
    } else if error.is_some() {
        "failed"
    } else {
        "missing"
    };
    Status {
        state,
        percent: PERCENT.load(Ordering::SeqCst),
        error: error.filter(|_| state == "failed"),
        download_mb: SPECS.iter().map(|spec| spec.bytes).sum::<u64>() / 1_000_000,
    }
}

/// Share of the whole download done, given the bytes of the file in progress.
fn overall_percent(done_before: u64, in_this_file: u64) -> u8 {
    let total: u64 = SPECS.iter().map(|spec| spec.bytes).sum();
    download::percent(done_before + in_this_file, total)
}

/// Downloads whatever is missing, in the background. Does nothing if the
/// files are there or a download is already running.
pub fn ensure<R: Runtime>(app: &AppHandle<R>) {
    let Some(dir) = DIR.get() else { return };
    if installed_in(dir) || DOWNLOADING.swap(true, Ordering::SeqCst) {
        return;
    }
    *LAST_ERROR.lock().unwrap_or_else(|e| e.into_inner()) = None;
    PERCENT.store(0, Ordering::SeqCst);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = app.emit(EVENT_STATUS, status());
        let never = CancellationToken::new();
        let mut done_before = 0u64;
        let mut failure = None;
        for spec in SPECS {
            if !on_disk(dir, spec) {
                let progress_app = app.clone();
                let result = download::fetch(dir, spec, &never, |progress| {
                    let percent = overall_percent(done_before, progress.downloaded_bytes);
                    if PERCENT.swap(percent, Ordering::SeqCst) != percent {
                        let _ = progress_app.emit(EVENT_STATUS, status());
                    }
                })
                .await;
                match result {
                    Ok(()) => {}
                    Err(Failure::Cancelled) => failure = Some("The download stopped.".to_string()),
                    Err(Failure::Failed(error)) => failure = Some(error),
                }
                if failure.is_some() {
                    break;
                }
            }
            done_before += spec.bytes;
        }
        if let Some(error) = &failure {
            log::error!("Speaker models: download failed: {}", error);
        } else {
            log::info!("Speaker models: downloaded");
        }
        *LAST_ERROR.lock().unwrap_or_else(|e| e.into_inner()) = failure;
        DOWNLOADING.store(false, Ordering::SeqCst);
        let _ = app.emit(EVENT_STATUS, status());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_files_are_pinned_by_size_and_checksum() {
        for spec in SPECS {
            assert!(spec.url.starts_with("https://"));
            assert_eq!(spec.sha256.len(), 64);
            assert!(spec.sha256.chars().all(|c| c.is_ascii_hexdigit()));
            assert!(spec.bytes > 1_000_000);
            assert!(spec.filename.ends_with(".onnx"));
        }
        let revision = SEGMENTATION.url.split("/resolve/").nth(1).unwrap();
        assert_eq!(revision.split('/').next().unwrap().len(), 40);
        assert_ne!(SEGMENTATION.filename, EMBEDDING.filename);
    }

    #[test]
    fn only_both_files_at_their_exact_size_count_as_installed() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!installed_in(dir.path()));
        let write = |spec: &Spec, bytes: u64| {
            let file = std::fs::File::create(dir.path().join(spec.filename)).unwrap();
            file.set_len(bytes).unwrap();
        };
        write(&SEGMENTATION, SEGMENTATION.bytes);
        assert!(!installed_in(dir.path()));
        write(&EMBEDDING, EMBEDDING.bytes - 1);
        assert!(!installed_in(dir.path()));
        write(&EMBEDDING, EMBEDDING.bytes);
        assert!(installed_in(dir.path()));
    }

    #[test]
    fn progress_counts_both_files_as_one_download() {
        assert_eq!(overall_percent(0, 0), 0);
        assert!(overall_percent(SEGMENTATION.bytes, 0) < 20);
        // 6 MB done and half of 29 MB, of 35 MB in all.
        assert_eq!(overall_percent(SEGMENTATION.bytes, EMBEDDING.bytes / 2), 58);
    }
}
