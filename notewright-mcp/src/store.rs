//! FORK: F13 - reading the meetings folder: `meetings.jsonl` and each
//! meeting's `raw/meeting.json` (or its Markdown files when metadata export
//! is off). Read-only: files are only ever opened for reading.
//!
//! The format is described in `docs/fork/EXPORT-FORMAT.md` and, for the
//! F10/F11 additions, `docs/specs/architecture-f10-f13.md` §6. Every field
//! added by a later feature is optional: older exports lack it.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{DateTime, FixedOffset, NaiveDate};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::paths::{self, ReadError, Resolved, RootResolver, Stamp};
use crate::search::SearchText;

pub const INDEX_FILE: &str = "meetings.jsonl";
/// Every action, with the standalone ones no meeting file holds (RD-9).
pub const ACTIONS_FILE: &str = "actions.json";
/// The largest files read. Real exports are far smaller (a three-hour
/// meeting's `meeting.json` is a few MB); the caps bound memory and time
/// whatever is in the folder (review finding N4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Each of a meeting's files.
    pub meeting_file: u64,
    /// `meetings.jsonl`.
    pub index_file: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            meeting_file: 32 * 1024 * 1024,
            index_file: 64 * 1024 * 1024,
        }
    }
}

/// Reads a meeting's files within the limit, noting any that were too large.
struct Reader {
    limit: u64,
    too_large: std::cell::Cell<bool>,
}

impl Reader {
    fn new(limit: u64) -> Self {
        Self {
            limit,
            too_large: std::cell::Cell::new(false),
        }
    }

    /// The file's text; `None` when unreadable, not UTF-8 or too large.
    fn text(&self, path: &Path) -> Option<String> {
        match paths::read_limited(path, self.limit) {
            Ok(bytes) => String::from_utf8(bytes).ok(),
            Err(ReadError::TooLarge) => {
                self.too_large.set(true);
                None
            }
            Err(ReadError::Unreadable) => None,
        }
    }
}

/// At most this many parsed meetings are kept between calls. This bounds
/// the cache only: one call still holds every current meeting while it runs.
pub const CACHE_LIMIT: usize = 2_000;

/// `null` reads as the type's default, so a stray null does not reject a file.
fn lenient<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

// ---------------------------------------------------------------- index

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct IndexPaths {
    pub summary: Option<String>,
    pub transcript: Option<String>,
    pub metadata: Option<String>,
    pub notes: Option<String>,
}

/// One line of `meetings.jsonl`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct IndexEntry {
    pub id: String,
    pub title: Option<String>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub source: Option<String>,
    pub summary_status: Option<String>,
    /// F10: open actions in this meeting.
    pub open_actions: Option<Value>,
    pub deleted: Option<bool>,
    pub paths: Option<IndexPaths>,
}

impl IndexEntry {
    fn open_actions(&self) -> Option<u32> {
        self.open_actions
            .as_ref()
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
    }
}

/// The current meetings: the last line per id, deleted ones dropped, in the
/// order each id first appeared.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Index {
    pub entries: Vec<IndexEntry>,
    /// Lines that could not be read (including a half-written last line).
    pub bad_lines: usize,
}

pub fn parse_index(text: &str) -> Index {
    let mut order: Vec<String> = Vec::new();
    let mut latest: HashMap<String, IndexEntry> = HashMap::new();
    let mut bad_lines = 0;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        match serde_json::from_str::<IndexEntry>(line) {
            Ok(entry) if !entry.id.trim().is_empty() => {
                if !latest.contains_key(&entry.id) {
                    order.push(entry.id.clone());
                }
                latest.insert(entry.id.clone(), entry);
            }
            _ => bad_lines += 1,
        }
    }
    let entries = order
        .into_iter()
        .filter_map(|id| latest.remove(&id))
        .filter(|entry| entry.deleted != Some(true))
        .collect();
    Index { entries, bad_lines }
}

// ---------------------------------------------------------------- meeting

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
}

