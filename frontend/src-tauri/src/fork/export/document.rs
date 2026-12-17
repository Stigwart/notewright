//! FORK: the data that goes into an export, and how it is rendered.
//! Pure functions only - no I/O - so the format is easy to test.

use std::path::PathBuf;

use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::EXPORT_VERSION;
use crate::fork::actions::model::{Action, Decision};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    pub start_s: Option<f64>,
    pub end_s: Option<f64>,
    pub speaker: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Attendee {
    pub name: Option<String>,
    pub email: Option<String>,
}

/// Calendar event matched to the meeting (filled in by F3; `None` until then).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalendarInfo {
    pub event_id: Option<String>,
    pub title: Option<String>,
    pub organiser: Option<String>,
    pub attendees: Vec<Attendee>,
    pub conference_url: Option<String>,
    /// Agenda / description (max 2,000 characters). In `meeting.json` only.
    pub description: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SummaryStatus {
    Generated,
    /// Still being generated when the export was written.
    Pending,
    Failed,
    /// Never generated (auto-summary off, or not requested yet).
    Missing,
}

impl SummaryStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            SummaryStatus::Generated => "generated",
            SummaryStatus::Pending => "pending",
            SummaryStatus::Failed => "failed",
            SummaryStatus::Missing => "missing",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeetingDoc {
    pub meeting_id: String,
    pub title: String,
    /// Recording start in local time (with its UTC offset).
    pub start: DateTime<FixedOffset>,
    pub end: Option<DateTime<FixedOffset>>,
    pub duration_seconds: Option<f64>,
    /// zoom | google-meet | slack-huddle | manual | import
    pub source: String,
    pub auto_recorded: bool,
    pub calendar: Option<CalendarInfo>,
    pub template: Option<String>,
    pub summary_model: Option<String>,
    pub language: Option<String>,
    pub app_version: String,
    pub updated: DateTime<FixedOffset>,
    pub summary_status: SummaryStatus,
    /// Summary body without a title heading.
    pub summary_markdown: Option<String>,
    pub segments: Vec<Segment>,
    /// The app's own audio file for this meeting, if it exists.
    pub audio_source: Option<PathBuf>,
    /// The folder the recording's own files are in right now, if it exists.
    pub recording_dir: Option<PathBuf>,
    /// F9: my notes, if I wrote any (never blank).
    pub notes: Option<crate::fork::notes::Notes>,
    /// F10: the meeting's actions and decisions in order, without the ones I
    /// deleted.
    pub actions: Vec<Action>,
    pub decisions: Vec<Decision>,
    /// FORK: F11 - quick-action results saved to the meeting, by name.
    pub outputs: Vec<OutputDoc>,
}

/// FORK: F11 - one saved quick-action result.
#[derive(Debug, Clone, PartialEq)]
pub struct OutputDoc {
    /// The action's name; the file is `outputs/<name>.md`.
    pub name: String,
    pub markdown: String,
    /// `provider:model`
    pub model: Option<String>,
    pub updated: DateTime<FixedOffset>,
}

/// Names of the sibling files as they should appear inside each exported file
/// (relative paths where possible). `None` means that file is not exported.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileRefs {
    pub summary: Option<String>,
    pub transcript: Option<String>,
    pub audio: Option<String>,
    /// F9: `notes.md`.
    pub notes: Option<String>,
    /// FORK: F11 - each output's file, in the order of `MeetingDoc::outputs`
    /// (`None`: not exported).
    pub outputs: Vec<Option<String>>,
}

impl MeetingDoc {
    pub fn duration_minutes(&self) -> Option<i64> {
        self.duration_seconds.map(|s| (s / 60.0).round() as i64)
    }
}

fn ts(t: &DateTime<FixedOffset>) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

/// A YAML double-quoted scalar. JSON string escaping (U+0000–U+001F, `"`
/// and `\`) is valid YAML; on top of it, [`yaml_escape`] writes the
/// characters YAML must not hold raw.
fn yq(s: &str) -> String {
    let json = serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string());
    if !json.chars().any(|c| yaml_escape(c).is_some()) {
        return json;
    }
    let mut out = String::with_capacity(json.len() + 16);
    for c in json.chars() {
        match yaml_escape(c) {
            Some(escaped) => out.push_str(&escaped),
            None => out.push(c),
        }
    }
    out
}

