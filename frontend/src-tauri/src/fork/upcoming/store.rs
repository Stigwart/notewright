//! FORK: F12 - the last calendar fetch (`fork_upcoming_cache`, one row) and
//! the recorded meetings with their matched calendar events. Calendar text
//! and summaries are private: nothing here logs them.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::SqlitePool;

use super::history::PastMeeting;
use crate::fork::calendar::model::Event;
use crate::fork::calendar::store::STATUS_MATCHED;
use crate::fork::export::gather::parse_db_time;
use crate::fork::export::summary_md;
use crate::fork::templates::preview;

/// The cache row. Shared with the query-plan test, as are the queries below,
/// so the test checks exactly the SQL the app runs.
pub(super) const CACHE_SQL: &str =
    "SELECT events_json, fetched_at FROM fork_upcoming_cache WHERE id = 1";

/// Every meeting with its start, matched event and whether it has a summary.
pub(super) const PAST_MEETINGS_SQL: &str =
    "SELECT m.id, m.title, m.created_at, mm.started_at, c.event_json,
            COALESCE(sp.result IS NOT NULL AND TRIM(sp.result) != '', 0)
     FROM meetings m
     LEFT JOIN fork_meeting_meta mm ON mm.meeting_id = m.id
     LEFT JOIN fork_meeting_calendar c ON c.meeting_id = m.id AND c.status = ?
     LEFT JOIN summary_processes sp ON sp.meeting_id = m.id";

/// The summaries of the meetings in a JSON array bound as the one parameter.
pub(super) const SUMMARIES_SQL: &str = "SELECT meeting_id, result FROM summary_processes
     WHERE meeting_id IN (SELECT value FROM json_each(?))";

#[cfg(test)]
thread_local! {
    static QUERIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Notes one query run for the views. Counted only in tests, where it proves
/// the number of queries does not grow with the number of meetings.
pub(super) fn count_query() {
    #[cfg(test)]
    QUERIES.with(|q| q.set(q.get() + 1));
}

/// The queries counted on this thread since the last call; starts again at 0.
#[cfg(test)]
pub(super) fn reset_query_count() -> usize {
    QUERIES.with(|q| q.replace(0))
}

/// The events of the last complete fetch.
#[derive(Debug, Clone, PartialEq)]
pub struct Cached {
    pub events: Vec<Event>,
    pub fetched_at: DateTime<Utc>,
}

/// The cached events, or `None` before the first complete fetch. A damaged
/// row reads as no cache.
pub async fn cache(pool: &SqlitePool) -> Result<Option<Cached>, sqlx::Error> {
    count_query();
    let row: Option<(String, String)> = sqlx::query_as(CACHE_SQL).fetch_optional(pool).await?;
    Ok(row.and_then(|(json, fetched_at)| {
        Some(Cached {
            events: serde_json::from_str(&json).ok()?,
            fetched_at: parse_db_time(&fetched_at)?,
        })
    }))
}

/// Replaces the cache with this fetch: only the last fetch is kept.
pub async fn replace_cache(
    pool: &SqlitePool,
    events: &[Event],
    fetched_at: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    count_query();
    let json = serde_json::to_string(events).unwrap_or_else(|_| "[]".into());
    sqlx::query(
        "INSERT INTO fork_upcoming_cache (id, events_json, fetched_at) VALUES (1, ?, ?)
         ON CONFLICT(id) DO UPDATE SET events_json = excluded.events_json, fetched_at = excluded.fetched_at",
    )
    .bind(json)
    .bind(fetched_at.to_rfc3339())
    .execute(pool)
    .await?;
    Ok(())
}

type PastRow = (String, String, String, Option<String>, Option<String>, bool);

/// Every recorded meeting (template previews left out) with its matched
/// calendar event, in one query. The date is `fork_meeting_meta.started_at`,
/// else `meetings.created_at`; a meeting with neither readable is skipped.
pub async fn past_meetings(pool: &SqlitePool) -> Result<Vec<PastMeeting>, sqlx::Error> {
    count_query();
    let rows: Vec<PastRow> = sqlx::query_as(PAST_MEETINGS_SQL)
        .bind(STATUS_MATCHED)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .filter(|row| !preview::is_preview(&row.0))
        .filter_map(
            |(meeting_id, title, created_at, started_at, event_json, has_summary)| {
                let started_at = started_at
                    .as_deref()
                    .and_then(parse_db_time)
                    .or_else(|| parse_db_time(&created_at))?;
                Some(PastMeeting {
                    meeting_id,
                    title,
                    started_at,
                    event: event_json.and_then(|json| serde_json::from_str(&json).ok()),
                    has_summary,
                })
            },
        )
        .collect())
}

