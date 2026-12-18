//! FORK: redesign phase 2 - one read-only row per recorded meeting for Today,
//! All meetings and the meeting page heading: when it started, how long it
//! ran, who was there, the first line of its summary, its action counts and
//! where its transcript and summary have got to. One query whatever the
//! number of meetings. Meeting text is private: nothing here logs it.

use serde::Serialize;
use serde_json::Value;
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager, Runtime};

use crate::fork::calendar::model::Event;
use crate::fork::calendar::service as calendar;
use crate::fork::calendar::store::STATUS_MATCHED;
use crate::fork::export::gather::parse_db_time;
use crate::fork::export::summary_md;
use crate::fork::templates::preview;
use crate::fork::upcoming::history::{first_line, others, person_key, Me};
use crate::state::AppState;

const NOT_LOADED: &str = "Your meetings could not be loaded.";

pub(crate) const LIST_SQL: &str =
    "SELECT m.id, m.title, m.created_at, mm.started_at, mm.duration_seconds, mm.source,
            mm.template_id, mm.summary_model, c.event_json, sp.status, sp.error, sp.result,
            ft.status,
            (SELECT COUNT(*) FROM fork_actions a WHERE a.meeting_id = m.id AND a.deleted = 0),
            (SELECT COUNT(*) FROM fork_actions a WHERE a.meeting_id = m.id AND a.deleted = 0 AND a.done = 0)
     FROM meetings m
     LEFT JOIN fork_meeting_meta mm ON mm.meeting_id = m.id
     LEFT JOIN fork_meeting_calendar c ON c.meeting_id = m.id AND c.status = ?
     LEFT JOIN summary_processes sp ON sp.meeting_id = m.id
     LEFT JOIN fork_final_transcript ft ON ft.meeting_id = m.id
     ORDER BY COALESCE(mm.started_at, m.created_at) DESC";

#[derive(sqlx::FromRow)]
struct Row(
    String,
    String,
    String,
    Option<String>,
    Option<f64>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    i64,
);

/// Someone else who was invited: a name to show and the key of their page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ListedPerson {
    pub key: String,
    pub name: String,
}

/// Where a meeting's transcript and summary have got to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// The final transcript is still being written.
    Transcribing,
    Summarising,
    /// The summary failed (the reason is in `error`).
    Failed,
    Done,
    /// No summary has been asked for.
    NoSummary,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ListedMeeting {
    pub id: String,
    /// As stored, with its `ddmmyy hh:mm` prefix.
    pub title: String,
    /// RFC 3339, UTC.
    pub started_at: String,
    pub duration_seconds: Option<f64>,
    pub source: Option<String>,
    pub template_id: Option<String>,
    pub summary_model: Option<String>,
    /// The other people invited, when a calendar event is matched.
    pub people: Vec<ListedPerson>,
    /// RD-17: the key of its recurring series (`fork_series.key`), when the
    /// matched event is part of one.
    pub series_id: Option<String>,
    pub first_line: Option<String>,
    pub actions_total: i64,
    pub actions_open: i64,
    pub stage: Stage,
    pub error: Option<String>,
}

fn shown_name(person: &crate::fork::calendar::model::Person) -> Option<String> {
    let name = person.name.as_deref().map(str::trim).unwrap_or("");
    if !name.is_empty() {
        return Some(name.to_string());
    }
    let email = person.email.as_deref().map(str::trim).unwrap_or("");
    let local = email.split('@').next().unwrap_or("");
    (!local.is_empty()).then(|| local.to_string())
}

fn stage(summary: Option<&str>, has_summary: bool, final_transcript: Option<&str>) -> Stage {
    match summary {
        Some("pending") | Some("processing") => return Stage::Summarising,
        Some("failed") | Some("error") => return Stage::Failed,
        _ => {}
    }
    if has_summary {
        return Stage::Done;
    }
    match final_transcript {
        Some("waiting") | Some("running") => Stage::Transcribing,
        _ => Stage::NoSummary,
    }
}

