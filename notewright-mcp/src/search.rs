//! FORK: F13 - search over the meetings: every term must occur somewhere,
//! fields are weighted like the app's own search, snippets come from the
//! best field. Case-insensitive (Unicode lower case), no stemming, accents
//! as written.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::store::{lower, one_line, Meeting};

/// At most this many words or phrases in one query.
pub const MAX_TERMS: usize = 10;
/// Occurrences of a term in one field count up to this many times.
pub const OCCURRENCE_CAP: usize = 5;
/// Length of a snippet, in characters.
pub const SNIPPET_CHARS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Title,
    Notes,
    Attendees,
    Summary,
    Transcript,
}

impl Field {
    /// In the order `found_in` prefers them: highest weight first, and notes
    /// before attendees (same weight) because notes make a better snippet.
    pub const ALL: [Field; 5] = [
        Field::Title,
        Field::Notes,
        Field::Attendees,
        Field::Summary,
        Field::Transcript,
    ];

    /// The app's own search weights (`fork/search/index.rs`).
    pub fn weight(self) -> u32 {
        match self {
            Field::Title => 10,
            Field::Attendees => 5,
            Field::Summary => 3,
            Field::Notes => 5,
            Field::Transcript => 1,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Field::Title => "title",
            Field::Notes => "notes",
            Field::Attendees => "attendees",
            Field::Summary => "summary",
            Field::Transcript => "transcript",
        }
    }

    fn slot(self) -> usize {
        self as usize
    }
}

/// `parts` joined by `separator`, each part's words joined by one space
/// (whitespace collapsed), one character at a time.
fn joined<'a, P, W>(parts: P, separator: &'static str) -> impl Iterator<Item = char> + 'a
where
    P: Iterator<Item = W> + 'a,
    W: Iterator<Item = &'a str> + 'a,
{
    parts
        .map(|words| words.peekable())
        .filter_map(|mut words| words.peek().is_some().then_some(words))
        .enumerate()
        .flat_map(move |(i, words)| {
            let lead = if i > 0 { separator } else { "" };
            lead.chars().chain(
                words
                    .enumerate()
                    .flat_map(|(j, w)| (j > 0).then_some(' ').into_iter().chain(w.chars())),
            )
        })
}

fn words(text: Option<&str>) -> std::str::SplitWhitespace<'_> {
    text.unwrap_or_default().split_whitespace()
}

/// The field's text as written, whitespace collapsed, one character at a
/// time: nothing is copied, so a snippet costs no more than the snippet.
/// [`SearchText`] is its lower case.
pub fn field_chars(meeting: &Meeting, field: Field) -> Box<dyn Iterator<Item = char> + '_> {
    match field {
        Field::Title => Box::new(joined(std::iter::once(words(Some(&meeting.title))), " ")),
        Field::Summary => Box::new(joined(
            std::iter::once(words(meeting.summary.as_deref())),
            " ",
        )),
        Field::Notes => Box::new(joined(
            std::iter::once(words(meeting.notes.as_deref())),
            " ",
        )),
        Field::Attendees => Box::new(joined(
            meeting
                .attendees
                .iter()
                .map(|p| words(p.name.as_deref()).chain(words(p.email.as_deref()))),
            ", ",
        )),
        Field::Transcript => Box::new(joined(
            meeting.segments.iter().map(|s| s.text.split_whitespace()),
            " ",
        )),
    }
}

/// The field's text as written, whitespace collapsed.
#[cfg(test)]
pub fn field_text(meeting: &Meeting, field: Field) -> String {
    field_chars(meeting, field).collect()
}

/// Lower-case text of each field, built once per parsed meeting.
#[derive(Debug, Clone, Default)]
pub struct SearchText {
    fields: [String; 5],
}

impl SearchText {
    pub fn build(meeting: &Meeting) -> Self {
        let mut fields: [String; 5] = Default::default();
        for field in Field::ALL {
            fields[field.slot()] = field_chars(meeting, field)
                .flat_map(char::to_lowercase)
                .collect();
        }
        Self { fields }
    }

    fn get(&self, field: Field) -> &str {
        &self.fields[field.slot()]
    }
}

