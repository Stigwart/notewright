//! FORK: AM-1 - the summary is the one source of a meeting's actions and
//! decisions. This reads them out of the summary's Markdown: the "Action
//! Items" section (a table, or a plain list) and the "Key Decisions" section
//! (a list, or a table). Nothing here asks a model anything.
//!
//! Also the rules added to the summary's instructions so that the sections
//! come out in a shape this can read.

use chrono::NaiveDate;

use super::model::{is_date, DECISION_MAX, DUE_TEXT_MAX, OWNER_MAX, TASK_MAX};

/// Shown when a section is there but holds neither a table, a list nor
/// "None noted".
pub const UNREADABLE: &str = "Couldn't read the actions from this summary.";

/// A recording time may be this far past the end and still count.
const STAMP_SLACK_SECONDS: f64 = 1.0;

/// A section is there but is neither a table, a list nor "None noted".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Unreadable;

/// An action as the summary states it.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct FoundAction {
    pub task: String,
    pub owner: Option<String>,
    pub owner_is_me: bool,
    /// `YYYY-MM-DD`.
    pub due: Option<String>,
    /// The due date's wording, when the summary gives any.
    pub due_text: Option<String>,
    pub at_seconds: Option<f64>,
}

/// A decision as the summary states it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FoundDecision {
    pub decision: String,
    pub at_seconds: Option<f64>,
}

/// What a summary says.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Found {
    pub actions: Vec<FoundAction>,
    pub decisions: Vec<FoundDecision>,
}

/// The rules added to the summary's instructions. `meeting_day` is the
/// meeting's date (`YYYY-MM-DD`) when known.
pub fn prompt_rules(meeting_day: Option<&str>) -> String {
    let day = match meeting_day {
        Some(day) => format!(" The meeting took place on {}.", day),
        None => String::new(),
    };
    format!(
        "Rules for the \"Action Items\" and \"Key Decisions\" sections, when the template has them:\n\
         - Action Items: one table row per action, with the template's columns. If there are no actions, write only \"None noted\" under the heading, with no table.\n\
         - Every checkbox line in my notes (\"- [ ]\" or \"- [x]\") is an action: give each one its own row.\n\
         - Due column: when a date was said or can be worked out, write it as YYYY-MM-DD followed by the words used in brackets, for example \"2026-12-18 (next Friday)\". When no date was given, leave the cell empty.{}\n\
         - Segment Time stamp column: the time in the recording as mm:ss.\n\
         - Key Decisions: one bullet per decision, one sentence each. If there are none, write only \"None noted\".",
        day
    )
}

// ------------------------------------------------------------- sections

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Actions,
    Decisions,
}

/// The title of a heading line: `## Title`, or a line that is only
/// `**Title**` (how the summary models write section titles).
fn heading(line: &str) -> Option<String> {
    let line = line.trim();
    let title = if let Some(rest) = line.strip_prefix('#') {
        rest.trim_start_matches('#').trim()
    } else if line.len() > 4 && line.starts_with("**") && line.ends_with("**") {
        let inner = &line[2..line.len() - 2];
        if inner.contains("**") {
            return None;
        }
        inner.trim()
    } else {
        return None;
    };
    let title = plain(title);
    let title = title.trim_end_matches(':').trim();
    (!title.is_empty()).then(|| title.to_string())
}

fn kind_of(title: &str) -> Option<Kind> {
    let title = title.to_lowercase();
    if title.contains("action item") {
        Some(Kind::Actions)
    } else if title.contains("decision") {
        Some(Kind::Decisions)
    } else {
        None
    }
}

/// The lines under the first heading of `kind`, up to the next heading.
/// `None` when the summary has no such section.
fn section(markdown: &str, kind: Kind) -> Option<Vec<&str>> {
    let mut lines = markdown.lines();
    lines.find(|line| heading(line).as_deref().and_then(kind_of) == Some(kind))?;
    Some(lines.take_while(|line| heading(line).is_none()).collect())
}

// ---------------------------------------------------------------- text

/// Inline Markdown removed: emphasis marks, code ticks, `<br>` and the
/// backslash of an escaped character.
fn plain(text: &str) -> String {
    let text = text
        .replace("<br>", " ")
        .replace("<br/>", " ")
        .replace("<br />", " ")
        .replace("**", "")
        .replace("__", "")
        .replace('`', "");
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek().is_some_and(|next| next.is_ascii_punctuation()) {
            continue;
        }
        out.push(c);
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = out.trim();
    // A cell that is one emphasised phrase: `*Stu*`.
    match trimmed.strip_prefix('*').and_then(|t| t.strip_suffix('*')) {
        Some(inner) if !inner.contains('*') && !inner.is_empty() => inner.trim().to_string(),
        _ => trimmed.to_string(),
    }
}

