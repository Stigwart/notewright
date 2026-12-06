//! FORK: F10 - the pure part of extracting actions and decisions: the prompt,
//! reading the model's answer, the checkbox lines of my notes, splitting a
//! long transcript and the merge rules for re-extraction. No I/O, nothing
//! logged: everything here is private meeting content.

use std::collections::HashSet;

use chrono::{DateTime, FixedOffset};
use serde::Deserialize;

use super::model::{
    is_date, new_action_id, new_decision_id, Action, Decision, Stored, ORIGIN_MODEL, ORIGIN_NOTES,
    TASK_MAX,
};
use crate::fork::notes::Notes;

/// At most this many actions and decisions are taken from one extraction.
pub const MAX_ACTIONS: usize = 50;
pub const MAX_DECISIONS: usize = 30;
/// The run's error when the model's answer could not be read twice.
pub const UNREADABLE: &str = "The model's answer could not be read.";
/// The run's error when the prompt without the transcript (instructions,
/// summary and notes) leaves no room for the transcript in the model's limit
/// (decision P-8: fail rather than cut the summary).
pub const TOO_LONG: &str = "This meeting's summary and notes are too long for the selected model. Choose a model with a larger context in Settings, then try again.";
/// Share of the model's token limit kept free for its answer.
const ANSWER_MARGIN: f64 = 0.2;
/// The smallest transcript piece sent, in tokens. When the rest of the prompt
/// leaves less room than this, the extraction fails ([`TOO_LONG`]).
pub const MIN_PIECE_TOKENS: usize = 200;
/// How far past the end of the recording a time may point (rounding).
const STAMP_SLACK_SECONDS: f64 = 1.0;

/// Everything the prompt says about the meeting, apart from the transcript.
#[derive(Debug, Clone)]
pub struct Context {
    pub meeting_id: String,
    pub title: String,
    /// When the meeting started, in local time.
    pub start: DateTime<FixedOffset>,
    /// My display name (the "Me" speaker name setting).
    pub my_name: String,
    /// Names (or addresses) of the calendar event's guests.
    pub attendees: Vec<String>,
    pub summary: Option<String>,
    pub notes: Option<Notes>,
    /// How long the recording lasts, if known: times after it are dropped.
    pub duration: Option<f64>,
}

/// A Markdown task line in my notes (`- [ ] text`).
#[derive(Debug, Clone, PartialEq)]
pub struct Checkbox {
    /// Index of the line in the notes.
    pub line: usize,
    pub text: String,
    pub done: bool,
    pub at_seconds: Option<f64>,
}

impl Checkbox {
    /// `N1`, `N2`, … : how the prompt and the model name it.
    pub fn key(index: usize) -> String {
        format!("N{}", index + 1)
    }
}

/// What the model said about one of my checkbox lines: only the owner and the
/// due date may change.
#[derive(Debug, Clone, PartialEq)]
pub struct NoteOverride {
    /// Index into the checkboxes (`N1` is 0).
    pub index: usize,
    pub owner: Option<String>,
    pub owner_is_me: bool,
    pub due: Option<String>,
    pub due_text: Option<String>,
}

/// One answer (or several, combined), validated.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Extracted {
    pub actions: Vec<Action>,
    pub decisions: Vec<Decision>,
    pub overrides: Vec<NoteOverride>,
}

// ------------------------------------------------------------------ notes

/// The task lines of my notes, in order. Any indent, `-`, `*` or `+`, `[ ]`
/// or `[x]`; never inside a fenced code block; a box with no text is not an
/// action.
pub fn checkboxes(notes: &Notes) -> Vec<Checkbox> {
    let mut in_fence = false;
    let mut found = Vec::new();
    for (line, text) in notes.markdown.split('\n').enumerate() {
        let trimmed = text.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if let Some((done, task)) = task_line(trimmed) {
            found.push(Checkbox {
                line,
                text: task,
                done,
                at_seconds: notes
                    .line_times
                    .get(line)
                    .copied()
                    .flatten()
                    .filter(|t| t.is_finite() && *t >= 0.0),
            });
        }
    }
    found
}

/// `- [x] text` → `(true, "text")`, for a line with its indent removed.
fn task_line(line: &str) -> Option<(bool, String)> {
    let rest = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .or_else(|| line.strip_prefix("+ "))?
        .trim_start();
    let rest = rest.strip_prefix('[')?;
    let mut chars = rest.chars();
    let done = match chars.next()? {
        ' ' => false,
        'x' | 'X' => true,
        _ => return None,
    };
    let rest = chars.as_str().strip_prefix(']')?;
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let task = rest.trim();
    (!task.is_empty()).then(|| (done, task.to_string()))
}

/// My checkbox lines as actions: owned by me, ticked as in the notes, timed
/// from the note's line. A line longer than an action may be is shortened
/// (see [`fit_task`]). A line with no text left once control characters are
/// removed is left out of the result but keeps its index in `boxes`, so the
/// result is `(checkbox index, action)` pairs.
pub fn notes_actions(ctx: &Context, boxes: &[Checkbox]) -> Vec<(usize, Action)> {
    boxes
        .iter()
        .enumerate()
        .filter_map(|(index, b)| {
            let mut action = Action {
                id: new_action_id(),
                meeting_id: ctx.meeting_id.clone(),
                task: b.text.clone(),
                owner: Some(ctx.my_name.clone()),
                owner_is_me: true,
                due: None,
                due_text: None,
                at_seconds: b.at_seconds,
                done: b.done,
                done_at: None,
                origin: ORIGIN_NOTES.to_string(),
                edited: false,
            }
            .normalised();
            action.task = fit_task(action.task);
            action.validate().ok().map(|_| (index, action))
        })
        .collect()
}

/// A checkbox line is always an action, however long: text longer than an
/// action may be is cut at the last word boundary that fits and ends with
/// "…".
fn fit_task(task: String) -> String {
    if task.chars().count() <= TASK_MAX {
        return task;
    }
    let head: String = task.chars().take(TASK_MAX - 1).collect();
    let next_is_space = task
        .chars()
        .nth(TASK_MAX - 1)
        .is_some_and(char::is_whitespace);
    let cut = match head.rfind(char::is_whitespace) {
        _ if next_is_space => head.as_str(),
        Some(i) if !head[..i].trim().is_empty() => &head[..i],
        _ => head.as_str(),
    };
    format!("{}…", cut.trim_end())
}