/// Words split on whitespace; text in double quotes is one phrase (an
/// unclosed quote runs to the end). Lower case, duplicates removed.
pub fn parse_query(query: &str) -> Result<Vec<String>, String> {
    let mut raw: Vec<String> = Vec::new();
    for (i, part) in query.split('"').enumerate() {
        if i % 2 == 1 {
            raw.push(one_line(part));
        } else {
            raw.extend(part.split_whitespace().map(str::to_string));
        }
    }
    let mut terms: Vec<String> = Vec::new();
    for term in raw.into_iter().filter(|t| !t.is_empty()).map(|t| lower(&t)) {
        if !terms.contains(&term) {
            terms.push(term);
        }
    }
    if terms.is_empty() {
        return Err("The query has no words to search for.".to_string());
    }
    if terms.len() > MAX_TERMS {
        return Err(format!(
            "Use at most {} words or phrases in a query.",
            MAX_TERMS
        ));
    }
    Ok(terms)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Score {
    pub score: u32,
    /// The highest-weight field that contains a term.
    pub found_in: Field,
}

/// `None` unless every term occurs in at least one field. The score is the
/// sum over terms and fields of weight × occurrences (at most 5 each).
pub fn score(text: &SearchText, terms: &[String]) -> Option<Score> {
    let mut total = 0;
    let mut best: Option<usize> = None;
    for term in terms {
        let mut found = false;
        for (rank, field) in Field::ALL.into_iter().enumerate() {
            let count = text
                .get(field)
                .match_indices(term.as_str())
                .take(OCCURRENCE_CAP)
                .count() as u32;
            if count > 0 {
                found = true;
                total += field.weight() * count;
                best = Some(best.map_or(rank, |b| b.min(rank)));
            }
        }
        if !found {
            return None;
        }
    }
    Some(Score {
        score: total,
        found_in: Field::ALL[best?],
    })
}

/// About [`SNIPPET_CHARS`] characters of the meeting's `field` around the
/// first match of any term, `…` where text was cut. Works through the
/// field's characters once, holding only the snippet (review finding N4).
pub fn meeting_snippet(meeting: &Meeting, field: Field, terms: &[String]) -> String {
    snippet_from(field_chars(meeting, field), meeting.text.get(field), terms)
}

/// The same for plain text.
#[cfg(test)]
pub fn snippet(text: &str, terms: &[String]) -> String {
    snippet_from(text.chars(), &lower(text), terms)
}

/// `chars` is the text; `lowered` is its per-character lower case, where
/// the terms are looked for. The window starts a third of a snippet before
/// the character holding the first match and is moved back when the text
/// ends sooner, so it is always [`SNIPPET_CHARS`] long when the text is.
fn snippet_from(chars: impl Iterator<Item = char>, lowered: &str, terms: &[String]) -> String {
    let first_match = terms.iter().filter_map(|t| lowered.find(t.as_str())).min();
    let mut chars = chars.peekable();
    // The last SNIPPET_CHARS characters read, and how many were read.
    let mut window: VecDeque<char> = VecDeque::with_capacity(SNIPPET_CHARS + 1);
    let mut read = 0usize;
    // Where the window should start, once the match has been reached.
    let mut start: Option<usize> = first_match.map_or(Some(0), |_| None);
    let mut lowered_at = 0usize;
    while start.is_none_or(|s| read < s.saturating_add(SNIPPET_CHARS)) {
        let Some(c) = chars.next() else { break };
        if let (None, Some(pos)) = (start, first_match) {
            lowered_at += c.to_lowercase().map(char::len_utf8).sum::<usize>();
            if lowered_at > pos {
                start = Some(read.saturating_sub(SNIPPET_CHARS / 3));
            }
        }
        window.push_back(c);
        if window.len() > SNIPPET_CHARS {
            window.pop_front();
        }
        read += 1;
    }
    let cut_before = read > window.len();
    let cut_after = chars.peek().is_some();
    let text: String = window.into_iter().collect();
    if !cut_before && !cut_after {
        return text;
    }
    let mut out = String::new();
    if cut_before {
        out.push('…');
    }
    out.push_str(text.trim());
    if cut_after {
        out.push('…');
    }
    out
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub meeting: Arc<Meeting>,
    pub score: Score,
}

/// Matching meetings, best first; ties go to the newer meeting.
pub fn search(meetings: &[Arc<Meeting>], terms: &[String]) -> Vec<Hit> {
    let mut hits: Vec<Hit> = meetings
        .iter()
        .filter_map(|m| {
            score(&m.text, terms).map(|score| Hit {
                meeting: m.clone(),
                score,
            })
        })
        .collect();
    hits.sort_by(|a, b| {
        b.score
            .score
            .cmp(&a.score.score)
            .then_with(|| b.meeting.started.cmp(&a.meeting.started))
            .then_with(|| a.meeting.id.cmp(&b.meeting.id))
    });
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::test_dir::TestDir;
    use crate::paths::RootResolver;
    use crate::store::test_support::{write_index, Fixture};
    use crate::store::Store;

    fn terms(q: &str) -> Vec<String> {
        parse_query(q).unwrap()
    }

    fn meetings(fixtures: &[Fixture]) -> (TestDir, Vec<Arc<Meeting>>) {
        let root = TestDir::new();
        let lines: Vec<_> = fixtures.iter().map(|f| f.write(&root)).collect();
        write_index(&root, &lines);
        let mut store = Store::new(RootResolver::new(
            "/none".into(),
            Some(root.path().to_path_buf()),
        ));
        let all = store.all().unwrap();
        (root, all)
    }

    fn ids(hits: &[Hit]) -> Vec<&str> {
        hits.iter().map(|h| h.meeting.id.as_str()).collect()
    }

    #[test]
    fn queries_split_into_words_and_quoted_phrases() {
        assert_eq!(terms("Pricing  deck"), vec!["pricing", "deck"]);
        assert_eq!(
            terms(r#"annual "Price   Increase" plan"#),
            vec!["annual", "price increase", "plan"]
        );
        assert_eq!(
            terms(r#"deck "unclosed phrase"#),
            vec!["deck", "unclosed phrase"]
        );
        assert_eq!(terms("Deck deck DECK"), vec!["deck"]);
        assert_eq!(terms("ÉCOLE"), vec!["école"]);
        assert!(parse_query("  \"\" ").is_err());
        assert!(parse_query("a b c d e f g h i j").is_ok());
        assert_eq!(
            parse_query("a b c d e f g h i j k").unwrap_err(),
            "Use at most 10 words or phrases in a query."
        );
    }

    #[test]
    fn every_term_must_occur_somewhere() {
        let mut a = Fixture::new("a", "Pricing review", "2026-12-01T10:00:00+00:00");
        a.summary = Some("We discussed the deck.".into());
        let mut b = Fixture::new("b", "Pricing only", "2026-12-02T10:00:00+00:00");
        b.summary = Some("Nothing else.".into());
        let (_root, all) = meetings(&[a, b]);
        assert_eq!(ids(&search(&all, &terms("pricing deck"))), vec!["a"]);
        assert_eq!(ids(&search(&all, &terms("pricing"))).len(), 2);
        assert!(search(&all, &terms("pricing missingword")).is_empty());
    }

    #[test]
    fn a_phrase_must_occur_as_written() {
        let mut a = Fixture::new("a", "One", "2026-12-01T10:00:00+00:00");
        a.summary = Some("The annual\nplan stays.".into());
        let mut b = Fixture::new("b", "Two", "2026-12-02T10:00:00+00:00");
        b.summary = Some("The plan is annual.".into());
        let (_root, all) = meetings(&[a, b]);
        assert_eq!(ids(&search(&all, &terms(r#""annual plan""#))), vec!["a"]);
        assert_eq!(search(&all, &terms("annual plan")).len(), 2);
    }

    #[test]
    fn fields_rank_by_weight() {
        let mut title = Fixture::new("title", "Roadmap", "2026-12-01T10:00:00+00:00");
        title.summary = Some("x".into());
        let mut notes = Fixture::new("notes", "N", "2026-12-02T10:00:00+00:00");
        notes.notes = Some("roadmap".into());
        let mut attendee = Fixture::new("attendee", "A", "2026-12-03T10:00:00+00:00");
        attendee.attendees = vec![(Some("Roadmap Person".into()), None)];
        let mut summary = Fixture::new("summary", "S", "2026-12-04T10:00:00+00:00");
        summary.summary = Some("roadmap".into());
        let mut transcript = Fixture::new("transcript", "T", "2026-12-05T10:00:00+00:00");
        transcript.segments = vec![(1.0, "Me".into(), "roadmap".into())];
        let (_root, all) = meetings(&[transcript, summary, attendee, notes, title]);
        let hits = search(&all, &terms("roadmap"));
        assert_eq!(
            ids(&hits),
            vec!["title", "attendee", "notes", "summary", "transcript"],
            "10, then the two 5s newest first, then 3, then 1"
        );
        let found: Vec<_> = hits.iter().map(|h| h.score.found_in.name()).collect();
        assert_eq!(
            found,
            vec!["title", "attendees", "notes", "summary", "transcript"]
        );
        assert_eq!(hits[0].score.score, 10);
        assert_eq!(hits[4].score.score, 1);
    }

    #[test]
    fn occurrences_count_up_to_five_per_field() {
        let mut many = Fixture::new("many", "M", "2026-12-01T10:00:00+00:00");
        many.segments = vec![(1.0, "Me".into(), "budget ".repeat(40))];
        let mut summary = Fixture::new("summary", "S", "2026-12-02T10:00:00+00:00");
        summary.summary = Some("budget budget".into());
        let (_root, all) = meetings(&[many, summary]);
        let hits = search(&all, &terms("budget"));
        assert_eq!(ids(&hits), vec!["summary", "many"]);
        assert_eq!(hits[0].score.score, 6);
        assert_eq!(hits[1].score.score, 5, "40 transcript mentions count as 5");
    }

    #[test]
    fn matching_ignores_case_but_keeps_accents_as_written() {
        let mut a = Fixture::new("a", "Réunion à l'ÉCOLE", "2026-12-01T10:00:00+00:00");
        a.summary = Some("Straße und Größe".into());
        let (_root, all) = meetings(&[a]);
        assert_eq!(search(&all, &terms("école")).len(), 1);
        assert_eq!(search(&all, &terms("RÉUNION")).len(), 1);
        assert_eq!(search(&all, &terms("größe")).len(), 1);
        assert!(
            search(&all, &terms("ecole")).is_empty(),
            "no accent folding"
        );
        assert!(search(&all, &terms("reunion")).is_empty());
    }

    #[test]
    fn ties_go_to_the_newer_meeting() {
        let mut old = Fixture::new("old", "Pricing", "2026-11-01T10:00:00+00:00");
        old.summary = Some("x".into());
        let mut new = Fixture::new("new", "Pricing", "2026-12-01T10:00:00+00:00");
        new.summary = Some("x".into());
        let (_root, all) = meetings(&[old, new]);
        assert_eq!(ids(&search(&all, &terms("pricing"))), vec!["new", "old"]);
    }

    #[test]
    fn found_in_is_the_highest_weight_field_with_a_term() {
        let mut a = Fixture::new("a", "Budget", "2026-12-01T10:00:00+00:00");
        a.segments = vec![(1.0, "Me".into(), "deck".into())];
        let (_root, all) = meetings(&[a]);
        let hit = &search(&all, &terms("budget deck"))[0];
        assert_eq!(hit.score.found_in, Field::Title);
        assert_eq!(hit.score.score, 11);
    }

    #[test]
    fn short_text_is_its_own_snippet() {
        assert_eq!(snippet("Keep the plan.", &terms("plan")), "Keep the plan.");
    }

    #[test]
    fn snippets_surround_the_first_match_and_mark_cuts() {
        let text = format!("{} pricing decision {}", "a".repeat(300), "b".repeat(300));
        let s = snippet(&text, &terms("decision pricing"));
        assert!(s.starts_with('…') && s.ends_with('…'), "{}", s);
        assert!(s.contains("pricing decision"));
        assert_eq!(s.chars().count(), SNIPPET_CHARS + 2);
        let at_start = snippet(&format!("pricing {}", "c".repeat(400)), &terms("pricing"));
        assert!(at_start.starts_with("pricing") && at_start.ends_with('…'));
        let at_end = snippet(&format!("{} pricing", "c".repeat(400)), &terms("pricing"));
        assert!(at_end.starts_with('…') && at_end.ends_with("pricing"));
    }

    #[test]
    fn snippets_cut_multi_byte_text_on_character_boundaries() {
        let text = format!("{}İstanbul toplantısı {}", "ğ".repeat(250), "ş".repeat(250));
        let s = snippet(&text, &terms("toplantısı"));
        assert!(s.contains("toplantısı"));
        assert_eq!(s.chars().count(), SNIPPET_CHARS + 2);
        // "İ" lower-cases to two characters; positions after it still line up.
        let s = snippet(&text, &terms("i̇stanbul"));
        assert!(s.contains("İstanbul"), "{}", s);
        let emoji = format!("{}🎉 launch {}", "😀".repeat(300), "x".repeat(10));
        assert!(snippet(&emoji, &terms("launch")).contains("🎉 launch"));
    }

    /// The snippet algorithm before review finding N4 (copies the whole
    /// text and two position tables): the streaming version must agree.
    fn reference_snippet(text: &str, terms: &[String]) -> String {
        let chars: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
        let total = chars.len();
        if total <= SNIPPET_CHARS {
            return text.to_string();
        }
        let mut lowered = String::new();
        let mut starts = Vec::new();
        for c in text.chars() {
            starts.push(lowered.len());
            lowered.extend(c.to_lowercase());
        }
        let first = terms
            .iter()
            .filter_map(|t| lowered.find(t.as_str()))
            .min()
            .map(|pos| starts.partition_point(|&s| s <= pos).saturating_sub(1))
            .unwrap_or(0);
        let start = first
            .saturating_sub(SNIPPET_CHARS / 3)
            .min(total - SNIPPET_CHARS);
        let end = start + SNIPPET_CHARS;
        let to = if end < total { chars[end] } else { text.len() };
        let mut out = String::new();
        if start > 0 {
            out.push('…');
        }
        out.push_str(text[chars[start]..to].trim());
        if end < total {
            out.push('…');
        }
        out
    }

    #[test]
    fn streaming_snippets_agree_with_the_previous_algorithm() {
        let pieces = ["a", "é", "İ", "😀", "ß", "x y", "Ω", "deal", "DEAL"];
        let mut checked = 0;
        for len in [0, 1, 50, 199, 200, 201, 260, 400, 1_000] {
            for seed in 0..6usize {
                let text: String = (0..len)
                    .map(|i| pieces[(i * 7 + seed * 3 + i / 5) % pieces.len()])
                    .collect();
                for query in ["deal", "i̇", "ß", "😀", "zzz", "y deal", "é ω"] {
                    let t = terms(query);
                    assert_eq!(
                        snippet(&text, &t),
                        reference_snippet(&text, &t),
                        "{} {:?}",
                        len,
                        query
                    );
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 9 * 6 * 7);
    }

    #[test]
    fn meeting_snippets_match_snippets_of_the_whole_field_text() {
        // Review finding N4: snippets are built without copying the field;
        // the result must be exactly what the whole-text version gives.
        let mut a = Fixture::new(
            "a",
            &format!("İstanbul {}", "ğ".repeat(100)),
            "2026-12-01T10:00:00+00:00",
        );
        a.summary = Some(format!(
            "{} pricing\n\n  decision {}",
            "Ş".repeat(300),
            "😀".repeat(300)
        ));
        a.notes = Some(format!(
            "## Notes\n- {} owns   it {}",
            "é".repeat(120),
            "z".repeat(10)
        ));
        a.attendees = vec![
            (Some("Édouard  Ñoño".into()), Some("ed@example.com".into())),
            (None, Some("ann@example.com".into())),
            (Some("   ".into()), None),
            (Some("Zoë".into()), None),
        ];
        a.segments = (0..80)
            .map(|i| {
                (
                    i as f64,
                    "Me".to_string(),
                    format!("segment {} {}", i, "ü".repeat(i % 7)),
                )
            })
            .collect();
        let (_root, all) = meetings(&[a]);
        let m = &all[0];
        for field in Field::ALL {
            for query in [
                "pricing",
                "decision",
                "owns",
                "zoë",
                "ann",
                "segment 79",
                "i̇stanbul",
                "absent",
                "ş",
            ] {
                let t = terms(query);
                assert_eq!(
                    meeting_snippet(m, field, &t),
                    snippet(&field_text(m, field), &t),
                    "{} / {}",
                    field.name(),
                    query
                );
            }
        }
        assert_eq!(
            field_text(m, Field::Attendees),
            "Édouard Ñoño ed@example.com, ann@example.com, Zoë"
        );
    }

    #[test]
    fn snippets_come_from_the_found_in_field_with_whitespace_collapsed() {
        let mut a = Fixture::new("a", "Weekly", "2026-12-01T10:00:00+00:00");
        a.notes = Some("## Pricing\n\n- Ed   owns the page".into());
        let (_root, all) = meetings(&[a]);
        let hit = &search(&all, &terms("owns"))[0];
        assert_eq!(hit.score.found_in, Field::Notes);
        assert_eq!(
            snippet(
                &field_text(&hit.meeting, hit.score.found_in),
                &terms("owns")
            ),
            "## Pricing - Ed owns the page"
        );
    }
}
