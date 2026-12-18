//! FORK: RD-17 - reads and writes `fork_series`.

use std::collections::HashMap;

use chrono::{DateTime, Datelike, NaiveDateTime, Timelike, Utc};
use serde::Serialize;
use sqlx::SqlitePool;

use super::key_of;
use crate::fork::db_lock::begin_write;
use crate::fork::upcoming::history::PastMeeting;
use crate::fork::upcoming::store::past_meetings;

/// Shown for a series whose calendar event has no title.
pub const NO_NAME: &str = "Untitled series";
/// Longest name I can give a series, in characters.
pub const NAME_MAX: usize = 100;

/// A series as the sidebar, the filters and the lists show it.
#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
pub struct SeriesRow {
    pub key: String,
    /// My name for it, else the calendar's title.
    pub name: String,
    /// The calendar's title, when I renamed it.
    pub title: Option<String>,
    pub renamed: bool,
    pub pinned: bool,
    pub pin_position: Option<i64>,
    /// Recorded meetings in it.
    pub meetings: i64,
}

const ROW_SQL: &str = "SELECT s.key,
        COALESCE(NULLIF(TRIM(s.name), ''), NULLIF(TRIM(s.title), ''), 'Untitled series') AS name,
        NULLIF(TRIM(s.title), '') AS title,
        (NULLIF(TRIM(s.name), '') IS NOT NULL) AS renamed,
        s.pinned, s.pin_position,
        (SELECT COUNT(*) FROM fork_meeting_calendar c WHERE c.series_key = s.key) AS meetings
     FROM fork_series s";

/// The latest calendar title of each series among the recorded meetings.
fn titles(past: &[PastMeeting]) -> HashMap<String, (DateTime<Utc>, String)> {
    let mut latest: HashMap<String, (DateTime<Utc>, String)> = HashMap::new();
    for meeting in past {
        let Some(event) = &meeting.event else {
            continue;
        };
        let Some(key) = key_of(event) else { continue };
        let title = event.title.trim().to_string();
        match latest.get(&key) {
            Some((when, _)) if *when >= meeting.started_at => {}
            _ => {
                latest.insert(key, (meeting.started_at, title));
            }
        }
    }
    latest
}

