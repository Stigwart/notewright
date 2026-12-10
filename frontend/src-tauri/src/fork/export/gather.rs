//! FORK: collects everything about one meeting that an export needs, from the
//! database and from the recording folder's `metadata.json`.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, FixedOffset, Local, Utc};
use serde_json::Value;
use sqlx::SqlitePool;

use super::document::{MeetingDoc, Segment, SummaryStatus};
use super::store::{self, Facts, Meta};
use super::summary_md;

/// transcript, audio_start_time, audio_end_time, speaker, voice
type SegmentRow = (
    String,
    Option<f64>,
    Option<f64>,
    Option<String>,
    Option<i64>,
);

/// What upstream writes into `<recording folder>/metadata.json`.
#[derive(Debug, Default, Clone, PartialEq)]
struct RecordingInfo {
    started: Option<DateTime<Utc>>,
    completed: Option<DateTime<Utc>>,
    duration_seconds: Option<f64>,
    imported: bool,
    language: Option<String>,
    audio_file: Option<String>,
}

fn parse_time(value: Option<&Value>) -> Option<DateTime<Utc>> {
    value
        .and_then(Value::as_str)
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|t| t.with_timezone(&Utc))
}

fn read_recording_info(folder: &Path) -> RecordingInfo {
    let Ok(text) = std::fs::read_to_string(folder.join("metadata.json")) else {
        return RecordingInfo::default();
    };
    let Ok(json) = serde_json::from_str::<Value>(&text) else {
        return RecordingInfo::default();
    };
    let text_field = |key: &str| {
        json.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    RecordingInfo {
        started: parse_time(json.get("created_at")),
        completed: parse_time(json.get("completed_at")),
        duration_seconds: json
            .get("duration_seconds")
            .and_then(Value::as_f64)
            .filter(|d| d.is_finite() && *d > 0.0),
        imported: json.get("source").and_then(Value::as_str) == Some("import"),
        language: text_field("summary_language")
            .or_else(|| text_field("detected_summary_language")),
        audio_file: text_field("audio_file"),
    }
}

/// The app's own audio file for a meeting: the one named in `metadata.json`,
/// otherwise any `audio.*` in the recording folder.
fn find_audio(folder: &Path, named: Option<&str>) -> Option<PathBuf> {
    if let Some(name) = named {
        let path = folder.join(name);
        if path.is_file() {
            return Some(path);
        }
    }
    let mut candidates: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.file_stem().map(|s| s == "audio").unwrap_or(false))
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}

fn local(t: DateTime<Utc>) -> DateTime<FixedOffset> {
    t.with_timezone(&Local).fixed_offset()
}

