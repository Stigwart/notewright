//! The batch side (final transcript, "Retranscribe", imports): upstream's
//! loops ask here when the chosen provider is Cohere.

use super::{engine, provider::language_hint, PROVIDER};

/// The Cohere model a batch job should use, or None for Whisper or Parakeet.
pub fn model_for(provider: Option<&str>, model: Option<&str>) -> Option<String> {
    (provider == Some(PROVIDER)).then(|| model.unwrap_or(super::catalog::FULL).to_string())
}

/// Loads the model before the first piece, so a missing download fails early.
pub async fn prepare(model: &str) -> Result<(), String> {
    engine::engine()?.load(model).await.map(|_| ())
}

pub async fn transcribe(
    model: &str,
    samples: &[f32],
    language: Option<&str>,
) -> Result<String, String> {
    let language = language_hint(language.map(str::to_string));
    engine::engine()?
        .transcribe(model, samples, language.as_deref())
        .await
}

/// Frees the model after a batch job, unless a recording or a voice action
/// is running (it may be using the same model).
pub async fn unload_after_batch(model: &str) {
    if crate::audio::recording_commands::is_recording().await
        || crate::fork::voice::engines_in_use()
    {
        return;
    }
    if let Ok(engine) = engine::engine() {
        engine.unload(model).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_cohere_provider_is_taken() {
        assert_eq!(
            model_for(Some("cohere"), Some("cohere-transcribe-2.0-nano")).as_deref(),
            Some("cohere-transcribe-2.0-nano")
        );
        assert_eq!(
            model_for(Some("cohere"), None).as_deref(),
            Some(super::super::catalog::FULL)
        );
        assert_eq!(model_for(Some("parakeet"), Some("x")), None);
        assert_eq!(
            model_for(Some("localWhisper"), Some("large-v3-turbo")),
            None
        );
        assert_eq!(model_for(None, Some("cohere-transcribe-2.0")), None);
    }
}
