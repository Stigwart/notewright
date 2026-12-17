//! FORK: RD-11, RD-24, RD-27 - which of a meeting's stored actions a changed
//! summary still states. Pure logic; action text is private and never logged.
//!
//! An action carries over when the wording is the same (see
//! `normalise_text`), or close: the two wordings share at least half of
//! their meaningful words. An action I deleted stays hidden only while the
//! summary keeps exactly that wording.

use std::collections::HashSet;

use super::model::{Changes, Reworded};
use super::summary::normalise_text;

/// Words that say nothing about what an action is.
const STOP_WORDS: [&str; 28] = [
    "the", "a", "an", "to", "of", "for", "and", "with", "on", "in", "at", "by", "it", "its",
    "this", "that", "be", "is", "are", "will", "i", "we", "you", "my", "our", "your", "about",
    "from",
];

fn words(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .filter(|w| !STOP_WORDS.contains(&w.as_str()))
        .collect()
}

/// Shared meaningful words and all meaningful words of the two wordings.
fn overlap(a: &str, b: &str) -> (usize, usize) {
    let (a, b) = (words(a), words(b));
    (a.intersection(&b).count(), a.union(&b).count())
}

/// RD-24: at least half of the meaningful words are shared.
pub fn is_close(a: &str, b: &str) -> bool {
    let (shared, all) = overlap(a, b);
    all > 0 && shared * 2 >= all
}

/// A stored action of the meeting.
#[derive(Debug, Clone, PartialEq)]
pub struct Old<'a> {
    pub task: &'a str,
    /// A meeting action I deleted (RD-27).
    pub deleted: bool,
}

/// What becomes of one action the summary states.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Match {
    /// The stored action at this index, wording unchanged.
    Same(usize),
    /// The stored action at this index, reworded.
    Reworded(usize),
    /// The action I deleted at this index: it stays hidden.
    Hidden(usize),
    New,
}

impl Match {
    /// The stored action it continues, if any.
    pub fn old(self) -> Option<usize> {
        match self {
            Match::Same(i) | Match::Reworded(i) | Match::Hidden(i) => Some(i),
            Match::New => None,
        }
    }
}

