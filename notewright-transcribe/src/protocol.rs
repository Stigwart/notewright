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

pub fn parse_args(mut args: impl Iterator<Item = String>) -> Result<String, String> {
    match (args.next().as_deref(), args.next(), args.next()) {
        (Some("--model"), Some(path), None) if !path.is_empty() => Ok(path),
        _ => Err("Usage: notewright-transcribe --model <file.gguf>".to_string()),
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
        assert_eq!(args(&["--model", "/m.gguf"]).unwrap(), "/m.gguf");
        assert!(args(&[]).is_err());
        assert!(args(&["--model"]).is_err());
        assert!(args(&["--model", ""]).is_err());
        assert!(args(&["--model", "a", "b"]).is_err());
        assert!(args(&["/m.gguf"]).is_err());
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