/// How a character JSON leaves raw is written in a YAML double-quoted
/// scalar, or `None` when it can stay as it is. DEL and the C1 controls are
/// not printable in YAML, and the byte order mark is special to YAML readers:
/// `\uXXXX`. U+2028 and U+2029 are line breaks to YAML: `\L` and `\P`
/// (libyaml drops the spaces around `\u2028`). U+FFFE and U+FFFF are not
/// characters at all and libyaml refuses them even escaped: written as the
/// replacement character U+FFFD.
fn yaml_escape(c: char) -> Option<String> {
    match c {
        '\u{7f}'..='\u{9f}' | '\u{feff}' => Some(format!("\\u{:04x}", c as u32)),
        '\u{2028}' => Some("\\L".to_string()),
        '\u{2029}' => Some("\\P".to_string()),
        '\u{fffe}' | '\u{ffff}' => Some("\\ufffd".to_string()),
        _ => None,
    }
}

fn yq_opt(s: Option<&str>) -> String {
    s.map(yq).unwrap_or_else(|| "null".to_string())
}

/// YAML front matter shared by `summary.md`, `transcript.md` and `notes.md`.
/// `kind` is `meeting-summary`, `meeting-transcript` or `meeting-notes`.
pub fn front_matter(doc: &MeetingDoc, kind: &str, refs: &FileRefs) -> String {
    let mut y = String::from("---\n");
    y.push_str(&format!("type: {}\n", kind));
    y.push_str(&format!("meeting_id: {}\n", yq(&doc.meeting_id)));
    y.push_str(&format!("title: {}\n", yq(&doc.title)));
    y.push_str(&format!("start: {}\n", ts(&doc.start)));
    y.push_str(&format!(
        "end: {}\n",
        doc.end.as_ref().map(ts).unwrap_or_else(|| "null".into())
    ));
    y.push_str(&format!(
        "duration_minutes: {}\n",
        doc.duration_minutes()
            .map(|m| m.to_string())
            .unwrap_or_else(|| "null".into())
    ));
    y.push_str(&format!("source: {}\n", doc.source));
    y.push_str(&format!("auto_recorded: {}\n", doc.auto_recorded));
    match &doc.calendar {
        None => y.push_str("calendar: null\n"),
        Some(c) => {
            y.push_str("calendar:\n");
            y.push_str(&format!("  event_id: {}\n", yq_opt(c.event_id.as_deref())));
            y.push_str(&format!("  title: {}\n", yq_opt(c.title.as_deref())));
            y.push_str(&format!(
                "  organiser: {}\n",
                yq_opt(c.organiser.as_deref())
            ));
            if c.attendees.is_empty() {
                y.push_str("  attendees: []\n");
            } else {
                y.push_str("  attendees:\n");
                for a in &c.attendees {
                    y.push_str(&format!("    - name: {}\n", yq_opt(a.name.as_deref())));
                    y.push_str(&format!("      email: {}\n", yq_opt(a.email.as_deref())));
                }
            }
            y.push_str(&format!(
                "  conference_url: {}\n",
                yq_opt(c.conference_url.as_deref())
            ));
        }
    }
    y.push_str(&format!("template: {}\n", yq_opt(doc.template.as_deref())));
    y.push_str(&format!(
        "summary_model: {}\n",
        yq_opt(doc.summary_model.as_deref())
    ));
    y.push_str(&format!(
        "summary_status: {}\n",
        doc.summary_status.as_str()
    ));
    y.push_str(&format!(
        "summary_file: {}\n",
        yq_opt(refs.summary.as_deref())
    ));
    y.push_str(&format!(
        "transcript_file: {}\n",
        yq_opt(refs.transcript.as_deref())
    ));
    y.push_str(&format!("notes_file: {}\n", yq_opt(refs.notes.as_deref())));
    y.push_str(&format!("language: {}\n", yq_opt(doc.language.as_deref())));
    y.push_str(&format!("app_version: {}\n", yq(&doc.app_version)));
    y.push_str(&format!("updated: {}\n", ts(&doc.updated)));
    // FORK: F10 - actions and decisions, in summary.md only.
    if kind == "meeting-summary" {
        y.push_str(&actions_yaml(doc));
    }
    y.push_str("---\n");
    y
}

