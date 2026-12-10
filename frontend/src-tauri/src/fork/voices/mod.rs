//! FORK: CT-4, CT-13 to CT-15 - speaker separation. After a meeting, the
//! call's side of the audio (or the whole of an imported file) is split into
//! "Speaker 1", "Speaker 2"..., which can be renamed per meeting. The
//! microphone side stays "Me". The work is done by the helper program
//! (`notewright-transcribe --speakers`) with two small models.

use std::collections::HashMap;

pub mod assign;
pub mod commands;
pub mod helper;
pub mod models;
pub mod service;
pub mod store;

const MAX_NAME_CHARS: usize = 40;

/// "Speaker 2", before it is given a name.
pub fn default_name(voice: i64) -> String {
    format!("Speaker {}", voice)
}

/// A name as typed, tidied; `None` means "back to Speaker N".
pub fn clean_name(name: &str) -> Option<String> {
    let name: String = name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_NAME_CHARS)
        .collect();
    (!name.is_empty()).then_some(name)
}

/// What a transcript line's speaker is called on screen, in exports and in
/// text sent to a model: the name given to its speaker, "Speaker N", or the
/// side-of-the-call label when the speakers were not separated.
pub fn label(raw: Option<&str>, voice: Option<i64>, names: &HashMap<i64, String>) -> String {
    match voice {
        Some(voice) => names
            .get(&voice)
            .cloned()
            .unwrap_or_else(|| default_name(voice)),
        None => crate::fork::speakers::live::label(raw),
    }
}

/// True for "Speaker 3" (any letter case): a label, not a person's name.
pub fn is_default_name(name: &str) -> bool {
    let mut words = name.split_whitespace();
    matches!(
        (words.next(), words.next(), words.next()),
        (Some(word), Some(number), None)
            if word.eq_ignore_ascii_case("speaker")
                && !number.is_empty()
                && number.chars().all(|c| c.is_ascii_digit())
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_shows_its_speakers_name_or_number() {
        let names = HashMap::from([(2, "Priya".to_string())]);
        assert_eq!(label(Some("system"), Some(1), &names), "Speaker 1");
        assert_eq!(label(Some("system"), Some(2), &names), "Priya");
        assert_eq!(label(None, Some(3), &names), "Speaker 3");
        assert_eq!(label(Some("system"), None, &names), "Them");
        assert_eq!(label(None, None, &names), "Speaker");
    }

    #[test]
    fn names_are_tidied_and_an_empty_one_means_no_name() {
        assert_eq!(
            clean_name("  Priya \n Shah ").as_deref(),
            Some("Priya Shah")
        );
        assert_eq!(clean_name("   "), None);
        assert_eq!(clean_name(&"x".repeat(90)).unwrap().chars().count(), 40);
    }

    #[test]
    fn only_speaker_and_a_number_is_a_default_name() {
        for label in ["Speaker 1", "speaker 12", " SPEAKER  3 "] {
            assert!(is_default_name(label), "{}", label);
        }
        for name in [
            "Speaker",
            "Speaker one",
            "Speaker 1 Smith",
            "Priya",
            "",
            "Speakers 2",
        ] {
            assert!(!is_default_name(name), "{}", name);
        }
    }
}