/// The summary Markdown of these meetings (those that have one), read the
/// way the export reads it.
pub async fn summaries(
    pool: &SqlitePool,
    meeting_ids: &[String],
) -> Result<HashMap<String, String>, sqlx::Error> {
    if meeting_ids.is_empty() {
        return Ok(HashMap::new());
    }
    count_query();
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(SUMMARIES_SQL)
        .bind(serde_json::to_string(meeting_ids).unwrap_or_else(|_| "[]".into()))
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, result)| {
            let json = serde_json::from_str::<Value>(result.as_deref()?).ok()?;
            Some((id, summary_md::extract(&json)?))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::super::history::test_support::{at, event, person};
    use super::*;
    use crate::fork::calendar::store::{self as calendar_store, Row, STATUS_NONE};
    use crate::fork::export::store::test_support::{insert_meeting, insert_summary, pool};

    async fn set_started(pool: &SqlitePool, id: &str, started_at: &str) {
        sqlx::query(
            "INSERT INTO fork_meeting_meta (meeting_id, started_at, created_at, updated_at) VALUES (?, ?, ?, ?)",
        )
        .bind(id)
        .bind(started_at)
        .bind(started_at)
        .bind(started_at)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn link(pool: &SqlitePool, id: &str, status: &str, event: Option<Event>) {
        let row = Row {
            status: status.into(),
            event,
            ..Default::default()
        };
        calendar_store::save(pool, id, &row).await.unwrap();
    }

    #[tokio::test]
    async fn the_cache_holds_only_the_last_fetch() {
        let pool = pool().await;
        assert_eq!(cache(&pool).await.unwrap(), None);
        let first = vec![event("a", "A", at(9, 10), &[])];
        replace_cache(&pool, &first, at(6, 9)).await.unwrap();
        let second = vec![
            event("b", "B", at(10, 10), &[]),
            event("c", "C", at(11, 10), &[]),
        ];
        replace_cache(&pool, &second, at(6, 10)).await.unwrap();
        assert_eq!(
            cache(&pool).await.unwrap(),
            Some(Cached {
                events: second,
                fetched_at: at(6, 10)
            })
        );
        let (rows,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM fork_upcoming_cache")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(rows, 1);
    }

    #[tokio::test]
    async fn a_damaged_cache_reads_as_none() {
        let pool = pool().await;
        sqlx::query("INSERT INTO fork_upcoming_cache (id, events_json, fetched_at) VALUES (1, 'oops', 'never')")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(cache(&pool).await.unwrap(), None);
    }

    #[tokio::test]
    async fn past_meetings_carry_their_matched_event_and_start() {
        let pool = pool().await;
        insert_meeting(
            &pool,
            "m1",
            "021226 10:00 Design",
            "2026-12-02T11:00:00+00:00",
            None,
        )
        .await;
        set_started(&pool, "m1", "2026-12-02T10:00:00+00:00").await;
        let ed = person(Some("Ed"), Some("ed@client.com"));
        link(
            &pool,
            "m1",
            STATUS_MATCHED,
            Some(event("e1", "Design", at(2, 10), &[ed])),
        )
        .await;
        insert_summary(
            &pool,
            "m1",
            "completed",
            Some(r#"{"markdown":"We agreed."}"#),
        )
        .await;
        // Saved time only (naive upstream format), and a looked-at but unmatched event.
        insert_meeting(&pool, "m2", "Imported", "2026-12-03 09:30:00", None).await;
        link(
            &pool,
            "m2",
            STATUS_NONE,
            Some(event("e2", "Other", at(3, 9), &[])),
        )
        .await;
        insert_meeting(
            &pool,
            "fork-preview-x",
            "Preview",
            "2026-12-03T09:00:00+00:00",
            None,
        )
        .await;

        let mut list = past_meetings(&pool).await.unwrap();
        list.sort_by(|a, b| a.meeting_id.cmp(&b.meeting_id));
        assert_eq!(list.len(), 2, "previews are left out");
        assert_eq!(list[0].started_at, at(2, 10));
        assert_eq!(list[0].event.as_ref().map(|e| e.id.as_str()), Some("e1"));
        assert!(list[0].has_summary);
        assert_eq!(list[1].started_at.to_rfc3339(), "2026-12-03T09:30:00+00:00");
        assert_eq!(list[1].event, None, "only matched events count");
        assert!(!list[1].has_summary);
    }

    #[tokio::test]
    async fn events_stored_before_the_series_id_still_load() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Old", "2026-11-02T10:00:00+00:00", None).await;
        let mut stored = serde_json::to_value(event("e1", "Old", at(2, 10), &[])).unwrap();
        stored.as_object_mut().unwrap().remove("recurring_event_id");
        sqlx::query(
            "INSERT INTO fork_meeting_calendar (meeting_id, status, event_json, updated_at) VALUES ('m1', 'matched', ?, '2026-11-02T10:00:00+00:00')",
        )
        .bind(stored.to_string())
        .execute(&pool)
        .await
        .unwrap();
        let list = past_meetings(&pool).await.unwrap();
        assert_eq!(
            list[0].event.as_ref().map(|e| e.recurring_event_id.clone()),
            Some(None)
        );
    }

    #[tokio::test]
    async fn a_deleted_meeting_is_gone_from_history() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Design", "2026-12-02T10:00:00+00:00", None).await;
        link(
            &pool,
            "m1",
            STATUS_MATCHED,
            Some(event("e1", "Design", at(2, 10), &[])),
        )
        .await;
        sqlx::query("DELETE FROM meetings WHERE id = 'm1'")
            .execute(&pool)
            .await
            .unwrap();
        assert!(past_meetings(&pool).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn summaries_are_read_as_the_export_reads_them() {
        let pool = pool().await;
        for id in ["m1", "m2", "m3"] {
            insert_meeting(&pool, id, id, "2026-12-02T10:00:00+00:00", None).await;
        }
        insert_summary(
            &pool,
            "m1",
            "completed",
            Some("{\"markdown\":\"# Title\\n\\nWe agreed.\"}"),
        )
        .await;
        insert_summary(&pool, "m2", "failed", None).await;
        insert_summary(&pool, "m3", "completed", Some("not json")).await;
        let found = summaries(
            &pool,
            &["m1".into(), "m2".into(), "m3".into(), "nope".into()],
        )
        .await
        .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found["m1"], "We agreed.");
        assert!(summaries(&pool, &[]).await.unwrap().is_empty());
    }
}
