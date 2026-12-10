//! Which Cohere models are on disk, which are loaded, and their downloads.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use tauri::{AppHandle, Emitter, Manager, Runtime};
use tokio_util::sync::CancellationToken;

use super::catalog::{self, Spec};
use super::download::{self, Failure};
use super::helper::{self, Helper};

pub const EVENT_PROGRESS: &str = "fork-cohere-download-progress";
pub const EVENT_COMPLETE: &str = "fork-cohere-download-complete";
pub const EVENT_ERROR: &str = "fork-cohere-download-error";

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Status {
    Installed,
    Missing,
    Downloading { progress: u8 },
}

struct ActiveDownload {
    cancel: CancellationToken,
    progress: u8,
}

pub struct CohereEngine {
    dir: PathBuf,
    /// One helper process per loaded model.
    loaded: tokio::sync::Mutex<HashMap<String, Arc<Helper>>>,
    downloads: Mutex<HashMap<String, ActiveDownload>>,
}

static ENGINE: OnceLock<CohereEngine> = OnceLock::new();

/// Called once at startup, beside the Whisper and Parakeet folders.
pub fn init<R: Runtime>(app: &AppHandle<R>) {
    if let Ok(data) = app.path().app_data_dir() {
        let _ = ENGINE.set(CohereEngine::new(data.join("models").join("cohere")));
    }
}

pub fn engine() -> Result<&'static CohereEngine, String> {
    ENGINE
        .get()
        .ok_or_else(|| "The Cohere models folder is not ready yet.".to_string())
}

/// True if the model's file is on disk at its exact size. Works before
/// `init`, for code that only has the app's data folder.
pub fn installed_in(models_dir: &Path, name: &str) -> bool {
    catalog::find(name).is_some_and(|spec| {
        std::fs::metadata(models_dir.join("cohere").join(spec.filename))
            .map(|meta| meta.is_file() && meta.len() == spec.bytes)
            .unwrap_or(false)
    })
}