/// Applies the model's word on my checkbox lines: owner, "mine" and due date
/// only, never the task text. An owner the model does not know leaves the
/// line mine.
pub fn apply_overrides(actions: &mut [(usize, Action)], overrides: &[NoteOverride]) {
    for o in overrides {
        let Some((_, action)) = actions.iter_mut().find(|(i, _)| *i == o.index) else {
            continue;
        };
        let mut changed = action.clone();
        if o.owner.is_some() {
            changed.owner = o.owner.clone();
            changed.owner_is_me = o.owner_is_me;
        }
        if o.due.is_some() || o.due_text.is_some() {
            changed.due = o.due.clone();
            changed.due_text = o.due_text.clone();
        }
        let changed = changed.normalised();
        if changed.validate().is_ok() {
            *action = changed;
        }
    }
}

// ----------------------------------------------------------------- prompt

/// What the model is told to do. Static: the meeting's details are in the
/// user prompt.
pub fn system_prompt() -> String {
    format!(
        r#"You read a meeting's summary, my notes and the transcript, and list the action items and decisions.

Rules:
- Extract only what was actually agreed or committed to in the meeting. Do not list ideas, suggestions or open questions.
- Never invent an owner or a due date. If the meeting does not say who or when, use null.
- "task" and "decision" are short sentences in the meeting's language.
- "owner" is the person's name as it appears in the meeting, or null. "owner_is_me" is true when the owner is me (my name, "Me" or "I").
- {}
- "due" is a date written as YYYY-MM-DD, resolved from the meeting date given below, or null. "due_text" is the words used for the date ("next Friday"), or null.
- "at" is the time in square brackets at the start of the transcript line the item comes from ("12:34" or "1:02:03"), or null.
- "note" is the number of my checkbox line (such as "N2") when the action is one of them, otherwise null.
- If there is nothing to list, answer with empty lists.

Answer with one JSON object and nothing else, in exactly this shape:
{{"actions":[{{"task":"...","owner":null,"owner_is_me":false,"due":null,"due_text":null,"at":null,"note":null}}],
 "decisions":[{{"decision":"...","at":null}}]}}"#,
        crate::fork::speakers::prompt::LABEL_RULE
    )
}

/// My notes with every checkbox line numbered (`[N1] - [ ] …`).
fn numbered_notes(notes: &Notes, boxes: &[Checkbox]) -> String {
    notes
        .markdown
        .split('\n')
        .enumerate()
        .map(
            |(line, text)| match boxes.iter().position(|b| b.line == line) {
                Some(index) => format!("[{}] {}", Checkbox::key(index), text.trim_end()),
                None => text.trim_end().to_string(),
            },
        )
        .collect::<Vec<_>>()
        .join("\n")
        .trim_matches('\n')
        .to_string()
}