impl Person {
    /// `"Name <email>"`, `"Name"` or `"email"`: how the app writes the organiser.
    fn from_display(text: &str) -> Option<Person> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        if let Some((name, email)) = text.strip_suffix('>').and_then(|t| t.rsplit_once('<')) {
            let (name, email) = (name.trim(), email.trim());
            return Some(Person {
                name: (!name.is_empty()).then(|| name.to_string()),
                email: (!email.is_empty()).then(|| email.to_string()),
            });
        }
        if text.contains('@') && !text.contains(' ') {
            return Some(Person {
                name: None,
                email: Some(text.to_string()),
            });
        }
        Some(Person {
            name: Some(text.to_string()),
            email: None,
        })
    }

    /// The name, or the email when there is no name.
    pub fn label(&self) -> Option<&str> {
        self.name
            .as_deref()
            .filter(|n| !n.trim().is_empty())
            .or(self.email.as_deref().filter(|e| !e.trim().is_empty()))
    }

    /// Key used to treat two entries as the same person.
    pub fn key(&self) -> Option<String> {
        match (&self.email, &self.name) {
            (Some(email), _) if !email.trim().is_empty() => Some(lower(email.trim())),
            (_, Some(name)) if !name.trim().is_empty() => Some(lower(name.trim())),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Segment {
    /// `hh:mm:ss` into the recording, or null when unknown.
    pub at: Option<String>,
    pub speaker: String,
    pub text: String,
}

/// An action item (F10), as exported.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Action {
    #[serde(default, deserialize_with = "lenient")]
    pub id: String,
    #[serde(default, deserialize_with = "lenient")]
    pub task: String,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub owner_is_me: bool,
    #[serde(default)]
    pub due: Option<String>,
    #[serde(default)]
    pub due_text: Option<String>,
    /// Seconds into the recording.
    #[serde(default)]
    pub at: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub done: bool,
    /// `todo` | `doing` | `waiting` | `done`; absent in exports written
    /// before the actions database (redesign phase 3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// My notes on the action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

impl Action {
    /// The stored status, or for an older export the one it would have
    /// been given: done, waiting on someone else, or to do.
    pub fn status_text(&self) -> String {
        match &self.status {
            Some(status) => status.clone(),
            None if self.done => "done".into(),
            None if !self.owner_is_me
                && self.owner.as_deref().is_some_and(|o| !o.trim().is_empty()) =>
            {
                "waiting".into()
            }
            None => "todo".into(),
        }
    }
}

/// An action that belongs to no meeting (typed or spoken), as `actions.json`
/// lists it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct StandaloneAction {
    #[serde(flatten)]
    pub action: Action,
    /// `voice` | `added`
    #[serde(default, deserialize_with = "lenient")]
    pub source: String,
    #[serde(default)]
    pub created_at: Option<String>,
    /// `null` for a standalone action; meeting actions are read from their
    /// meeting's own files instead.
    #[serde(default)]
    meeting: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
struct ActionsFile {
    #[serde(default)]
    actions: Vec<Value>,
}

/// A decision (F10), as exported.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    #[serde(default, deserialize_with = "lenient")]
    pub id: String,
    #[serde(default, deserialize_with = "lenient")]
    pub decision: String,
    #[serde(default)]
    pub at: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct Meeting {
    pub id: String,
    pub title: String,
    /// Local time with offset, as exported.
    pub start: Option<String>,
    pub end: Option<String>,
    pub duration_minutes: Option<i64>,
    pub source: Option<String>,
    pub summary_status: Option<String>,
    pub attendees: Vec<Person>,
    pub summary: Option<String>,
    pub notes: Option<String>,
    pub segments: Vec<Segment>,
    pub actions: Vec<Action>,
    pub decisions: Vec<Decision>,
    /// Whether the export carried actions at all (F10 and later).
    pub has_actions: bool,
    open_actions_in_index: Option<u32>,
    pub started: Option<DateTime<FixedOffset>>,
    pub text: SearchText,
}

impl Meeting {
    /// The meeting's local date (the date in its own UTC offset).
    pub fn date(&self) -> Option<NaiveDate> {
        self.started.map(|s| s.date_naive())
    }

    pub fn date_text(&self) -> Option<String> {
        self.date().map(|d| d.format("%Y-%m-%d").to_string())
    }

    pub fn attendee_labels(&self) -> Vec<String> {
        self.attendees
            .iter()
            .filter_map(|p| p.label().map(str::to_string))
            .collect()
    }

    /// Open actions: from the index (F10), else counted from the actions,
    /// else unknown.
    pub fn open_actions(&self) -> Option<u32> {
        self.open_actions_in_index.or_else(|| {
            self.has_actions
                .then(|| self.actions.iter().filter(|a| !a.done).count() as u32)
        })
    }

    /// `person` matches an attendee whose name or email contains it,
    /// ignoring case. `needle` must already be lower case.
    pub fn has_person(&self, needle: &str) -> bool {
        self.attendees.iter().any(|p| {
            [&p.name, &p.email]
                .into_iter()
                .flatten()
                .any(|v| lower(v).contains(needle))
        })
    }
}

/// Unicode lower case, one character at a time (the same mapping is used
/// for search text, queries and snippets, so positions line up).
pub fn lower(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn non_blank(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

/// `hh:mm:ss`, as in `transcript.md`.
fn clock(seconds: Option<f64>) -> Option<String> {
    let s = seconds.filter(|s| s.is_finite() && *s >= 0.0)?;
    let total = s.floor() as u64;
    Some(format!(
        "{:02}:{:02}:{:02}",
        total / 3600,
        (total % 3600) / 60,
        total % 60
    ))
}

fn parse_start(start: Option<&str>) -> Option<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(start?.trim()).ok()
}

/// Attendees plus the organiser, each person once.
fn people(attendees: Vec<Person>, organiser: Option<&str>) -> Vec<Person> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for person in attendees
        .into_iter()
        .chain(organiser.and_then(Person::from_display))
    {
        if person.key().is_some_and(|key| seen.insert(key)) {
            out.push(person);
        }
    }
    out
}

/// The parts of `meeting.json` this server reads.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct MeetingJson {
    title: Option<String>,
    start: Option<String>,
    end: Option<String>,
    duration_minutes: Option<f64>,
    source: Option<String>,
    summary_status: Option<String>,
    calendar: Option<CalendarJson>,
    summary_markdown: Option<String>,
    notes_markdown: Option<String>,
    segments: Option<Value>,
    actions: Option<Value>,
    decisions: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct CalendarJson {
    organiser: Option<String>,
    attendees: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct SegmentJson {
    start_s: Option<f64>,
    speaker: Option<String>,
    text: Option<String>,
}

/// The items of a JSON list. Items that do not parse are skipped, not the
/// whole file; anything other than a list reads as an empty one.
fn items<T: for<'de> Deserialize<'de>>(list: Option<Value>) -> Vec<T> {
    match list {
        Some(Value::Array(values)) => values
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect(),
        _ => Vec::new(),
    }
}

/// Everything known about a meeting before its search text is built.
struct Parts {
    title: Option<String>,
    start: Option<String>,
    end: Option<String>,
    duration_minutes: Option<i64>,
    source: Option<String>,
    summary_status: Option<String>,
    attendees: Vec<Person>,
    summary: Option<String>,
    notes: Option<String>,
    segments: Vec<Segment>,
    actions: Vec<Action>,
    decisions: Vec<Decision>,
    has_actions: bool,
}

fn parse_meeting_json(text: &str) -> Option<Parts> {
    let json: MeetingJson = serde_json::from_str(text).ok()?;
    let calendar = json.calendar.unwrap_or_default();
    let segments = items::<SegmentJson>(json.segments)
        .into_iter()
        .filter_map(|s| {
            let text = one_line(s.text.as_deref().unwrap_or_default());
            (!text.is_empty()).then(|| Segment {
                at: clock(s.start_s),
                speaker: s.speaker.unwrap_or_default(),
                text,
            })
        })
        .collect();
    let has_actions = matches!(json.actions, Some(Value::Array(_)));
    Some(Parts {
        title: json.title,
        start: json.start,
        end: json.end,
        duration_minutes: json.duration_minutes.map(|m| m.round() as i64),
        source: json.source,
        summary_status: json.summary_status,
        attendees: people(items(calendar.attendees), calendar.organiser.as_deref()),
        summary: non_blank(json.summary_markdown),
        notes: non_blank(json.notes_markdown),
        segments,
        // An item without its text (for example `{"bad":1}`) is not an
        // action or decision: skip it rather than return or count it empty.
        actions: items::<Action>(json.actions)
            .into_iter()
            .filter(|a| !a.task.trim().is_empty())
            .collect(),
        decisions: items::<Decision>(json.decisions)
            .into_iter()
            .filter(|d| !d.decision.trim().is_empty())
            .collect(),
        has_actions,
    })
}

// ---------------------------------------------------------------- Markdown fallback

/// Splits `---` front matter from the body. Without front matter, all body.
pub fn split_front_matter(text: &str) -> (Option<&str>, &str) {
    let rest = match text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    {
        Some(rest) => rest,
        None => return (None, text),
    };
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return (Some(&rest[..offset]), &rest[offset + line.len()..]);
        }
        offset += line.len();
    }
    (None, text)
}

/// The body without its leading `# Title` heading.
pub fn strip_heading(body: &str) -> &str {
    let body = body.trim_start_matches(['\n', '\r']);
    match body.split_once('\n') {
        Some((first, rest)) if first.starts_with("# ") => rest,
        None if body.starts_with("# ") => "",
        _ => body,
    }
}

/// `[hh:mm:ss] **Speaker:** text` paragraphs; other lines are ignored.
pub fn parse_transcript(body: &str) -> Vec<Segment> {
    body.lines()
        .filter_map(|line| {
            let line = line.trim();
            let rest = line.strip_prefix('[')?;
            let (time, rest) = rest.split_once("] **")?;
            let (speaker, text) = rest.split_once(":** ")?;
            let text = one_line(text);
            if text.is_empty() {
                return None;
            }
            let at = (time.len() == 8 && time.chars().all(|c| c.is_ascii_digit() || c == ':'))
                .then(|| time.to_string());
            Some(Segment {
                at,
                speaker: speaker.to_string(),
                text,
            })
        })
        .collect()
}

/// `notes.md` adds ` [hh:mm:ss]` (or ` [--:--:--]`) to timed lines; the
/// notes as typed do not have it.
pub fn strip_note_times(body: &str) -> String {
    body.lines()
        .map(|line| {
            // Split with `strip_suffix`/`rsplit_once` only, so every cut is on
            // a character boundary whatever the text (review finding B1).
            let timed = line
                .strip_suffix(']')
                .and_then(|rest| rest.rsplit_once(" ["))
                .filter(|(_, time)| is_note_time(time));
            match timed {
                Some((before, _)) => before,
                None => line,
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `hh:mm:ss` (ASCII digits) or `--:--:--`.
fn is_note_time(time: &str) -> bool {
    time == "--:--:--"
        || (time.len() == 8
            && time.bytes().enumerate().all(|(i, b)| {
                if i % 3 == 2 {
                    b == b':'
                } else {
                    b.is_ascii_digit()
                }
            }))
}

/// The front-matter values the fallback needs. The app writes one key per
/// line, strings as JSON strings, `null` for nothing.
#[derive(Debug, Default, PartialEq)]
pub struct FrontMatter {
    pub title: Option<String>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub duration_minutes: Option<i64>,
    pub source: Option<String>,
    pub summary_status: Option<String>,
    pub organiser: Option<String>,
    pub attendees: Vec<Person>,
}

fn scalar(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || value == "null" {
        return None;
    }
    if value.starts_with('"') {
        return serde_json::from_str::<String>(value).ok();
    }
    Some(value.to_string())
}

pub fn parse_front_matter(text: &str) -> FrontMatter {
    let mut fm = FrontMatter::default();
    let mut in_calendar = false;
    for line in text.lines() {
        if !line.starts_with(' ') {
            in_calendar = false;
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            match key {
                "title" => fm.title = scalar(value),
                "start" => fm.start = scalar(value),
                "end" => fm.end = scalar(value),
                "duration_minutes" => {
                    fm.duration_minutes = scalar(value).and_then(|v| v.parse().ok())
                }
                "source" => fm.source = scalar(value),
                "summary_status" => fm.summary_status = scalar(value),
                "calendar" => in_calendar = scalar(value).is_none(),
                _ => {}
            }
            continue;
        }
        if !in_calendar {
            continue;
        }
        let trimmed = line.trim_start();
        if let Some(value) = trimmed.strip_prefix("organiser:") {
            fm.organiser = scalar(value);
        } else if let Some(value) = trimmed.strip_prefix("- name:") {
            fm.attendees.push(Person {
                name: scalar(value),
                email: None,
            });
        } else if let Some(value) = trimmed.strip_prefix("email:") {
            if let Some(last) = fm.attendees.last_mut() {
                last.email = scalar(value);
            }
        }
    }
    fm
}

/// Front matter and body of a Markdown file, without the title heading.
fn read_markdown(reader: &Reader, path: Option<&PathBuf>) -> Option<(FrontMatter, String)> {
    let text = reader.text(path?)?;
    let (fm, body) = split_front_matter(&text);
    Some((
        fm.map(parse_front_matter).unwrap_or_default(),
        strip_heading(body).to_string(),
    ))
}

fn parse_markdown(reader: &Reader, files: &Files) -> Option<Parts> {
    let summary = read_markdown(reader, files.summary.as_ref());
    let transcript = read_markdown(reader, files.transcript.as_ref());
    let notes = read_markdown(reader, files.notes.as_ref());
    if summary.is_none() && transcript.is_none() && notes.is_none() {
        return None;
    }
    // All three carry the same front matter; use the first one present.
    let mut first_fm = None;
    let mut body = |file: Option<(FrontMatter, String)>| {
        file.map(|(fm, body)| {
            first_fm.get_or_insert(fm);
            body
        })
    };
    let (summary, transcript, notes) = (body(summary), body(transcript), body(notes));
    let fm = first_fm.unwrap_or_default();
    Some(Parts {
        attendees: people(fm.attendees, fm.organiser.as_deref()),
        title: fm.title,
        start: fm.start,
        end: fm.end,
        duration_minutes: fm.duration_minutes,
        source: fm.source,
        summary_status: fm.summary_status,
        summary: non_blank(summary),
        notes: non_blank(notes.map(|body| strip_note_times(&body))),
        segments: transcript
            .map(|body| parse_transcript(&body))
            .unwrap_or_default(),
        actions: Vec::new(),
        decisions: Vec::new(),
        has_actions: false,
    })
}

// ---------------------------------------------------------------- loading

/// The meeting's files, each resolved inside the root (`None` = absent).
#[derive(Debug, Clone, PartialEq)]
struct Files {
    metadata: Option<PathBuf>,
    summary: Option<PathBuf>,
    transcript: Option<PathBuf>,
    notes: Option<PathBuf>,
}

/// `None` when any path from the index leaves the root: the meeting is skipped.
fn resolve_files(root: &Path, entry: &IndexEntry) -> Option<Files> {
    let paths = entry.paths.clone().unwrap_or_default();
    let resolve = |p: &Option<String>| -> Result<Option<PathBuf>, ()> {
        match p.as_deref() {
            None => Ok(None),
            Some(relative) => match paths::resolve_inside(root, relative) {
                Resolved::Inside(path) => Ok(Some(path)),
                Resolved::Missing => Ok(None),
                Resolved::Rejected => Err(()),
            },
        }
    };
    Some(Files {
        metadata: resolve(&paths.metadata).ok()?,
        summary: resolve(&paths.summary).ok()?,
        transcript: resolve(&paths.transcript).ok()?,
        notes: resolve(&paths.notes).ok()?,
    })
}

fn stamps(files: &Files) -> Vec<Option<Stamp>> {
    [
        &files.metadata,
        &files.summary,
        &files.transcript,
        &files.notes,
    ]
    .into_iter()
    .map(|p| p.as_deref().and_then(paths::stamp))
    .collect()
}

/// Reads one meeting. `None` when none of its files can be read.
fn load_meeting(reader: &Reader, entry: &IndexEntry, files: &Files) -> Option<Meeting> {
    #[cfg(test)]
    if entry.id == test_support::PANICS_ON_READ {
        panic!("test: reading this meeting panics");
    }
    let parts = files
        .metadata
        .as_ref()
        .and_then(|p| reader.text(p))
        .and_then(|text| parse_meeting_json(&text))
        .or_else(|| parse_markdown(reader, files))?;
    let start = parts.start.or_else(|| entry.start.clone());
    let started = parse_start(start.as_deref());
    let mut meeting = Meeting {
        id: entry.id.clone(),
        title: non_blank(parts.title)
            .or_else(|| non_blank(entry.title.clone()))
            .unwrap_or_else(|| "Untitled meeting".to_string()),
        start,
        end: parts.end.or_else(|| entry.end.clone()),
        duration_minutes: parts.duration_minutes,
        source: parts.source.or_else(|| entry.source.clone()),
        summary_status: entry.summary_status.clone().or(parts.summary_status),
        attendees: parts.attendees,
        summary: parts.summary,
        notes: parts.notes,
        segments: parts.segments,
        actions: parts.actions,
        decisions: parts.decisions,
        has_actions: parts.has_actions,
        open_actions_in_index: entry.open_actions(),
        started,
        text: SearchText::default(),
    };
    meeting.text = SearchText::build(&meeting);
    Some(meeting)
}

struct Cached {
    entry: IndexEntry,
    files: Files,
    stamps: Vec<Option<Stamp>>,
    meeting: Arc<Meeting>,
    last_used: u64,
    /// The pass (one `all` or `get`) that last used this entry.
    pass: u64,
}

/// What reading one meeting gave.
enum Loaded {
    Found(Arc<Meeting>),
    /// None of its files could be read.
    Absent,
    /// A path from the index leads outside the root.
    Rejected,
    /// Its files are over [`Limits::meeting_file`].
    TooLarge,
    /// Reading it failed unexpectedly (a panic, caught).
    Unreadable,
}

/// A meeting whose read failed, remembered so unchanged files are not read
/// again on every call.
struct Failed {
    entry: IndexEntry,
    files: Files,
    stamps: Vec<Option<Stamp>>,
}

struct CachedIndex {
    root: PathBuf,
    stamp: Option<Stamp>,
    index: Index,
}

/// The meetings folder, read lazily and cached.
pub struct Store {
    resolver: RootResolver,
    index: Option<CachedIndex>,
    cache: HashMap<String, Cached>,
    tick: u64,
    /// Counts calls to `all` and `get`; see [`Store::keep`].
    pass: u64,
    /// The pass in which the cache was found full of entries that pass used.
    full_in_pass: u64,
    reported_rejected: usize,
    reported_too_large: usize,
    reported_unreadable: usize,
    /// Meetings that could not be read in the last `all`.
    unreadable: usize,
    failed: HashMap<String, Failed>,
    pub limits: Limits,
    /// Meetings parsed from their files so far (cache misses).
    reads: usize,
}

impl Store {
    pub fn new(resolver: RootResolver) -> Self {
        Self {
            resolver,
            index: None,
            cache: HashMap::new(),
            tick: 0,
            pass: 0,
            full_in_pass: 0,
            reported_rejected: 0,
            reported_too_large: 0,
            reported_unreadable: 0,
            unreadable: 0,
            failed: HashMap::new(),
            limits: Limits::default(),
            reads: 0,
        }
    }

    /// Re-reads `meetings.jsonl` when the root, its size or its time changed.
    fn refresh_index(&mut self) -> Result<PathBuf, String> {
        let root = self.resolver.current().map_err(|e| e.message())?;
        // The index itself must be inside the root too (it may be a symlink).
        let index_path = match paths::resolve_inside(&root, INDEX_FILE) {
            Resolved::Inside(path) => Some(path),
            Resolved::Missing | Resolved::Rejected => None,
        };
        let stamp = index_path.as_deref().and_then(paths::stamp);
        let fresh = matches!(&self.index, Some(c) if c.root == root && c.stamp == stamp);
        if !fresh {
            let index = match (&index_path, stamp) {
                (Some(path), Some(_)) => match paths::read_limited(path, self.limits.index_file) {
                    Ok(bytes) => parse_index(&String::from_utf8_lossy(&bytes)),
                    Err(ReadError::TooLarge) => {
                        self.index = None;
                        return Err(format!(
                            "The meetings list ({}) is too large to read (the limit is {}).",
                            INDEX_FILE,
                            paths::size_text(self.limits.index_file)
                        ));
                    }
                    Err(ReadError::Unreadable) => Index::default(),
                },
                _ => Index::default(),
            };
            if index.bad_lines > 0 {
                eprintln!(
                    "notewright-mcp: skipped {} unreadable line(s) in {}",
                    index.bad_lines, INDEX_FILE
                );
            }
            if self.index.as_ref().is_some_and(|c| c.root != root) {
                self.cache.clear();
                self.failed.clear();
            }
            let ids: HashSet<&str> = index.entries.iter().map(|e| e.id.as_str()).collect();
            self.cache.retain(|id, _| ids.contains(id.as_str()));
            self.failed.retain(|id, _| ids.contains(id.as_str()));
            self.index = Some(CachedIndex { root, stamp, index });
        }
        Ok(self
            .index
            .as_ref()
            .map(|c| c.root.clone())
            .unwrap_or_default())
    }

    fn entries(&self) -> Vec<IndexEntry> {
        self.index
            .as_ref()
            .map(|c| c.index.entries.clone())
            .unwrap_or_default()
    }

    /// The meeting for this index line, from the cache when its files are
    /// unchanged.
    fn load(&mut self, root: &Path, entry: &IndexEntry) -> Loaded {
        let Some(files) = resolve_files(root, entry) else {
            return Loaded::Rejected;
        };
        let stamps = stamps(&files);
        self.tick += 1;
        if let Some(cached) = self.cache.get_mut(&entry.id) {
            if cached.entry == *entry && cached.files == files && cached.stamps == stamps {
                cached.last_used = self.tick;
                cached.pass = self.pass;
                return Loaded::Found(cached.meeting.clone());
            }
        }
        if let Some(failed) = self.failed.get(&entry.id) {
            if failed.entry == *entry && failed.files == files && failed.stamps == stamps {
                return Loaded::Unreadable;
            }
        }
        // A fault while reading one meeting must not take the others down:
        // that meeting is skipped. The panic hook in `main.rs` prints only
        // where it happened, never the text being read.
        self.reads += 1;
        let reader = Reader::new(self.limits.meeting_file);
        let loaded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            load_meeting(&reader, entry, &files)
        }));
        let Ok(loaded) = loaded else {
            self.cache.remove(&entry.id);
            self.failed.insert(
                entry.id.clone(),
                Failed {
                    entry: entry.clone(),
                    files,
                    stamps,
                },
            );
            return Loaded::Unreadable;
        };
        self.failed.remove(&entry.id);
        let Some(meeting) = loaded else {
            self.cache.remove(&entry.id);
            return if reader.too_large.get() {
                Loaded::TooLarge
            } else {
                Loaded::Absent
            };
        };
        let meeting = Arc::new(meeting);
        if self.keep(&entry.id) {
            self.cache.insert(
                entry.id.clone(),
                Cached {
                    entry: entry.clone(),
                    files,
                    stamps,
                    meeting: meeting.clone(),
                    last_used: self.tick,
                    pass: self.pass,
                },
            );
        }
        Loaded::Found(meeting)
    }

    /// Whether a newly read meeting may be cached, making room if needed.
    /// The least recently used entry is dropped, unless it was used in this
    /// pass: then the newcomer is not cached. With more meetings than
    /// [`CACHE_LIMIT`], each pass re-reads only the excess instead of
    /// evicting what the next pass needs first (review finding S1).
    fn keep(&mut self, id: &str) -> bool {
        if self.cache.contains_key(id) || self.cache.len() < CACHE_LIMIT {
            return true;
        }
        if self.full_in_pass == self.pass {
            return false;
        }
        let oldest = self
            .cache
            .iter()
            .min_by_key(|(_, c)| c.last_used)
            .map(|(id, c)| (id.clone(), c.pass));
        match oldest {
            Some((oldest, pass)) if pass != self.pass => {
                self.cache.remove(&oldest);
                true
            }
            _ => {
                self.full_in_pass = self.pass;
                false
            }
        }
    }

    /// Counts only, and only when they change.
    fn report_skipped(&mut self, rejected: usize, too_large: usize, unreadable: usize) {
        if unreadable != self.reported_unreadable {
            if unreadable > 0 {
                eprintln!(
                    "notewright-mcp: skipped {} meeting(s) that could not be read",
                    unreadable
                );
            }
            self.reported_unreadable = unreadable;
        }
        if rejected != self.reported_rejected {
            if rejected > 0 {
                eprintln!(
                    "notewright-mcp: skipped {} meeting(s) whose paths in {} lead outside the meetings folder",
                    rejected, INDEX_FILE
                );
            }
            self.reported_rejected = rejected;
        }
        if too_large != self.reported_too_large {
            if too_large > 0 {
                eprintln!(
                    "notewright-mcp: skipped {} meeting(s) whose files are larger than {}",
                    too_large,
                    paths::size_text(self.limits.meeting_file)
                );
            }
            self.reported_too_large = too_large;
        }
    }

    fn too_large_message(&self) -> String {
        format!(
            "That meeting's files are too large to read (the limit is {} per file).",
            paths::size_text(self.limits.meeting_file)
        )
    }

    /// The actions that belong to no meeting, from `actions.json`, in the
    /// file's order. Empty when the file is missing, unreadable or from a
    /// version before it existed: the meetings' own actions are unaffected.
    pub fn standalone_actions(&mut self) -> Vec<StandaloneAction> {
        let Ok(root) = self.resolver.current() else {
            return Vec::new();
        };
        let Resolved::Inside(path) = paths::resolve_inside(&root, ACTIONS_FILE) else {
            return Vec::new();
        };
        let Ok(bytes) = paths::read_limited(&path, self.limits.index_file) else {
            return Vec::new();
        };
        let Ok(file) = serde_json::from_slice::<ActionsFile>(&bytes) else {
            eprintln!("notewright-mcp: {} could not be read", ACTIONS_FILE);
            return Vec::new();
        };
        file.actions
            .into_iter()
            .filter_map(|value| serde_json::from_value::<StandaloneAction>(value).ok())
            .filter(|a| a.meeting.is_none() && !a.action.task.trim().is_empty())
            .collect()
    }

    /// Every current meeting, in index order. The error is the plain-English
    /// text the tools return.
    pub fn all(&mut self) -> Result<Vec<Arc<Meeting>>, String> {
        self.pass += 1;
        let root = self.refresh_index()?;
        let mut out = Vec::new();
        let (mut rejected, mut too_large, mut unreadable) = (0, 0, 0);
        for entry in self.entries() {
            match self.load(&root, &entry) {
                Loaded::Found(meeting) => out.push(meeting),
                Loaded::Absent => {}
                Loaded::Rejected => rejected += 1,
                Loaded::TooLarge => too_large += 1,
                Loaded::Unreadable => unreadable += 1,
            }
        }
        self.unreadable = unreadable;
        self.report_skipped(rejected, too_large, unreadable);
        Ok(out)
    }

    /// One meeting by id, or `None` when there is no such current meeting.
    pub fn get(&mut self, id: &str) -> Result<Option<Arc<Meeting>>, String> {
        self.pass += 1;
        let root = self.refresh_index()?;
        let entry = self
            .index
            .as_ref()
            .and_then(|c| c.index.entries.iter().find(|e| e.id == id).cloned());
        match entry.map(|entry| self.load(&root, &entry)) {
            Some(Loaded::Found(meeting)) => Ok(Some(meeting)),
            Some(Loaded::TooLarge) => Err(self.too_large_message()),
            Some(Loaded::Unreadable) => Err("That meeting could not be read.".to_string()),
            _ => Ok(None),
        }
    }

    /// How many meetings in the index could not be read in the last [`Store::all`]
    /// (their reading failed unexpectedly). They are left out of the results.
    pub fn unreadable(&self) -> usize {
        self.unreadable
    }

    #[cfg(test)]
    fn cached_count(&self) -> usize {
        self.cache.len()
    }

    #[cfg(test)]
    fn reads(&self) -> usize {
        self.reads
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use serde_json::{json, Value};

    use crate::paths::test_dir::TestDir;

    /// A meeting folder written the way the app writes it.
    pub struct Fixture {
        pub id: String,
        pub title: String,
        pub start: String,
        pub attendees: Vec<(Option<String>, Option<String>)>,
        pub organiser: Option<String>,
        pub summary: Option<String>,
        pub notes: Option<String>,
        pub segments: Vec<(f64, String, String)>,
        pub actions: Option<Value>,
        pub decisions: Option<Value>,
        pub open_actions: Option<u32>,
        pub metadata: bool,
    }

    impl Fixture {
        pub fn new(id: &str, title: &str, start: &str) -> Self {
            Self {
                id: id.into(),
                title: title.into(),
                start: start.into(),
                attendees: Vec::new(),
                organiser: None,
                summary: None,
                notes: None,
                segments: Vec::new(),
                actions: None,
                decisions: None,
                open_actions: None,
                metadata: true,
            }
        }

        pub fn dir_name(&self) -> String {
            format!("{} {}", &self.start[..10], self.title)
        }

        fn calendar(&self) -> Value {
            if self.attendees.is_empty() && self.organiser.is_none() {
                return Value::Null;
            }
            json!({
                "event_id": "evt-1",
                "title": self.title,
                "organiser": self.organiser,
                "attendees": self.attendees.iter().map(|(n, e)| json!({"name": n, "email": e})).collect::<Vec<_>>(),
                "conference_url": null,
                "description": null,
            })
        }

        fn front_matter(&self, kind: &str) -> String {
            let q = |s: &str| serde_json::to_string(s).unwrap();
            let qo = |s: &Option<String>| s.as_deref().map(q).unwrap_or_else(|| "null".into());
            let mut y = format!(
                "---\ntype: {}\nmeeting_id: {}\ntitle: {}\nstart: {}\nend: null\nduration_minutes: 30\nsource: manual\nauto_recorded: false\n",
                kind,
                q(&self.id),
                q(&self.title),
                self.start
            );
            if self.attendees.is_empty() && self.organiser.is_none() {
                y.push_str("calendar: null\n");
            } else {
                y.push_str("calendar:\n  event_id: \"evt-1\"\n");
                y.push_str(&format!("  title: {}\n", q(&self.title)));
                y.push_str(&format!("  organiser: {}\n", qo(&self.organiser)));
                if self.attendees.is_empty() {
                    y.push_str("  attendees: []\n");
                } else {
                    y.push_str("  attendees:\n");
                    for (n, e) in &self.attendees {
                        y.push_str(&format!("    - name: {}\n      email: {}\n", qo(n), qo(e)));
                    }
                }
                y.push_str("  conference_url: null\n");
            }
            y.push_str("template: null\nsummary_model: null\n");
            y.push_str(&format!(
                "summary_status: {}\n",
                if self.summary.is_some() {
                    "generated"
                } else {
                    "missing"
                }
            ));
            y.push_str("language: \"en\"\napp_version: \"1.0.3\"\nupdated: 2026-12-03T15:06:02+00:00\n---\n");
            y
        }

        /// Writes the files and returns the index line.
        pub fn write(&self, root: &TestDir) -> Value {
            let dir = self.dir_name();
            let rel = |name: &str| format!("{}/{}", dir, name);
            let mut summary = Value::Null;
            if let Some(text) = &self.summary {
                root.write(
                    &rel("summary.md"),
                    &format!(
                        "{}\n# {}\n\n{}\n",
                        self.front_matter("meeting-summary"),
                        self.title,
                        text
                    ),
                );
                summary = json!(rel("summary.md"));
            }
            let mut transcript = format!(
                "{}\n# {}\n",
                self.front_matter("meeting-transcript"),
                self.title
            );
            for (at, speaker, text) in &self.segments {
                let t = *at as u64;
                transcript.push_str(&format!(
                    "\n[{:02}:{:02}:{:02}] **{}:** {}\n",
                    t / 3600,
                    (t % 3600) / 60,
                    t % 60,
                    speaker,
                    text
                ));
            }
            root.write(&rel("transcript.md"), &transcript);
            let mut notes = Value::Null;
            if let Some(text) = &self.notes {
                let timed: Vec<String> =
                    text.lines().map(|l| format!("{} [00:01:02]", l)).collect();
                root.write(
                    &rel("notes.md"),
                    &format!(
                        "{}\n# {}\n\n{}\n",
                        self.front_matter("meeting-notes"),
                        self.title,
                        timed.join("\n")
                    ),
                );
                notes = json!(rel("notes.md"));
            }
            let mut metadata = Value::Null;
            if self.metadata {
                let mut doc = json!({
                    "export_version": 1,
                    "type": "meeting",
                    "meeting_id": self.id,
                    "title": self.title,
                    "start": self.start,
                    "end": null,
                    "duration_minutes": 30,
                    "duration_seconds": 1800.0,
                    "source": "manual",
                    "auto_recorded": false,
                    "calendar": self.calendar(),
                    "template": null,
                    "summary_model": null,
                    "summary_status": if self.summary.is_some() { "generated" } else { "missing" },
                    "summary_file": "../summary.md",
                    "transcript_file": "../transcript.md",
                    "notes_file": null,
                    "audio_file": null,
                    "language": "en",
                    "app_version": "1.0.3",
                    "updated": "2026-12-03T15:06:02+00:00",
                    "summary_markdown": self.summary,
                    "notes_markdown": self.notes,
                    "notes_line_times": null,
                    "segments": self.segments.iter().map(|(at, sp, tx)| json!({"start_s": at, "end_s": at + 5.0, "speaker": sp, "text": tx})).collect::<Vec<_>>(),
                });
                if let Some(actions) = &self.actions {
                    doc["actions"] = actions.clone();
                }
                if let Some(decisions) = &self.decisions {
                    doc["decisions"] = decisions.clone();
                }
                root.write(
                    &rel("raw/meeting.json"),
                    &serde_json::to_string_pretty(&doc).unwrap(),
                );
                metadata = json!(rel("raw/meeting.json"));
            }
            let mut line = json!({
                "id": self.id,
                "title": self.title,
                "start": self.start,
                "end": null,
                "source": "manual",
                "summary_status": if self.summary.is_some() { "generated" } else { "missing" },
                "paths": {
                    "dir": dir,
                    "raw": rel("raw"),
                    "summary": summary,
                    "transcript": rel("transcript.md"),
                    "metadata": metadata,
                    "notes": notes,
                    "audio": null,
                },
                "updated": "2026-12-03T15:06:02+00:00",
            });
            if let Some(n) = self.open_actions {
                line["open_actions"] = json!(n);
            }
            line
        }
    }

    /// Reading the meeting with this id panics (tests only), to drive the
    /// guard in [`super::Store::load`].
    pub const PANICS_ON_READ: &str = "test-panics-on-read";

    /// Writes `meetings.jsonl` from index lines.
    pub fn write_index(root: &TestDir, lines: &[Value]) {
        let text: String = lines
            .iter()
            .map(|l| format!("{}\n", serde_json::to_string(l).unwrap()))
            .collect();
        root.write(super::INDEX_FILE, &text);
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;
    use crate::paths::test_dir::TestDir;
    use serde_json::json;

    fn store_for(root: &TestDir) -> Store {
        Store::new(RootResolver::new(
            PathBuf::from("/nonexistent-data-dir"),
            Some(root.path().to_path_buf()),
        ))
    }

    fn line(id: &str, title: &str) -> String {
        json!({"id": id, "title": title, "start": "2026-12-03T14:35:00+00:00", "paths": {}})
            .to_string()
    }

    // ---- index

    #[test]
    fn the_last_line_per_id_wins_and_order_follows_first_appearance() {
        let text = [
            line("a", "First"),
            line("b", "Second"),
            line("a", "First renamed"),
        ]
        .join("\n");
        let index = parse_index(&text);
        assert_eq!(index.bad_lines, 0);
        let titles: Vec<_> = index
            .entries
            .iter()
            .map(|e| e.title.clone().unwrap())
            .collect();
        assert_eq!(titles, vec!["First renamed", "Second"]);
    }

    #[test]
    fn deleted_meetings_are_dropped_unless_written_again() {
        let deleted =
            json!({"id": "a", "title": "First", "deleted": true, "paths": {}}).to_string();
        let index =
            parse_index(&[line("a", "First"), line("b", "Second"), deleted.clone()].join("\n"));
        assert_eq!(index.entries.len(), 1);
        assert_eq!(index.entries[0].id, "b");

        let index = parse_index(&[line("a", "First"), deleted, line("a", "Restored")].join("\n"));
        assert_eq!(index.entries.len(), 1);
        assert_eq!(index.entries[0].title.as_deref(), Some("Restored"));
    }

    #[test]
    fn a_meeting_the_app_marked_deleted_is_not_listed() {
        // P-14: the app copies the meeting's last line, paths included (its
        // folder may still exist when the move to the Trash failed), and
        // adds "deleted": true and a newer "updated".
        let exported = json!({
            "id": "a", "title": "First", "start": "2026-12-03T14:35:00+00:00",
            "summary_status": "generated", "open_actions": 2,
            "updated": "2026-12-03T15:00:00+00:00",
            "paths": {"dir": "2026-12-03 1435 - First", "summary": "2026-12-03 1435 - First/summary.md"}
        });
        let mut deleted = exported.clone();
        deleted["deleted"] = json!(true);
        deleted["updated"] = json!("2026-12-06T09:00:00+00:00");
        let text = [
            exported.to_string(),
            line("b", "Second"),
            deleted.to_string(),
        ]
        .join("\n");
        let index = parse_index(&text);
        assert_eq!(index.bad_lines, 0);
        let ids: Vec<_> = index.entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["b"]);
    }

    #[test]
    fn bad_lines_and_a_half_written_last_line_are_skipped_and_counted() {
        let text = format!(
            "{}\nnot json\n\n{{\"title\":\"no id\"}}\n{}\n{{\"id\":\"c\",\"title\":\"Half",
            line("a", "First"),
            line("b", "Second")
        );
        let index = parse_index(&text);
        assert_eq!(index.entries.len(), 2);
        assert_eq!(index.bad_lines, 3);
    }

    #[test]
    fn an_empty_index_has_no_meetings() {
        assert_eq!(parse_index(""), Index::default());
        assert_eq!(parse_index("\n\n").entries.len(), 0);
    }

    #[test]
    fn a_missing_index_file_means_no_meetings_not_an_error() {
        let root = TestDir::new();
        let mut store = store_for(&root);
        assert_eq!(store.all().unwrap().len(), 0);
    }

    #[test]
    fn index_lines_with_f10_fields_and_unknown_fields_parse() {
        let text = json!({"id": "a", "open_actions": 3, "something_new": [1, 2], "paths": {"metadata": "x/raw/meeting.json", "audio": "/abs/audio.mp4"}}).to_string();
        let index = parse_index(&text);
        assert_eq!(index.entries[0].open_actions(), Some(3));
        let older = parse_index(&line("b", "Old"));
        assert_eq!(older.entries[0].open_actions(), None);
    }

    // ---- meeting.json

    /// CONTRACT CHECK: this `meeting.json` is written to match
    /// `docs/fork/EXPORT-FORMAT.md` and `docs/specs/architecture-f10-f13.md`
    /// §6 exactly (F9 notes, F10 actions and decisions, F11 outputs). Update
    /// it whenever the export format gains a field.
    const CONTRACT_MEETING_JSON: &str = r###"{
  "export_version": 1,
  "type": "meeting",
  "meeting_id": "meeting-6f1c",
  "title": "Weekly sync",
  "start": "2026-12-03T14:35:00+00:00",
  "end": "2026-12-03T15:05:10+00:00",
  "duration_minutes": 30,
  "duration_seconds": 1810.0,
  "source": "manual",
  "auto_recorded": false,
  "calendar": {
    "event_id": "evt-123",
    "title": "Weekly sync",
    "organiser": "Stuart Davis <stuart@example.com>",
    "attendees": [
      { "name": "Stuart Davis", "email": "stuart@example.com" },
      { "name": "Ed Example", "email": "ed@example.com" },
      { "name": null, "email": "guest@example.com" }
    ],
    "conference_url": "https://meet.google.com/abc-defg-hij",
    "description": "Agenda: pricing"
  },
  "template": "standard_meeting",
  "summary_model": "ollama:llama3.1",
  "summary_status": "generated",
  "summary_file": "../summary.md",
  "transcript_file": "../transcript.md",
  "notes_file": "../notes.md",
  "audio_file": "audio.mp4",
  "language": "en",
  "app_version": "1.0.3",
  "updated": "2026-12-03T15:06:02+00:00",
  "summary_markdown": "## Pricing\nKeep the annual plan.",
  "notes_markdown": "## Pricing\n- Ed owns the page update",
  "notes_line_times": [750.0, 761.0],
  "segments": [
    { "start_s": 12.0, "end_s": 15.5, "speaker": "Me", "text": "Shall we talk about pricing?" },
    { "start_s": 3725.4, "end_s": 3730.0, "speaker": "Them", "text": "Yes,\n  the annual plan." }
  ],
  "actions": [
    { "id": "action-1b2c", "task": "Send the pricing deck", "owner": "Ed", "owner_is_me": false,
      "due": "2026-12-11", "due_text": "next Friday", "at": 754, "done": false },
    { "id": "action-2d3e", "task": "Book the review", "owner": null, "owner_is_me": true,
      "due": null, "due_text": null, "at": null, "done": true }
  ],
  "decisions": [
    { "id": "decision-9f", "decision": "Keep the annual plan at the current price", "at": 1312 }
  ],
  "outputs": [
    { "name": "Follow-up email", "file": "../outputs/Follow-up email.md", "model": "ollama:llama3.1", "updated": "2026-12-03T15:10:00+00:00" }
  ]
}"###;

    #[test]
    fn the_contract_meeting_json_parses_completely() {
        let parts = parse_meeting_json(CONTRACT_MEETING_JSON).unwrap();
        assert_eq!(parts.title.as_deref(), Some("Weekly sync"));
        assert_eq!(parts.start.as_deref(), Some("2026-12-03T14:35:00+00:00"));
        assert_eq!(parts.end.as_deref(), Some("2026-12-03T15:05:10+00:00"));
        assert_eq!(parts.duration_minutes, Some(30));
        assert_eq!(parts.source.as_deref(), Some("manual"));
        assert_eq!(parts.summary_status.as_deref(), Some("generated"));
        assert_eq!(
            parts.attendees,
            vec![
                Person {
                    name: Some("Stuart Davis".into()),
                    email: Some("stuart@example.com".into())
                },
                Person {
                    name: Some("Ed Example".into()),
                    email: Some("ed@example.com".into())
                },
                Person {
                    name: None,
                    email: Some("guest@example.com".into())
                },
            ],
            "the organiser is already an attendee, so appears once"
        );
        assert_eq!(
            parts.summary.as_deref(),
            Some("## Pricing\nKeep the annual plan.")
        );
        assert_eq!(
            parts.notes.as_deref(),
            Some("## Pricing\n- Ed owns the page update")
        );
        assert_eq!(
            parts.segments,
            vec![
                Segment {
                    at: Some("00:00:12".into()),
                    speaker: "Me".into(),
                    text: "Shall we talk about pricing?".into()
                },
                Segment {
                    at: Some("01:02:05".into()),
                    speaker: "Them".into(),
                    text: "Yes, the annual plan.".into()
                },
            ]
        );
        assert!(parts.has_actions);
        assert_eq!(
            parts.actions[0],
            Action {
                id: "action-1b2c".into(),
                task: "Send the pricing deck".into(),
                owner: Some("Ed".into()),
                owner_is_me: false,
                due: Some("2026-12-11".into()),
                due_text: Some("next Friday".into()),
                at: Some(754.0),
                done: false,
                status: None,
                notes: None,
            }
        );
        assert!(
            parts.actions[1].done
                && parts.actions[1].owner_is_me
                && parts.actions[1].owner.is_none()
        );
        assert_eq!(
            parts.decisions,
            vec![Decision {
                id: "decision-9f".into(),
                decision: "Keep the annual plan at the current price".into(),
                at: Some(1312.0)
            }]
        );
    }

    #[test]
    fn an_older_meeting_json_without_f9_f10_f11_fields_parses() {
        let text = json!({
            "export_version": 1, "type": "meeting", "meeting_id": "m", "title": "Old",
            "start": "2026-01-02T09:00:00+01:00", "end": null, "duration_minutes": null,
            "source": "import", "calendar": null, "summary_status": "missing",
            "summary_markdown": null, "segments": [{"start_s": null, "end_s": null, "speaker": "Speaker", "text": "Hello"}]
        })
        .to_string();
        let parts = parse_meeting_json(&text).unwrap();
        assert!(!parts.has_actions);
        assert!(parts.actions.is_empty() && parts.decisions.is_empty());
        assert!(parts.attendees.is_empty());
        assert_eq!(parts.summary, None);
        assert_eq!(parts.notes, None);
        assert_eq!(parts.segments[0].at, None);
    }

    #[test]
    fn a_malformed_action_is_skipped_not_the_meeting() {
        let text = json!({"title": "T", "actions": [{"task": 5}, {"id": "a2", "task": "Real", "done": null}], "decisions": "oops"}).to_string();
        let parts = parse_meeting_json(&text).unwrap();
        assert!(
            parts.decisions.is_empty(),
            "a list of the wrong type reads as empty"
        );
        assert_eq!(parts.actions.len(), 1);
        assert_eq!(parts.actions[0].task, "Real");
        assert!(!parts.actions[0].done);
    }

    #[test]
    fn organisers_are_read_from_the_display_form() {
        assert_eq!(
            Person::from_display("Ann Lee <ann@example.com>"),
            Some(Person {
                name: Some("Ann Lee".into()),
                email: Some("ann@example.com".into())
            })
        );
        assert_eq!(
            Person::from_display("ann@example.com"),
            Some(Person {
                name: None,
                email: Some("ann@example.com".into())
            })
        );
        assert_eq!(
            Person::from_display("Ann Lee"),
            Some(Person {
                name: Some("Ann Lee".into()),
                email: None
            })
        );
        assert_eq!(Person::from_display("  "), None);
    }

    // ---- Markdown fallback

    #[test]
    fn front_matter_is_split_from_the_body() {
        let (fm, body) = split_front_matter("---\ntitle: \"A\"\n---\n\n# A\n\nBody\n");
        assert_eq!(fm, Some("title: \"A\"\n"));
        assert_eq!(strip_heading(body), "\nBody\n");
        assert_eq!(
            split_front_matter("# No front matter"),
            (None, "# No front matter")
        );
        assert_eq!(split_front_matter("---\nunclosed"), (None, "---\nunclosed"));
    }

    #[test]
    fn front_matter_values_and_calendar_people_are_read() {
        let fm = parse_front_matter(
            "type: meeting-summary\nmeeting_id: \"m-1\"\ntitle: \"Q: \\\"pricing\\\"\"\nstart: 2026-12-03T14:35:00+00:00\nend: null\nduration_minutes: 30\nsource: manual\ncalendar:\n  event_id: \"e\"\n  title: \"Q\"\n  organiser: \"Ann <ann@example.com>\"\n  attendees:\n    - name: \"Ed\"\n      email: \"ed@example.com\"\n    - name: null\n      email: \"guest@example.com\"\n  conference_url: null\ntemplate: null\nsummary_status: generated\n",
        );
        assert_eq!(fm.title.as_deref(), Some("Q: \"pricing\""));
        assert_eq!(fm.start.as_deref(), Some("2026-12-03T14:35:00+00:00"));
        assert_eq!(fm.end, None);
        assert_eq!(fm.duration_minutes, Some(30));
        assert_eq!(fm.source.as_deref(), Some("manual"));
        assert_eq!(fm.summary_status.as_deref(), Some("generated"));
        assert_eq!(fm.organiser.as_deref(), Some("Ann <ann@example.com>"));
        assert_eq!(
            fm.attendees,
            vec![
                Person {
                    name: Some("Ed".into()),
                    email: Some("ed@example.com".into())
                },
                Person {
                    name: None,
                    email: Some("guest@example.com".into())
                },
            ]
        );
        assert_eq!(parse_front_matter("calendar: null\n").attendees, vec![]);
    }

    #[test]
    fn transcript_paragraphs_become_segments() {
        let body = "\n[00:00:12] **Me:** Hello there.\n\n[--:--:--] **Them:** Unknown time.\n\nnot a segment\n[01:02:03] **Speaker:** Colon: inside **bold**.\n[00:00:01] **Me:** \n";
        assert_eq!(
            parse_transcript(body),
            vec![
                Segment {
                    at: Some("00:00:12".into()),
                    speaker: "Me".into(),
                    text: "Hello there.".into()
                },
                Segment {
                    at: None,
                    speaker: "Them".into(),
                    text: "Unknown time.".into()
                },
                Segment {
                    at: Some("01:02:03".into()),
                    speaker: "Speaker".into(),
                    text: "Colon: inside **bold**.".into()
                },
            ]
        );
        assert!(parse_transcript("").is_empty());
    }

    #[test]
    fn malformed_actions_and_decisions_are_skipped_not_returned_empty() {
        // Review finding N1.
        let parts = parse_meeting_json(
            r#"{"actions": [{"bad": 1}, {"id": "a1", "task": "Send the deck"}, {"id": "a2", "task": "   "}, {"id": "a3", "task": null}, 7],
                "decisions": [{"x": 1}, {"id": "d1", "decision": "Keep the plan"}, {"decision": ""}]}"#,
        )
        .unwrap();
        assert_eq!(
            parts
                .actions
                .iter()
                .map(|a| a.id.as_str())
                .collect::<Vec<_>>(),
            vec!["a1"]
        );
        assert_eq!(
            parts
                .decisions
                .iter()
                .map(|d| d.id.as_str())
                .collect::<Vec<_>>(),
            vec!["d1"]
        );
        assert!(parts.has_actions);

        let root = TestDir::new();
        let mut f = Fixture::new("m", "Sync", "2026-12-03T10:00:00+00:00");
        f.actions = Some(json!([{"bad": 1}, {"id": "a1", "task": "Send the deck"}, {"task": ""}]));
        write_index(&root, &[f.write(&root)]);
        let m = store_for(&root).get("m").unwrap().unwrap();
        assert_eq!(m.actions.len(), 1);
        assert_eq!(m.open_actions(), Some(1), "empty items are not counted");
    }

    #[test]
    fn note_times_are_removed() {
        assert_eq!(
            strip_note_times("## Pricing [00:12:30]\n- [ ] send deck Fri [00:14:02]\nunknown [--:--:--]\na line added after\nkeep [not a time]"),
            "## Pricing\n- [ ] send deck Fri\nunknown\na line added after\nkeep [not a time]"
        );
    }

    #[test]
    fn note_times_are_removed_from_non_ascii_lines_without_panicking() {
        // Lines ending in `]` whose last eleven bytes cut through a
        // multi-byte character (review finding B1).
        for line in [
            "agreed price é1234567]",
            "a é1234567]",
            "x 🙂123456]",
            "x 🙂]",
            "日本語の会議メモ]",
            "价格 [商定的价格]",
            "café [12:34:5é]",
            " 123456789]",
            "1234567890]",
            "é]",
            "]",
        ] {
            assert_eq!(strip_note_times(line), line, "{:?}", line);
        }
        assert_eq!(
            strip_note_times("Réunion à l'école [00:12:30]"),
            "Réunion à l'école"
        );
        assert_eq!(
            strip_note_times("価格を決めた 🎉 [01:02:03]"),
            "価格を決めた 🎉"
        );
        assert_eq!(strip_note_times("ñ [--:--:--]"), "ñ");
        assert_eq!(strip_note_times("é [0é:00:00]"), "é [0é:00:00]");
    }

    #[test]
    fn without_meeting_json_the_markdown_files_are_used() {
        let root = TestDir::new();
        let mut f = Fixture::new("m1", "Pricing review", "2026-12-03T14:35:00+01:00");
        f.metadata = false;
        f.summary = Some("We kept the **annual** plan.".into());
        f.notes = Some("## Pricing\n- Ed owns it".into());
        f.segments = vec![
            (12.0, "Me".into(), "Hello".into()),
            (75.0, "Them".into(), "Hi".into()),
        ];
        f.attendees = vec![(Some("Ed".into()), Some("ed@example.com".into()))];
        f.organiser = Some("Ann <ann@example.com>".into());
        f.actions = Some(json!([{"id": "a", "task": "ignored without meeting.json"}]));
        write_index(&root, &[f.write(&root)]);
        let mut store = store_for(&root);
        let m = store.get("m1").unwrap().unwrap();
        assert_eq!(m.title, "Pricing review");
        assert_eq!(m.date_text().as_deref(), Some("2026-12-03"));
        assert_eq!(m.duration_minutes, Some(30));
        assert_eq!(m.summary.as_deref(), Some("We kept the **annual** plan."));
        assert_eq!(m.notes.as_deref(), Some("## Pricing\n- Ed owns it"));
        assert_eq!(m.segments.len(), 2);
        assert_eq!(m.segments[1].at.as_deref(), Some("00:01:15"));
        assert_eq!(m.attendee_labels(), vec!["Ed", "Ann"]);
        assert!(m.actions.is_empty() && m.decisions.is_empty());
        assert_eq!(m.open_actions(), None);
    }

    // ---- store

    #[test]
    fn a_meeting_with_a_path_outside_the_root_is_skipped() {
        let outer = TestDir::new();
        outer.write(
            "private/meeting.json",
            r#"{"title":"Private","summary_markdown":"secret"}"#,
        );
        let root_dir = outer.path().join("Meetings");
        std::fs::create_dir_all(root_dir.join("ok/raw")).unwrap();
        std::fs::write(root_dir.join("ok/raw/meeting.json"), r#"{"title":"Fine"}"#).unwrap();
        std::fs::create_dir_all(root_dir.join("link/raw")).unwrap();
        std::os::unix::fs::symlink(
            outer.path().join("private/meeting.json"),
            root_dir.join("link/raw/meeting.json"),
        )
        .unwrap();
        let lines = [
            json!({"id": "abs", "paths": {"metadata": outer.path().join("private/meeting.json")}}),
            json!({"id": "dots", "paths": {"metadata": "../private/meeting.json"}}),
            json!({"id": "sym", "paths": {"metadata": "link/raw/meeting.json"}}),
            json!({"id": "ok", "paths": {"metadata": "ok/raw/meeting.json"}}),
            json!({"id": "half", "paths": {"metadata": "ok/raw/meeting.json", "summary": "../private/meeting.json"}}),
        ];
        let text: String = lines.iter().map(|l| format!("{}\n", l)).collect();
        std::fs::write(root_dir.join(INDEX_FILE), text).unwrap();
        let mut store = Store::new(RootResolver::new(PathBuf::from("/none"), Some(root_dir)));
        let all = store.all().unwrap();
        assert_eq!(
            all.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            vec!["ok"]
        );
        assert!(all.iter().all(|m| m.summary.is_none()));
        assert_eq!(store.get("sym").unwrap().map(|m| m.id.clone()), None);
    }

    #[test]
    fn an_index_that_is_a_symlink_out_of_the_root_is_not_read() {
        let outer = TestDir::new();
        let root_dir = outer.path().join("Meetings");
        std::fs::create_dir_all(root_dir.join("m/raw")).unwrap();
        std::fs::write(root_dir.join("m/raw/meeting.json"), r#"{"title":"T"}"#).unwrap();
        outer.write(
            "elsewhere.jsonl",
            &format!(
                "{}\n",
                json!({"id": "m", "paths": {"metadata": "m/raw/meeting.json"}})
            ),
        );
        std::os::unix::fs::symlink(
            outer.path().join("elsewhere.jsonl"),
            root_dir.join(INDEX_FILE),
        )
        .unwrap();
        let mut store = Store::new(RootResolver::new(PathBuf::from("/none"), Some(root_dir)));
        assert!(store.all().unwrap().is_empty());
        assert!(store.get("m").unwrap().is_none());
    }

    #[test]
    fn fifos_named_in_the_index_are_skipped_without_waiting() {
        // Review finding N3: a FIFO used to block the server for good.
        use crate::paths::test_dir::make_fifo;
        let root = TestDir::new();
        let f = Fixture::new("ok", "Fine", "2026-12-03T10:00:00+00:00");
        let mut lines = vec![f.write(&root)];
        std::fs::create_dir_all(root.path().join("pipe/raw")).unwrap();
        make_fifo(&root.path().join("pipe/raw/meeting.json"));
        make_fifo(&root.path().join("pipe/summary.md"));
        lines.push(json!({"id": "pipe", "paths": {"metadata": "pipe/raw/meeting.json", "summary": "pipe/summary.md"}}));
        write_index(&root, &lines);
        let path = root.path().to_path_buf();
        let (done, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut store = Store::new(RootResolver::new(PathBuf::from("/none"), Some(path)));
            let ids: Vec<String> = store.all().unwrap().iter().map(|m| m.id.clone()).collect();
            let _ = done.send((ids, store.get("pipe").unwrap().is_none()));
        });
        let (ids, pipe_absent) = wait
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("reading the folder waited on a FIFO");
        assert_eq!(ids, vec!["ok"]);
        assert!(pipe_absent);

        // A FIFO in place of the index: no meetings, no wait.
        let other = TestDir::new();
        make_fifo(&other.path().join(INDEX_FILE));
        let path = other.path().to_path_buf();
        let (done, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut store = Store::new(RootResolver::new(PathBuf::from("/none"), Some(path)));
            let _ = done.send(store.all().unwrap().len());
        });
        assert_eq!(
            wait.recv_timeout(std::time::Duration::from_secs(10))
                .expect("reading the index waited on a FIFO"),
            0
        );
    }

    #[test]
    fn oversize_files_are_skipped_with_a_plain_message() {
        // Review finding N4: memory is bounded by a cap on each file read.
        let root = TestDir::new();
        let mut small = Fixture::new("small", "Small", "2026-12-03T10:00:00+00:00");
        small.summary = Some("short".into());
        let mut big = Fixture::new("big", "Big", "2026-12-04T10:00:00+00:00");
        big.summary = Some("x".repeat(5_000));
        big.segments = vec![(1.0, "Me".into(), "y".repeat(5_000))];
        let lines = vec![small.write(&root), big.write(&root)];
        write_index(&root, &lines);
        let mut store = store_for(&root);
        store.limits = Limits {
            meeting_file: 4_096,
            index_file: 1_000_000,
        };
        let ids: Vec<_> = store.all().unwrap().iter().map(|m| m.id.clone()).collect();
        assert_eq!(ids, vec!["small"]);
        assert_eq!(
            store.get("big").unwrap_err(),
            "That meeting's files are too large to read (the limit is 4 KB per file)."
        );
        assert!(store.get("small").unwrap().is_some());

        let mut other = store_for(&root);
        other.limits.index_file = 100;
        assert_eq!(
            other.all().unwrap_err(),
            "The meetings list (meetings.jsonl) is too large to read (the limit is 100 bytes)."
        );
    }

    #[test]
    fn the_real_limits_are_generous_but_bounded() {
        assert_eq!(Limits::default().meeting_file, 32 * 1024 * 1024);
        assert_eq!(Limits::default().index_file, 64 * 1024 * 1024);
    }

    #[test]
    fn a_meeting_whose_files_are_all_gone_is_skipped() {
        let root = TestDir::new();
        write_index(
            &root,
            &[
                json!({"id": "gone", "title": "Gone", "paths": {"metadata": "x/raw/meeting.json", "transcript": "x/transcript.md"}}),
            ],
        );
        let mut store = store_for(&root);
        assert!(store.all().unwrap().is_empty());
    }

    #[test]
    fn a_changed_meeting_file_is_picked_up_and_unchanged_ones_come_from_the_cache() {
        let root = TestDir::new();
        let mut f = Fixture::new("m1", "Sync", "2026-12-03T14:35:00+00:00");
        f.summary = Some("First version".into());
        let line = f.write(&root);
        write_index(&root, &[line]);
        let mut store = store_for(&root);
        let first = store.get("m1").unwrap().unwrap();
        assert_eq!(first.summary.as_deref(), Some("First version"));
        let again = store.get("m1").unwrap().unwrap();
        assert!(
            Arc::ptr_eq(&first, &again),
            "unchanged files are not parsed again"
        );

        f.summary = Some("Second, longer version of the summary".into());
        f.write(&root);
        let changed = store.get("m1").unwrap().unwrap();
        assert_eq!(
            changed.summary.as_deref(),
            Some("Second, longer version of the summary")
        );
    }

    #[test]
    fn a_changed_index_is_picked_up_without_restarting() {
        let root = TestDir::new();
        let a = Fixture::new("a", "Alpha", "2026-12-01T10:00:00+00:00");
        let b = Fixture::new("b", "Beta", "2026-12-02T10:00:00+00:00");
        let (la, lb) = (a.write(&root), b.write(&root));
        write_index(&root, std::slice::from_ref(&la));
        let mut store = store_for(&root);
        assert_eq!(store.all().unwrap().len(), 1);
        write_index(&root, &[la.clone(), lb.clone()]);
        assert_eq!(store.all().unwrap().len(), 2);
        let mut deleted = la.clone();
        deleted["deleted"] = json!(true);
        write_index(&root, &[la, lb, deleted]);
        let ids: Vec<_> = store.all().unwrap().iter().map(|m| m.id.clone()).collect();
        assert_eq!(ids, vec!["b"]);
        assert_eq!(
            store.cached_count(),
            1,
            "the deleted meeting left the cache"
        );
        assert!(store.get("a").unwrap().is_none());
    }

    #[test]
    fn the_cache_keeps_at_most_the_limit() {
        let root = TestDir::new();
        let lines: Vec<_> = (0..CACHE_LIMIT + 5)
            .map(|i| {
                let id = format!("m{}", i);
                root.write(&format!("{}/raw/meeting.json", id), r#"{"title":"T"}"#);
                json!({"id": id, "paths": {"metadata": format!("{}/raw/meeting.json", id)}})
            })
            .collect();
        write_index(&root, &lines);
        let mut store = store_for(&root);
        assert_eq!(store.all().unwrap().len(), CACHE_LIMIT + 5);
        assert_eq!(store.cached_count(), CACHE_LIMIT);
        assert!(
            store.get("m0").unwrap().is_some(),
            "an evicted meeting is read again"
        );
    }

    #[test]
    fn a_meeting_that_cannot_be_read_is_counted_not_hidden() {
        // Review 2, N17: a meeting whose read panicked vanished without a
        // count, `get` called it missing, and it was re-read on every call.
        let root = TestDir::new();
        let ok = Fixture::new("ok", "Fine", "2026-12-03T10:00:00+00:00");
        let bad = Fixture::new(PANICS_ON_READ, "Broken", "2026-12-04T10:00:00+00:00");
        write_index(&root, &[ok.write(&root), bad.write(&root)]);
        let mut store = store_for(&root);
        assert_eq!(store.unreadable(), 0);
        let ids: Vec<String> = store.all().unwrap().iter().map(|m| m.id.clone()).collect();
        assert_eq!(ids, vec!["ok"]);
        assert_eq!(store.unreadable(), 1);
        assert_eq!(
            store.get(PANICS_ON_READ).unwrap_err(),
            "That meeting could not be read."
        );
        assert!(store.get("no-such-id").unwrap().is_none());
        // Unchanged files are not read again.
        let before = store.reads();
        store.all().unwrap();
        assert!(store.get(PANICS_ON_READ).is_err());
        assert_eq!(store.reads(), before);
        assert_eq!(store.unreadable(), 1);
        // Once it is gone from the index, the count goes back to 0.
        write_index(&root, &[ok.write(&root)]);
        store.all().unwrap();
        assert_eq!(store.unreadable(), 0);
    }

    #[test]
    fn above_the_limit_a_repeat_pass_rereads_only_the_excess() {
        // Review finding S1: with more meetings than the cache holds, every
        // pass used to evict exactly what the next pass needed first.
        let extra = 7;
        let root = TestDir::new();
        let lines: Vec<_> = (0..CACHE_LIMIT + extra)
            .map(|i| {
                let id = format!("m{}", i);
                root.write(&format!("{}/raw/meeting.json", id), r#"{"title":"T"}"#);
                json!({"id": id, "paths": {"metadata": format!("{}/raw/meeting.json", id)}})
            })
            .collect();
        write_index(&root, &lines);
        let mut store = store_for(&root);
        assert_eq!(store.all().unwrap().len(), CACHE_LIMIT + extra);
        assert_eq!(store.reads(), CACHE_LIMIT + extra);
        for pass in 2..=4 {
            let before = store.reads();
            assert_eq!(store.all().unwrap().len(), CACHE_LIMIT + extra);
            assert_eq!(
                store.reads() - before,
                extra,
                "pass {} re-read more than the meetings beyond the cache",
                pass
            );
            assert_eq!(store.cached_count(), CACHE_LIMIT);
        }
    }

    #[test]
    fn a_missing_root_is_a_clear_error_and_recovers() {
        let parent = TestDir::new();
        let root = parent.path().join("Meetings");
        let mut store = Store::new(RootResolver::new(
            PathBuf::from("/none"),
            Some(root.clone()),
        ));
        assert_eq!(
            store.all().unwrap_err(),
            format!("The meetings folder {} is not available.", root.display())
        );
        std::fs::create_dir_all(&root).unwrap();
        assert!(store.all().unwrap().is_empty());
    }

    #[test]
    fn dates_use_the_local_date_in_the_meetings_own_offset() {
        let root = TestDir::new();
        let f = Fixture::new("late", "Late call", "2026-12-03T23:30:00-05:00");
        write_index(&root, &[f.write(&root)]);
        let mut store = store_for(&root);
        let m = store.get("late").unwrap().unwrap();
        assert_eq!(
            m.date_text().as_deref(),
            Some("2026-12-03"),
            "not the UTC date (4 December)"
        );
    }

    #[test]
    fn people_match_by_name_or_email_ignoring_case() {
        let root = TestDir::new();
        let mut f = Fixture::new("m", "Sync", "2026-12-03T10:00:00+00:00");
        f.attendees = vec![(Some("Édouard Ñoño".into()), Some("Ed@Example.com".into()))];
        write_index(&root, &[f.write(&root)]);
        let mut store = store_for(&root);
        let m = store.get("m").unwrap().unwrap();
        assert!(m.has_person(&lower("ÉDOUARD")));
        assert!(m.has_person(&lower("ed@example")));
        assert!(m.has_person("ñoño"));
        assert!(!m.has_person("ann"));
    }
}