/// Lowercase, punctuation removed, whitespace collapsed: two items with the
/// same normalised text are the same item.
pub fn normalise_text(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_lowercase().collect::<String>()
            } else if c.is_whitespace() {
                " ".to_string()
            } else {
                String::new()
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// True for the ways a summary says "nothing here": empty, dashes, "None
/// noted", "N/A", "No decisions were made".
fn is_none_text(text: &str) -> bool {
    let text = normalise_text(text);
    text.is_empty()
        || text == "na"
        || text == "n a"
        || text == "tbd"
        || text == "tbc"
        || text == "unassigned"
        || text == "unknown"
        || text == "nothing"
        || text.starts_with("none")
        || text.starts_with("not applicable")
        || text.starts_with("not specified")
        || text.starts_with("not stated")
        || text.starts_with("not mentioned")
        || text.starts_with("no action")
        || text.starts_with("no decision")
        || text.starts_with("no key decision")
        || text.starts_with("no formal decision")
        || text.starts_with("nothing noted")
}

fn cut(text: &str, max: usize) -> String {
    text.chars()
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}

/// `12:34`, `[12:34]` or `1:02:03` → seconds. Minutes may pass 59 in the
/// two-part form (the transcript writes `[75:10]`). `None` for anything else
/// or for a time after the end of the recording.
pub fn parse_stamp(text: &str, duration: Option<f64>) -> Option<f64> {
    let text = text
        .trim()
        .trim_start_matches(['[', '('])
        .trim_end_matches([']', ')', ',', '.'])
        .trim();
    let parts: Vec<&str> = text.split(':').collect();
    let number = |s: &str| -> Option<u64> {
        (!s.is_empty() && s.len() <= 6 && s.chars().all(|c| c.is_ascii_digit()))
            .then(|| s.parse().ok())
            .flatten()
    };
    let two = |s: &str| number(s).filter(|n| s.len() == 2 && *n < 60);
    let seconds = match parts.as_slice() {
        [m, s] => number(m)? * 60 + two(s)?,
        [h, m, s] => number(h)? * 3600 + two(m)? * 60 + two(s)?,
        _ => return None,
    } as f64;
    match duration {
        Some(d) if d.is_finite() && seconds > d + STAMP_SLACK_SECONDS => None,
        _ => Some(seconds),
    }
}

/// The first recording time written anywhere in `text` ("00:28–00:41").
fn first_stamp(text: &str, duration: Option<f64>) -> Option<f64> {
    text.split(|c: char| c.is_whitespace() || matches!(c, '–' | '—' | '-' | '~'))
        .find_map(|piece| parse_stamp(piece, duration))
}

// ------------------------------------------------------- owner and due

/// The owner and "mine" as stored. Mine when the owner is my display name,
/// "Me" or "I" (which become my name). An owner that is only the other side's
/// speaker label ("Them", "Other speaker") is no owner (P-18).
fn owner_of(cell: &str, my_name: &str) -> (Option<String>, bool) {
    let owner = plain(cell);
    if is_none_text(&owner) || crate::fork::speakers::prompt::is_speaker_label(&owner) {
        return (None, false);
    }
    let my_name = my_name.trim();
    let generic = owner.eq_ignore_ascii_case("me") || owner.eq_ignore_ascii_case("i");
    if generic {
        return match my_name.is_empty() {
            true => (Some(owner), true),
            false => (Some(my_name.to_string()), true),
        };
    }
    let mine = !my_name.is_empty() && owner.eq_ignore_ascii_case(my_name);
    (Some(cut(&owner, OWNER_MAX)), mine)
}

const WRITTEN_DATES: [&str; 4] = ["%d %b %Y", "%d %B %Y", "%b %d, %Y", "%B %d, %Y"];

/// A real date written out ("18 Dec 2026", "December 18, 2026"), as
/// `YYYY-MM-DD`.
fn written_date(text: &str) -> Option<String> {
    let text = text.trim();
    WRITTEN_DATES
        .iter()
        .find_map(|format| NaiveDate::parse_from_str(text, format).ok())
        .map(|day| day.format("%Y-%m-%d").to_string())
}

/// The first `YYYY-MM-DD` in `text` that is a real date, with where it is.
fn iso_date(text: &str) -> Option<(usize, String)> {
    let bytes = text.as_bytes();
    (0..bytes.len().saturating_sub(9)).find_map(|start| {
        let piece = text.get(start..start + 10)?;
        let before = start > 0 && bytes[start - 1].is_ascii_digit();
        let after = bytes.get(start + 10).is_some_and(u8::is_ascii_digit);
        (!before && !after && is_date(piece)).then(|| (start, piece.to_string()))
    })
}

/// The Due cell as a date and its wording: "2026-12-18 (next Friday)" is the
/// date with "next Friday"; "Friday" is wording only; "18 Dec 2026" is a date.
fn due_of(cell: &str) -> (Option<String>, Option<String>) {
    let text = plain(cell);
    if is_none_text(&text) {
        return (None, None);
    }
    let wording = |words: String| {
        let words = words
            .trim_matches(|c: char| {
                c.is_whitespace() || matches!(c, '(' | ')' | ',' | ';' | '-' | '–' | '—' | ':')
            })
            .to_string();
        (!is_none_text(&words)).then(|| cut(&words, DUE_TEXT_MAX))
    };
    if let Some((at, day)) = iso_date(&text) {
        let rest = format!("{} {}", &text[..at], &text[at + 10..]);
        return (Some(day), wording(rest));
    }
    if let Some(day) = written_date(&text) {
        return (Some(day), None);
    }
    // "next Friday, 18 Dec 2026" or "next Friday (18 Dec 2026)".
    for (at, _) in text.match_indices([',', '(']) {
        let tail = text[at + 1..].trim().trim_end_matches(')');
        if let Some(day) = written_date(tail) {
            return (Some(day), wording(text[..at].to_string()));
        }
    }
    (None, wording(text))
}

// ----------------------------------------------------- tables and lists

/// The cells of a table row, or `None` when the line is not one.
fn cells(line: &str) -> Option<Vec<String>> {
    let line = line.trim();
    if !line.starts_with('|') {
        return None;
    }
    let inner = line.strip_prefix('|')?;
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let mut out = vec![String::new()];
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                chars.next();
                out.last_mut()?.push('|');
            }
            '|' => out.push(String::new()),
            c => out.last_mut()?.push(c),
        }
    }
    Some(
        out.into_iter()
            .map(|cell| cell.trim().to_string())
            .collect(),
    )
}

