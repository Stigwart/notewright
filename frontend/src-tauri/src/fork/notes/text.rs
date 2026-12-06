//! FORK: F9 - my notes as text: how they are written into `notes.md` and how
//! they are given to the summary model. Pure functions only.

use serde::{Deserialize, Serialize};

/// My notes on one meeting, exactly as typed, plus when each line was started.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Notes {
    pub markdown: String,
    /// One entry per line of `markdown`: seconds into the recording when the
    /// line was started, or `None` (written outside a recording).
    #[serde(default)]
    pub line_times: Vec<Option<f64>>,
}

impl Notes {
    /// The notes with exactly one time per line (missing ones are `None`,
    /// extra ones dropped, impossible values cleared).
    pub fn normalised(mut self) -> Self {
        let lines = self.markdown.split('\n').count();
        self.line_times.resize(lines, None);
        for time in &mut self.line_times {
            if !time.is_some_and(|t| t.is_finite() && t >= 0.0) {
                *time = None;
            }
        }
        self
    }

    pub fn is_blank(&self) -> bool {
        self.markdown.trim().is_empty()
    }

    /// Each line with the time it was started, if it has one and is not blank.
    fn lines(&self) -> impl Iterator<Item = (&str, Option<f64>)> {
        self.markdown
            .split('\n')
            .enumerate()
            .map(|(i, line)| (line, self.line_times.get(i).copied().flatten()))
    }

    /// The text with ` [stamp]` at the end of every timed, non-blank line.
    /// Lines inside fenced code blocks are left alone.
    fn stamped(&self, stamp: impl Fn(f64) -> String) -> String {
        let mut in_fence = false;
        let mut out = Vec::new();
        for (line, time) in self.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                in_fence = !in_fence;
                out.push(line.trim_end().to_string());
                continue;
            }
            match time {
                Some(t) if !in_fence && !line.trim().is_empty() => {
                    out.push(format!("{} [{}]", line.trim_end(), stamp(t)))
                }
                _ => out.push(line.trim_end().to_string()),
            }
        }
        out.join("\n").trim_matches('\n').to_string()
    }

    /// The body of `notes.md`: each timed line ends with ` [HH:MM:SS]`, the
    /// same clock as `transcript.md`.
    pub fn for_export(&self) -> String {
        self.stamped(|t| crate::fork::export::document::clock(Some(t)))
    }

    /// The notes as the summary model sees them: each timed line ends with
    /// ` [mm:ss]`, the same clock as the transcript it is given.
    pub fn for_summary(&self) -> String {
        self.stamped(|t| {
            let total = t as u64;
            format!("{:02}:{:02}", total / 60, total % 60)
        })
    }
}

/// What the summary model is told about my notes. Goes into the summary's
/// `custom_prompt`, ahead of the calendar context and vocabulary.
pub fn summary_block(notes: &Notes) -> Option<String> {
    if notes.is_blank() {
        return None;
    }
    Some(format!(
        "My notes from this meeting. They show what matters most to me:\n\
         - Treat them as my priorities and reflect every note in the summary.\n\
         - Expand shorthand using the transcript, but never add detail the transcript does not support.\n\
         - Where I wrote headings, keep them as headings inside the template's sections.\n\
         - A time in square brackets at the end of a line is when I wrote it; it matches the transcript's times.\n\
         <my_notes>\n{}\n</my_notes>",
        notes.for_summary()
    ))
}

/// Joins two sets of notes (used when a meeting already had notes and more
/// arrive from its recording). The second set's lines keep their times.
pub fn append(first: Notes, second: Notes) -> Notes {
    if first.is_blank() {
        return second;
    }
    if second.is_blank() {
        return first;
    }
    let first = Notes {
        markdown: first.markdown.trim_end_matches('\n').to_string(),
        line_times: first.line_times,
    }
    .normalised();
    let second = second.normalised();
    let mut line_times = first.line_times;
    line_times.push(None); // the blank line between them
    line_times.extend(second.line_times);
    Notes {
        markdown: format!("{}\n\n{}", first.markdown, second.markdown),
        line_times,
    }
    .normalised()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes(markdown: &str, times: &[Option<f64>]) -> Notes {
        Notes {
            markdown: markdown.into(),
            line_times: times.to_vec(),
        }
    }

    #[test]
    fn times_are_kept_one_per_line() {
        let n = notes("a\nb\nc", &[Some(1.0)]).normalised();
        assert_eq!(n.line_times, vec![Some(1.0), None, None]);
        let n = notes("a", &[Some(1.0), Some(2.0), Some(f64::NAN)]).normalised();
        assert_eq!(n.line_times, vec![Some(1.0)]);
        let n = notes("a\nb", &[Some(-1.0), Some(f64::INFINITY)]).normalised();
        assert_eq!(n.line_times, vec![None, None]);
    }

    #[test]
    fn export_adds_the_transcript_clock_to_timed_lines() {
        let n = notes(
            "## Pricing\n- Ed owns page\n\n- [ ] send deck  \nwritten later",
            &[Some(65.0), Some(3725.4), Some(80.0), Some(90.0), None],
        );
        assert_eq!(
            n.for_export(),
            "## Pricing [00:01:05]\n- Ed owns page [01:02:05]\n\n- [ ] send deck [00:01:30]\nwritten later"
        );
    }

    #[test]
    fn summary_uses_minutes_and_seconds_like_its_transcript() {
        let n = notes("- churn halved\n- q3 budget", &[Some(3725.0), Some(5.0)]);
        assert_eq!(
            n.for_summary(),
            "- churn halved [62:05]\n- q3 budget [00:05]"
        );
    }

    #[test]
    fn code_blocks_are_not_stamped() {
        let n = notes(
            "```\nx = 1\n```\nafter",
            &[Some(1.0), Some(2.0), Some(3.0), Some(4.0)],
        );
        assert_eq!(n.for_export(), "```\nx = 1\n```\nafter [00:00:04]");
    }

    #[test]
    fn blank_notes_give_no_summary_block() {
        assert_eq!(summary_block(&notes(" \n\n", &[])), None);
        let block = summary_block(&notes("- pricing: Ed", &[Some(12.0)])).unwrap();
        assert!(
            block.starts_with("My notes from this meeting."),
            "{}",
            block
        );
        assert!(block.contains("reflect every note"));
        assert!(block.contains("never add detail the transcript does not support"));
        assert!(block.contains("keep them as headings"));
        assert!(
            block.ends_with("<my_notes>\n- pricing: Ed [00:12]\n</my_notes>"),
            "{}",
            block
        );
    }

    #[test]
    fn appended_notes_keep_both_sets_of_times() {
        let joined = append(
            notes("before\n", &[None, None]),
            notes("during", &[Some(30.0)]),
        );
        assert_eq!(joined.markdown, "before\n\nduring");
        assert_eq!(joined.line_times, vec![None, None, Some(30.0)]);
        assert_eq!(
            append(notes("", &[]), notes("x", &[Some(1.0)])).markdown,
            "x"
        );
        assert_eq!(append(notes("x", &[]), notes("  ", &[])).markdown, "x");
    }
}
