//! The live-transcript side: one Cohere model behind upstream's provider trait.

use async_trait::async_trait;

use crate::audio::transcription::provider::{
    TranscriptResult, TranscriptionError, TranscriptionProvider,
};

pub struct CohereProvider {
    model: String,
}

impl CohereProvider {
    pub fn new(model: String) -> Self {
        Self { model }
    }
}

/// Whisper's "auto" and "auto-translate" mean "detect it" here.
pub fn language_hint(preference: Option<String>) -> Option<String> {
    preference.filter(|l| !l.is_empty() && !l.starts_with("auto"))
}

#[async_trait]
impl TranscriptionProvider for CohereProvider {
    async fn transcribe(
        &self,
        audio: Vec<f32>,
        language: Option<String>,
    ) -> Result<TranscriptResult, TranscriptionError> {
        let engine = super::engine::engine().map_err(TranscriptionError::EngineFailed)?;
        let language = language_hint(language);
        engine
            .transcribe(&self.model, &audio, language.as_deref())
            .await
            .map(|text| TranscriptResult {
                text: text.trim().to_string(),
                confidence: None,
                is_partial: false,
            })
            .map_err(TranscriptionError::EngineFailed)
    }

    async fn is_model_loaded(&self) -> bool {
        match super::engine::engine() {
            Ok(engine) => engine.is_loaded(&self.model).await,
            Err(_) => false,
        }
    }

    async fn get_current_model(&self) -> Option<String> {
        Some(self.model.clone())
    }

    fn provider_name(&self) -> &'static str {
        "Cohere"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_settings_leave_the_language_to_the_model() {
        assert_eq!(language_hint(Some("en".into())), Some("en".into()));
        assert_eq!(language_hint(Some("auto".into())), None);
        assert_eq!(language_hint(Some("auto-translate".into())), None);
        assert_eq!(language_hint(Some("".into())), None);
        assert_eq!(language_hint(None), None);
    }
}