/// True for the `| --- | :-: |` row under a table's header.
fn is_rule(row: &[String]) -> bool {
    !row.is_empty()
        && row
            .iter()
            .all(|cell| !cell.is_empty() && cell.chars().all(|c| matches!(c, '-' | ':' | ' ')))
}

/// A table: its header (plain, lowercase) and its rows.
struct Table {
    header: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl Table {
    fn column(&self, names: &[&str]) -> Option<usize> {
        self.header
            .iter()
            .position(|title| names.iter().any(|name| title.contains(name)))
    }
}

/// The first table in `lines`, if any.
fn table(lines: &[&str]) -> Option<Table> {
    let mut rows = lines
        .iter()
        .skip_while(|line| cells(line).is_none())
        .map_while(|line| cells(line));
    let header: Vec<String> = rows
        .next()?
        .iter()
        .map(|c| plain(c).to_lowercase())
        .collect();
    let rows: Vec<Vec<String>> = rows.filter(|row| !is_rule(row)).collect();
    Some(Table { header, rows })
}

/// The text of a list line (`- x`, `* x`, `1. x`, `- [ ] x`) and how far it
/// is indented, or `None` when the line is not one.
fn bullet(line: &str) -> Option<(usize, String)> {
    let indent = line.len() - line.trim_start().len();
    let rest = line.trim_start();
    let rest = if let Some(rest) = ["- ", "* ", "+ "]
        .iter()
        .find_map(|mark| rest.strip_prefix(mark))
    {
        rest
    } else {
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 || digits > 3 {
            return None;
        }
        rest[digits..]
            .strip_prefix(". ")
            .or_else(|| rest[digits..].strip_prefix(") "))?
    };
    let rest = rest.trim_start();
    let rest = ["[ ] ", "[x] ", "[X] "]
        .iter()
        .find_map(|mark| rest.strip_prefix(mark))
        .unwrap_or(rest);
    Some((indent, plain(rest)))
}

/// The top-level list items in `lines`; a nested item or a wrapped line joins
/// the item above it.
fn bullets(lines: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut top: Option<usize> = None;
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        match bullet(line) {
            Some((indent, text)) if top.map_or(true, |t| indent <= t) => {
                top = Some(indent);
                out.push(text);
            }
            Some((_, text)) => {
                if let Some(last) = out.last_mut() {
                    last.push_str("; ");
                    last.push_str(&text);
                }
            }
            None => {
                if let (Some(last), true) = (out.last_mut(), line.starts_with(' ')) {
                    last.push(' ');
                    last.push_str(&plain(line));
                }
            }
        }
    }
    out
}