/// F10: whole seconds into the recording, for the `at` fields.
fn at(seconds: Option<f64>) -> Option<u64> {
    seconds
        .filter(|s| s.is_finite() && *s >= 0.0)
        .map(|s| s.floor() as u64)
}

fn at_text(seconds: Option<f64>) -> String {
    at(seconds)
        .map(|s| s.to_string())
        .unwrap_or_else(|| "null".into())
}

/// F10: the `actions:` and `decisions:` lists of the front matter, one key
/// per line; every string quoted.
fn actions_yaml(doc: &MeetingDoc) -> String {
    let mut y = String::new();
    if doc.actions.is_empty() {
        y.push_str("actions: []\n");
    } else {
        y.push_str("actions:\n");
        for a in &doc.actions {
            y.push_str(&format!("  - id: {}\n", yq(&a.id)));
            y.push_str(&format!("    task: {}\n", yq(&a.task)));
            y.push_str(&format!("    owner: {}\n", yq_opt(a.owner.as_deref())));
            y.push_str(&format!("    owner_is_me: {}\n", a.owner_is_me));
            y.push_str(&format!("    due: {}\n", yq_opt(a.due.as_deref())));
            y.push_str(&format!(
                "    due_text: {}\n",
                yq_opt(a.due_text.as_deref())
            ));
            y.push_str(&format!("    at: {}\n", at_text(a.at_seconds)));
            y.push_str(&format!("    done: {}\n", a.done));
            // FORK: RD-9 - the status and my notes on the action.
            y.push_str(&format!("    status: {}\n", yq(&a.status)));
            y.push_str(&format!("    notes: {}\n", yq_opt(a.notes.as_deref())));
        }
    }
    if doc.decisions.is_empty() {
        y.push_str("decisions: []\n");
    } else {
        y.push_str("decisions:\n");
        for d in &doc.decisions {
            y.push_str(&format!("  - id: {}\n", yq(&d.id)));
            y.push_str(&format!("    decision: {}\n", yq(&d.decision)));
            y.push_str(&format!("    at: {}\n", at_text(d.at_seconds)));
        }
    }
    y
}

/// F10: the actions and decisions as `meeting.json` lists them.
fn actions_json(doc: &MeetingDoc) -> (Value, Value) {
    let actions = doc
        .actions
        .iter()
        .map(|a| {
            json!({
                "id": a.id,
                "task": a.task,
                "owner": a.owner,
                "owner_is_me": a.owner_is_me,
                "due": a.due,
                "due_text": a.due_text,
                "at": at(a.at_seconds),
                "done": a.done,
                "status": a.status, // FORK: RD-9
                "notes": a.notes,
            })
        })
        .collect();
    let decisions = doc
        .decisions
        .iter()
        .map(|d| json!({ "id": d.id, "decision": d.decision, "at": at(d.at_seconds) }))
        .collect();
    (Value::Array(actions), Value::Array(decisions))
}

/// `summary.md`, or `None` when there is no summary to write.
pub fn summary_md(doc: &MeetingDoc, refs: &FileRefs) -> Option<String> {
    let body = doc.summary_markdown.as_deref()?.trim();
    if body.is_empty() {
        return None;
    }
    Some(format!(
        "{}\n# {}\n\n{}\n",
        front_matter(doc, "meeting-summary", refs),
        heading_text(&doc.title),
        body
    ))
}

pub fn transcript_md(doc: &MeetingDoc, refs: &FileRefs) -> String {
    let mut out = format!(
        "{}\n# {}\n",
        front_matter(doc, "meeting-transcript", refs),
        heading_text(&doc.title)
    );
    for segment in &doc.segments {
        let text = one_line(&segment.text);
        if text.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "\n[{}] **{}:** {}\n",
            clock(segment.start_s),
            segment.speaker,
            text
        ));
    }
    out
}

/// F9: `notes.md`, or `None` when I wrote no notes. Each timed line ends
/// with ` [HH:MM:SS]`, the same clock as `transcript.md`.
pub fn notes_md(doc: &MeetingDoc, refs: &FileRefs) -> Option<String> {
    let notes = doc.notes.as_ref().filter(|n| !n.is_blank())?;
    Some(format!(
        "{}\n# {}\n\n{}\n",
        front_matter(doc, "meeting-notes", refs),
        heading_text(&doc.title),
        notes.for_export()
    ))
}