fn listed(row: Row, me: &Me) -> Option<ListedMeeting> {
    let Row(
        id,
        title,
        created_at,
        started_at,
        duration_seconds,
        source,
        template_id,
        summary_model,
        event_json,
        summary_status,
        summary_error,
        result,
        final_status,
        actions_total,
        actions_open,
    ) = row;
    if preview::is_preview(&id) {
        return None;
    }
    let started = started_at
        .as_deref()
        .and_then(parse_db_time)
        .or_else(|| parse_db_time(&created_at))?;
    let event: Option<Event> = event_json.and_then(|json| serde_json::from_str(&json).ok());
    let people = event
        .as_ref()
        .map(|event| {
            others(event, me)
                .into_iter()
                .filter_map(|p| {
                    Some(ListedPerson {
                        key: person_key(p)?,
                        name: shown_name(p)?,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let markdown = result
        .as_deref()
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .and_then(|json| summary_md::extract(&json));
    let stage = stage(
        summary_status.as_deref(),
        markdown.is_some(),
        final_status.as_deref(),
    );
    Some(ListedMeeting {
        id,
        title,
        started_at: started.to_rfc3339(),
        duration_seconds: duration_seconds.filter(|d| *d > 0.0),
        source,
        template_id,
        summary_model,
        people,
        series_id: event.as_ref().and_then(crate::fork::series::key_of),
        first_line: markdown.as_deref().and_then(first_line),
        actions_total,
        actions_open,
        stage,
        error: (stage == Stage::Failed).then_some(summary_error).flatten(),
    })
}

/// Every recorded meeting, newest first. `accounts` are my calendar
/// addresses, so I am left out of each meeting's people.
pub async fn list(
    pool: &SqlitePool,
    accounts: &[String],
) -> Result<Vec<ListedMeeting>, sqlx::Error> {
    let me = Me::new(accounts);
    let rows: Vec<Row> = sqlx::query_as(LIST_SQL)
        .bind(STATUS_MATCHED)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| listed(row, &me))
        .collect())
}

/// Every recorded meeting with the facts the lists show, newest first.
#[tauri::command]
pub async fn fork_meetings_list<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Vec<ListedMeeting>, String> {
    let pool = app
        .try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
        .ok_or_else(|| "The database is not ready yet.".to_string())?;
    let accounts: Vec<String> = calendar::accounts(&app)
        .into_iter()
        .map(|account| account.email)
        .collect();
    list(&pool, &accounts).await.map_err(|e| {
        log::error!("Meetings list: could not read: {}", e);
        NOT_LOADED.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork::calendar::store::{self as calendar_store, Row as CalendarRow};
    use crate::fork::export::store::test_support::{insert_meeting, insert_summary, pool};
    use crate::fork::upcoming::history::test_support::{at, event, person};

    async fn action(pool: &SqlitePool, id: &str, meeting: &str, done: bool, deleted: bool) {
        sqlx::query(
            "INSERT INTO fork_actions (id, meeting_id, task, owner_is_me, done, origin, edited, deleted, position, created_at, updated_at)
             VALUES (?, ?, 'Do it', 1, ?, 'summary', 0, ?, 0, '2026-12-01T10:00:00+00:00', '2026-12-01T10:00:00+00:00')",
        )
        .bind(id)
        .bind(meeting)
        .bind(done)
        .bind(deleted)
        .execute(pool)
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn rows_carry_people_counts_first_line_and_stage() {
        let pool = pool().await;
        insert_meeting(
            &pool,
            "m-old",
            "011226 10:00 Old",
            "2026-12-01T10:30:00+00:00",
            None,
        )
        .await;
        insert_meeting(
            &pool,
            "m-new",
            "021226 09:00 New",
            "2026-12-02T09:40:00+00:00",
            None,
        )
        .await;
        sqlx::query(
            "INSERT INTO fork_meeting_meta (meeting_id, started_at, duration_seconds, source, created_at, updated_at)
             VALUES ('m-new', '2026-12-02T09:00:00+00:00', 1920.0, 'zoom', 'x', 'x')",
        )
        .execute(&pool)
        .await
        .unwrap();
        insert_summary(
            &pool,
            "m-new",
            "completed",
            Some(r###"{"markdown":"## Summary\n\nWe agreed **the plan**."}"###),
        )
        .await;
        insert_summary(&pool, "m-old", "failed", None).await;
        action(&pool, "a1", "m-new", false, false).await;
        action(&pool, "a2", "m-new", true, false).await;
        action(&pool, "a3", "m-new", false, true).await;
        let mut matched = event(
            "e1",
            "New",
            at(2, 9),
            &[
                person(Some("Ed Example"), Some("ed@client.example")),
                person(Some("Me"), Some("me@mine.example")),
                person(None, Some("fay@client.example")),
            ],
        );
        matched.recurring_event_id = Some("series-1".into());
        calendar_store::save(
            &pool,
            "m-new",
            &CalendarRow {
                status: STATUS_MATCHED.into(),
                matched_by: Some("overlap".into()),
                event: Some(matched),
                meet_code: None,
                applied_title: None,
            },
        )
        .await
        .unwrap();

        let rows = list(&pool, &["me@mine.example".to_string()]).await.unwrap();
        assert_eq!(
            rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ["m-new", "m-old"]
        );
        let new = &rows[0];
        assert_eq!(new.duration_seconds, Some(1920.0));
        assert_eq!(new.first_line.as_deref(), Some("We agreed the plan."));
        assert_eq!((new.actions_total, new.actions_open), (2, 1));
        assert_eq!(new.stage, Stage::Done);
        assert_eq!(new.series_id.as_deref(), Some("me@acme.com|series-1"));
        assert_eq!(
            new.people
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["Ed Example", "fay"]
        );
        assert_eq!(rows[1].stage, Stage::Failed);
        assert!(rows[1].people.is_empty());
    }

    #[test]
    fn stages() {
        assert_eq!(stage(Some("processing"), true, None), Stage::Summarising);
        assert_eq!(stage(Some("error"), false, None), Stage::Failed);
        assert_eq!(stage(Some("completed"), true, Some("done")), Stage::Done);
        assert_eq!(stage(None, false, Some("running")), Stage::Transcribing);
        assert_eq!(
            stage(Some("cancelled"), false, Some("done")),
            Stage::NoSummary
        );
    }
}
