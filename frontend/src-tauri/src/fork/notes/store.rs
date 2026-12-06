//! FORK: F9 - reads and writes `fork_meeting_notes` and `fork_live_notes`.
//! Notes are private meeting content: nothing here logs their text.

use std::path::Path;

use chrono::Utc;
use sqlx::SqlitePool;

use super::text::{self, Notes};

fn now() -> String {
    Utc::now().to_rfc3339()
}

fn times_json(notes: &Notes) -> String {
    serde_json::to_string(&notes.line_times).unwrap_or_else(|_| "[]".into())
}

fn from_row(markdown: String, line_times: String) -> Notes {
    Notes {
        markdown,
        line_times: serde_json::from_str(&line_times).unwrap_or_default(),
    }
    .normalised()
}

/// A saved meeting's notes, if it has any.
pub async fn get(pool: &SqlitePool, meeting_id: &str) -> Result<Option<Notes>, sqlx::Error> {
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT markdown, line_times FROM fork_meeting_notes WHERE meeting_id = ?")
            .bind(meeting_id)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(markdown, times)| from_row(markdown, times)))
}

/// Stores a saved meeting's notes, replacing what was there.
pub async fn save(pool: &SqlitePool, meeting_id: &str, notes: &Notes) -> Result<(), sqlx::Error> {
    let notes = notes.clone().normalised();
    sqlx::query(
        "INSERT INTO fork_meeting_notes (meeting_id, markdown, line_times, updated_at) VALUES (?, ?, ?, ?)
         ON CONFLICT(meeting_id) DO UPDATE SET
            markdown = excluded.markdown, line_times = excluded.line_times, updated_at = excluded.updated_at",
    )
    .bind(meeting_id)
    .bind(&notes.markdown)
    .bind(times_json(&notes))
    .bind(now())
    .execute(pool)
    .await?;
    Ok(())
}

/// The summary model's view of a meeting's notes, or `None` without notes.
pub async fn summary_block(pool: &SqlitePool, meeting_id: &str) -> Option<String> {
    match get(pool, meeting_id).await {
        Ok(notes) => notes.as_ref().and_then(text::summary_block),
        Err(e) => {
            log::error!("Could not read the notes of meeting {}: {}", meeting_id, e);
            None
        }
    }
}

/// Notes typed during the recording in `folder`, if any.
pub async fn live_get(pool: &SqlitePool, folder: &str) -> Result<Option<Notes>, sqlx::Error> {
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT markdown, line_times FROM fork_live_notes WHERE folder_path = ?")
            .bind(folder)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(markdown, times)| from_row(markdown, times)))
}

/// Stores the notes of the recording in `folder`, replacing what was there.
pub async fn live_save(pool: &SqlitePool, folder: &str, notes: &Notes) -> Result<(), sqlx::Error> {
    let notes = notes.clone().normalised();
    sqlx::query(
        "INSERT INTO fork_live_notes (folder_path, markdown, line_times, updated_at) VALUES (?, ?, ?, ?)
         ON CONFLICT(folder_path) DO UPDATE SET
            markdown = excluded.markdown, line_times = excluded.line_times, updated_at = excluded.updated_at",
    )
    .bind(folder)
    .bind(&notes.markdown)
    .bind(times_json(&notes))
    .bind(now())
    .execute(pool)
    .await?;
    Ok(())
}

/// True if the recording in `folder` has notes with some text in them.
pub async fn live_has_text(pool: &SqlitePool, folder: &str) -> bool {
    matches!(live_get(pool, folder).await, Ok(Some(notes)) if !notes.is_blank())
}

fn same_folder(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    match (Path::new(a).canonicalize(), Path::new(b).canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => Path::new(a.trim_end_matches('/')) == Path::new(b.trim_end_matches('/')),
    }
}