/// FORK: F11 - `outputs/<name>.md` for one saved quick-action result: the
/// shared front matter (`type: meeting-output`) plus the action's name and
/// the model that wrote it, then the result under the action's name.
pub fn output_md(doc: &MeetingDoc, output: &OutputDoc, refs: &FileRefs) -> String {
    let shared = front_matter(doc, "meeting-output", refs);
    let mut y = shared.strip_suffix("---\n").unwrap_or(&shared).to_string();
    y.push_str(&format!("action: {}\n", yq(&output.name)));
    y.push_str(&format!(
        "output_model: {}\n",
        yq_opt(output.model.as_deref())
    ));
    y.push_str("---\n");
    format!(
        "{}\n# {}\n\n{}\n",
        y,
        heading_text(&output.name),
        output.markdown.trim()
    )
}

/// `meeting.json`: everything in the front matter plus the segments, the
/// summary text and the audio file name. Fields are only ever added.
pub fn meeting_json(doc: &MeetingDoc, refs: &FileRefs) -> Value {
    let (actions, decisions) = actions_json(doc); // FORK: F10
    json!({
        "export_version": EXPORT_VERSION,
        "type": "meeting",
        "meeting_id": doc.meeting_id,
        "title": doc.title,
        "start": ts(&doc.start),
        "end": doc.end.as_ref().map(ts),
        "duration_minutes": doc.duration_minutes(),
        "duration_seconds": doc.duration_seconds,
        "source": doc.source,
        "auto_recorded": doc.auto_recorded,
        "calendar": doc.calendar,
        "template": doc.template,
        "summary_model": doc.summary_model,
        "summary_status": doc.summary_status.as_str(),
        "summary_file": refs.summary,
        "transcript_file": refs.transcript,
        "notes_file": refs.notes,
        "audio_file": refs.audio,
        "language": doc.language,
        "app_version": doc.app_version,
        "updated": ts(&doc.updated),
        "summary_markdown": doc.summary_markdown,
        // F9: my notes as typed, and per line the seconds into the recording
        // when it was started (null if unknown).
        "notes_markdown": doc.notes.as_ref().map(|n| n.markdown.clone()),
        "notes_line_times": doc.notes.as_ref().map(|n| n.line_times.clone()),
        // F10: actions and decisions, the same keys as the front matter.
        "actions": actions,
        "decisions": decisions,
        // FORK: F11 - saved quick-action results; `file` is null when not exported.
        "outputs": doc
            .outputs
            .iter()
            .enumerate()
            .map(|(i, o)| json!({
                "name": o.name,
                "file": refs.outputs.get(i).cloned().flatten(),
                "model": o.model,
                "updated": ts(&o.updated),
            }))
            .collect::<Vec<_>>(),
        "segments": doc.segments,
    })
}