/// True when the section says only that there is nothing ("None noted").
fn says_none(lines: &[&str]) -> bool {
    let text: Vec<String> = lines
        .iter()
        .map(|line| plain(line))
        .filter(|line| !line.is_empty())
        .collect();
    text.is_empty() || text.iter().all(|line| is_none_text(line))
}

// ------------------------------------------------------------- reading

fn actions(
    lines: &[&str],
    my_name: &str,
    duration: Option<f64>,
) -> Result<Vec<FoundAction>, Unreadable> {
    if let Some(table) = table(lines) {
        let task = table
            .column(&["task", "action", "item", "what"])
            .ok_or(Unreadable)?;
        let owner = table.column(&["owner", "who", "assignee", "responsible"]);
        let due = table.column(&["due", "deadline", "when", "date"]);
        let stamp = table.column(&["time stamp", "timestamp", "time"]);
        let cell = |row: &[String], at: Option<usize>| -> String {
            at.and_then(|at| row.get(at)).cloned().unwrap_or_default()
        };
        return Ok(table
            .rows
            .iter()
            .filter_map(|row| {
                let text = plain(&cell(row, Some(task)));
                if is_none_text(&text) {
                    return None;
                }
                let (owner, owner_is_me) = owner_of(&cell(row, owner), my_name);
                let (due, due_text) = due_of(&cell(row, due));
                Some(FoundAction {
                    task: cut(&text, TASK_MAX),
                    owner,
                    owner_is_me,
                    due,
                    due_text,
                    at_seconds: first_stamp(&plain(&cell(row, stamp)), duration),
                })
            })
            .collect());
    }
    let items = bullets(lines);
    if items.is_empty() {
        return says_none(lines).then(Vec::new).ok_or(Unreadable);
    }
    Ok(items
        .into_iter()
        .filter(|text| !is_none_text(text))
        .map(|text| FoundAction {
            task: cut(&text, TASK_MAX),
            ..FoundAction::default()
        })
        .collect())
}

fn decisions(lines: &[&str], duration: Option<f64>) -> Result<Vec<FoundDecision>, Unreadable> {
    if let Some(table) = table(lines) {
        let text = table.column(&["decision"]).unwrap_or(0);
        let stamp = table.column(&["time stamp", "timestamp", "time"]);
        return Ok(table
            .rows
            .iter()
            .filter_map(|row| {
                let decision = plain(row.get(text)?);
                (!is_none_text(&decision)).then(|| FoundDecision {
                    decision: cut(&decision, DECISION_MAX),
                    at_seconds: stamp
                        .and_then(|at| row.get(at))
                        .and_then(|cell| first_stamp(&plain(cell), duration)),
                })
            })
            .collect());
    }
    let items = bullets(lines);
    if items.is_empty() {
        return says_none(lines).then(Vec::new).ok_or(Unreadable);
    }
    Ok(items
        .into_iter()
        .filter(|text| !is_none_text(text))
        .map(|text| FoundDecision {
            at_seconds: bracketed_stamp(&text, duration),
            decision: cut(&text, DECISION_MAX),
        })
        .collect())
}

/// A recording time written in brackets inside a decision: "… [12:34]".
fn bracketed_stamp(text: &str, duration: Option<f64>) -> Option<f64> {
    text.match_indices(['[', '(']).find_map(|(at, _)| {
        let rest = &text[at + 1..];
        let end = rest.find([']', ')'])?;
        parse_stamp(&rest[..end], duration)
    })
}