impl CohereEngine {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            loaded: tokio::sync::Mutex::new(HashMap::new()),
            downloads: Mutex::new(HashMap::new()),
        }
    }

    fn spec(name: &str) -> Result<&'static Spec, String> {
        catalog::find(name)
            .ok_or_else(|| format!("'{}' is not a Cohere model Notewright knows.", name))
    }

    pub fn is_installed(&self, name: &str) -> bool {
        catalog::find(name).is_some_and(|spec| {
            std::fs::metadata(self.dir.join(spec.filename))
                .map(|meta| meta.is_file() && meta.len() == spec.bytes)
                .unwrap_or(false)
        })
    }

    pub fn status(&self, name: &str) -> Status {
        if let Some(active) = self
            .downloads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(name)
        {
            return Status::Downloading {
                progress: active.progress,
            };
        }
        if self.is_installed(name) {
            Status::Installed
        } else {
            Status::Missing
        }
    }

    /// The running helper for this model, started if needed. A helper that
    /// failed is replaced.
    pub async fn load(&self, name: &str) -> Result<Arc<Helper>, String> {
        let spec = Self::spec(name)?;
        let mut loaded = self.loaded.lock().await;
        if let Some(helper) = loaded.get(name) {
            if !helper.is_broken() {
                return Ok(helper.clone());
            }
            loaded.remove(name);
        }
        if !self.is_installed(name) {
            return Err(format!(
                "The model '{}' is not downloaded. Download it in Settings → Transcription.",
                name
            ));
        }
        let binary = helper::installed_binary()
            .ok_or("The transcription helper is missing from this copy of Notewright.")?;
        let helper = Arc::new(Helper::start(&binary, &self.dir.join(spec.filename)).await?);
        log::info!("Cohere model '{}' loaded on {}", name, helper.backend);
        loaded.insert(name.to_string(), helper.clone());
        Ok(helper)
    }

    pub async fn is_loaded(&self, name: &str) -> bool {
        self.loaded
            .lock()
            .await
            .get(name)
            .is_some_and(|helper| !helper.is_broken())
    }

    /// Stops the model's helper, which frees its memory.
    pub async fn unload(&self, name: &str) -> bool {
        self.loaded.lock().await.remove(name).is_some()
    }

    pub async fn unload_all(&self) {
        self.loaded.lock().await.clear();
    }

    pub async fn transcribe(
        &self,
        name: &str,
        samples: &[f32],
        language: Option<&str>,
    ) -> Result<String, String> {
        let helper = self.load(name).await?;
        match helper.transcribe(samples, language).await {
            Err(_) if helper.is_broken() => {
                // The helper died: start a fresh one and try this piece once more.
                let helper = self.load(name).await?;
                helper.transcribe(samples, language).await
            }
            other => other,
        }
    }

    pub async fn delete(&self, name: &str) -> Result<(), String> {
        let spec = Self::spec(name)?;
        self.cancel_download(name);
        self.unload(name).await;
        for path in [
            self.dir.join(spec.filename),
            download::part_path(&self.dir, spec),
        ] {
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("Could not delete the model: {}", e)),
            }
        }
        Ok(())
    }

    pub fn cancel_download(&self, name: &str) -> bool {
        match self
            .downloads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(name)
        {
            Some(active) => {
                active.cancel.cancel();
                true
            }
            None => false,
        }
    }

    /// Downloads in the background; progress and the outcome arrive as events.
    pub fn start_download<R: Runtime>(
        &'static self,
        app: AppHandle<R>,
        name: &str,
    ) -> Result<(), String> {
        let spec = Self::spec(name)?;
        if self.is_installed(name) {
            let _ = app.emit(EVENT_COMPLETE, serde_json::json!({ "modelName": name }));
            return Ok(());
        }
        let cancel = CancellationToken::new();
        {
            let mut downloads = self.downloads.lock().unwrap_or_else(|e| e.into_inner());
            if downloads.contains_key(name) {
                return Ok(()); // already on its way
            }
            downloads.insert(
                name.to_string(),
                ActiveDownload {
                    cancel: cancel.clone(),
                    progress: 0,
                },
            );
        }
        tokio::spawn(async move {
            let progress_app = app.clone();
            let result = download::fetch(&self.dir, spec, &cancel, |progress| {
                if let Some(active) = self
                    .downloads
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_mut(spec.name)
                {
                    active.progress = progress.percent;
                }
                let _ = progress_app.emit(
                    EVENT_PROGRESS,
                    serde_json::json!({
                        "modelName": spec.name,
                        "progress": progress.percent,
                        "downloaded_mb": progress.downloaded_bytes as f64 / 1_048_576.0,
                        "total_mb": progress.total_bytes as f64 / 1_048_576.0,
                        "speed_mbps": progress.speed_mbps,
                    }),
                );
            })
            .await;
            self.downloads
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(spec.name);
            match result {
                Ok(()) => {
                    let _ = app.emit(
                        EVENT_COMPLETE,
                        serde_json::json!({ "modelName": spec.name }),
                    );
                }
                Err(Failure::Cancelled) => {
                    let _ = app.emit(
                        EVENT_ERROR,
                        serde_json::json!({ "modelName": spec.name, "cancelled": true, "error": "Download cancelled" }),
                    );
                }
                Err(Failure::Failed(error)) => {
                    log::error!("Download of {} failed: {}", spec.name, error);
                    let _ = app.emit(
                        EVENT_ERROR,
                        serde_json::json!({ "modelName": spec.name, "cancelled": false, "error": error }),
                    );
                }
            }
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_a_file_of_the_exact_size_counts_as_installed() {
        let dir = tempfile::tempdir().unwrap();
        let engine = CohereEngine::new(dir.path().join("cohere"));
        assert_eq!(engine.status(catalog::NANO), Status::Missing);
        std::fs::create_dir_all(dir.path().join("cohere")).unwrap();
        let spec = catalog::find(catalog::NANO).unwrap();
        let file = dir.path().join("cohere").join(spec.filename);
        std::fs::write(&file, b"partial").unwrap();
        assert_eq!(engine.status(catalog::NANO), Status::Missing);
        assert!(!installed_in(dir.path(), catalog::NANO));
        // A sparse file of the right length stands in for the real download.
        std::fs::File::create(&file)
            .unwrap()
            .set_len(spec.bytes)
            .unwrap();
        assert_eq!(engine.status(catalog::NANO), Status::Installed);
        assert!(installed_in(dir.path(), catalog::NANO));
        assert!(!installed_in(dir.path(), "large-v3-turbo"));

        engine.delete(catalog::NANO).await.unwrap();
        assert_eq!(engine.status(catalog::NANO), Status::Missing);
        engine.delete(catalog::NANO).await.unwrap(); // already gone is fine
        assert!(engine.delete("nonsense").await.is_err());
    }

    #[tokio::test]
    async fn a_model_that_is_not_downloaded_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let engine = CohereEngine::new(dir.path().to_path_buf());
        let error = engine
            .transcribe(catalog::FULL, &[0.0; 16000], None)
            .await
            .unwrap_err();
        assert!(error.contains("not downloaded"), "{}", error);
        assert!(!engine.is_loaded(catalog::FULL).await);
    }
}
