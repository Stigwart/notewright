//! FORK: which model writes the transcript while a meeting is recorded (TR-1).
//!
//! With two passes switched on, the live transcript comes from the fast
//! Parakeet model and the model chosen in Settings is kept for the final
//! transcript. If Parakeet has not been downloaded the chosen model is used
//! for both, as before.

use tauri::{AppHandle, Manager, Runtime};

use crate::api::api::TranscriptConfig;
use crate::config::DEFAULT_PARAKEET_MODEL;
use crate::state::AppState;

pub const LIVE_PROVIDER: &str = "parakeet";

fn choose(
    chosen: Option<TranscriptConfig>,
    two_passes: bool,
    parakeet_ready: bool,
) -> Option<TranscriptConfig> {
    if two_passes && parakeet_ready {
        Some(TranscriptConfig {
            provider: LIVE_PROVIDER.to_string(),
            model: DEFAULT_PARAKEET_MODEL.to_string(),
            api_key: None,
        })
    } else {
        chosen
    }
}

fn parakeet_ready<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.path()
        .app_data_dir()
        .map(|dir| {
            let model = dir
                .join("models")
                .join("parakeet")
                .join(DEFAULT_PARAKEET_MODEL);
            // A download in progress has the folder but not yet every file.
            [
                "encoder-model.int8.onnx",
                "decoder_joint-model.int8.onnx",
                "nemo128.onnx",
                "vocab.txt",
            ]
            .iter()
            .all(|file| model.join(file).is_file())
        })
        .unwrap_or(false)
}

/// True when the live transcript and the final one use different models.
pub fn is_separate<R: Runtime>(app: &AppHandle<R>) -> bool {
    super::settings::load(app).enabled && parakeet_ready(app)
}

/// True if switching two passes on would give a separate live model.
pub fn would_be_separate<R: Runtime>(app: &AppHandle<R>) -> bool {
    parakeet_ready(app)
}

/// Stands in for `api_get_transcript_config` wherever the recorder asks which
/// model to use (same arguments, so the upstream call sites change by a name).
pub async fn live_config<R: Runtime>(
    app: AppHandle<R>,
    state: tauri::State<'_, AppState>,
    auth_token: Option<String>,
) -> Result<Option<TranscriptConfig>, String> {
    let separate = is_separate(&app);
    let chosen = crate::api::api::api_get_transcript_config(app, state, auth_token).await?;
    Ok(choose(chosen, separate, separate))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen() -> Option<TranscriptConfig> {
        Some(TranscriptConfig {
            provider: "localWhisper".into(),
            model: "large-v3-turbo".into(),
            api_key: None,
        })
    }

    #[test]
    fn the_fast_model_is_used_live_only_when_two_passes_are_on_and_it_is_installed() {
        let live = choose(chosen(), true, true).unwrap();
        assert_eq!(live.provider, "parakeet");
        assert_eq!(live.model, DEFAULT_PARAKEET_MODEL);
        assert_eq!(
            choose(chosen(), false, true).unwrap().model,
            "large-v3-turbo"
        );
        assert_eq!(
            choose(chosen(), true, false).unwrap().model,
            "large-v3-turbo"
        );
        assert!(choose(None, false, true).is_none());
    }
}