/// The actions and decisions a summary states. A summary without one of the
/// sections has none of that kind. `Err` when a section is there but is
/// neither a table, a list nor "None noted". `my_name` marks my own actions;
/// `duration` (seconds) drops recording times past the end.
pub fn read(markdown: &str, my_name: &str, duration: Option<f64>) -> Result<Found, Unreadable> {
    let actions = match section(markdown, Kind::Actions) {
        Some(lines) => actions(&lines, my_name, duration)?,
        None => Vec::new(),
    };
    let decisions = match section(markdown, Kind::Decisions) {
        Some(lines) => decisions(&lines, duration)?,
        None => Vec::new(),
    };
    Ok(Found { actions, decisions })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STANDARD: &str = "## Meeting details\n\n- **Date:** Thu 10 Dec 2026\n\n**Summary**\n\nA short call.\n\n**Key Decisions**\n\n- Ship on Friday.\n- Keep **Copilot** for now [01:05]\n\n**Action Items**\n\n| **Owner** | Task | Due | Reference Transcript Segment | Segment Time stamp |\n| --- | --- | --- | --- | --- |\n| **Stu** | Send the proposal | 2026-12-18 (next Friday) | \"I will send it\" | 00:32 |\n| Claire | Review the A\\|B draft |  | \"I'll review\" | [01:10] |\n| Them | Book a room | Friday | - | 99:00 |\n\n**Discussion Highlights**\n\n- **Tools:** Copilot today.\n";

    #[test]
    fn the_standard_template_is_read_row_for_row() {
        let found = read(STANDARD, "Stu", Some(120.0)).unwrap();
        assert_eq!(found.actions.len(), 3);
        let first = &found.actions[0];
        assert_eq!(first.task, "Send the proposal");
        assert_eq!(first.owner.as_deref(), Some("Stu"));
        assert!(first.owner_is_me);
        assert_eq!(first.due.as_deref(), Some("2026-12-18"));
        assert_eq!(first.due_text.as_deref(), Some("next Friday"));
        assert_eq!(first.at_seconds, Some(32.0));
        let second = &found.actions[1];
        assert_eq!(second.task, "Review the A|B draft");
        assert_eq!(second.owner.as_deref(), Some("Claire"));
        assert!(!second.owner_is_me);
        assert_eq!((second.due.clone(), second.due_text.clone()), (None, None));
        assert_eq!(second.at_seconds, Some(70.0));
        // A speaker label is not an owner; a time past the end is dropped.
        let third = &found.actions[2];
        assert_eq!(third.owner, None);
        assert_eq!(third.due, None);
        assert_eq!(third.due_text.as_deref(), Some("Friday"));
        assert_eq!(third.at_seconds, None);

        assert_eq!(
            found.decisions,
            vec![
                FoundDecision {
                    decision: "Ship on Friday.".into(),
                    at_seconds: None
                },
                FoundDecision {
                    decision: "Keep Copilot for now [01:05]".into(),
                    at_seconds: Some(65.0)
                },
            ]
        );
    }

    #[test]
    fn none_noted_is_an_empty_list_not_a_failure() {
        for body in [
            "None noted",
            "None noted in this section.",
            "*None.*",
            "- None noted",
            "N/A",
            "",
            "No decisions were made.",
        ] {
            let text = format!(
                "**Key Decisions**\n\n{}\n\n**Action Items**\n\n{}\n\n**Next**\n\nx",
                body, body
            );
            let found = read(&text, "Stu", None);
            assert_eq!(found, Ok(Found::default()), "{:?}", body);
        }
        // A table whose only row says so.
        let text = "## Action Items\n\n| Owner | Task | Due |\n|---|---|---|\n| None noted | | |\n| - | None | - |\n";
        assert_eq!(read(text, "Stu", None), Ok(Found::default()));
        // A header with no rows.
        let text = "## Action Items\n\n| Owner | Task | Due |\n|---|---|---|\n";
        assert_eq!(read(text, "Stu", None), Ok(Found::default()));
    }

    #[test]
    fn a_summary_without_the_sections_has_nothing() {
        assert_eq!(
            read(
                "**Summary**\n\nJust a chat.\n\n**Highlights**\n\n- One",
                "Stu",
                None
            ),
            Ok(Found::default())
        );
        assert_eq!(read("", "Stu", None), Ok(Found::default()));
    }

    #[test]
    fn prose_in_a_section_cannot_be_read() {
        let text = "**Action Items**\n\nStu will send the proposal and Claire will review it.\n";
        assert_eq!(read(text, "Stu", None), Err(Unreadable));
        let text =
            "**Key Decisions**\n\nThe team agreed to ship.\n\n**Action Items**\n\nNone noted\n";
        assert_eq!(read(text, "Stu", None), Err(Unreadable));
        // A table with no task column.
        let text = "## Action Items\n\n| Owner | Due |\n|---|---|\n| Stu | Friday |\n";
        assert_eq!(read(text, "Stu", None), Err(Unreadable));
    }

    #[test]
    fn a_plain_list_of_actions_is_read_as_tasks() {
        let text = "### Action Items\n\n- [ ] Send the **proposal**\n  - by email\n1. Book a room\n\n### Other\n\n- not an action\n";
        let found = read(text, "Stu", None).unwrap();
        let tasks: Vec<&str> = found.actions.iter().map(|a| a.task.as_str()).collect();
        assert_eq!(tasks, vec!["Send the proposal; by email", "Book a room"]);
        assert!(found
            .actions
            .iter()
            .all(|a| a.owner.is_none() && !a.owner_is_me));
    }

    #[test]
    fn headings_are_matched_by_title_in_either_style() {
        for title in [
            "## Action Items",
            "### 3. Action Items:",
            "**Action Items**",
            "**Action items:**",
            "# ACTION ITEMS",
        ] {
            let text = format!("{}\n\n| Task | Owner |\n|---|---|\n| Do it | me |\n", title);
            let found = read(&text, "Stu", None).unwrap();
            assert_eq!(found.actions.len(), 1, "{}", title);
            assert_eq!(found.actions[0].owner.as_deref(), Some("Stu"));
            assert!(found.actions[0].owner_is_me);
        }
        // Bold inside a sentence, a list or a table is not a heading.
        assert_eq!(heading("**Action Items** are below"), None);
        assert_eq!(heading("- **Action Items**"), None);
        assert_eq!(heading("| **Owner** | Task |"), None);
        assert_eq!(heading("**Owner** and **Task**"), None);
    }

    #[test]
    fn decisions_in_a_table_use_the_decision_column() {
        let text = "## Key Decisions\n\n| Decision | Rationale | Timestamp |\n|---|---|---|\n| Ship Friday | Ready | 02:00 |\n| None | | |\n";
        assert_eq!(
            read(text, "Stu", None).unwrap().decisions,
            vec![FoundDecision {
                decision: "Ship Friday".into(),
                at_seconds: Some(120.0)
            }]
        );
    }

    #[test]
    fn due_dates_are_read_in_the_ways_models_write_them() {
        let both = |date: &str, words: &str| (Some(date.to_string()), Some(words.to_string()));
        assert_eq!(
            due_of("2026-12-18 (next Friday)"),
            both("2026-12-18", "next Friday")
        );
        assert_eq!(
            due_of("next Friday, 18 Dec 2026"),
            both("2026-12-18", "next Friday")
        );
        assert_eq!(
            due_of("next Friday (December 18, 2026)"),
            both("2026-12-18", "next Friday")
        );
        assert_eq!(due_of("**2026-12-18**"), (Some("2026-12-18".into()), None));
        assert_eq!(
            due_of("18 December 2026"),
            (Some("2026-12-18".into()), None)
        );
        assert_eq!(due_of("Friday"), (None, Some("Friday".into())));
        // Not a real date: kept as wording.
        assert_eq!(due_of("2026-02-30"), (None, Some("2026-02-30".into())));
        for none in ["", "-", "—", "N/A", "None", "TBD", "Not specified"] {
            assert_eq!(due_of(none), (None, None), "{:?}", none);
        }
    }

    #[test]
    fn recording_times_are_read_and_bounded() {
        assert_eq!(parse_stamp("12:34", None), Some(754.0));
        assert_eq!(parse_stamp("[75:10]", None), Some(4510.0));
        assert_eq!(parse_stamp("1:02:03", None), Some(3723.0));
        assert_eq!(parse_stamp("12:3", None), None);
        assert_eq!(parse_stamp("noon", None), None);
        assert_eq!(parse_stamp("00:32", Some(31.5)), Some(32.0));
        assert_eq!(parse_stamp("00:40", Some(31.5)), None);
        assert_eq!(first_stamp("00:28–00:41", None), Some(28.0));
        assert_eq!(first_stamp("around 01:05 in", None), Some(65.0));
        assert_eq!(first_stamp("-", None), None);
    }

    #[test]
    fn long_text_is_cut_to_the_stored_limits() {
        let long = "x".repeat(TASK_MAX + 50);
        let text = format!("## Action Items\n\n| Task |\n|---|\n| {} |\n", long);
        assert_eq!(
            read(&text, "Stu", None).unwrap().actions[0]
                .task
                .chars()
                .count(),
            TASK_MAX
        );
    }

    #[test]
    fn the_rules_name_the_meeting_day_when_known() {
        assert!(prompt_rules(Some("2026-12-10")).contains("took place on 2026-12-10"));
        assert!(!prompt_rules(None).contains("took place"));
        assert!(prompt_rules(None).contains("None noted"));
    }
}