/// `[HH:MM:SS]` offset from the start of the recording.
pub fn clock(seconds: Option<f64>) -> String {
    match seconds {
        Some(s) if s.is_finite() && s >= 0.0 => {
            let total = s.floor() as u64;
            format!(
                "{:02}:{:02}:{:02}",
                total / 3600,
                (total % 3600) / 60,
                total % 60
            )
        }
        _ => "--:--:--".to_string(),
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn heading_text(title: &str) -> String {
    let title = one_line(title);
    if title.is_empty() {
        "Untitled meeting".to_string()
    } else {
        title
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    pub fn time(s: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(s).unwrap()
    }

    pub fn sample_doc() -> MeetingDoc {
        MeetingDoc {
            meeting_id: "meeting-1234".into(),
            title: "Hustle Badger weekly sync".into(),
            start: time("2026-12-03T14:05:00+00:00"),
            end: Some(time("2026-12-03T14:52:10+00:00")),
            duration_seconds: Some(2830.0),
            source: "manual".into(),
            auto_recorded: false,
            calendar: None,
            template: Some("standard_meeting".into()),
            summary_model: Some("ollama:llama3.1".into()),
            language: Some("en".into()),
            app_version: "0.5.0".into(),
            updated: time("2026-12-03T15:01:00+00:00"),
            summary_status: SummaryStatus::Generated,
            summary_markdown: Some("## Decisions\n- Ship on Friday".into()),
            segments: vec![
                Segment {
                    start_s: Some(192.4),
                    end_s: Some(199.0),
                    speaker: "Speaker".into(),
                    text: "Hello  there,\nhow are you?".into(),
                },
                Segment {
                    start_s: Some(3725.0),
                    end_s: None,
                    speaker: "Speaker".into(),
                    text: "Over an hour in.".into(),
                },
                Segment {
                    start_s: None,
                    end_s: None,
                    speaker: "Speaker".into(),
                    text: "  ".into(),
                },
            ],
            audio_source: None,
            recording_dir: None,
            notes: None,
            actions: Vec::new(),
            decisions: Vec::new(),
            outputs: Vec::new(), // FORK: F11
        }
    }

    pub fn sample_refs() -> FileRefs {
        FileRefs {
            summary: Some("summary.md".into()),
            transcript: Some("transcript.md".into()),
            audio: None,
            notes: None,
            outputs: Vec::new(), // FORK: F11
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    #[test]
    fn summary_file_matches_the_spec_layout() {
        let out = summary_md(&sample_doc(), &sample_refs()).unwrap();
        assert_eq!(
            out,
            r#"---
type: meeting-summary
meeting_id: "meeting-1234"
title: "Hustle Badger weekly sync"
start: 2026-12-03T14:05:00+00:00
end: 2026-12-03T14:52:10+00:00
duration_minutes: 47
source: manual
auto_recorded: false
calendar: null
template: "standard_meeting"
summary_model: "ollama:llama3.1"
summary_status: generated
summary_file: "summary.md"
transcript_file: "transcript.md"
notes_file: null
language: "en"
app_version: "0.5.0"
updated: 2026-12-03T15:01:00+00:00
actions: []
decisions: []
---

# Hustle Badger weekly sync

## Decisions
- Ship on Friday
"#
        );
    }

    #[test]
    fn transcript_has_one_line_per_segment_with_clock_and_speaker() {
        let out = transcript_md(&sample_doc(), &sample_refs());
        assert!(out.starts_with("---\ntype: meeting-transcript\n"));
        let body = out.split("---\n").nth(2).unwrap();
        assert_eq!(
            body,
            "\n# Hustle Badger weekly sync\n\n[00:03:12] **Speaker:** Hello there, how are you?\n\n[01:02:05] **Speaker:** Over an hour in.\n"
        );
    }

    #[test]
    fn titles_with_quotes_colons_and_newlines_stay_valid_yaml() {
        let mut doc = sample_doc();
        doc.title = "Q4: \"plan\" \\ review\nline two #tag".into();
        let fm = front_matter(&doc, "meeting-summary", &sample_refs());
        assert!(
            fm.contains(r#"title: "Q4: \"plan\" \\ review\nline two #tag""#),
            "{}",
            fm
        );
        assert_eq!(fm.lines().filter(|l| l.starts_with("title:")).count(), 1);
        let md = summary_md(&doc, &sample_refs()).unwrap();
        assert!(md.contains("\n# Q4: \"plan\" \\ review line two #tag\n"));
    }

    #[test]
    fn every_string_becomes_a_valid_yaml_string() {
        // (input, exact output, whether the output is also JSON for the input)
        let cases: &[(&str, &str, bool)] = &[
            ("plain", r#""plain""#, true),
            ("tab\there\r\n", r#""tab\there\r\n""#, true),
            (
                "nul \u{0} esc \u{1b} us \u{1f}",
                r#""nul \u0000 esc \u001b us \u001f""#,
                true,
            ),
            ("del \u{7f} end", r#""del \u007f end""#, true),
            (
                "c1 \u{80} \u{85} \u{9f}",
                r#""c1 \u0080 \u0085 \u009f""#,
                true,
            ),
            ("nbsp \u{a0} é 🎉", "\"nbsp \u{a0} é 🎉\"", true),
            ("bom \u{feff}", r#""bom \ufeff""#, true),
            ("lines \u{2028} \u{2029}", r#""lines \L \P""#, false),
            (
                "not chars \u{fffe} \u{ffff}",
                r#""not chars \ufffd \ufffd""#,
                false,
            ),
            (
                "last ok \u{fffd} \u{10ffff}",
                "\"last ok \u{fffd} \u{10ffff}\"",
                true,
            ),
            (r#"quote " back \"#, r#""quote \" back \\""#, true),
        ];
        for (input, expected, json) in cases {
            let out = yq(input);
            assert_eq!(&out, expected, "{:?}", input);
            if *json {
                let back: String = serde_json::from_str(&out).unwrap();
                assert_eq!(&back, input, "the same string read back");
            }
            assert!(
                !out.chars()
                    .any(|c| c.is_control() || yaml_escape(c).is_some()),
                "nothing raw that YAML could refuse: {:?}",
                out
            );
        }
        assert_eq!(yq_opt(None), "null");
    }

    #[test]
    fn calendar_block_renders_attendees() {
        let mut doc = sample_doc();
        doc.calendar = Some(CalendarInfo {
            event_id: Some("evt_1".into()),
            title: Some("Weekly sync".into()),
            organiser: Some("Ed Biden <ed@example.com>".into()),
            attendees: vec![Attendee {
                name: Some("Ed Biden".into()),
                email: Some("ed@example.com".into()),
            }],
            conference_url: Some("https://meet.google.com/abc-defg-hij".into()),
            description: None,
        });
        let fm = front_matter(&doc, "meeting-summary", &sample_refs());
        assert!(fm.contains(
            "calendar:\n  event_id: \"evt_1\"\n  title: \"Weekly sync\"\n  organiser: \"Ed Biden <ed@example.com>\"\n  attendees:\n    - name: \"Ed Biden\"\n      email: \"ed@example.com\"\n  conference_url: \"https://meet.google.com/abc-defg-hij\"\n"
        ), "{}", fm);
    }

    #[test]
    fn missing_summary_writes_no_summary_file_and_is_marked_in_metadata() {
        let mut doc = sample_doc();
        doc.summary_markdown = None;
        doc.summary_status = SummaryStatus::Missing;
        doc.end = None;
        doc.duration_seconds = None;
        let refs = FileRefs {
            summary: None,
            transcript: Some("transcript.md".into()),
            audio: None,
            notes: None,
            outputs: Vec::new(), // FORK: F11
        };
        assert_eq!(summary_md(&doc, &refs), None);
        let fm = front_matter(&doc, "meeting-transcript", &refs);
        assert!(fm.contains("summary_status: missing\nsummary_file: null\n"));
        assert!(fm.contains("end: null\nduration_minutes: null\n"));
        let json = meeting_json(&doc, &refs);
        assert_eq!(json["summary_status"], "missing");
        assert!(json["summary_markdown"].is_null() && json["summary_file"].is_null());
    }

    #[test]
    fn meeting_json_has_front_matter_fields_segments_and_version() {
        let mut refs = sample_refs();
        refs.audio = Some("audio.mp4".into());
        let json = meeting_json(&sample_doc(), &refs);
        assert_eq!(json["export_version"], 1);
        assert_eq!(json["meeting_id"], "meeting-1234");
        assert_eq!(json["start"], "2026-12-03T14:05:00+00:00");
        assert_eq!(json["duration_minutes"], 47);
        assert_eq!(json["audio_file"], "audio.mp4");
        assert_eq!(json["summary_markdown"], "## Decisions\n- Ship on Friday");
        assert_eq!(json["segments"].as_array().unwrap().len(), 3);
        assert_eq!(
            json["segments"][0],
            serde_json::json!({"start_s": 192.4, "end_s": 199.0, "speaker": "Speaker", "text": "Hello  there,\nhow are you?"})
        );
        for key in [
            "title",
            "end",
            "source",
            "auto_recorded",
            "calendar",
            "template",
            "summary_model",
            "transcript_file",
            "language",
            "app_version",
            "updated",
        ] {
            assert!(json.get(key).is_some(), "missing {}", key);
        }
    }

    #[test]
    fn notes_file_has_front_matter_and_timed_lines() {
        let mut doc = sample_doc();
        let mut refs = sample_refs();
        assert_eq!(notes_md(&doc, &refs), None, "no notes, no file");
        doc.notes = Some(crate::fork::notes::Notes {
            markdown: "## Pricing\n- Ed owns page\nadded later".into(),
            line_times: vec![Some(192.0), Some(200.5), None],
        });
        refs.notes = Some("notes.md".into());
        let out = notes_md(&doc, &refs).unwrap();
        assert!(out.starts_with("---\ntype: meeting-notes\n"), "{}", out);
        assert!(out.contains("notes_file: \"notes.md\"\n"));
        assert!(out.ends_with(
            "---\n\n# Hustle Badger weekly sync\n\n## Pricing [00:03:12]\n- Ed owns page [00:03:20]\nadded later\n"
        ), "{}", out);
        let json = meeting_json(&doc, &refs);
        assert_eq!(json["notes_file"], "notes.md");
        assert_eq!(
            json["notes_markdown"],
            "## Pricing\n- Ed owns page\nadded later"
        );
        assert_eq!(
            json["notes_line_times"],
            serde_json::json!([192.0, 200.5, null])
        );
        doc.notes = None;
        let json = meeting_json(&doc, &sample_refs());
        assert!(json["notes_markdown"].is_null() && json["notes_file"].is_null());
    }

    fn with_items() -> MeetingDoc {
        use crate::fork::actions::model::test_support::{sample_action, sample_decision};
        let mut doc = sample_doc();
        let mut tricky = sample_action("meeting-1234", "", "model");
        tricky.id = "action-1".into();
        tricky.task = "- Say \"hi\": #1 \\ then\nnext line 🎉".into();
        tricky.owner = Some("O'Brien: \"Ed\"".into());
        tricky.due = Some("2026-12-11".into());
        tricky.due_text = Some("next Friday #soon".into());
        tricky.at_seconds = Some(754.9);
        tricky.status = "waiting".into();
        tricky.notes = Some("Chase: \"Ed\"".into());
        let mut mine = sample_action("meeting-1234", "Book the room", "manual");
        mine.id = "action-2".into();
        mine.owner = Some("Stuart".into());
        mine.owner_is_me = true;
        mine.done = true;
        mine.status = "done".into();
        let mut decision = sample_decision("meeting-1234", "Keep: the \"annual\" plan", "model");
        decision.id = "decision-1".into();
        decision.at_seconds = Some(1312.0);
        let mut undated = sample_decision("meeting-1234", "Hire Ana", "manual");
        undated.id = "decision-2".into();
        doc.actions = vec![tricky, mine];
        doc.decisions = vec![decision, undated];
        doc
    }

    #[test]
    fn summary_front_matter_lists_actions_and_decisions_as_valid_yaml() {
        let out = summary_md(&with_items(), &sample_refs()).unwrap();
        let expected = r#"updated: 2026-12-03T15:01:00+00:00
actions:
  - id: "action-1"
    task: "- Say \"hi\": #1 \\ then\nnext line 🎉"
    owner: "O'Brien: \"Ed\""
    owner_is_me: false
    due: "2026-12-11"
    due_text: "next Friday #soon"
    at: 754
    done: false
    status: "waiting"
    notes: "Chase: \"Ed\""
  - id: "action-2"
    task: "Book the room"
    owner: "Stuart"
    owner_is_me: true
    due: null
    due_text: null
    at: null
    done: true
    status: "done"
    notes: null
decisions:
  - id: "decision-1"
    decision: "Keep: the \"annual\" plan"
    at: 1312
  - id: "decision-2"
    decision: "Hire Ana"
    at: null
---
"#;
        assert!(out.contains(expected), "{}", out);
        // Every quoted value is a JSON string, which YAML reads the same way.
        for line in out.lines().filter(|l| l.contains(": \"")) {
            let value = line.splitn(2, ": ").nth(1).unwrap();
            let parsed: String = serde_json::from_str(value).unwrap();
            assert!(!parsed.is_empty() || value == "\"\"", "{}", line);
        }
    }

    #[test]
    fn very_long_item_text_stays_on_one_line() {
        let mut doc = with_items();
        let task = format!("{} \"end\"", "word ".repeat(98).trim_end());
        doc.actions[0].task = task.clone();
        doc.decisions[0].decision = "d: ".repeat(333);
        let out = summary_md(&doc, &sample_refs()).unwrap();
        let line = out
            .lines()
            .find(|l| l.starts_with("    task: \"word"))
            .unwrap();
        assert_eq!(
            line,
            format!("    task: {}", serde_json::to_string(&task).unwrap())
        );
        let line = out
            .lines()
            .find(|l| l.starts_with("    decision: \"d:"))
            .unwrap();
        assert_eq!(line.chars().count(), "    decision: ".len() + 999 + 2);
    }

    #[test]
    fn only_the_summary_front_matter_has_actions() {
        let doc = with_items();
        for kind in ["meeting-transcript", "meeting-notes"] {
            let fm = front_matter(&doc, kind, &sample_refs());
            assert!(
                !fm.contains("actions") && !fm.contains("decisions"),
                "{}",
                fm
            );
        }
    }

    #[test]
    fn meeting_json_lists_actions_and_decisions_with_the_same_keys() {
        let json = meeting_json(&with_items(), &sample_refs());
        assert_eq!(
            json["actions"][0],
            serde_json::json!({
                "id": "action-1",
                "task": "- Say \"hi\": #1 \\ then\nnext line 🎉",
                "owner": "O'Brien: \"Ed\"",
                "owner_is_me": false,
                "due": "2026-12-11",
                "due_text": "next Friday #soon",
                "at": 754,
                "done": false,
                "status": "waiting",
                "notes": "Chase: \"Ed\""
            })
        );
        assert!(json["actions"][1]["due"].is_null() && json["actions"][1]["at"].is_null());
        assert_eq!(json["actions"][1]["done"], true);
        assert_eq!(
            json["decisions"],
            serde_json::json!([
                {"id": "decision-1", "decision": "Keep: the \"annual\" plan", "at": 1312},
                {"id": "decision-2", "decision": "Hire Ana", "at": null}
            ])
        );
        let empty = meeting_json(&sample_doc(), &sample_refs());
        assert_eq!(empty["actions"], serde_json::json!([]));
        assert_eq!(empty["decisions"], serde_json::json!([]));
    }

    // FORK: F11
    fn sample_output() -> OutputDoc {
        OutputDoc {
            name: "Follow-up email".into(),
            markdown: "Subject: Next steps\n\nHi Ed,\n".into(),
            model: Some("ollama:llama3.1".into()),
            updated: time("2026-12-03T15:30:00+00:00"),
        }
    }

    #[test]
    fn output_file_has_front_matter_with_action_and_model() {
        let doc = sample_doc();
        let refs = FileRefs {
            summary: Some("../summary.md".into()),
            transcript: Some("../transcript.md".into()),
            audio: None,
            notes: None,
            outputs: vec![Some("Follow-up email.md".into())],
        };
        let out = output_md(&doc, &sample_output(), &refs);
        assert!(
            out.starts_with("---\ntype: meeting-output\nmeeting_id: \"meeting-1234\"\n"),
            "{}",
            out
        );
        assert!(out.contains("summary_file: \"../summary.md\"\n"), "{}", out);
        assert!(out.ends_with(
            "updated: 2026-12-03T15:01:00+00:00\naction: \"Follow-up email\"\noutput_model: \"ollama:llama3.1\"\n---\n\n# Follow-up email\n\nSubject: Next steps\n\nHi Ed,\n"
        ), "{}", out);
        assert_eq!(out.matches("---\n").count(), 2, "one front matter block");
        let mut no_model = sample_output();
        no_model.model = None;
        no_model.name = "Q4 \"plan\" review".into();
        let out = output_md(&doc, &no_model, &refs);
        assert!(
            out.contains("action: \"Q4 \\\"plan\\\" review\"\noutput_model: null\n"),
            "{}",
            out
        );
    }

    #[test]
    fn meeting_json_lists_outputs_and_an_empty_list_when_none() {
        let mut doc = sample_doc();
        let json = meeting_json(&doc, &sample_refs());
        assert_eq!(json["outputs"], serde_json::json!([]));
        doc.outputs = vec![
            sample_output(),
            OutputDoc {
                name: "Slack update".into(),
                model: None,
                ..sample_output()
            },
        ];
        let mut refs = sample_refs();
        refs.outputs = vec![Some("../outputs/Follow-up email.md".into()), None];
        let json = meeting_json(&doc, &refs);
        assert_eq!(
            json["outputs"],
            serde_json::json!([
                {"name": "Follow-up email", "file": "../outputs/Follow-up email.md", "model": "ollama:llama3.1", "updated": "2026-12-03T15:30:00+00:00"},
                {"name": "Slack update", "file": null, "model": null, "updated": "2026-12-03T15:30:00+00:00"}
            ])
        );
    }

    #[test]
    fn clock_formats_and_handles_bad_values() {
        assert_eq!(clock(Some(0.0)), "00:00:00");
        assert_eq!(clock(Some(59.99)), "00:00:59");
        assert_eq!(clock(Some(36000.0)), "10:00:00");
        assert_eq!(clock(None), "--:--:--");
        assert_eq!(clock(Some(-1.0)), "--:--:--");
        assert_eq!(clock(Some(f64::NAN)), "--:--:--");
    }
}
