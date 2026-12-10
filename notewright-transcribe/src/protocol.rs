//! The parts of the conversation with the app that need no model.

use serde::Deserialize;

/// Ten minutes of 16 kHz audio: far more than the app ever sends at once.
pub const MAX_SAMPLES: usize = 16_000 * 600;

#[derive(Debug, Deserialize, PartialEq)]
pub struct Request {
    pub id: u64,
    pub samples: usize,
    #[serde(default)]
    pub language: Option<String>,
}

/// One whole side of a meeting can be sent for speaker separation: 6 hours.
pub const MAX_SPEAKER_SAMPLES: usize = 16_000 * 3600 * 6;

/// What the helper was started to do.
#[derive(Debug, PartialEq)]
pub enum Mode {
    /// Speech to text with this model file.
    Transcribe(String),
    /// Who spoke when (CT-4), with these two model files.
    Speakers {
        segmentation: String,
        embedding: String,
    },
}

pub const USAGE: &str = "Usage: notewright-transcribe --model <file.gguf> | --speakers <segmentation.onnx> <embedding.onnx>";

pub fn parse_args(args: impl Iterator<Item = String>) -> Result<Mode, String> {
    let args: Vec<String> = args.collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--model", path] if !path.is_empty() => Ok(Mode::Transcribe(path.to_string())),
        ["--speakers", segmentation, embedding]
            if !segmentation.is_empty() && !embedding.is_empty() =>
        {
            Ok(Mode::Speakers {
                segmentation: segmentation.to_string(),
                embedding: embedding.to_string(),
            })
        }
        _ => Err(USAGE.to_string()),
    }
}

pub fn samples_from_bytes(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_single_model_argument_is_accepted() {
        let args = |list: &[&str]| parse_args(list.iter().map(|s| s.to_string()));
        assert_eq!(
            args(&["--model", "/m.gguf"]).unwrap(),
            Mode::Transcribe("/m.gguf".into())
        );
        assert!(args(&[]).is_err());
        assert!(args(&["--model"]).is_err());
        assert!(args(&["--model", ""]).is_err());
        assert!(args(&["--model", "a", "b"]).is_err());
        assert!(args(&["/m.gguf"]).is_err());
    }

    #[test]
    fn speaker_mode_needs_exactly_two_model_files() {
        let args = |list: &[&str]| parse_args(list.iter().map(|s| s.to_string()));
        assert_eq!(
            args(&["--speakers", "/s.onnx", "/e.onnx"]).unwrap(),
            Mode::Speakers {
                segmentation: "/s.onnx".into(),
                embedding: "/e.onnx".into()
            }
        );
        assert!(args(&["--speakers"]).is_err());
        assert!(args(&["--speakers", "/s.onnx"]).is_err());
        assert!(args(&["--speakers", "/s.onnx", ""]).is_err());
        assert!(args(&["--speakers", "a", "b", "c"]).is_err());
        assert!(args(&["--model", "a", "--speakers", "b", "c"]).is_err());
    }

    #[test]
    fn a_request_line_is_read_with_or_without_a_language() {
        let with: Request =
            serde_json::from_str(r#"{"id":7,"samples":3,"language":"en"}"#).unwrap();
        assert_eq!(
            with,
            Request {
                id: 7,
                samples: 3,
                language: Some("en".into())
            }
        );
        let without: Request = serde_json::from_str(r#"{"id":8,"samples":0}"#).unwrap();
        assert_eq!(without.language, None);
    }

    #[test]
    fn samples_are_little_endian_floats_and_a_ragged_tail_is_dropped() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&0.5f32.to_le_bytes());
        bytes.extend_from_slice(&(-1.0f32).to_le_bytes());
        bytes.push(9);
        assert_eq!(samples_from_bytes(&bytes), vec![0.5, -1.0]);
    }
}