/// One `Match` per action of the summary, in the summary's order. Each
/// stored action is matched at most once.
pub fn plan(old: &[Old<'_>], new: &[&str]) -> Vec<Match> {
    let mut free: Vec<bool> = vec![true; old.len()];
    let old_keys: Vec<String> = old.iter().map(|o| normalise_text(o.task)).collect();
    let mut matches = vec![Match::New; new.len()];
    // Same wording first: a kept action before one I deleted.
    for (n, task) in new.iter().enumerate() {
        let key = normalise_text(task);
        let find = |deleted: bool, free: &[bool]| {
            (0..old.len()).find(|&o| free[o] && old[o].deleted == deleted && old_keys[o] == key)
        };
        if let Some(o) = find(false, &free) {
            free[o] = false;
            matches[n] = Match::Same(o);
        } else if let Some(o) = find(true, &free) {
            free[o] = false;
            matches[n] = Match::Hidden(o);
        }
    }
    // Then close wording, the closest pairs first.
    let mut close: Vec<(usize, usize, usize, usize)> = Vec::new();
    for (n, task) in new.iter().enumerate() {
        if matches[n] != Match::New {
            continue;
        }
        for (o, stored) in old.iter().enumerate() {
            if !free[o] || stored.deleted {
                continue;
            }
            let (shared, all) = overlap(task, stored.task);
            if all > 0 && shared * 2 >= all {
                close.push((shared, all, n, o));
            }
        }
    }
    // shared/all descending without floats: a/b > c/d  <=>  a*d > c*b.
    close.sort_by(|x, y| {
        (y.0 * x.1)
            .cmp(&(x.0 * y.1))
            .then(x.2.cmp(&y.2))
            .then(x.3.cmp(&y.3))
    });
    for (_, _, n, o) in close {
        if matches[n] == Match::New && free[o] {
            free[o] = false;
            matches[n] = Match::Reworded(o);
        }
    }
    matches
}

/// What the plan changes in the list I see: actions added, removed and
/// reworded. Actions that stay hidden, and ones whose wording differs only
/// in case or punctuation, are not changes.
pub fn changes(old: &[Old<'_>], new: &[&str], plan: &[Match]) -> Changes {
    let mut used: HashSet<usize> = HashSet::new();
    let mut out = Changes::default();
    for (n, m) in plan.iter().enumerate() {
        if let Some(o) = m.old() {
            used.insert(o);
        }
        match m {
            Match::New => out.added.push(new[n].to_string()),
            Match::Reworded(o) => out.reworded.push(Reworded {
                from: old[*o].task.to_string(),
                to: new[n].to_string(),
            }),
            Match::Same(_) | Match::Hidden(_) => {}
        }
    }
    out.removed = old
        .iter()
        .enumerate()
        .filter(|(o, stored)| !stored.deleted && !used.contains(o))
        .map(|(_, stored)| stored.task.to_string())
        .collect();
    out
}

/// Identifies a list of actions by wording, whatever their order (RD-11:
/// "Keep current" holds until the summary states a different list).
pub fn list_key(tasks: &[&str]) -> String {
    let mut keys: Vec<String> = tasks.iter().map(|t| normalise_text(t)).collect();
    keys.sort();
    keys.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn old<'a>(tasks: &[&'a str]) -> Vec<Old<'a>> {
        tasks
            .iter()
            .map(|task| Old {
                task,
                deleted: false,
            })
            .collect()
    }

    /// RD-24: the examples Stuart was shown on 17 December 2026.
    #[test]
    fn the_agreed_examples_carry_over_or_not() {
        let carry = [
            (
                "Send the pricing deck to the board",
                "Send the pricing deck to the board by Friday",
            ),
            (
                "Make an offer to Priyanat Rajan for the back end role",
                "Make an offer to Priya Rajan for the back end role this week",
            ),
            (
                "Book the room for the January offsite",
                "Book a venue for the January offsite",
            ),
            (
                "Draft reminder flow for Priya",
                "Draft the reminder email flow for Priya's clinic",
            ),
            ("Share the agenda", "Share the agenda and the pre-read"),
        ];
        for (a, b) in carry {
            assert!(is_close(a, b), "{} | {}", a, b);
            assert!(is_close(b, a), "{} | {}", b, a);
        }
        let new_action = [
            (
                "Check with procurement whether the purchase order has been raised",
                "Ask procurement if the purchase order for the audit has been raised and report back",
            ),
            ("Send Ed the Q1 numbers", "Send Ed the Q2 forecast"),
            ("Call the venue about catering", "Email the venue about parking"),
        ];
        for (a, b) in new_action {
            assert!(!is_close(a, b), "{} | {}", a, b);
        }
        assert!(!is_close("the to of", "a an"), "no meaningful words");
    }

    #[test]
    fn same_wording_wins_then_the_closest_rewording() {
        let stored = old(&[
            "Share the agenda",
            "Book the room for the January offsite",
            "Call the venue about catering",
        ]);
        let new = [
            "Book a venue for the January offsite",
            "share the agenda.",
            "Send Ed the Q1 numbers",
        ];
        let plan = plan(&stored, &new);
        assert_eq!(plan, vec![Match::Reworded(1), Match::Same(0), Match::New]);
        let diff = changes(&stored, &new, &plan);
        assert_eq!(diff.added, vec!["Send Ed the Q1 numbers"]);
        assert_eq!(diff.removed, vec!["Call the venue about catering"]);
        assert_eq!(
            diff.reworded,
            vec![Reworded {
                from: "Book the room for the January offsite".into(),
                to: "Book a venue for the January offsite".into()
            }]
        );
        assert!(!diff.is_empty());
    }

    #[test]
    fn a_stored_action_is_matched_once_and_by_the_closest() {
        let stored = old(&["Send the pricing deck to the board"]);
        let new = [
            "Send the pricing deck",
            "Send the pricing deck to the board by Friday",
        ];
        // 3 of 4 words against 4 of 5: the second is closer.
        assert_eq!(plan(&stored, &new), vec![Match::New, Match::Reworded(0)]);
        // Two with the same wording each take their own stored action.
        let twice = old(&["Follow up", "Follow up"]);
        assert_eq!(
            plan(&twice, &["Follow up", "Follow up", "Follow up"]),
            vec![Match::Same(0), Match::Same(1), Match::New]
        );
    }

    #[test]
    fn a_deleted_action_stays_hidden_only_with_the_same_wording() {
        let stored = vec![
            Old {
                task: "Share the agenda",
                deleted: true,
            },
            Old {
                task: "Book the room",
                deleted: false,
            },
        ];
        let same = ["Share the agenda", "Book the room"];
        let kept = plan(&stored, &same);
        assert_eq!(kept, vec![Match::Hidden(0), Match::Same(1)]);
        assert!(changes(&stored, &same, &kept).is_empty());
        // Reworded: it comes back as a new action; the tombstone is not "removed".
        let reworded = ["Share the agenda and the pre-read", "Book the room"];
        let back = plan(&stored, &reworded);
        assert_eq!(back, vec![Match::New, Match::Same(1)]);
        let diff = changes(&stored, &reworded, &back);
        assert_eq!(diff.added, vec!["Share the agenda and the pre-read"]);
        assert!(diff.removed.is_empty());
    }

    #[test]
    fn the_list_key_ignores_order_case_and_punctuation() {
        assert_eq!(list_key(&["B.", "a"]), list_key(&["A", "b"]));
        assert_ne!(list_key(&["a"]), list_key(&["a", "b"]));
        assert_eq!(list_key(&[]), "");
    }
}