/// Saves every series found among the recorded meetings, with the title of
/// its latest one. My name and pin are never touched.
pub async fn sync(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let past = past_meetings(pool).await?;
    let latest = titles(&past);
    if latest.is_empty() {
        return Ok(());
    }
    let stamp = Utc::now().to_rfc3339();
    let mut tx = begin_write(pool).await?;
    for (key, (_, title)) in &latest {
        sqlx::query(
            "INSERT INTO fork_series (key, title, created_at, updated_at) VALUES (?, ?, ?, ?)
             ON CONFLICT(key) DO UPDATE SET title = excluded.title, updated_at = excluded.updated_at
             WHERE title IS NOT excluded.title",
        )
        .bind(key)
        .bind((!title.is_empty()).then_some(title))
        .bind(&stamp)
        .bind(&stamp)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

/// Every series that has a recorded meeting or is pinned, by name.
pub async fn list(pool: &SqlitePool) -> Result<Vec<SeriesRow>, sqlx::Error> {
    let rows: Vec<SeriesRow> = sqlx::query_as(&format!("{} ORDER BY LOWER(name), s.key", ROW_SQL))
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .filter(|row| row.meetings > 0 || row.pinned)
        .collect())
}

pub async fn get(pool: &SqlitePool, key: &str) -> Result<Option<SeriesRow>, sqlx::Error> {
    sqlx::query_as(&format!("{} WHERE s.key = ?", ROW_SQL))
        .bind(key)
        .fetch_optional(pool)
        .await
}

/// Gives the series my name; `None` goes back to the calendar's title.
/// False if the series does not exist.
pub async fn rename(pool: &SqlitePool, key: &str, name: Option<&str>) -> Result<bool, sqlx::Error> {
    let done = sqlx::query("UPDATE fork_series SET name = ?, updated_at = ? WHERE key = ?")
        .bind(name)
        .bind(Utc::now().to_rfc3339())
        .bind(key)
        .execute(pool)
        .await?;
    Ok(done.rows_affected() > 0)
}

/// Pins the series to the sidebar, after the ones pinned before, or unpins
/// it. False if the series does not exist.
pub async fn set_pinned(pool: &SqlitePool, key: &str, pinned: bool) -> Result<bool, sqlx::Error> {
    let mut tx = begin_write(pool).await?;
    let done = sqlx::query(
        "UPDATE fork_series SET pinned = ?1,
            pin_position = CASE WHEN ?1 = 0 THEN NULL WHEN pinned = 1 THEN pin_position
                ELSE (SELECT COALESCE(MAX(pin_position) + 1, 0) FROM fork_series WHERE pinned = 1) END,
            updated_at = ?2
         WHERE key = ?3",
    )
    .bind(pinned)
    .bind(Utc::now().to_rfc3339())
    .bind(key)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(done.rows_affected() > 0)
}

/// Puts the pinned series in this order (keys not pinned are ignored).
pub async fn reorder(pool: &SqlitePool, keys: &[String]) -> Result<(), sqlx::Error> {
    let mut tx = begin_write(pool).await?;
    for (position, key) in keys.iter().enumerate() {
        sqlx::query("UPDATE fork_series SET pin_position = ? WHERE key = ? AND pinned = 1")
            .bind(position as i64)
            .bind(key)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}

/// The decisions of the series' meetings: `(decision, meeting id)`, each
/// meeting's in their order.
pub async fn decisions(pool: &SqlitePool, key: &str) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT d.decision, d.meeting_id FROM fork_decisions d
         JOIN fork_meeting_calendar c ON c.meeting_id = d.meeting_id
         WHERE c.series_key = ? AND d.deleted = 0
         ORDER BY d.meeting_id, d.position, d.rowid",
    )
    .bind(key)
    .fetch_all(pool)
    .await
}

const WEEKDAYS: [&str; 7] = [
    "Mondays",
    "Tuesdays",
    "Wednesdays",
    "Thursdays",
    "Fridays",
    "Saturdays",
    "Sundays",
];