/// Builds the export document for a meeting, or `None` if the meeting does not
/// exist. Also stores newly discovered facts (start/end time, template...) so
/// later exports stay stable even if the recording folder is removed.
pub async fn load(
    pool: &SqlitePool,
    meeting_id: &str,
) -> Result<Option<(MeetingDoc, Meta)>, String> {
    let meeting: Option<(String, String, Option<String>)> =
        sqlx::query_as("SELECT title, created_at, folder_path FROM meetings WHERE id = ?")
            .bind(meeting_id)
            .fetch_optional(pool)
            .await
            .map_err(|e| format!("Could not read meeting: {}", e))?;
    let Some((title, created_at, folder_path)) = meeting else {
        return Ok(None);
    };
    let saved_at = parse_db_time(&created_at).unwrap_or_else(Utc::now);

    let rows: Vec<SegmentRow> = sqlx::query_as(
        "SELECT transcript, audio_start_time, audio_end_time, speaker, voice FROM transcripts
         WHERE meeting_id = ? ORDER BY (audio_start_time IS NULL), audio_start_time, rowid",
    )
    .bind(meeting_id)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Could not read transcript: {}", e))?;
    // CT-13: a separated speaker is "Speaker N" or the name I gave it.
    let names = crate::fork::voices::store::names(pool, meeting_id)
        .await
        .map_err(|e| format!("Could not read speaker names: {}", e))?;
    let segments: Vec<Segment> = rows
        .into_iter()
        .map(|(text, start_s, end_s, speaker, voice)| Segment {
            start_s,
            end_s,
            speaker: crate::fork::voices::label(speaker.as_deref(), voice, &names),
            text,
        })
        .collect();
    let transcript_length = segments
        .iter()
        .filter_map(|s| s.end_s.or(s.start_s))
        .fold(None, |max: Option<f64>, v| {
            Some(max.map_or(v, |m| m.max(v)))
        });

    let summary: Option<(String, Option<String>)> =
        sqlx::query_as("SELECT status, result FROM summary_processes WHERE meeting_id = ?")
            .bind(meeting_id)
            .fetch_optional(pool)
            .await
            .map_err(|e| format!("Could not read summary: {}", e))?;
    let result_json = summary
        .as_ref()
        .and_then(|(_, result)| result.as_deref())
        .and_then(|r| serde_json::from_str::<Value>(r).ok());
    let summary_markdown = result_json.as_ref().and_then(summary_md::extract);
    let summary_status = if summary_markdown.is_some() {
        SummaryStatus::Generated
    } else {
        match summary
            .as_ref()
            .map(|(status, _)| status.to_lowercase())
            .as_deref()
        {
            Some("pending") | Some("processing") => SummaryStatus::Pending,
            Some("failed") | Some("error") => SummaryStatus::Failed,
            _ => SummaryStatus::Missing,
        }
    };

    let model: Option<(String, String)> =
        sqlx::query_as("SELECT model, model_name FROM transcript_chunks WHERE meeting_id = ?")
            .bind(meeting_id)
            .fetch_optional(pool)
            .await
            .map_err(|e| format!("Could not read summary model: {}", e))?;

    let folder = folder_path.as_deref().map(Path::new).filter(|p| p.is_dir());
    let recording = folder.map(read_recording_info).unwrap_or_default();
    let existing = store::get(pool, meeting_id)
        .await
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let stored_time =
        |s: &Option<String>| parse_time(s.as_ref().map(|s| Value::String(s.clone())).as_ref());

    // Times: what we already stored wins, then the recording's own metadata,
    // then an estimate from when the meeting was saved.
    let duration = existing
        .duration_seconds
        .or(recording.duration_seconds)
        .or(transcript_length);
    let start = stored_time(&existing.started_at)
        .or(recording.started)
        .unwrap_or_else(|| {
            if recording.imported {
                saved_at
            } else {
                // The row is saved just after the recording ends.
                saved_at - Duration::milliseconds((duration.unwrap_or(0.0) * 1000.0) as i64)
            }
        });
    let end = stored_time(&existing.ended_at)
        .or(recording.completed)
        .or_else(|| duration.map(|d| start + Duration::milliseconds((d * 1000.0) as i64)));

    let source = existing.source.clone().unwrap_or_else(|| {
        if recording.imported {
            "import"
        } else {
            "manual"
        }
        .to_string()
    });
    let template = result_json
        .as_ref()
        .and_then(summary_md::template_id)
        .or_else(|| existing.template_id.clone());
    let summary_model = model
        .map(|(provider, name)| format!("{}:{}", provider, name))
        .or_else(|| existing.summary_model.clone());
    let language = recording
        .language
        .clone()
        .or_else(|| existing.language.clone());

    let facts = Facts {
        source: Some(source.clone()),
        auto_recorded: None,
        started_at: Some(start.to_rfc3339()),
        ended_at: end.map(|e| e.to_rfc3339()),
        duration_seconds: duration,
        template_id: template.clone(),
        summary_model: summary_model.clone(),
        language: language.clone(),
    };
    store::set_facts(pool, meeting_id, &facts)
        .await
        .map_err(|e| e.to_string())?;
    let meta = store::get(pool, meeting_id)
        .await
        .map_err(|e| e.to_string())?
        .unwrap_or_default();

    let doc = MeetingDoc {
        meeting_id: meeting_id.to_string(),
        title,
        start: local(start),
        end: end.map(local),
        duration_seconds: duration,
        source,
        auto_recorded: meta.auto_recorded,
        calendar: calendar_info(pool, meeting_id).await,
        template,
        summary_model,
        language,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        updated: local(Utc::now()),
        summary_status,
        summary_markdown,
        segments,
        audio_source: folder.and_then(|f| find_audio(f, recording.audio_file.as_deref())),
        recording_dir: folder.map(Path::to_path_buf),
        // F9: my notes, if I wrote any.
        notes: crate::fork::notes::store::get(pool, meeting_id)
            .await
            .map_err(|e| format!("Could not read notes: {}", e))?
            .filter(|n| !n.is_blank()),
        // F10: actions and decisions, without the ones I deleted.
        actions: crate::fork::actions::store::actions(pool, meeting_id)
            .await
            .map_err(|e| format!("Could not read actions: {}", e))?,
        decisions: crate::fork::actions::store::decisions(pool, meeting_id)
            .await
            .map_err(|e| format!("Could not read decisions: {}", e))?,
        outputs: outputs(pool, meeting_id).await?, // FORK: F11
    };
    Ok(Some((doc, meta)))
}