/// A recording was saved as `meeting_id`: its live notes become the
/// meeting's notes. Must run before the meeting's folder is moved and before
/// its summary starts. Returns true if notes were moved.
pub async fn adopt_live(pool: &SqlitePool, meeting_id: &str) -> Result<bool, sqlx::Error> {
    let folder: Option<(Option<String>,)> =
        sqlx::query_as("SELECT folder_path FROM meetings WHERE id = ?")
            .bind(meeting_id)
            .fetch_optional(pool)
            .await?;
    let Some(folder) = folder
        .and_then(|row| row.0)
        .filter(|f| !f.trim().is_empty())
    else {
        return Ok(false);
    };
    let live: Vec<(String, String, String)> =
        sqlx::query_as("SELECT folder_path, markdown, line_times FROM fork_live_notes")
            .fetch_all(pool)
            .await?;
    let Some((key, markdown, times)) = live.into_iter().find(|row| same_folder(&row.0, &folder))
    else {
        return Ok(false);
    };
    let live = from_row(markdown, times);
    let existing = get(pool, meeting_id).await?.unwrap_or_default();
    let mut tx = pool.begin().await?;
    if !live.is_blank() {
        let merged = text::append(existing, live);
        sqlx::query(
            "INSERT INTO fork_meeting_notes (meeting_id, markdown, line_times, updated_at) VALUES (?, ?, ?, ?)
             ON CONFLICT(meeting_id) DO UPDATE SET
                markdown = excluded.markdown, line_times = excluded.line_times, updated_at = excluded.updated_at",
        )
        .bind(meeting_id)
        .bind(&merged.markdown)
        .bind(times_json(&merged))
        .bind(now())
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("DELETE FROM fork_live_notes WHERE folder_path = ?")
        .bind(&key)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork::export::store::test_support::*;

    fn notes(markdown: &str, times: &[Option<f64>]) -> Notes {
        Notes {
            markdown: markdown.into(),
            line_times: times.to_vec(),
        }
    }

    #[tokio::test]
    async fn notes_are_saved_replaced_and_read_back() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-05T10:00:00+00:00", None).await;
        assert_eq!(get(&pool, "m1").await.unwrap(), None);
        save(&pool, "m1", &notes("a\nb", &[Some(3.0)]))
            .await
            .unwrap();
        save(
            &pool,
            "m1",
            &notes("a\nb\nc", &[Some(3.0), None, Some(9.5)]),
        )
        .await
        .unwrap();
        assert_eq!(
            get(&pool, "m1").await.unwrap(),
            Some(notes("a\nb\nc", &[Some(3.0), None, Some(9.5)]))
        );
        assert!(summary_block(&pool, "m1")
            .await
            .unwrap()
            .contains("a [00:03]\nb\nc [00:09]"));
        assert_eq!(summary_block(&pool, "m2").await, None);
    }

    #[tokio::test]
    async fn deleting_the_meeting_deletes_its_notes() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-05T10:00:00+00:00", None).await;
        save(&pool, "m1", &notes("x", &[])).await.unwrap();
        sqlx::query("DELETE FROM meetings WHERE id = 'm1'")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(get(&pool, "m1").await.unwrap(), None);
    }

    #[tokio::test]
    async fn live_notes_move_to_the_meeting_saved_from_the_same_folder() {
        let pool = pool().await;
        live_save(&pool, "/rec/one", &notes("- pricing", &[Some(12.0)]))
            .await
            .unwrap();
        live_save(&pool, "/rec/two", &notes("other", &[None]))
            .await
            .unwrap();
        assert!(live_has_text(&pool, "/rec/one").await);
        assert!(!live_has_text(&pool, "/rec/none").await);

        insert_meeting(
            &pool,
            "m1",
            "Sync",
            "2026-12-05T10:00:00+00:00",
            Some("/rec/one/"),
        )
        .await;
        assert!(adopt_live(&pool, "m1").await.unwrap());
        assert_eq!(
            get(&pool, "m1").await.unwrap(),
            Some(notes("- pricing", &[Some(12.0)]))
        );
        assert_eq!(live_get(&pool, "/rec/one").await.unwrap(), None);
        assert!(
            live_get(&pool, "/rec/two").await.unwrap().is_some(),
            "other recordings untouched"
        );
        assert!(
            !adopt_live(&pool, "m1").await.unwrap(),
            "nothing left to move"
        );
    }

    #[tokio::test]
    async fn adopting_keeps_notes_the_meeting_already_had() {
        let pool = pool().await;
        insert_meeting(
            &pool,
            "m1",
            "Sync",
            "2026-12-05T10:00:00+00:00",
            Some("/rec/one"),
        )
        .await;
        save(&pool, "m1", &notes("agenda", &[None])).await.unwrap();
        live_save(&pool, "/rec/one", &notes("during", &[Some(5.0)]))
            .await
            .unwrap();
        adopt_live(&pool, "m1").await.unwrap();
        assert_eq!(
            get(&pool, "m1").await.unwrap(),
            Some(notes("agenda\n\nduring", &[None, None, Some(5.0)]))
        );
    }

    #[tokio::test]
    async fn meetings_without_a_folder_or_live_notes_are_left_alone() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Import", "2026-12-05T10:00:00+00:00", None).await;
        insert_meeting(
            &pool,
            "m2",
            "Rec",
            "2026-12-05T10:00:00+00:00",
            Some("/rec/x"),
        )
        .await;
        assert!(!adopt_live(&pool, "m1").await.unwrap());
        assert!(!adopt_live(&pool, "m2").await.unwrap());
        assert_eq!(get(&pool, "m2").await.unwrap(), None);
    }

    #[tokio::test]
    async fn blank_live_notes_are_cleared_without_creating_meeting_notes() {
        let pool = pool().await;
        insert_meeting(
            &pool,
            "m1",
            "Rec",
            "2026-12-05T10:00:00+00:00",
            Some("/rec/x"),
        )
        .await;
        live_save(&pool, "/rec/x", &notes("  \n", &[]))
            .await
            .unwrap();
        assert!(adopt_live(&pool, "m1").await.unwrap());
        assert_eq!(get(&pool, "m1").await.unwrap(), None);
        assert_eq!(live_get(&pool, "/rec/x").await.unwrap(), None);
    }

    #[tokio::test]
    async fn notes_are_searchable_after_the_index_catches_up() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-05T10:00:00+00:00", None).await;
        crate::fork::search::index::sync(&pool).await.unwrap();
        crate::fork::search::index::sync(&pool).await.unwrap();
        save(&pool, "m1", &notes("follow up on zebrafish pricing", &[]))
            .await
            .unwrap();
        let found = crate::fork::search::index::search(
            &pool,
            "zebrafish",
            &crate::fork::search::index::Filters::default(),
        )
        .await
        .unwrap();
        assert!(found.hits.is_empty(), "not indexed until the next sync");
        crate::fork::search::index::sync(&pool).await.unwrap();
        let found = crate::fork::search::index::search(
            &pool,
            "zebrafish",
            &crate::fork::search::index::Filters::default(),
        )
        .await
        .unwrap();
        assert_eq!(found.hits.len(), 1);
        assert_eq!(found.hits[0].found_in, "notes");
        assert!(found.hits[0].snippet.contains("zebrafish"));
    }
}