/// "Tuesdays 09:00" when the last few meetings (their calendar start, on
/// this Mac's clock, newest first) share a weekday and a time; "Tuesdays"
/// when only the weekday; nothing for fewer than two or mixed days.
pub fn schedule(starts: &[NaiveDateTime]) -> Option<String> {
    let recent = &starts[..starts.len().min(4)];
    let first = recent.first()?;
    if recent.len() < 2 || recent.iter().any(|s| s.weekday() != first.weekday()) {
        return None;
    }
    let day = WEEKDAYS[first.weekday().num_days_from_monday() as usize];
    let same_time = recent
        .iter()
        .all(|s| (s.hour(), s.minute()) == (first.hour(), first.minute()));
    Some(if same_time {
        format!("{} {:02}:{:02}", day, first.hour(), first.minute())
    } else {
        day.to_string()
    })
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;
    use crate::fork::calendar::store::{self as calendar_store, Row, STATUS_MATCHED};
    use crate::fork::export::store::test_support::{insert_meeting, pool};
    use crate::fork::upcoming::history::test_support::{at, event};

    async fn recorded(pool: &SqlitePool, id: &str, day: u32, title: &str, series: Option<&str>) {
        insert_meeting(
            pool,
            id,
            title,
            &format!("2026-12-{:02} 10:00:00", day),
            None,
        )
        .await;
        let mut e = event(&format!("e-{}", id), title, at(day, 10), &[]);
        e.recurring_event_id = series.map(str::to_string);
        let row = Row {
            status: STATUS_MATCHED.into(),
            matched_by: Some("overlap".into()),
            event: Some(e),
            meet_code: None,
            applied_title: None,
        };
        calendar_store::save(pool, id, &row).await.unwrap();
    }

    #[tokio::test]
    async fn a_series_is_saved_from_its_recordings_with_the_latest_title() {
        let pool = pool().await;
        recorded(&pool, "m1", 1, "Ed / Me weekly", Some("s1")).await;
        recorded(&pool, "m2", 8, "Ed / Me catch-up", Some("s1")).await;
        recorded(&pool, "m3", 3, "One-off", None).await;
        sync(&pool).await.unwrap();

        let all = list(&pool).await.unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].key, "me@acme.com|s1");
        assert_eq!(all[0].name, "Ed / Me catch-up");
        assert_eq!(all[0].meetings, 2);
        assert!(!all[0].renamed && !all[0].pinned);
    }

    #[tokio::test]
    async fn the_generated_series_key_matches_the_one_worked_out_in_rust() {
        let pool = pool().await;
        recorded(&pool, "m1", 1, "Weekly", Some("s1")).await;
        recorded(&pool, "m2", 2, "One-off", None).await;
        let keys: Vec<(String, Option<String>)> = sqlx::query_as(
            "SELECT meeting_id, series_key FROM fork_meeting_calendar ORDER BY meeting_id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            keys,
            vec![
                ("m1".to_string(), Some("me@acme.com|s1".to_string())),
                ("m2".to_string(), None)
            ]
        );
    }

    #[tokio::test]
    async fn my_name_and_pin_survive_a_sync_and_can_be_undone() {
        let pool = pool().await;
        recorded(&pool, "m1", 1, "Weekly", Some("s1")).await;
        recorded(&pool, "m2", 2, "Standup", Some("s2")).await;
        sync(&pool).await.unwrap();
        let key = "me@acme.com|s1";
        assert!(rename(&pool, key, Some("Ed 1:1")).await.unwrap());
        assert!(set_pinned(&pool, key, true).await.unwrap());
        assert!(set_pinned(&pool, "me@acme.com|s2", true).await.unwrap());
        sync(&pool).await.unwrap();

        let row = get(&pool, key).await.unwrap().unwrap();
        assert_eq!(row.name, "Ed 1:1");
        assert_eq!(row.title.as_deref(), Some("Weekly"));
        assert!(row.renamed && row.pinned);
        assert_eq!(row.pin_position, Some(0));
        let other = get(&pool, "me@acme.com|s2").await.unwrap().unwrap();
        assert_eq!(other.pin_position, Some(1));

        reorder(&pool, &["me@acme.com|s2".into(), key.into()])
            .await
            .unwrap();
        assert_eq!(
            get(&pool, key).await.unwrap().unwrap().pin_position,
            Some(1)
        );

        assert!(rename(&pool, key, None).await.unwrap());
        assert!(set_pinned(&pool, key, false).await.unwrap());
        let row = get(&pool, key).await.unwrap().unwrap();
        assert_eq!(row.name, "Weekly");
        assert!(!row.renamed && !row.pinned);
        assert_eq!(row.pin_position, None);
        assert!(!rename(&pool, "nobody|x", Some("x")).await.unwrap());
    }

    #[test]
    fn the_schedule_is_named_only_when_the_last_meetings_agree() {
        let at = |day: u32, hour: u32, minute: u32| {
            NaiveDate::from_ymd_opt(2026, 12, day)
                .unwrap()
                .and_hms_opt(hour, minute, 0)
                .unwrap()
        };
        // 15, 8 and 1 December 2026 are Tuesdays.
        assert_eq!(
            schedule(&[at(15, 9, 0), at(8, 9, 0), at(1, 9, 0)]).as_deref(),
            Some("Tuesdays 09:00")
        );
        assert_eq!(
            schedule(&[at(15, 9, 0), at(8, 14, 30)]).as_deref(),
            Some("Tuesdays")
        );
        assert_eq!(schedule(&[at(15, 9, 0), at(9, 9, 0)]), None);
        assert_eq!(schedule(&[at(15, 9, 0)]), None);
        assert_eq!(schedule(&[]), None);
    }
}