/// The user prompt for one call. `piece` is `(n, of)` when the transcript was
/// split.
pub fn user_prompt(
    ctx: &Context,
    boxes: &[Checkbox],
    transcript: &str,
    piece: Option<(usize, usize)>,
) -> String {
    let mut p = String::new();
    p.push_str(&format!("Meeting: {}\n", one_line(&ctx.title)));
    p.push_str(&format!(
        "Meeting date: {} ({}). Resolve relative dates such as \"next Friday\" from this date.\n",
        ctx.start.format("%A %-d %B %Y"),
        ctx.start.format("%Y-%m-%d")
    ));
    p.push_str(&format!(
        "Me: {} (\"Me\" or \"I\" in the transcript and notes)\n",
        one_line(&ctx.my_name)
    ));
    if ctx.attendees.is_empty() {
        p.push_str("Attendees: not known\n");
    } else {
        p.push_str(&format!(
            "Attendees: {}\n",
            ctx.attendees
                .iter()
                .map(|a| one_line(a))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if let Some(summary) = ctx.summary.as_deref().filter(|s| !s.trim().is_empty()) {
        p.push_str(&format!("\n<summary>\n{}\n</summary>\n", summary.trim()));
    }
    if let Some(notes) = ctx.notes.as_ref().filter(|n| !n.is_blank()) {
        p.push_str("\n<my_notes>\n");
        if !boxes.is_empty() {
            p.push_str(
                "My checkbox lines are numbered [N1], [N2], … ; when an action is one of them, set \"note\" to its number.\n",
            );
        }
        p.push_str(&numbered_notes(notes, boxes));
        p.push_str("\n</my_notes>\n");
    }
    match piece {
        Some((n, of)) if of > 1 => p.push_str(&format!(
            "\n<transcript part=\"{} of {}\">\n{}\n</transcript>\n",
            n, of, transcript
        )),
        _ => p.push_str(&format!("\n<transcript>\n{}\n</transcript>\n", transcript)),
    }
    p
}

/// The same request again, after an answer that could not be read.
pub fn retry_prompt(user: &str, error: &str) -> String {
    format!(
        "{}\nYour last answer was not valid: {}. Answer with only the JSON object.",
        user, error
    )
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

// --------------------------------------------------------------- splitting

/// How many tokens of transcript fit in one call, given the model's limit and
/// the tokens the rest of the prompt takes. A fifth of the limit is kept for
/// the answer. `None` when the rest leaves less than [`MIN_PIECE_TOKENS`]:
/// the summary is never cut to fit (decision P-8).
pub fn transcript_budget(threshold: usize, prompt_tokens: usize) -> Option<usize> {
    let usable = (threshold as f64 * (1.0 - ANSWER_MARGIN)) as usize;
    usable
        .checked_sub(prompt_tokens)
        .filter(|room| *room >= MIN_PIECE_TOKENS)
}

/// Splits the transcript at line ends into pieces of at most `max_tokens`
/// (estimated with `estimate`). A single longer line is cut by characters.
pub fn split_transcript(
    transcript: &str,
    max_tokens: usize,
    estimate: impl Fn(&str) -> usize,
) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut current = String::new();
    for line in transcript.lines() {
        let candidate = if current.is_empty() {
            line.to_string()
        } else {
            format!("{}\n{}", current, line)
        };
        if estimate(&candidate) <= max_tokens {
            current = candidate;
            continue;
        }
        if !current.is_empty() {
            pieces.push(std::mem::take(&mut current));
        }
        if estimate(line) <= max_tokens {
            current = line.to_string();
        } else {
            pieces.extend(cut_line(line, max_tokens, &estimate));
        }
    }
    if !current.trim().is_empty() {
        pieces.push(current);
    }
    pieces
}

fn cut_line(line: &str, max_tokens: usize, estimate: &impl Fn(&str) -> usize) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut pieces = Vec::new();
    let mut start = 0;
    let fits = |from: usize, to: usize| {
        estimate(&chars[from..to].iter().collect::<String>()) <= max_tokens
    };
    while start < chars.len() {
        // The longest piece from `start` that fits; at least one character.
        let (mut low, mut high) = (start + 1, chars.len());
        while low < high {
            let mid = (low + high).div_ceil(2);
            if fits(start, mid) {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        pieces.push(chars[start..low].iter().collect());
        start = low;
    }
    pieces
}

// ----------------------------------------------------------------- answer

#[derive(Deserialize)]
struct RawAnswer {
    #[serde(default)]
    actions: Vec<RawAction>,
    #[serde(default)]
    decisions: Vec<RawDecision>,
}

#[derive(Deserialize)]
struct RawAction {
    #[serde(default)]
    task: Option<String>,
    #[serde(default)]
    owner: Option<String>,
    #[serde(default)]
    owner_is_me: Option<bool>,
    #[serde(default)]
    due: Option<String>,
    #[serde(default)]
    due_text: Option<String>,
    #[serde(default)]
    at: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

#[derive(Deserialize)]
struct RawDecision {
    #[serde(default)]
    decision: Option<String>,
    #[serde(default)]
    at: Option<String>,
}

/// `12:34`, `[12:34]` or `1:02:03` → seconds. Minutes may pass 59 in the
/// two-part form (the transcript writes `[75:10]`). `None` for anything else
/// or for a time after the end of the recording.
pub fn parse_stamp(text: &str, duration: Option<f64>) -> Option<f64> {
    let text = text
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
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

/// True when `owner` names me: my display name, "Me" or "I".
fn names_me(owner: &str, my_name: &str) -> bool {
    let owner = owner.trim();
    owner.eq_ignore_ascii_case("me")
        || owner.eq_ignore_ascii_case("i")
        || owner.eq_ignore_ascii_case(my_name.trim())
}

/// The owner and "mine" as stored: mine when the model says so or the owner
/// names me; then a missing owner, "Me" or "I" becomes my display name.
/// P-18: an owner that is only the other side's speaker label ("Them",
/// "Other speaker") is stored as no owner, and not mine.
fn owner_of(owner: Option<String>, flag: bool, my_name: &str) -> (Option<String>, bool) {
    let owner = owner
        .map(|o| o.trim().to_string())
        .filter(|o| !o.is_empty());
    if owner
        .as_deref()
        .is_some_and(crate::fork::speakers::prompt::is_speaker_label)
    {
        return (None, false);
    }
    let is_me = flag || owner.as_deref().is_some_and(|o| names_me(o, my_name));
    let generic = owner
        .as_deref()
        .is_some_and(|o| o.eq_ignore_ascii_case("me") || o.eq_ignore_ascii_case("i"));
    if is_me && (owner.is_none() || generic) {
        (Some(my_name.to_string()), true)
    } else {
        (owner, is_me)
    }
}

/// `due` must be a real date; anything else moves to `due_text` (unless the
/// model gave wording already).
fn due_of(due: Option<String>, due_text: Option<String>) -> (Option<String>, Option<String>) {
    let due = due.map(|d| d.trim().to_string()).filter(|d| !d.is_empty());
    match due {
        Some(d) if is_date(&d) => (Some(d), due_text),
        Some(d) => (None, due_text.filter(|t| !t.trim().is_empty()).or(Some(d))),
        None => (None, due_text),
    }
}

/// The checkbox index a `note` such as `N2` names, if it exists.
fn note_index(note: Option<&str>, boxes: usize) -> Option<usize> {
    let n: usize = note?
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .strip_prefix(['N', 'n'])?
        .parse()
        .ok()?;
    (1..=boxes).contains(&n).then(|| n - 1)
}

/// Reads one answer. `Err` (a short reason, said back to the model in the
/// retry) when it holds no JSON object or the object has the wrong shape or
/// types; items that fail the length and date checks are dropped.
pub fn parse_answer(answer: &str, ctx: &Context, boxes: usize) -> Result<Extracted, String> {
    let json = crate::fork::llm::extract_json(answer)
        .ok_or_else(|| "it did not contain a JSON object".to_string())?;
    let raw: RawAnswer = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let mut out = Extracted::default();
    for a in raw.actions {
        let (owner, owner_is_me) = owner_of(a.owner, a.owner_is_me.unwrap_or(false), &ctx.my_name);
        let (due, due_text) = due_of(a.due, a.due_text);
        if let Some(index) = note_index(a.note.as_deref(), boxes) {
            if !out.overrides.iter().any(|o| o.index == index) {
                out.overrides.push(NoteOverride {
                    index,
                    owner,
                    owner_is_me,
                    due,
                    due_text,
                });
            }
            continue;
        }
        let action = Action {
            id: new_action_id(),
            meeting_id: ctx.meeting_id.clone(),
            task: a.task.unwrap_or_default(),
            owner,
            owner_is_me,
            due,
            due_text,
            at_seconds: a.at.as_deref().and_then(|s| parse_stamp(s, ctx.duration)),
            done: false,
            done_at: None,
            origin: ORIGIN_MODEL.to_string(),
            edited: false,
        }
        .normalised();
        if action.validate().is_ok() {
            out.actions.push(action);
        }
    }
    for d in raw.decisions {
        let decision = Decision {
            id: new_decision_id(),
            meeting_id: ctx.meeting_id.clone(),
            decision: d.decision.unwrap_or_default(),
            at_seconds: d.at.as_deref().and_then(|s| parse_stamp(s, ctx.duration)),
            origin: ORIGIN_MODEL.to_string(),
            edited: false,
        }
        .normalised();
        if decision.validate().is_ok() {
            out.decisions.push(decision);
        }
    }
    Ok(combine(vec![out]))
}

/// Joins the answers for the pieces of a long transcript: one item per
/// normalised text (the first wins), the first word on each checkbox line,
/// then the caps.
pub fn combine(parts: Vec<Extracted>) -> Extracted {
    let mut out = Extracted::default();
    let mut tasks = HashSet::new();
    let mut decisions = HashSet::new();
    for part in parts {
        for a in part.actions {
            if tasks.insert(normalise_text(&a.task)) {
                out.actions.push(a);
            }
        }
        for d in part.decisions {
            if decisions.insert(normalise_text(&d.decision)) {
                out.decisions.push(d);
            }
        }
        for o in part.overrides {
            if !out.overrides.iter().any(|x| x.index == o.index) {
                out.overrides.push(o);
            }
        }
    }
    out.actions.truncate(MAX_ACTIONS);
    out.decisions.truncate(MAX_DECISIONS);
    out
}

// ------------------------------------------------------------------ merge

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

/// The normalised texts that block a new item: each row's current text and
/// the text it was extracted with, so an item I reworded (and perhaps then
/// deleted) does not come back in its original words.
fn blocking_keys<T>(rows: &[&Stored<T>], text: impl Fn(&T) -> &str) -> HashSet<String> {
    let mut keys = HashSet::new();
    for row in rows {
        keys.insert(normalise_text(text(&row.item)));
        if let Some(source) = &row.source_text {
            keys.insert(normalise_text(source));
        }
    }
    keys
}

/// The new items to pass to a store replace function: drops every item whose
/// text equals a row that stays (`blocking`, see [`blocking_keys`]) or an
/// earlier new item, and reuses the id of a replaced row with the same text
/// so ids stay stable across runs.
fn merge_items<T: Clone>(
    new: Vec<T>,
    blocking: HashSet<String>,
    replaced: &[&T],
    text: impl Fn(&T) -> &str,
    set_id: impl Fn(&mut T, String),
    id: impl Fn(&T) -> &str,
) -> Vec<T> {
    let mut seen = blocking;
    let mut reused: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for mut item in new {
        let key = normalise_text(text(&item));
        if !seen.insert(key.clone()) {
            continue;
        }
        if let Some(old) = replaced
            .iter()
            .find(|r| normalise_text(text(r)) == key && !reused.contains(id(r)))
        {
            reused.insert(id(old).to_string());
            set_id(&mut item, id(old).to_string());
        }
        out.push(item);
    }
    out
}

/// Step 1 (merge rules): which of my checkbox actions to pass to
/// `store::replace_notes_actions`, given every stored action of the meeting.
/// Kept rows (edited, done, manual, deleted) block an action with the same
/// text, current or as extracted: so a line I ticked in the app stays done
/// even if the notes still show it unticked, and a line I deleted or
/// reworded does not come back.
pub fn merge_notes(existing: &[Stored<Action>], new: Vec<Action>) -> Vec<Action> {
    let kept: Vec<&Stored<Action>> = existing.iter().filter(|s| s.is_kept()).collect();
    let replaced: Vec<&Action> = existing
        .iter()
        .filter(|s| !s.is_kept() && s.item.origin == ORIGIN_NOTES)
        .map(|s| &s.item)
        .collect();
    merge_items(
        new,
        blocking_keys(&kept, |a| &a.task),
        &replaced,
        |a| &a.task,
        |a, id| a.id = id,
        |a| &a.id,
    )
}

/// The order of my notes actions (decision P-12: the order of their lines in
/// the notes), as ids for `store::replace_notes_actions`. `lines` are my
/// checkbox actions in notes order, `merged` what [`merge_notes`] kept of
/// them. Each line is its merged item or, when the merge dropped it, the kept
/// notes action (not deleted) with its text, current or as extracted: a line
/// ticked in the notes or in the app, or one I reworded. A line that only a
/// tombstone, my own item or a model item blocks has no place.
pub fn notes_order(
    existing: &[Stored<Action>],
    lines: &[Action],
    merged: &[Action],
) -> Vec<String> {
    let kept_notes: Vec<&Stored<Action>> = existing
        .iter()
        .filter(|s| s.is_kept() && !s.deleted && s.item.origin == ORIGIN_NOTES)
        .collect();
    let mut placed: HashSet<&str> = HashSet::new();
    let mut order = Vec::new();
    for line in lines {
        let key = normalise_text(&line.task);
        let id = merged
            .iter()
            .find(|a| normalise_text(&a.task) == key)
            .map(|a| a.id.as_str())
            .or_else(|| {
                kept_notes
                    .iter()
                    .find(|s| {
                        !placed.contains(s.item.id.as_str())
                            && (normalise_text(&s.item.task) == key
                                || s.source_text.as_deref().map(normalise_text)
                                    == Some(key.clone()))
                    })
                    .map(|s| s.item.id.as_str())
            });
        if let Some(id) = id {
            if placed.insert(id) {
                order.push(id.to_string());
            }
        }
    }
    order
}

/// Step 2 (merge rules): which of the model's items to pass to
/// `store::replace_model_items`. Everything that stays after the step blocks
/// an item with the same text, current or as extracted: kept rows,
/// tombstones and my notes actions.
pub fn merge_model(
    existing_actions: &[Stored<Action>],
    existing_decisions: &[Stored<Decision>],
    actions: Vec<Action>,
    decisions: Vec<Decision>,
) -> (Vec<Action>, Vec<Decision>) {
    let stays = |s: &&Stored<Action>| s.is_kept() || s.item.origin != ORIGIN_MODEL;
    let staying: Vec<&Stored<Action>> = existing_actions.iter().filter(stays).collect();
    let replaced: Vec<&Action> = existing_actions
        .iter()
        .filter(|s| !stays(s))
        .map(|s| &s.item)
        .collect();
    let actions = merge_items(
        actions,
        blocking_keys(&staying, |a| &a.task),
        &replaced,
        |a| &a.task,
        |a, id| a.id = id,
        |a| &a.id,
    );
    let kept: Vec<&Stored<Decision>> = existing_decisions.iter().filter(|s| s.is_kept()).collect();
    let replaced: Vec<&Decision> = existing_decisions
        .iter()
        .filter(|s| !s.is_kept())
        .map(|s| &s.item)
        .collect();
    let decisions = merge_items(
        decisions,
        blocking_keys(&kept, |d| &d.decision),
        &replaced,
        |d| &d.decision,
        |d, id| d.id = id,
        |d| &d.id,
    );
    (actions, decisions)
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    pub fn context(notes: Option<&str>) -> Context {
        Context {
            meeting_id: "m1".into(),
            title: "Pricing sync".into(),
            start: DateTime::parse_from_rfc3339("2026-12-04T10:00:00+00:00").unwrap(),
            my_name: "Stuart".into(),
            attendees: vec!["Ed Biden".into(), "ana@example.com".into()],
            summary: Some("## Decisions\n- Keep the price".into()),
            notes: notes.map(|m| {
                Notes {
                    markdown: m.into(),
                    line_times: Vec::new(),
                }
                .normalised()
            }),
            duration: Some(1800.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::test_support::{sample_action, sample_decision};
    use super::super::model::ORIGIN_MANUAL;
    use super::test_support::context;
    use super::*;

    /// P-18: the extraction is told a speaker label is never a name.
    #[test]
    fn the_prompt_says_a_speaker_label_is_not_a_name() {
        let p = system_prompt();
        assert!(
            p.contains(crate::fork::speakers::prompt::LABEL_RULE),
            "{}",
            p
        );
    }

    fn parse(answer: &str) -> Result<Extracted, String> {
        parse_answer(answer, &context(None), 2)
    }

    fn tasks(list: &[Action]) -> Vec<&str> {
        list.iter().map(|a| a.task.as_str()).collect()
    }

    fn stored(item: Action, deleted: bool) -> Stored<Action> {
        Stored {
            item,
            deleted,
            source_text: None,
        }
    }

    /// A row whose text I changed by hand from `source`.
    fn reworded<T>(item: T, source: &str, deleted: bool) -> Stored<T> {
        Stored {
            item,
            deleted,
            source_text: Some(source.into()),
        }
    }

    // ------------------------------------------------------------ prompt

    #[test]
    fn prompt_gives_the_date_weekday_names_and_numbered_checkboxes() {
        let ctx = context(Some(
            "## Pricing\n- [ ] Send the deck\nplain line\n  * [x] Book room",
        ));
        let boxes = checkboxes(ctx.notes.as_ref().unwrap());
        let prompt = user_prompt(&ctx, &boxes, "[00:12] Ed: Hello", None);
        assert!(prompt.contains("Meeting: Pricing sync\n"), "{}", prompt);
        assert!(prompt.contains("Friday 4 December 2026 (2026-12-04)"));
        assert!(prompt.contains("Me: Stuart"));
        assert!(prompt.contains("Attendees: Ed Biden, ana@example.com\n"));
        assert!(prompt.contains("<summary>\n## Decisions\n- Keep the price\n</summary>"));
        assert!(prompt.contains("[N1] - [ ] Send the deck\nplain line\n[N2]   * [x] Book room"));
        assert!(prompt.contains("<transcript>\n[00:12] Ed: Hello\n</transcript>"));

        let mut bare = context(None);
        bare.attendees.clear();
        let prompt = user_prompt(&bare, &[], "", Some((2, 3)));
        assert!(prompt.contains("Attendees: not known"));
        assert!(!prompt.contains("<my_notes>"));
        assert!(prompt.contains("<transcript part=\"2 of 3\">"));
        assert!(system_prompt().contains("Never invent an owner or a due date"));
    }

    #[test]
    fn retry_prompt_repeats_the_request_with_the_error() {
        let again = retry_prompt("the request", "expected a boolean");
        assert!(again.starts_with("the request\n"));
        assert!(again.ends_with(
            "Your last answer was not valid: expected a boolean. Answer with only the JSON object."
        ));
    }

    // ------------------------------------------------------------ answer

    /// P-18: an owner that is only the other side's speaker label is no
    /// owner, and never "mine"; a checkbox line keeps its owner.
    #[test]
    fn a_speaker_label_is_never_stored_as_an_owner() {
        for label in [
            "Them",
            "them",
            "THEM.",
            " Them! ",
            "Other speaker",
            "other Speaker:",
            "OTHER SPEAKER.",
        ] {
            let answer = format!(
                r#"{{"actions":[{{"task":"Share the plan","owner":{},"owner_is_me":true,"note":null}},
                   {{"task":"Book the room","owner":{},"owner_is_me":false,"note":"N1"}}]}}"#,
                serde_json::to_string(label).unwrap(),
                serde_json::to_string(label).unwrap()
            );
            let out = parse(&answer).unwrap();
            assert_eq!(out.actions.len(), 1, "{}", label);
            assert_eq!(out.actions[0].owner, None, "{}", label);
            assert!(!out.actions[0].owner_is_me, "{}", label);
            assert_eq!(out.overrides[0].owner, None, "{}", label);
            assert!(!out.overrides[0].owner_is_me, "{}", label);
        }
        // Real names, and names that merely contain the word, are kept.
        let out = parse(
            r#"{"actions":[{"task":"Share the plan","owner":"Themba","owner_is_me":false},
               {"task":"Send the deck","owner":"Ed","owner_is_me":false}]}"#,
        )
        .unwrap();
        assert_eq!(out.actions[0].owner.as_deref(), Some("Themba"));
        assert_eq!(out.actions[1].owner.as_deref(), Some("Ed"));
    }

    const CLEAN: &str = r#"{"actions":[{"task":"Send the pricing deck","owner":"Ed","owner_is_me":false,"due":"2026-12-11","due_text":"next Friday","at":"12:34","note":null}],"decisions":[{"decision":"Keep the annual plan","at":"21:52"}]}"#;

    #[test]
    fn a_clean_answer_is_read_with_every_field() {
        let got = parse(CLEAN).unwrap();
        assert_eq!(got.actions.len(), 1);
        let a = &got.actions[0];
        assert_eq!(a.task, "Send the pricing deck");
        assert_eq!(a.owner.as_deref(), Some("Ed"));
        assert!(!a.owner_is_me);
        assert_eq!(a.due.as_deref(), Some("2026-12-11"));
        assert_eq!(a.due_text.as_deref(), Some("next Friday"));
        assert_eq!(a.at_seconds, Some(754.0));
        assert_eq!(a.origin, ORIGIN_MODEL);
        assert_eq!(a.meeting_id, "m1");
        assert!(a.id.starts_with("action-"));
        assert_eq!(got.decisions[0].decision, "Keep the annual plan");
        assert_eq!(got.decisions[0].at_seconds, Some(1312.0));
        assert!(got.decisions[0].id.starts_with("decision-"));
    }

    #[test]
    fn fenced_answers_and_prose_around_the_json_are_read() {
        let fenced = format!("```json\n{}\n```", CLEAN);
        assert_eq!(parse(&fenced).unwrap().actions.len(), 1);
        let prose = format!("Here is what I found:\n{}\nLet me know!", CLEAN);
        assert_eq!(parse(&prose).unwrap().decisions.len(), 1);
    }

    #[test]
    fn no_json_or_wrong_types_are_errors() {
        assert!(parse("I could not find any actions.").is_err());
        assert!(parse(r#"[{"task":"x"}]"#).is_err());
        assert!(parse(r#"{"actions":"none"}"#).is_err());
        assert!(parse(r#"{"actions":[{"task":"x","owner_is_me":"yes"}]}"#).is_err());
        assert!(parse(r#"{"actions":[{"task":"x","at":754}]}"#).is_err());
        assert!(parse(r#"{"actions":[],"decisions":[{"decision":5}]}"#).is_err());
        let empty = parse(r#"{"actions":[],"decisions":[],"extra":"ignored"}"#).unwrap();
        assert_eq!(empty, Extracted::default());
    }

    #[test]
    fn invalid_items_are_dropped_and_valid_ones_kept() {
        let answer = format!(
            r#"{{"actions":[{{"task":""}},{{"owner":"Ed"}},{{"task":"{}"}},{{"task":"Ok","owner":"{}"}},{{"task":"Book the room"}}],
                 "decisions":[{{"decision":"  "}},{{"decision":"{}"}},{{"decision":"Ship it"}}]}}"#,
            "x".repeat(501),
            "o".repeat(101),
            "d".repeat(1001)
        );
        let got = parse(&answer).unwrap();
        assert_eq!(
            got.actions
                .iter()
                .map(|a| a.task.as_str())
                .collect::<Vec<_>>(),
            ["Book the room"]
        );
        assert_eq!(got.decisions.len(), 1);
        assert_eq!(got.decisions[0].decision, "Ship it");
    }

    #[test]
    fn stamps_convert_to_seconds_and_bad_ones_become_null() {
        assert_eq!(parse_stamp("12:34", None), Some(754.0));
        assert_eq!(parse_stamp("[75:10]", None), Some(4510.0));
        assert_eq!(parse_stamp("1:02:03", None), Some(3723.0));
        assert_eq!(parse_stamp("00:00", Some(10.0)), Some(0.0));
        for bad in [
            "", "12", "12:3", "12:60", "1:60:00", "a:bc", "-1:00", "1:2:3:4", "12:34pm",
        ] {
            assert_eq!(parse_stamp(bad, None), None, "{}", bad);
        }
        assert_eq!(parse_stamp("30:00", Some(1800.0)), Some(1800.0));
        assert_eq!(
            parse_stamp("30:02", Some(1800.0)),
            None,
            "after the recording"
        );
        let got = parse(
            r#"{"actions":[{"task":"x","at":"99:00"}],"decisions":[{"decision":"y","at":"soon"}]}"#,
        )
        .unwrap();
        assert_eq!(got.actions[0].at_seconds, None);
        assert_eq!(got.decisions[0].at_seconds, None);
    }

    #[test]
    fn a_due_that_is_not_a_real_date_moves_to_the_wording() {
        let got = parse(
            r#"{"actions":[{"task":"a","due":"next Friday"},{"task":"b","due":"2026-02-30","due_text":"end of Feb"},{"task":"c","due":"2026-12-11"}]}"#,
        )
        .unwrap();
        let a = &got.actions;
        assert_eq!(
            (a[0].due.as_deref(), a[0].due_text.as_deref()),
            (None, Some("next Friday"))
        );
        assert_eq!(
            (a[1].due.as_deref(), a[1].due_text.as_deref()),
            (None, Some("end of Feb"))
        );
        assert_eq!(a[2].due.as_deref(), Some("2026-12-11"));
    }

    #[test]
    fn owners_that_mean_me_are_stored_with_my_name() {
        let got = parse(
            r#"{"actions":[
                {"task":"a","owner":null,"owner_is_me":true},
                {"task":"b","owner":"Me"},
                {"task":"c","owner":"I","owner_is_me":true},
                {"task":"d","owner":"stuart"},
                {"task":"e","owner":"Ed","owner_is_me":false},
                {"task":"f","owner":null}]}"#,
        )
        .unwrap();
        let owners: Vec<(Option<&str>, bool)> = got
            .actions
            .iter()
            .map(|a| (a.owner.as_deref(), a.owner_is_me))
            .collect();
        assert_eq!(
            owners,
            [
                (Some("Stuart"), true),
                (Some("Stuart"), true),
                (Some("Stuart"), true),
                (Some("stuart"), true),
                (Some("Ed"), false),
                (None, false),
            ]
        );
    }

    #[test]
    fn at_most_50_actions_and_30_decisions_are_taken() {
        let actions: Vec<String> = (0..60)
            .map(|i| format!(r#"{{"task":"task {}"}}"#, i))
            .collect();
        let decisions: Vec<String> = (0..40)
            .map(|i| format!(r#"{{"decision":"decision {}"}}"#, i))
            .collect();
        let answer = format!(
            r#"{{"actions":[{}],"decisions":[{}]}}"#,
            actions.join(","),
            decisions.join(",")
        );
        let got = parse(&answer).unwrap();
        assert_eq!(got.actions.len(), MAX_ACTIONS);
        assert_eq!(got.decisions.len(), MAX_DECISIONS);
        assert_eq!(got.actions[49].task, "task 49");
    }

    #[test]
    fn duplicates_across_pieces_are_merged() {
        let first = parse(r#"{"actions":[{"task":"Send the deck!","owner":"Ed"}],"decisions":[{"decision":"Keep the price"}]}"#).unwrap();
        let second = parse(r#"{"actions":[{"task":"send  the DECK"},{"task":"Book a room"}],"decisions":[{"decision":"keep the price."},{"decision":"Hire Ana"}]}"#).unwrap();
        let both = combine(vec![first, second]);
        assert_eq!(
            both.actions
                .iter()
                .map(|a| a.task.as_str())
                .collect::<Vec<_>>(),
            ["Send the deck!", "Book a room"]
        );
        assert_eq!(
            both.actions[0].owner.as_deref(),
            Some("Ed"),
            "the first wins"
        );
        assert_eq!(
            both.decisions
                .iter()
                .map(|d| d.decision.as_str())
                .collect::<Vec<_>>(),
            ["Keep the price", "Hire Ana"]
        );
    }

    // ------------------------------------------------------------- notes

    #[test]
    fn checkbox_lines_are_found_in_any_form_but_not_in_code() {
        let notes = Notes {
            markdown: [
                "- [ ] Send the deck",
                "    * [x] Book the room",
                "+ [X] Call Ana",
                "- [] not a box",
                "- [ ]",
                "- [y] not a box",
                "- [ ]missing space",
                "[ ] no bullet",
                "- plain bullet",
                "```",
                "- [ ] inside code",
                "```",
                "~~~",
                "- [x] inside tilde code",
                "~~~",
                "\t- [ ] tab indent",
            ]
            .join("\n"),
            line_times: vec![Some(12.5), None, Some(f64::NAN)],
        };
        let found = checkboxes(&notes);
        assert_eq!(
            found
                .iter()
                .map(|b| (b.line, b.text.as_str(), b.done))
                .collect::<Vec<_>>(),
            [
                (0, "Send the deck", false),
                (1, "Book the room", true),
                (2, "Call Ana", true),
                (15, "tab indent", false),
            ]
        );
        assert_eq!(found[0].at_seconds, Some(12.5));
        assert_eq!(found[1].at_seconds, None);
        assert_eq!(found[2].at_seconds, None, "an impossible time is dropped");
    }

    #[test]
    fn checkbox_lines_become_my_actions() {
        let ctx = context(Some("- [ ] Send the deck\n- [x] Book the room"));
        let boxes = checkboxes(ctx.notes.as_ref().unwrap());
        let actions = notes_actions(&ctx, &boxes);
        assert_eq!(actions.len(), 2);
        let (index, a) = &actions[1];
        assert_eq!(*index, 1);
        assert_eq!(a.task, "Book the room");
        assert_eq!(a.owner.as_deref(), Some("Stuart"));
        assert!(a.owner_is_me && a.done);
        assert_eq!(a.origin, ORIGIN_NOTES);
    }

    #[test]
    fn a_checkbox_line_too_long_for_an_action_is_shortened_not_dropped() {
        let words = "word ".repeat(150);
        let longer_words = "abcdefgh ".repeat(70);
        let long_word = "x".repeat(600);
        let exact = "y".repeat(TASK_MAX);
        let ctx = context(Some(&format!(
            "- [ ] {}\n- [ ] {}\n- [x] {}\n- [ ] {}",
            words.trim(),
            longer_words.trim(),
            long_word,
            exact
        )));
        let boxes = checkboxes(ctx.notes.as_ref().unwrap());
        let actions = notes_actions(&ctx, &boxes);
        assert_eq!(actions.len(), 4, "every checkbox line is an action");
        assert!(actions.iter().all(|(_, a)| a.validate().is_ok()));

        // 499 characters end exactly between two words.
        let first = &actions[0].1.task;
        assert_eq!(first.chars().count(), TASK_MAX);
        assert_eq!(first, &format!("{}…", &words[..499]));
        // Here the 499th character is inside a word: cut before that word.
        let second = &actions[1].1.task;
        assert_eq!(second, &format!("{}…", "abcdefgh ".repeat(55).trim_end()));
        // One word longer than an action: cut inside it.
        let third = &actions[2].1;
        assert_eq!(third.task, format!("{}…", "x".repeat(TASK_MAX - 1)));
        assert!(third.done);
        assert_eq!(actions[3].1.task, exact, "a line that fits is kept whole");
    }

    #[test]
    fn a_model_item_pointing_at_a_checkbox_changes_only_owner_and_due() {
        let ctx = context(Some(
            "- [ ] Send the deck\n- [ ] Book the room\n- [ ] Call Ana",
        ));
        let boxes = checkboxes(ctx.notes.as_ref().unwrap());
        let answer = r#"{"actions":[
            {"task":"Send pricing deck to Ed","owner":"Ed","due":"2026-12-11","due_text":"Friday","note":"N1"},
            {"task":"Book it","owner":null,"owner_is_me":false,"due":"tomorrow","note":"N2"},
            {"task":"Something else","note":"N9"}]}"#;
        let got = parse_answer(answer, &ctx, boxes.len()).unwrap();
        assert_eq!(got.overrides.len(), 2);
        assert_eq!(
            got.actions
                .iter()
                .map(|a| a.task.as_str())
                .collect::<Vec<_>>(),
            ["Something else"],
            "a note number that does not exist is an ordinary action"
        );
        let mut mine = notes_actions(&ctx, &boxes);
        apply_overrides(&mut mine, &got.overrides);
        let first = &mine[0].1;
        assert_eq!(first.task, "Send the deck", "the task stays as I wrote it");
        assert_eq!(first.owner.as_deref(), Some("Ed"));
        assert!(!first.owner_is_me);
        assert_eq!(first.due.as_deref(), Some("2026-12-11"));
        assert_eq!(first.due_text.as_deref(), Some("Friday"));
        let second = &mine[1].1;
        assert_eq!(
            second.owner.as_deref(),
            Some("Stuart"),
            "an unknown owner leaves it mine"
        );
        assert!(second.owner_is_me);
        assert_eq!(
            (second.due.as_deref(), second.due_text.as_deref()),
            (None, Some("tomorrow"))
        );
        assert_eq!(mine[2].1.owner.as_deref(), Some("Stuart"), "untouched");
    }

    // ------------------------------------------------------------ split

    #[test]
    fn a_long_transcript_is_split_at_line_ends_to_fit() {
        let count = |s: &str| s.chars().count();
        let transcript = "aaaa\nbbbb\ncccc\ndddd";
        assert_eq!(split_transcript(transcript, 100, count), [transcript]);
        assert_eq!(
            split_transcript(transcript, 9, count),
            ["aaaa\nbbbb", "cccc\ndddd"]
        );
        assert_eq!(
            split_transcript("short\nxxxxxxxxxxxx\nend", 5, count),
            ["short", "xxxxx", "xxxxx", "xx", "end"],
            "a line longer than a piece is cut"
        );
        assert!(split_transcript("", 10, count).is_empty());
        assert_eq!(transcript_budget(1000, 100), Some(700));
    }

    #[test]
    fn no_budget_when_the_rest_of_the_prompt_leaves_too_little_room() {
        // 80% of 1,000 is usable: at least MIN_PIECE_TOKENS must be left.
        assert_eq!(transcript_budget(1000, 600), Some(MIN_PIECE_TOKENS));
        assert_eq!(transcript_budget(1000, 601), None);
        assert_eq!(transcript_budget(1000, 900), None);
        assert_eq!(transcript_budget(1000, 5_000), None);
    }

    // ------------------------------------------------------------ merge

    #[test]
    fn text_is_compared_without_case_punctuation_or_extra_spaces() {
        assert_eq!(
            normalise_text("  Send the DECK, to Ed!! "),
            "send the deck to ed"
        );
        assert_eq!(
            normalise_text("Send\tthe deck to Ed"),
            "send the deck to ed"
        );
        assert_eq!(normalise_text("Café – 2"), "café 2");
    }

    #[test]
    fn re_extraction_keeps_edited_done_manual_and_deleted_items() {
        let mut edited = sample_action("m1", "Edited one", ORIGIN_MODEL);
        edited.edited = true;
        let mut done = sample_action("m1", "Done one", ORIGIN_MODEL);
        done.done = true;
        let manual = sample_action("m1", "Manual one", ORIGIN_MANUAL);
        let deleted = sample_action("m1", "Deleted one", ORIGIN_MODEL);
        let replaceable = sample_action("m1", "Old model one", ORIGIN_MODEL);
        let mine = sample_action("m1", "From my notes", ORIGIN_NOTES);
        let existing = vec![
            stored(edited, false),
            stored(done, false),
            stored(manual, false),
            stored(deleted, true),
            stored(replaceable.clone(), false),
            stored(mine, false),
        ];
        let new: Vec<Action> = [
            "edited one",
            "Done one.",
            "MANUAL one",
            "Deleted one",
            "Old model one",
            "From my notes",
            "Brand new",
            "brand new!",
        ]
        .iter()
        .map(|t| sample_action("m1", t, ORIGIN_MODEL))
        .collect();
        let (actions, _) = merge_model(&existing, &[], new, Vec::new());
        assert_eq!(
            actions.iter().map(|a| a.task.as_str()).collect::<Vec<_>>(),
            ["Old model one", "Brand new"],
            "only items not matching a row that stays, once each"
        );
        assert_eq!(
            actions[0].id, replaceable.id,
            "a replaced row's id is reused"
        );
        assert_ne!(actions[1].id, replaceable.id);
    }

    #[test]
    fn decisions_follow_the_same_rules() {
        let mut edited = sample_decision("m1", "Edited", ORIGIN_MODEL);
        edited.edited = true;
        let existing = vec![
            Stored {
                item: edited,
                deleted: false,
                source_text: None,
            },
            Stored {
                item: sample_decision("m1", "Manual", ORIGIN_MANUAL),
                deleted: false,
                source_text: None,
            },
            Stored {
                item: sample_decision("m1", "Gone", ORIGIN_MODEL),
                deleted: true,
                source_text: None,
            },
            Stored {
                item: sample_decision("m1", "Old", ORIGIN_MODEL),
                deleted: false,
                source_text: None,
            },
        ];
        let new = ["edited", "manual", "gone", "old", "New"]
            .iter()
            .map(|t| sample_decision("m1", t, ORIGIN_MODEL))
            .collect();
        let (_, decisions) = merge_model(&[], &existing, Vec::new(), new);
        assert_eq!(
            decisions
                .iter()
                .map(|d| d.decision.as_str())
                .collect::<Vec<_>>(),
            ["old", "New"]
        );
        assert_eq!(decisions[0].id, existing[3].item.id);
    }

    #[test]
    fn an_item_i_reworded_does_not_come_back_in_its_original_words() {
        let mut model = sample_action("m1", "Send the pricing deck to Ed", ORIGIN_MODEL);
        model.edited = true;
        let mut note = sample_action("m1", "Book the big room", ORIGIN_NOTES);
        note.edited = true;
        let existing = vec![
            reworded(model, "Send the deck", false),
            reworded(note, "Book room", false),
        ];
        let (actions, _) = merge_model(
            &existing,
            &[],
            ["send the deck.", "Book room", "Brand new"]
                .iter()
                .map(|t| sample_action("m1", t, ORIGIN_MODEL))
                .collect(),
            Vec::new(),
        );
        assert_eq!(tasks(&actions), ["Brand new"]);
        let notes = merge_notes(
            &existing,
            vec![
                sample_action("m1", "Book room", ORIGIN_NOTES),
                sample_action("m1", "Call Ana", ORIGIN_NOTES),
            ],
        );
        assert_eq!(
            tasks(&notes),
            ["Call Ana"],
            "my notes line was reworded in the app"
        );

        let mut decision = sample_decision("m1", "Keep the annual price", ORIGIN_MODEL);
        decision.edited = true;
        let (_, decisions) = merge_model(
            &[],
            &[reworded(decision, "Keep the price", false)],
            Vec::new(),
            vec![
                sample_decision("m1", "Keep the price!", ORIGIN_MODEL),
                sample_decision("m1", "Hire Ana", ORIGIN_MODEL),
            ],
        );
        assert_eq!(
            decisions
                .iter()
                .map(|d| d.decision.as_str())
                .collect::<Vec<_>>(),
            ["Hire Ana"]
        );
    }

    #[test]
    fn an_item_reworded_then_deleted_does_not_come_back_either() {
        let mut model = sample_action("m1", "Send the pricing deck", ORIGIN_MODEL);
        model.edited = true;
        let existing = vec![reworded(model, "Send the deck", true)];
        let (actions, _) = merge_model(
            &existing,
            &[],
            vec![
                sample_action("m1", "Send the deck", ORIGIN_MODEL),
                sample_action("m1", "Send the pricing deck", ORIGIN_MODEL),
            ],
            Vec::new(),
        );
        assert!(actions.is_empty(), "{:?}", tasks(&actions));
        assert!(merge_notes(
            &existing,
            vec![sample_action("m1", "Send the deck", ORIGIN_NOTES)]
        )
        .is_empty());

        let mut decision = sample_decision("m1", "Keep the annual price", ORIGIN_MODEL);
        decision.edited = true;
        let (_, decisions) = merge_model(
            &[],
            &[reworded(decision, "Keep the price", true)],
            Vec::new(),
            vec![sample_decision("m1", "keep the price", ORIGIN_MODEL)],
        );
        assert!(decisions.is_empty());
    }

    #[test]
    fn a_row_without_a_recorded_source_blocks_by_its_text_only() {
        let mut manual = sample_action("m1", "Mine", ORIGIN_MANUAL);
        manual.edited = true;
        let (actions, _) = merge_model(
            &[stored(manual, false)],
            &[],
            vec![
                sample_action("m1", "mine", ORIGIN_MODEL),
                sample_action("m1", "Other", ORIGIN_MODEL),
            ],
            Vec::new(),
        );
        assert_eq!(tasks(&actions), ["Other"]);
    }

    #[test]
    fn a_notes_item_i_ticked_in_the_app_stays_done() {
        let mut ticked = sample_action("m1", "Send the deck", ORIGIN_NOTES);
        ticked.done = true;
        let old = sample_action("m1", "Book the room", ORIGIN_NOTES);
        let existing = vec![stored(ticked, false), stored(old.clone(), false)];
        let new: Vec<Action> = ["Send the deck", "Book the room", "Call Ana"]
            .iter()
            .map(|t| sample_action("m1", t, ORIGIN_NOTES))
            .collect();
        let merged = merge_notes(&existing, new);
        assert_eq!(
            merged.iter().map(|a| a.task.as_str()).collect::<Vec<_>>(),
            ["Book the room", "Call Ana"],
            "the ticked row stays; the unticked copy from the notes is dropped"
        );
        assert_eq!(merged[0].id, old.id);
    }

    #[test]
    fn notes_order_follows_the_lines_and_puts_kept_notes_rows_at_their_line() {
        // P-12. A line ticked in the notes (or in the app) and a line I
        // reworded are kept rows: the merge drops their new copies, but they
        // still take their line's place in the order.
        let mut ticked = sample_action("m1", "Share the agenda", ORIGIN_NOTES);
        ticked.done = true;
        let mut mine = sample_action("m1", "Order the big cake", ORIGIN_NOTES);
        mine.edited = true;
        let manual = sample_action("m1", "Call Ana", ORIGIN_MANUAL);
        let gone = sample_action("m1", "Old line", ORIGIN_NOTES);
        let existing = vec![
            stored(ticked.clone(), false),
            reworded(mine.clone(), "Order the cake", false),
            stored(manual, false),
            stored(gone, true),
        ];
        let lines: Vec<Action> = [
            "Send Ed the numbers",
            "Share the agenda",
            "Order the cake",
            "Call Ana",
            "Old line",
            "Book the room",
            "send Ed the numbers!",
        ]
        .iter()
        .map(|t| sample_action("m1", t, ORIGIN_NOTES))
        .collect();
        let merged = merge_notes(&existing, lines.clone());
        assert_eq!(tasks(&merged), ["Send Ed the numbers", "Book the room"]);
        assert_eq!(
            notes_order(&existing, &lines, &merged),
            [
                merged[0].id.clone(),
                ticked.id,
                mine.id,
                merged[1].id.clone()
            ],
            "my manual item and my deleted line are not notes actions to order"
        );
    }

    #[test]
    fn model_items_repeating_my_notes_are_dropped() {
        let existing = vec![stored(
            sample_action("m1", "Send the deck", ORIGIN_NOTES),
            false,
        )];
        let (actions, _) = merge_model(
            &existing,
            &[],
            vec![
                sample_action("m1", "send the deck", ORIGIN_MODEL),
                sample_action("m1", "Book a room", ORIGIN_MODEL),
            ],
            Vec::new(),
        );
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].task, "Book a room");
    }
}
