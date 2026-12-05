//! FORK: what changed between the quick transcript and the final one (TR-6).
//!
//! The two passes cut the audio into lines differently, so lines cannot be
//! matched one to one. Each speaker's words are compared as one sequence
//! (ignoring capitals and punctuation) and every run of differing words is
//! reported with the time of the line it falls in.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use similar::{capture_diff_slices, Algorithm, DiffOp};

/// More than this many differences are counted but not listed.
const MAX_LISTED: usize = 2000;

/// One transcript line, as kept in `transcript-quick.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub start_s: Option<f64>,
    pub end_s: Option<f64>,
    pub speaker: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Change {
    pub at_seconds: Option<f64>,
    pub speaker: String,
    pub quick: String,
    #[serde(rename = "final")]
    pub final_text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Comparison {
    pub words_quick: usize,
    pub words_final: usize,
    /// Words of the quick transcript that were wrong, missing or extra.
    pub words_changed: usize,
    /// `words_changed` as a share of the final transcript's words.
    pub changed_percent: f64,
    pub changes: Vec<Change>,
    /// True when there were more differences than are listed.
    pub changes_truncated: bool,
}

struct Word<'a> {
    key: String,
    shown: &'a str,
    at: Option<f64>,
}

fn words<'a>(lines: &[&'a Line]) -> Vec<Word<'a>> {
    let mut out = Vec::new();
    for line in lines {
        for shown in line.text.split_whitespace() {
            let key: String = shown
                .chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect();
            if !key.is_empty() {
                out.push(Word {
                    key,
                    shown,
                    at: line.start_s,
                });
            }
        }
    }
    out
}

fn shown(words: &[Word]) -> String {
    words.iter().map(|w| w.shown).collect::<Vec<_>>().join(" ")
}

fn by_speaker(lines: &[Line]) -> BTreeMap<&str, Vec<&Line>> {
    let mut map: BTreeMap<&str, Vec<&Line>> = BTreeMap::new();
    for line in lines {
        map.entry(line.speaker.as_str()).or_default().push(line);
    }
    map
}

pub fn compare(quick: &[Line], fin: &[Line]) -> Comparison {
    let quick_by = by_speaker(quick);
    let final_by = by_speaker(fin);
    let mut speakers: Vec<&str> = quick_by.keys().chain(final_by.keys()).copied().collect();
    speakers.sort_unstable();
    speakers.dedup();

    let (mut words_quick, mut words_final, mut words_changed) = (0, 0, 0);
    let mut changes = Vec::new();
    for speaker in speakers {
        let old = words(quick_by.get(speaker).map(Vec::as_slice).unwrap_or(&[]));
        let new = words(final_by.get(speaker).map(Vec::as_slice).unwrap_or(&[]));
        words_quick += old.len();
        words_final += new.len();
        let old_keys: Vec<&str> = old.iter().map(|w| w.key.as_str()).collect();
        let new_keys: Vec<&str> = new.iter().map(|w| w.key.as_str()).collect();
        for op in capture_diff_slices(Algorithm::Myers, &old_keys, &new_keys) {
            let (old_range, new_range) = match op {
                DiffOp::Equal { .. } => continue,
                DiffOp::Delete {
                    old_index,
                    old_len,
                    new_index,
                } => (old_index..old_index + old_len, new_index..new_index),
                DiffOp::Insert {
                    old_index,
                    new_index,
                    new_len,
                } => (old_index..old_index, new_index..new_index + new_len),
                DiffOp::Replace {
                    old_index,
                    old_len,
                    new_index,
                    new_len,
                } => (
                    old_index..old_index + old_len,
                    new_index..new_index + new_len,
                ),
            };
            words_changed += old_range.len().max(new_range.len());
            let at_seconds = new
                .get(new_range.start)
                .or_else(|| new.last())
                .filter(|_| !new_range.is_empty())
                .and_then(|w| w.at)
                .or_else(|| old.get(old_range.start).and_then(|w| w.at));
            changes.push(Change {
                at_seconds,
                speaker: speaker.to_string(),
                quick: shown(&old[old_range]),
                final_text: shown(&new[new_range]),
            });
        }
    }
    changes.sort_by(|a, b| {
        let key = |c: &Change| c.at_seconds.unwrap_or(f64::MAX);
        key(a).total_cmp(&key(b))
    });
    let changes_truncated = changes.len() > MAX_LISTED;
    changes.truncate(MAX_LISTED);
    let changed_percent = if words_final == 0 {
        if words_changed == 0 {
            0.0
        } else {
            100.0
        }
    } else {
        (words_changed as f64 * 1000.0 / words_final as f64).round() / 10.0
    };
    Comparison {
        words_quick,
        words_final,
        words_changed,
        changed_percent,
        changes,
        changes_truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start: f64, speaker: &str, text: &str) -> Line {
        Line {
            start_s: Some(start),
            end_s: None,
            speaker: speaker.into(),
            text: text.into(),
        }
    }

    #[test]
    fn identical_words_split_into_different_lines_are_not_a_change() {
        let quick = [
            line(0.0, "Me", "Hello there. How are"),
            line(4.0, "Me", "you today?"),
        ];
        let fin = [line(0.0, "Me", "hello there, how are you today")];
        let result = compare(&quick, &fin);
        assert_eq!(result.words_quick, 6);
        assert_eq!(result.words_final, 6);
        assert_eq!(result.words_changed, 0);
        assert_eq!(result.changed_percent, 0.0);
        assert!(result.changes.is_empty());
    }

    #[test]
    fn wrong_missing_and_extra_words_are_counted_and_listed_with_their_time() {
        let quick = [
            line(0.0, "Me", "We met the note right team"),
            line(30.0, "Me", "and agreed the plan"),
        ];
        let fin = [
            line(0.0, "Me", "We met the Notewright team"),
            line(31.0, "Me", "and we agreed the plan today"),
        ];
        let result = compare(&quick, &fin);
        assert_eq!(result.words_quick, 10);
        assert_eq!(result.words_final, 11);
        // "note right" -> "Notewright" (2), "we" added (1), "today" added (1)
        assert_eq!(result.words_changed, 4);
        assert_eq!(result.changed_percent, 36.4);
        assert_eq!(
            result.changes[0],
            Change {
                at_seconds: Some(0.0),
                speaker: "Me".into(),
                quick: "note right".into(),
                final_text: "Notewright".into(),
            }
        );
        assert_eq!(result.changes[1].at_seconds, Some(31.0));
        assert_eq!(result.changes[1].quick, "");
        assert_eq!(result.changes[1].final_text, "we");
        assert_eq!(result.changes.len(), 3);
    }

    #[test]
    fn each_speaker_is_compared_with_themselves() {
        // The two sides interleave differently in the two passes.
        let quick = [
            line(0.0, "Me", "shall we start"),
            line(1.0, "Them", "yes please"),
        ];
        let fin = [
            line(0.5, "Them", "yes please"),
            line(0.6, "Me", "shall we start"),
        ];
        assert_eq!(compare(&quick, &fin).words_changed, 0);
    }

    #[test]
    fn an_empty_side_counts_every_word() {
        let fin = [line(0.0, "Them", "three words here")];
        let result = compare(&[], &fin);
        assert_eq!(result.words_changed, 3);
        assert_eq!(result.changed_percent, 100.0);
        let result = compare(&fin, &[]);
        assert_eq!(result.words_changed, 3);
        assert_eq!(result.changed_percent, 100.0);
        assert_eq!(result.changes[0].at_seconds, Some(0.0));
        assert_eq!(compare(&[], &[]).changed_percent, 0.0);
    }
}
