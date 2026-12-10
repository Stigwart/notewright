//! Which model writes the live transcript and which the final one.
//!
//! The "after the meeting" choice is upstream's `transcript_settings` row
//! (imports and "Retranscribe" use it too). The "during the meeting" choice is
//! kept here. Until one is saved, an install from before CT-9 behaves as it
//! did: Parakeet live when two passes are on and it is installed, otherwise
//! the one chosen model for both (decision CT-11).

use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_store::StoreExt;

use super::catalog::{self, PARAKEET, WHISPER};
use crate::database::repositories::setting::SettingsRepository;
use crate::fork::cohere;
use crate::state::AppState;

const STORE_FILE: &str = "transcription_models.json";
const STORE_KEY: &str = "settings";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelRef {
    pub provider: String,
    pub model: String,
}

impl ModelRef {
    pub fn new(provider: &str, model: &str) -> Self {
        Self {
            provider: provider.to_string(),
            model: model.to_string(),
        }
    }

    fn of(entry: &catalog::Entry) -> Self {
        Self::new(entry.provider, entry.model)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stored {
    /// None = never chosen (an install from before CT-9, or a new one).
    pub live: Option<ModelRef>,
    /// The one-time "better models are available" offer was answered (CT-11).
    pub switch_offer_answered: bool,
}

pub fn load<R: Runtime>(app: &AppHandle<R>) -> Stored {
    app.store(STORE_FILE)
        .ok()
        .and_then(|store| store.get(STORE_KEY))
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}

pub fn save<R: Runtime>(app: &AppHandle<R>, stored: &Stored) -> Result<(), String> {
    let store = app
        .store(STORE_FILE)
        .map_err(|e| format!("Could not open the model settings: {}", e))?;
    store.set(
        STORE_KEY,
        serde_json::to_value(stored).map_err(|e| e.to_string())?,
    );
    store
        .save()
        .map_err(|e| format!("Could not save the model settings: {}", e))
}

/// True if the model's files are in `models_dir` (the app's `models` folder).
pub fn is_installed(models_dir: &Path, model: &ModelRef) -> bool {
    match model.provider.as_str() {
        cohere::PROVIDER => cohere::engine::installed_in(models_dir, &model.model),
        PARAKEET => {
            let dir = models_dir.join("parakeet").join(&model.model);
            // A download in progress has the folder but not yet every file.
            [
                "encoder-model.int8.onnx",
                "decoder_joint-model.int8.onnx",
                "nemo128.onnx",
                "vocab.txt",
            ]
            .iter()
            .all(|file| dir.join(file).is_file())
        }
        WHISPER => crate::config::WHISPER_MODEL_CATALOG
            .iter()
            .find(|(name, ..)| *name == model.model)
            .is_some_and(|(_, filename, size_mb, ..)| {
                // As the Whisper engine: at least 90% of the expected size.
                std::fs::metadata(models_dir.join(filename))
                    .map(|meta| meta.len() >= u64::from(*size_mb) * 1_048_576 * 9 / 10)
                    .unwrap_or(false)
            }),
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub model: ModelRef,
    /// The model asked for, when it is not installed and another is used.
    pub instead_of: Option<ModelRef>,
}

fn first_installed<'a>(
    candidates: impl IntoIterator<Item = &'a ModelRef>,
    installed: &dyn Fn(&ModelRef) -> bool,
) -> Option<ModelRef> {
    candidates
        .into_iter()
        .find(|model| installed(model))
        .cloned()
}

fn resolve(
    wanted: ModelRef,
    then: &[Option<&ModelRef>],
    group_first: catalog::Group,
    installed: &dyn Fn(&ModelRef) -> bool,
) -> Resolved {
    if installed(&wanted) {
        return Resolved {
            model: wanted,
            instead_of: None,
        };
    }
    // Decision CT-12: the best installed model, never a blocked recording.
    let listed: Vec<ModelRef> = catalog::ENTRIES
        .iter()
        .filter(|entry| entry.group == group_first)
        .chain(
            catalog::ENTRIES
                .iter()
                .filter(|entry| entry.group != group_first),
        )
        .map(ModelRef::of)
        .collect();
    let others: Vec<&ModelRef> = then.iter().flatten().copied().collect();
    match first_installed(listed.iter().chain(others), installed) {
        Some(model) => Resolved {
            model,
            instead_of: Some(wanted),
        },
        // Nothing is installed: the caller reports the wanted model as missing.
        None => Resolved {
            model: wanted,
            instead_of: None,
        },
    }
}

/// The model for the live transcript.
pub fn resolve_live(
    stored_live: Option<ModelRef>,
    after: Option<&ModelRef>,
    two_passes: bool,
    installed: &dyn Fn(&ModelRef) -> bool,
) -> Option<Resolved> {
    let parakeet = ModelRef::new(PARAKEET, crate::config::DEFAULT_PARAKEET_MODEL);
    let wanted = match stored_live {
        Some(live) => live,
        // Before CT-9: Parakeet when two passes are on and it is installed,
        // otherwise the one chosen model.
        None if two_passes && installed(&parakeet) => parakeet,
        None => after.cloned()?,
    };
    Some(resolve(wanted, &[after], catalog::Group::Small, installed))
}

/// The model for the final transcript, imports and "Retranscribe".
pub fn resolve_after(
    after: Option<&ModelRef>,
    live: Option<&ModelRef>,
    installed: &dyn Fn(&ModelRef) -> bool,
) -> Option<Resolved> {
    Some(resolve(
        after.cloned()?,
        &[live],
        catalog::Group::Large,
        installed,
    ))
}

pub fn models_dir<R: Runtime>(app: &AppHandle<R>) -> Option<std::path::PathBuf> {
    app.path().app_data_dir().ok().map(|dir| dir.join("models"))
}

/// The "after the meeting" choice as saved, without any fallback.
pub async fn saved_after<R: Runtime>(app: &AppHandle<R>) -> Option<ModelRef> {
    let state = app.try_state::<AppState>()?;
    SettingsRepository::get_transcript_config(state.db_manager.pool())
        .await
        .ok()
        .flatten()
        .filter(|config| !config.model.is_empty())
        .map(|config| ModelRef::new(&config.provider, &config.model))
}

/// The live model for a recording starting now.
pub async fn live<R: Runtime>(app: &AppHandle<R>) -> Option<Resolved> {
    let dir = models_dir(app)?;
    let after = saved_after(app).await;
    let two_passes = crate::fork::final_transcript::settings::load(app).enabled;
    resolve_live(load(app).live, after.as_ref(), two_passes, &|model| {
        is_installed(&dir, model)
    })
}

/// The model for a final transcript, import or retranscription starting now.
pub async fn after<R: Runtime>(app: &AppHandle<R>) -> Option<Resolved> {
    let dir = models_dir(app)?;
    let after = saved_after(app).await;
    let live = load(app).live;
    resolve_after(after.as_ref(), live.as_ref(), &|model| {
        is_installed(&dir, model)
    })
}

/// The name shown to the user for a model, catalogued or not.
pub fn label(model: &ModelRef) -> String {
    catalog::find(&model.provider, &model.model)
        .map(|entry| entry.label.to_string())
        .unwrap_or_else(|| model.model.clone())
}

/// What to tell the user when another model stands in (decision CT-12).
pub fn stand_in_message(resolved: &Resolved, when: &str) -> Option<String> {
    let wanted = resolved.instead_of.as_ref()?;
    Some(format!(
        "{} is not downloaded, so {} is writing the transcript {}. Download it in Settings → Transcription.",
        label(wanted),
        label(&resolved.model),
        when
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork::cohere::catalog::{COMPACT, FULL, NANO};

    fn nano() -> ModelRef {
        ModelRef::new(cohere::PROVIDER, NANO)
    }
    fn full() -> ModelRef {
        ModelRef::new(cohere::PROVIDER, FULL)
    }
    fn parakeet() -> ModelRef {
        ModelRef::new(PARAKEET, crate::config::DEFAULT_PARAKEET_MODEL)
    }
    fn turbo() -> ModelRef {
        ModelRef::new(WHISPER, "large-v3-turbo")
    }
    fn have(list: &'static [fn() -> ModelRef]) -> impl Fn(&ModelRef) -> bool {
        move |model| list.iter().any(|f| &f() == model)
    }

    #[test]
    fn the_chosen_live_model_is_used_when_it_is_installed() {
        let live = resolve_live(Some(nano()), Some(&full()), true, &have(&[nano, full])).unwrap();
        assert_eq!(live.model, nano());
        assert_eq!(live.instead_of, None);
        // Also with two passes off: the live choice is its own setting now.
        let live = resolve_live(Some(nano()), Some(&full()), false, &have(&[nano, full])).unwrap();
        assert_eq!(live.model, nano());
    }

    #[test]
    fn an_install_from_before_keeps_working_as_it_did() {
        // Two passes on, Parakeet installed: Parakeet live (TR-1).
        let live = resolve_live(None, Some(&turbo()), true, &have(&[parakeet, turbo])).unwrap();
        assert_eq!((live.model, live.instead_of), (parakeet(), None));
        // Two passes off, or Parakeet missing: the one chosen model.
        let live = resolve_live(None, Some(&turbo()), false, &have(&[parakeet, turbo])).unwrap();
        assert_eq!(live.model, turbo());
        let live = resolve_live(None, Some(&turbo()), true, &have(&[turbo])).unwrap();
        assert_eq!((live.model, live.instead_of), (turbo(), None));
        assert!(resolve_live(None, None, false, &have(&[])).is_none());
    }

    #[test]
    fn a_missing_live_model_falls_back_to_the_best_small_one_installed() {
        let live = resolve_live(
            Some(nano()),
            Some(&turbo()),
            true,
            &have(&[parakeet, turbo]),
        )
        .unwrap();
        assert_eq!(live.model, parakeet());
        assert_eq!(live.instead_of, Some(nano()));
        // No small model at all: a large one, rather than no transcript.
        let live = resolve_live(Some(nano()), Some(&turbo()), true, &have(&[turbo])).unwrap();
        assert_eq!(live.model, turbo());
        assert_eq!(live.instead_of, Some(nano()));
    }

    #[test]
    fn a_missing_final_model_falls_back_large_first() {
        let after = resolve_after(Some(&full()), Some(&nano()), &have(&[nano, turbo])).unwrap();
        assert_eq!(after.model, turbo());
        assert_eq!(after.instead_of, Some(full()));
        let after = resolve_after(Some(&full()), Some(&nano()), &have(&[nano])).unwrap();
        assert_eq!(after.model, nano());
        let after = resolve_after(Some(&full()), None, &have(&[full])).unwrap();
        assert_eq!((after.model, after.instead_of), (full(), None));
    }

    #[test]
    fn a_model_outside_the_list_still_works_and_can_stand_in() {
        // Someone who only ever downloaded Whisper "small".
        fn small() -> ModelRef {
            ModelRef::new(WHISPER, "small")
        }
        let after = resolve_after(Some(&small()), None, &have(&[small])).unwrap();
        assert_eq!((after.model, after.instead_of), (small(), None));
        let live = resolve_live(Some(nano()), Some(&small()), true, &have(&[small])).unwrap();
        assert_eq!(live.model, small());
    }

    #[test]
    fn with_nothing_installed_the_wanted_model_is_reported() {
        let live = resolve_live(Some(nano()), Some(&full()), true, &have(&[])).unwrap();
        assert_eq!((live.model, live.instead_of), (nano(), None));
    }

    #[test]
    fn the_stand_in_message_names_both_models() {
        let resolved = Resolved {
            model: parakeet(),
            instead_of: Some(nano()),
        };
        let message = stand_in_message(&resolved, "during this meeting").unwrap();
        assert!(message.starts_with(
            "Cohere Transcribe 2.0 Nano is not downloaded, so Parakeet v3 is writing"
        ));
        let plain = Resolved {
            model: nano(),
            instead_of: None,
        };
        assert!(stand_in_message(&plain, "now").is_none());
        assert_eq!(
            label(&ModelRef::new(cohere::PROVIDER, COMPACT)),
            "Cohere Transcribe 2.0 Compact"
        );
        assert_eq!(label(&ModelRef::new(WHISPER, "small")), "small");
    }

    #[test]
    fn installed_files_are_recognised_per_engine() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!is_installed(dir.path(), &turbo()));
        assert!(!is_installed(dir.path(), &parakeet()));
        assert!(!is_installed(
            dir.path(),
            &ModelRef::new("deepgram", "nova")
        ));

        let file = dir.path().join("ggml-large-v3-turbo.bin");
        std::fs::File::create(&file).unwrap().set_len(10).unwrap();
        assert!(!is_installed(dir.path(), &turbo()), "a stub is not a model");
        std::fs::File::create(&file)
            .unwrap()
            .set_len(1549 * 1_048_576)
            .unwrap();
        assert!(is_installed(dir.path(), &turbo()));

        let pk = dir
            .path()
            .join("parakeet")
            .join(crate::config::DEFAULT_PARAKEET_MODEL);
        std::fs::create_dir_all(&pk).unwrap();
        for file in [
            "encoder-model.int8.onnx",
            "decoder_joint-model.int8.onnx",
            "nemo128.onnx",
        ] {
            std::fs::write(pk.join(file), b"x").unwrap();
        }
        assert!(!is_installed(dir.path(), &parakeet()), "still downloading");
        std::fs::write(pk.join("vocab.txt"), b"x").unwrap();
        assert!(is_installed(dir.path(), &parakeet()));
    }
}
