//! FORK: P-18 - what models are told about the speaker labels in a
//! transcript, so the other side's label is never taken for a person's name.

use super::live::OTHER_SPEAKER;

/// The rule, word for word, in the summary, action-extraction and
/// quick-action prompts.
pub const LABEL_RULE: &str = "Speaker labels only say who is speaking. \"Other speaker\" (or \"Them\") means someone other than me and is not a person's name: never write it as a name, an owner or an attendee. \"Speaker 1\", \"Speaker 2\" and so on are different people whose names are not known: the same number is the same person, and a number is never a name, an owner or an attendee. Use a person's real name only if it appears in the transcript, my notes or the attendee list.";

/// Added to the summary's context when the transcript has lines from the
/// other side of a call; `None` otherwise.
pub fn summary_block(transcript: &str) -> Option<String> {
    let label = format!("{}: ", OTHER_SPEAKER);
    // CT-13: "[00:12] Speaker 2: ..." is a line from the other side too.
    let numbered = |line: &str| {
        let text = line.split_once("] ").map_or(line, |(_, text)| text);
        text.split_once(": ")
            .is_some_and(|(name, _)| crate::fork::voices::is_default_name(name))
    };
    let from_other_side = |line: &str| {
        line.starts_with(&label) || line.contains(&format!("] {}", label)) || numbered(line)
    };
    transcript
        .lines()
        .any(from_other_side)
        .then(|| format!("About the transcript's speaker labels:\n- {}", LABEL_RULE))
}

/// True when `name` is only the other side's speaker label ("Them", "Other
/// speaker" or "Other speakers", in any letter case, inside any quotes,
/// brackets, punctuation or spaces), not a person's name.
pub fn is_speaker_label(name: &str) -> bool {
    let around = |c: char| {
        c.is_whitespace()
            || c.is_ascii_punctuation()
            || matches!(c, '“' | '”' | '‘' | '’' | '«' | '»' | '„' | '‚')
    };
    let name = name.trim_matches(around);
    let plural = format!("{}s", OTHER_SPEAKER);
    crate::fork::voices::is_default_name(name)
        || name.eq_ignore_ascii_case(super::live::THEM)
        || name.eq_ignore_ascii_case(OTHER_SPEAKER)
        || name.eq_ignore_ascii_case(&plural)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbered_speakers_are_labels_and_get_the_rule() {
        for label in ["Speaker 1", "speaker 12", "(Speaker 3)", "\"Speaker 2\":"] {
            assert!(is_speaker_label(label), "{}", label);
        }
        for name in ["Speaker", "Speaker One", "Priya", "Speaker 1 and 2"] {
            assert!(!is_speaker_label(name), "{}", name);
        }
        let block = summary_block("[00:01] Stu: Hello\n[00:04] Speaker 2: Hi").unwrap();
        assert!(block.contains("\"Speaker 1\", \"Speaker 2\""));
        assert!(summary_block("Speaker 1: Hi").is_some());
        // A speaker I named is a real name: no rule needed for that alone.
        assert_eq!(summary_block("[00:01] Stu: Hello\n[00:04] Priya: Hi"), None);
    }

    #[test]
    fn speaker_labels_are_recognised_in_any_case() {
        for label in [
            "Them",
            "them",
            "THEM.",
            "Them!",
            " Other speaker: ",
            "other SPEAKER",
        ] {
            assert!(is_speaker_label(label), "{}", label);
        }
        for name in ["Themba", "Ed", "", "Other", "speaker", "Them both"] {
            assert!(!is_speaker_label(name), "{}", name);
        }
    }

    /// Review N5: quotes, brackets and punctuation on either side, and the
    /// plural "Other speakers", are still only the label.
    #[test]
    fn speaker_labels_are_recognised_inside_quotes_brackets_and_as_a_plural() {
        for label in [
            "\"Them\"",
            "'them'",
            "“Them”",
            "‘Other speaker’",
            "(Them)",
            "[Other speaker]",
            "{them}",
            "<Them>",
            "*Them*",
            " - Them.",
            "\"Other speaker\":",
            "Other speakers",
            "other SPEAKERS.",
            "(Other speakers)",
        ] {
            assert!(is_speaker_label(label), "{}", label);
        }
    }

    /// Review N5: real names and longer phrases are kept as owners.
    #[test]
    fn names_and_phrases_near_a_label_are_kept() {
        for name in [
            "Themba",
            "\"Themba\"",
            "(Themba)",
            "Otherson",
            "Other speakerz",
            "Them all",
            "them all",
            "The other speaker",
            "Them (other side)",
            "Thems",
            "Other",
            "Speakers",
            "\"\"",
            "()",
        ] {
            assert!(!is_speaker_label(name), "{}", name);
        }
    }

    #[test]
    fn a_summary_of_a_call_is_told_the_labels_are_not_names() {
        let text = "[00:01] Stu: Hello\n[00:04] Other speaker: Hi, let's share it with them both";
        let block = summary_block(text).expect("a call gets the rule");
        assert!(block.contains(LABEL_RULE), "{}", block);
        assert!(LABEL_RULE.contains("\"Other speaker\""));
        assert!(LABEL_RULE.contains("\"Them\""));
        assert!(LABEL_RULE.contains("never"));
    }

    #[test]
    fn a_transcript_without_the_other_side_gets_no_rule() {
        assert_eq!(summary_block("[00:01] Stu: Hello"), None);
        assert_eq!(summary_block("[00:01] Hello"), None);
        // A line with no time still counts.
        assert!(summary_block("Other speaker: Hi").is_some());
    }
}
