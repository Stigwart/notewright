//! FORK: RD-5 - writes down a short voice capture with one of the meeting
//! models: the "during the meeting" model while I speak, the "after the
//! meeting" model when I stop. The audio and the words are private: never
//! logged, never written to disk (RD-14).

use tauri::{AppHandle, Runtime};

use crate::fork::cohere;
use crate::fork::models::catalog::PARAKEET;
use crate::fork::models::choice::ModelRef;

/// 16 kHz mono.
pub const RATE: usize = 16_000;
/// Whisper reads at most 30 seconds at once; shorter pieces also keep the
/// live words coming.
const MAX_PIECE: usize = RATE * 25;
/// A piece shorter than this is a click, not a word.
const MIN_PIECE: usize = RATE / 10;

/// The spoken parts of the audio, each short enough for any model. A
/// capture the speech detector cannot read comes back whole.
pub async fn speech(mut samples: Vec<f32>, redemption_ms: u32) -> Vec<Vec<f32>> {
    in_range(&mut samples);
    let found = tokio::task::spawn_blocking(move || {
        let segments = crate::audio::vad::get_speech_chunks(&samples, redemption_ms);
        (samples, segments)
    })
    .await;
    let pieces: Vec<Vec<f32>> = match found {
        Ok((_, Ok(segments))) => segments.into_iter().map(|s| s.samples).collect(),
        Ok((samples, Err(e))) => {
            log::warn!("Voice action: speech detection failed: {}", e);
            vec![samples]
        }
        Err(e) => {
            log::warn!("Voice action: speech detection stopped: {}", e);
            Vec::new()
        }
    };
    pieces
        .into_iter()
        .filter(|piece| piece.len() >= MIN_PIECE)
        .flat_map(|piece| {
            piece
                .chunks(MAX_PIECE)
                .map(<[f32]>::to_vec)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Keeps every sample between -1 and 1. Changing the rate of loud sound can
/// overshoot by a little, and the speech detector refuses audio that does.
fn in_range(samples: &mut [f32]) {
    for sample in samples.iter_mut() {
        *sample = if sample.is_finite() {
            sample.clamp(-1.0, 1.0)
        } else {
            0.0
        };
    }
}

/// True when the model runs in one of the app's two built-in engines, which
/// hold a single model each (a Cohere model has a helper of its own).
pub fn shares_an_engine(model: &ModelRef) -> bool {
    model.provider != cohere::PROVIDER
}

/// True when both models need the same built-in engine.
pub fn same_engine(a: &ModelRef, b: &ModelRef) -> bool {
    shares_an_engine(a) && shares_an_engine(b) && a.provider == b.provider
}

/// One piece of speech as text.
pub async fn piece<R: Runtime>(
    app: &AppHandle<R>,
    model: &ModelRef,
    samples: Vec<f32>,
) -> Result<String, String> {
    let language = crate::get_language_preference_internal();
    let text = match model.provider.as_str() {
        cohere::PROVIDER => {
            cohere::batch::transcribe(&model.model, &samples, language.as_deref()).await?
        }
        PARAKEET => {
            let engine =
                crate::audio::retranscription::get_or_init_parakeet(app, Some(&model.model))
                    .await
                    .map_err(|e| e.to_string())?;
            engine
                .transcribe_audio(samples)
                .await
                .map_err(|e| e.to_string())?
        }
        _ => {
            let engine =
                crate::audio::retranscription::get_or_init_whisper(app, Some(&model.model))
                    .await
                    .map_err(|e| e.to_string())?;
            engine
                .transcribe_audio_with_confidence(samples, language)
                .await
                .map(|(text, _, _)| text)
                .map_err(|e| e.to_string())?
        }
    };
    Ok(text.trim().to_string())
}

/// Every piece as one text. Fails if any piece fails, so a half-written
/// final pass never replaces the live words.
pub async fn all<R: Runtime>(
    app: &AppHandle<R>,
    model: &ModelRef,
    pieces: Vec<Vec<f32>>,
) -> Result<String, String> {
    let mut texts = Vec::new();
    for samples in pieces {
        let text = piece(app, model, samples).await?;
        if !text.is_empty() {
            texts.push(text);
        }
    }
    Ok(texts.join(" "))
}

/// Frees a model a voice action loaded, as a batch job does.
pub async fn unload(model: &ModelRef) {
    match model.provider.as_str() {
        cohere::PROVIDER => cohere::batch::unload_after_batch(&model.model).await,
        provider => crate::audio::common::unload_engine_after_batch(provider == PARAKEET).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_built_in_engines_clash() {
        let nano = ModelRef::new(cohere::PROVIDER, "cohere-transcribe-2.0-nano");
        let full = ModelRef::new(cohere::PROVIDER, "cohere-transcribe-2.0");
        let small = ModelRef::new("localWhisper", "small");
        let large = ModelRef::new("localWhisper", "large-v3-turbo");
        let parakeet = ModelRef::new(PARAKEET, "parakeet-tdt-0.6b-v3-int8");
        assert!(!same_engine(&nano, &full));
        assert!(same_engine(&small, &large));
        assert!(!same_engine(&small, &parakeet));
        assert!(!same_engine(&parakeet, &full));
        assert!(same_engine(&parakeet, &parakeet));
    }

    #[test]
    fn samples_are_kept_in_range() {
        let mut samples = vec![0.5, 1.2, -1.01, f32::NAN, f32::INFINITY];
        in_range(&mut samples);
        assert_eq!(samples, vec![0.5, 1.0, -1.0, 0.0, 0.0]);
    }

    /// The fault of 17 December 2026: loud audio overshot after its rate
    /// was changed, the detector refused it, and the capture came back as
    /// one unsplit piece.
    #[tokio::test]
    async fn sound_that_overshoots_is_still_read() {
        let loud: Vec<f32> = (0..RATE * 2)
            .map(|i| 1.3 * (i as f32 * 0.05).sin())
            .collect();
        let mut clipped = loud.clone();
        in_range(&mut clipped);
        assert!(crate::audio::vad::get_speech_chunks(&clipped, 500).is_ok());
        // Nothing reaches a model out of range.
        for piece in speech(loud, 500).await {
            assert!(piece.iter().all(|s| (-1.0..=1.0).contains(s)));
        }
    }

    #[tokio::test]
    async fn silence_has_no_speech() {
        assert!(speech(vec![0.0; RATE * 2], 500).await.is_empty());
        assert!(speech(Vec::new(), 500).await.is_empty());
    }
}