/// FORK: F11 - the quick-action results saved to the meeting.
async fn outputs(
    pool: &SqlitePool,
    meeting_id: &str,
) -> Result<Vec<super::document::OutputDoc>, String> {
    let saved = crate::fork::quick_actions::store::outputs(pool, meeting_id)
        .await
        .map_err(|e| format!("Could not read saved quick-action results: {}", e))?;
    Ok(saved
        .into_iter()
        .map(|o| super::document::OutputDoc {
            updated: parse_db_time(&o.updated_at)
                .map(local)
                .unwrap_or_else(|| local(Utc::now())),
            name: o.name,
            markdown: o.markdown,
            model: o.model,
        })
        .collect())
}

/// The calendar event matched to the meeting (F3), if any.
async fn calendar_info(
    pool: &SqlitePool,
    meeting_id: &str,
) -> Option<super::document::CalendarInfo> {
    let event = crate::fork::calendar::store::get(pool, meeting_id)
        .await
        .ok()??
        .event?;
    Some(super::document::CalendarInfo {
        event_id: Some(event.id.clone()),
        title: Some(event.title.clone()),
        organiser: event.organiser.as_ref().map(|p| p.display()),
        attendees: event
            .attendees
            .iter()
            .map(|p| super::document::Attendee {
                name: p.name.clone(),
                email: p.email.clone(),
            })
            .collect(),
        conference_url: event.conference_url().map(str::to_string),
        description: event.trimmed_description(),
    })
}

/// Upstream writes RFC 3339 in most places but a naive `YYYY-MM-DD HH:MM:SS`
/// (UTC) in a few; accept both.
pub(crate) fn parse_db_time(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .map(|t| t.with_timezone(&Utc))
        .ok()
        .or_else(|| {
            chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f")
                .ok()
                .map(|n| n.and_utc())
        })
}

#[cfg(test)]
mod tests {
    use super::super::store::test_support::*;
    use super::*;

