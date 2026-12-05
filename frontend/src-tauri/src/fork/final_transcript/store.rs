//! FORK: reads and writes the `fork_final_transcript` table.

use chrono::Utc;
use serde::Serialize;
use sqlx::SqlitePool;

pub const WAITING: &str = "waiting";
pub const RUNNING: &str = "running";
pub const DONE: &str = "done";
pub const FAILED: &str = "failed";
pub const CANCELLED: &str = "cancelled";

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
pub struct Job {
    pub meeting_id: String,
    pub status: String,
    pub error: Option<String>,
    pub quick_model: Option<String>,
    pub final_model: Option<String>,
    pub words_quick: Option<i64>,
    pub words_final: Option<i64>,
    pub words_changed: Option<i64>,
}

const COLUMNS: &str =
    "meeting_id, status, error, quick_model, final_model, words_quick, words_final, words_changed";

fn now() -> String {
    Utc::now().to_rfc3339()
}

/// Puts a meeting in the queue (or back in it, for a retry).
pub async fn enqueue(
    pool: &SqlitePool,
    meeting_id: &str,
    quick_model: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO fork_final_transcript (meeting_id, status, quick_model, queued_at)
         VALUES (?, ?, ?, ?)
         ON CONFLICT(meeting_id) DO UPDATE SET
             status = excluded.status, error = NULL, finished_at = NULL,
             quick_model = COALESCE(fork_final_transcript.quick_model, excluded.quick_model)",
    )
    .bind(meeting_id)
    .bind(WAITING)
    .bind(quick_model)
    .bind(now())
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get(pool: &SqlitePool, meeting_id: &str) -> Result<Option<Job>, sqlx::Error> {
    sqlx::query_as::<_, Job>(&format!(
        "SELECT {COLUMNS} FROM fork_final_transcript WHERE meeting_id = ?"
    ))
    .bind(meeting_id)
    .fetch_optional(pool)
    .await
}

/// True while the meeting's final transcript is still to come.
pub async fn is_pending(pool: &SqlitePool, meeting_id: &str) -> bool {
    matches!(
        get(pool, meeting_id).await,
        Ok(Some(job)) if job.status == WAITING || job.status == RUNNING
    )
}

/// The oldest meeting still waiting.
pub async fn next_waiting(pool: &SqlitePool) -> Result<Option<Job>, sqlx::Error> {
    sqlx::query_as::<_, Job>(&format!(
        "SELECT {COLUMNS} FROM fork_final_transcript WHERE status = ? ORDER BY queued_at LIMIT 1"
    ))
    .bind(WAITING)
    .fetch_optional(pool)
    .await
}

pub async fn set_status(
    pool: &SqlitePool,
    meeting_id: &str,
    status: &str,
    error: Option<&str>,
) -> Result<(), sqlx::Error> {
    let finished = matches!(status, DONE | FAILED | CANCELLED).then(now);
    sqlx::query(
        "UPDATE fork_final_transcript SET status = ?, error = ?, finished_at = ? WHERE meeting_id = ?",
    )
    .bind(status)
    .bind(error)
    .bind(finished)
    .bind(meeting_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn set_result(
    pool: &SqlitePool,
    meeting_id: &str,
    final_model: &str,
    words: Option<(usize, usize, usize)>,
) -> Result<(), sqlx::Error> {
    let (quick, fin, changed) = match words {
        Some((q, f, c)) => (Some(q as i64), Some(f as i64), Some(c as i64)),
        None => (None, None, None),
    };
    sqlx::query(
        "UPDATE fork_final_transcript
         SET final_model = ?, words_quick = ?, words_final = ?, words_changed = ?
         WHERE meeting_id = ?",
    )
    .bind(final_model)
    .bind(quick)
    .bind(fin)
    .bind(changed)
    .bind(meeting_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// A job that was running when the app last closed starts again (TR-7).
pub async fn requeue_interrupted(pool: &SqlitePool) -> Result<u64, sqlx::Error> {
    let done = sqlx::query("UPDATE fork_final_transcript SET status = ? WHERE status = ?")
        .bind(WAITING)
        .bind(RUNNING)
        .execute(pool)
        .await?;
    Ok(done.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork::export::store::test_support::*;

    #[tokio::test]
    async fn jobs_run_oldest_first_and_an_interrupted_one_starts_again() {
        let pool = pool().await;
        for id in ["a", "b"] {
            insert_meeting(&pool, id, id, "2026-12-05T10:00:00+00:00", None).await;
        }
        enqueue(&pool, "a", Some("parakeet")).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        enqueue(&pool, "b", None).await.unwrap();
        assert!(is_pending(&pool, "a").await);
        assert_eq!(next_waiting(&pool).await.unwrap().unwrap().meeting_id, "a");

        set_status(&pool, "a", RUNNING, None).await.unwrap();
        assert_eq!(next_waiting(&pool).await.unwrap().unwrap().meeting_id, "b");
        assert_eq!(requeue_interrupted(&pool).await.unwrap(), 1);
        assert_eq!(next_waiting(&pool).await.unwrap().unwrap().meeting_id, "a");

        set_result(&pool, "a", "large-v3-turbo", Some((100, 104, 9)))
            .await
            .unwrap();
        set_status(&pool, "a", DONE, None).await.unwrap();
        let job = get(&pool, "a").await.unwrap().unwrap();
        assert_eq!(job.status, DONE);
        assert_eq!(job.quick_model.as_deref(), Some("parakeet"));
        assert_eq!(job.words_changed, Some(9));
        assert!(!is_pending(&pool, "a").await);
        assert!(!is_pending(&pool, "missing").await);
    }

    #[tokio::test]
    async fn a_retry_clears_the_error_and_keeps_the_quick_model() {
        let pool = pool().await;
        insert_meeting(&pool, "a", "a", "2026-12-05T10:00:00+00:00", None).await;
        enqueue(&pool, "a", Some("parakeet")).await.unwrap();
        set_status(&pool, "a", FAILED, Some("no audio"))
            .await
            .unwrap();
        enqueue(&pool, "a", None).await.unwrap();
        let job = get(&pool, "a").await.unwrap().unwrap();
        assert_eq!(job.status, WAITING);
        assert_eq!(job.error, None);
        assert_eq!(job.quick_model.as_deref(), Some("parakeet"));
    }
}