    fn utc(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    #[tokio::test]
    async fn separated_speakers_are_exported_by_number_or_name() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Call", "2026-12-10T14:00:00+00:00", None).await;
        insert_segment(&pool, "m1", 1, "First.", Some(0.0), Some(2.0)).await;
        insert_segment(&pool, "m1", 2, "Second.", Some(3.0), Some(5.0)).await;
        insert_segment(&pool, "m1", 3, "Third.", Some(6.0), Some(8.0)).await;
        sqlx::query("UPDATE transcripts SET speaker = 'system' WHERE meeting_id = 'm1'")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE transcripts SET voice = 1 WHERE transcript = 'First.'")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE transcripts SET voice = 2 WHERE transcript = 'Second.'")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO fork_speaker_names (meeting_id, voice, name) VALUES ('m1', 2, 'Priya')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let (doc, _) = load(&pool, "m1").await.unwrap().unwrap();
        let speakers: Vec<&str> = doc.segments.iter().map(|s| s.speaker.as_str()).collect();
        assert_eq!(speakers, ["Speaker 1", "Priya", "Them"]);
        // And that is what the summary is written from.
        let text = crate::fork::autosummary::transcript_text(&doc);
        assert!(text.contains("Speaker 1: First."), "{}", text);
        assert!(text.contains("Priya: Second."), "{}", text);
        assert!(text.contains("Other speaker: Third."), "{}", text);
    }

    #[tokio::test]
    async fn unknown_meeting_gives_none() {
        let pool = pool().await;
        assert_eq!(load(&pool, "nope").await.unwrap(), None);
    }

    #[tokio::test]
    async fn recording_metadata_supplies_real_times_language_and_audio() {
        let pool = pool().await;
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("metadata.json"),
            r#"{"created_at":"2026-12-03T16:24:27.813991+00:00","completed_at":"2026-12-03T16:25:36.650017+00:00",
                "duration_seconds":66.1,"audio_file":"audio.mp4","detected_summary_language":"en","status":"completed"}"#,
        )
        .unwrap();
        std::fs::write(dir.path().join("audio.mp4"), b"a").unwrap();
        // Saved to the DB 5 seconds after the recording ended.
        insert_meeting(
            &pool,
            "m1",
            "Weekly sync",
            "2026-12-03T16:25:41.159901+00:00",
            Some(&dir.path().to_string_lossy()),
        )
        .await;
        insert_segment(&pool, "m1", 2, "second", Some(10.0), Some(12.5)).await;
        insert_segment(&pool, "m1", 1, "first", Some(0.0), Some(2.0)).await;
        insert_segment(&pool, "m1", 3, "no time", None, None).await;
        insert_summary(
            &pool,
            "m1",
            "completed",
            Some(r#"{"markdown":"All good","english_cache":{"source":{"template_id":"standard_meeting"}}}"#),
        )
        .await;
        sqlx::query("INSERT INTO transcript_chunks (meeting_id, transcript_text, model, model_name, created_at) VALUES ('m1','t','builtin-ai','qwen3.5:4b','x')")
            .execute(&pool)
            .await
            .unwrap();

        let (doc, meta) = load(&pool, "m1").await.unwrap().unwrap();

        assert_eq!(doc.start, utc("2026-12-03T16:24:27.813991+00:00"));
        assert_eq!(doc.end.unwrap(), utc("2026-12-03T16:25:36.650017+00:00"));
        assert_eq!(doc.duration_minutes(), Some(1));
        assert_eq!(doc.source, "manual");
        assert_eq!(doc.language.as_deref(), Some("en"));
        assert_eq!(doc.template.as_deref(), Some("standard_meeting"));
        assert_eq!(doc.summary_model.as_deref(), Some("builtin-ai:qwen3.5:4b"));
        assert_eq!(doc.summary_status, SummaryStatus::Generated);
        assert_eq!(doc.summary_markdown.as_deref(), Some("All good"));
        assert_eq!(doc.audio_source, Some(dir.path().join("audio.mp4")));
        let texts: Vec<&str> = doc.segments.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(
            texts,
            vec!["first", "second", "no time"],
            "ordered by time, untimed last"
        );
        assert!(doc.segments.iter().all(|s| s.speaker == "Speaker"));
        assert_eq!(meta.template_id.as_deref(), Some("standard_meeting"));
    }

    #[tokio::test]
    async fn facts_survive_a_summary_edit_and_a_deleted_recording_folder() {
        let pool = pool().await;
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("metadata.json"),
            r#"{"created_at":"2026-12-03T16:24:27+00:00","completed_at":"2026-12-03T16:25:36+00:00","duration_seconds":69.0}"#,
        )
        .unwrap();
        insert_meeting(
            &pool,
            "m1",
            "Weekly sync",
            "2026-12-03T16:25:41+00:00",
            Some(&dir.path().to_string_lossy()),
        )
        .await;
        insert_summary(
            &pool,
            "m1",
            "completed",
            Some(r#"{"markdown":"v1","english_cache":{"source":{"template_id":"one_on_one"}}}"#),
        )
        .await;
        load(&pool, "m1").await.unwrap().unwrap();

        // The user edits the summary (upstream drops english_cache) and the recording folder goes away.
        insert_summary(&pool, "m1", "completed", Some(r#"{"summary_json":[{"type":"paragraph","content":[{"type":"text","text":"edited","styles":{}}]}]}"#)).await;
        drop(dir);

        let (doc, _) = load(&pool, "m1").await.unwrap().unwrap();
        assert_eq!(doc.template.as_deref(), Some("one_on_one"));
        assert_eq!(doc.start, utc("2026-12-03T16:24:27+00:00"));
        assert_eq!(doc.end.unwrap(), utc("2026-12-03T16:25:36+00:00"));
        assert_eq!(doc.summary_markdown.as_deref(), Some("edited"));
        assert_eq!(doc.audio_source, None);
    }

    #[tokio::test]
    async fn without_recording_metadata_times_are_estimated_from_the_transcript() {
        let pool = pool().await;
        insert_meeting(
            &pool,
            "m1",
            "Old meeting",
            "2026-12-03T16:30:00+00:00",
            None,
        )
        .await;
        insert_segment(&pool, "m1", 1, "hello", Some(0.0), Some(600.0)).await;

        let (doc, _) = load(&pool, "m1").await.unwrap().unwrap();

        assert_eq!(doc.start, utc("2026-12-03T16:20:00+00:00"));
        assert_eq!(doc.end.unwrap(), utc("2026-12-03T16:30:00+00:00"));
        assert_eq!(doc.duration_minutes(), Some(10));
        assert_eq!(doc.summary_status, SummaryStatus::Missing);
        assert_eq!(doc.summary_markdown, None);
        assert_eq!(
            (doc.template, doc.summary_model, doc.language),
            (None, None, None)
        );
    }

    #[tokio::test]
    async fn imported_audio_is_marked_as_import_and_keeps_its_extension() {
        let pool = pool().await;
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("metadata.json"),
            r#"{"created_at":"2026-12-03T10:00:00+00:00","completed_at":"2026-12-03T10:00:00+00:00","duration_seconds":120.0,"source":"import","audio_file":"audio.m4a"}"#,
        )
        .unwrap();
        std::fs::write(dir.path().join("audio.m4a"), b"a").unwrap();
        insert_meeting(
            &pool,
            "m1",
            "Imported",
            "2026-12-03T10:00:01+00:00",
            Some(&dir.path().to_string_lossy()),
        )
        .await;

        let (doc, meta) = load(&pool, "m1").await.unwrap().unwrap();

        assert_eq!(doc.source, "import");
        assert_eq!(meta.source.as_deref(), Some("import"));
        assert_eq!(doc.audio_source, Some(dir.path().join("audio.m4a")));
        assert_eq!(doc.duration_minutes(), Some(2));
    }

    #[tokio::test]
    async fn pending_and_failed_summaries_are_reported() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "A", "2026-12-03T10:00:00+00:00", None).await;
        insert_summary(&pool, "m1", "PENDING", None).await;
        assert_eq!(
            load(&pool, "m1").await.unwrap().unwrap().0.summary_status,
            SummaryStatus::Pending
        );
        insert_summary(&pool, "m1", "failed", None).await;
        assert_eq!(
            load(&pool, "m1").await.unwrap().unwrap().0.summary_status,
            SummaryStatus::Failed
        );
    }

    #[tokio::test]
    async fn actions_and_decisions_are_loaded_without_deleted_ones() {
        use crate::fork::actions::model::test_support::{sample_action, sample_decision};
        use crate::fork::actions::model::{ORIGIN_MANUAL, ORIGIN_MODEL};
        use crate::fork::actions::store as actions;
        let pool = pool().await;
        insert_meeting(&pool, "m1", "A", "2026-12-03T10:00:00+00:00", None).await;
        let kept = actions::insert_action(&pool, &sample_action("m1", "Kept", ORIGIN_MANUAL))
            .await
            .unwrap();
        let gone = actions::insert_action(&pool, &sample_action("m1", "Gone", ORIGIN_MODEL))
            .await
            .unwrap();
        // A row deleted by hand in a version before AM-1.
        sqlx::query("UPDATE fork_actions SET deleted = 1 WHERE id = ?")
            .bind(&gone.id)
            .execute(&pool)
            .await
            .unwrap();
        let decision =
            actions::insert_decision(&pool, &sample_decision("m1", "Ship it", ORIGIN_MODEL))
                .await
                .unwrap();
        let (doc, _) = load(&pool, "m1").await.unwrap().unwrap();
        assert_eq!(doc.actions, vec![kept]);
        assert_eq!(doc.decisions, vec![decision]);
    }

    // FORK: F11
    #[tokio::test]
    async fn saved_quick_action_results_are_loaded_by_name() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "A", "2026-12-03T10:00:00+00:00", None).await;
        assert!(load(&pool, "m1")
            .await
            .unwrap()
            .unwrap()
            .0
            .outputs
            .is_empty());
        for (name, text) in [
            ("Slack update", "- one"),
            ("Follow-up email", "Subject: Hi"),
        ] {
            crate::fork::quick_actions::store::save_output(
                &pool,
                "m1",
                &crate::fork::quick_actions::store::NewOutput {
                    action_id: "builtin-x",
                    name,
                    markdown: text,
                    model: Some("ollama:llama3.1"),
                },
            )
            .await
            .unwrap();
        }
        let (doc, _) = load(&pool, "m1").await.unwrap().unwrap();
        let names: Vec<&str> = doc.outputs.iter().map(|o| o.name.as_str()).collect();
        assert_eq!(names, vec!["Follow-up email", "Slack update"]);
        assert_eq!(doc.outputs[0].markdown, "Subject: Hi");
        assert_eq!(doc.outputs[0].model.as_deref(), Some("ollama:llama3.1"));
    }

    #[test]
    fn database_times_parse_in_both_upstream_formats() {
        assert_eq!(
            parse_db_time("2026-12-03T16:25:41.159901+00:00"),
            Some(utc("2026-12-03T16:25:41.159901+00:00"))
        );
        assert_eq!(
            parse_db_time("2026-12-03 16:25:41.5"),
            Some(utc("2026-12-03T16:25:41.5+00:00"))
        );
        assert_eq!(parse_db_time("nonsense"), None);
    }
}
