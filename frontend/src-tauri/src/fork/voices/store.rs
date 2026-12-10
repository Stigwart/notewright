//! FORK: CT-13 - speaker numbers and names in the database.

use std::collections::HashMap;

use sqlx::SqlitePool;

use super::assign::{Line, Spoken};
use crate::fork::speakers::SYSTEM;

/// The lines whose speaker is to be worked out: the call's side only, or
/// every line of a meeting that has no sides (an imported file).
pub async fn lines(
    pool: &SqlitePool,
    meeting_id: &str,
    call_side_only: bool,
) -> Result<Vec<Line>, sqlx::Error> {
    let rows: Vec<(String, f64, Option<f64>, Option<String>)> = sqlx::query_as(
        "SELECT id, audio_start_time, audio_end_time, speaker FROM transcripts
         WHERE meeting_id = ? AND audio_start_time IS NOT NULL",
    )
    .bind(meeting_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter(|(_, _, _, speaker)| !call_side_only || speaker.as_deref() == Some(SYSTEM))
        .map(|(id, start, end, _)| Line {
            id,
            start,
            end: end.unwrap_or(start).max(start),
        })
        .collect())
}

/// Each numbered line, for carrying names over a new separation.
pub async fn spoken(pool: &SqlitePool, meeting_id: &str) -> Result<Vec<Spoken>, sqlx::Error> {
    let rows: Vec<(f64, Option<f64>, i64)> = sqlx::query_as(
        "SELECT audio_start_time, audio_end_time, voice FROM transcripts
         WHERE meeting_id = ? AND voice IS NOT NULL AND audio_start_time IS NOT NULL",
    )
    .bind(meeting_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(start, end, voice)| Spoken {
            start,
            end: end.unwrap_or(start).max(start),
            voice,
        })
        .collect())
}

/// Speaker number -> the name given to it in this meeting.
pub async fn names(
    pool: &SqlitePool,
    meeting_id: &str,
) -> Result<HashMap<i64, String>, sqlx::Error> {
    let rows: Vec<(i64, String)> =
        sqlx::query_as("SELECT voice, name FROM fork_speaker_names WHERE meeting_id = ?")
            .bind(meeting_id)
            .fetch_all(pool)
            .await?;
    Ok(rows.into_iter().collect())
}

/// Transcript line id -> speaker number, for the lines that have one.
pub async fn voices(
    pool: &SqlitePool,
    meeting_id: &str,
) -> Result<HashMap<String, i64>, sqlx::Error> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT id, voice FROM transcripts WHERE meeting_id = ? AND voice IS NOT NULL",
    )
    .bind(meeting_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Replaces the meeting's speaker numbers and names in one step.
pub async fn replace(
    pool: &SqlitePool,
    meeting_id: &str,
    assigned: &[(String, i64)],
    names: &HashMap<i64, String>,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE transcripts SET voice = NULL WHERE meeting_id = ? AND voice IS NOT NULL")
        .bind(meeting_id)
        .execute(&mut *tx)
        .await?;
    for (id, voice) in assigned {
        sqlx::query("UPDATE transcripts SET voice = ? WHERE id = ? AND meeting_id = ?")
            .bind(voice)
            .bind(id)
            .bind(meeting_id)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("DELETE FROM fork_speaker_names WHERE meeting_id = ?")
        .bind(meeting_id)
        .execute(&mut *tx)
        .await?;
    for (voice, name) in names {
        sqlx::query("INSERT INTO fork_speaker_names (meeting_id, voice, name) VALUES (?, ?, ?)")
            .bind(meeting_id)
            .bind(voice)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}

/// Names a speaker of this meeting; `None` goes back to "Speaker N". Returns
/// false if the meeting has no such speaker.
pub async fn rename(
    pool: &SqlitePool,
    meeting_id: &str,
    voice: i64,
    name: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let exists: Option<(i64,)> =
        sqlx::query_as("SELECT 1 FROM transcripts WHERE meeting_id = ? AND voice = ? LIMIT 1")
            .bind(meeting_id)
            .bind(voice)
            .fetch_optional(pool)
            .await?;
    if exists.is_none() {
        return Ok(false);
    }
    match name {
        Some(name) => {
            sqlx::query(
                "INSERT INTO fork_speaker_names (meeting_id, voice, name) VALUES (?, ?, ?)
                 ON CONFLICT (meeting_id, voice) DO UPDATE SET name = excluded.name",
            )
            .bind(meeting_id)
            .bind(voice)
            .bind(name)
            .execute(pool)
            .await?;
        }
        None => {
            sqlx::query("DELETE FROM fork_speaker_names WHERE meeting_id = ? AND voice = ?")
                .bind(meeting_id)
                .bind(voice)
                .execute(pool)
                .await?;
        }
    }
    Ok(true)
}

/// True for a meeting made from an imported audio file.
pub async fn is_import(pool: &SqlitePool, meeting_id: &str) -> bool {
    sqlx::query_as::<_, (Option<String>,)>(
        "SELECT source FROM fork_meeting_meta WHERE meeting_id = ?",
    )
    .bind(meeting_id)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
    .and_then(|(source,)| source)
    .is_some_and(|source| source == "import")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork::export::store::test_support::*;

    async fn ids(pool: &SqlitePool) -> Vec<String> {
        sqlx::query_as::<_, (String,)>(
            "SELECT id FROM transcripts WHERE meeting_id = 'm1' ORDER BY audio_start_time",
        )
        .fetch_all(pool)
        .await
        .unwrap()
        .into_iter()
        .map(|(id,)| id)
        .collect()
    }

    async fn meeting(pool: &SqlitePool) -> Vec<String> {
        insert_meeting(pool, "m1", "Call", "2026-12-10T14:00:00+00:00", None).await;
        insert_segment(pool, "m1", 1, "Hello from me.", Some(0.0), Some(2.0)).await;
        insert_segment(pool, "m1", 2, "Hello from one.", Some(3.0), Some(5.0)).await;
        insert_segment(pool, "m1", 3, "Hello from two.", Some(6.0), Some(8.0)).await;
        insert_segment(pool, "m1", 4, "No time.", None, None).await;
        let ids = ids(pool).await;
        sqlx::query("UPDATE transcripts SET speaker = 'mic' WHERE id = ?")
            .bind(&ids[0])
            .execute(pool)
            .await
            .unwrap();
        for id in &ids[1..3] {
            sqlx::query("UPDATE transcripts SET speaker = 'system' WHERE id = ?")
                .bind(id)
                .execute(pool)
                .await
                .unwrap();
        }
        ids
    }

    #[tokio::test]
    async fn only_the_call_side_or_every_timed_line_is_offered() {
        let pool = pool().await;
        let ids = meeting(&pool).await;
        let call: Vec<String> = lines(&pool, "m1", true)
            .await
            .unwrap()
            .into_iter()
            .map(|l| l.id)
            .collect();
        assert_eq!(call.len(), 2);
        assert!(call.contains(&ids[1]) && call.contains(&ids[2]));
        assert_eq!(lines(&pool, "m1", false).await.unwrap().len(), 3);
    }

    #[tokio::test]
    async fn numbers_and_names_are_replaced_together_and_a_speaker_is_renamed() {
        let pool = pool().await;
        let ids = meeting(&pool).await;
        assert!(voices(&pool, "m1").await.unwrap().is_empty());
        assert!(!rename(&pool, "m1", 1, Some("Priya")).await.unwrap());

        let assigned = vec![(ids[1].clone(), 1), (ids[2].clone(), 2)];
        replace(&pool, "m1", &assigned, &HashMap::new())
            .await
            .unwrap();
        assert_eq!(
            voices(&pool, "m1").await.unwrap(),
            HashMap::from([(ids[1].clone(), 1), (ids[2].clone(), 2)])
        );
        assert_eq!(spoken(&pool, "m1").await.unwrap().len(), 2);

        assert!(rename(&pool, "m1", 2, Some("Priya")).await.unwrap());
        assert!(rename(&pool, "m1", 2, Some("Priya Shah")).await.unwrap());
        assert!(!rename(&pool, "m1", 9, Some("Nobody")).await.unwrap());
        assert_eq!(
            names(&pool, "m1").await.unwrap(),
            HashMap::from([(2, "Priya Shah".to_string())])
        );
        assert!(rename(&pool, "m1", 2, None).await.unwrap());
        assert!(names(&pool, "m1").await.unwrap().is_empty());

        // A new separation replaces everything, names included.
        rename(&pool, "m1", 1, Some("Old")).await.unwrap();
        let again = vec![(ids[2].clone(), 1)];
        let carried = HashMap::from([(1, "Ben".to_string())]);
        replace(&pool, "m1", &again, &carried).await.unwrap();
        assert_eq!(
            voices(&pool, "m1").await.unwrap(),
            HashMap::from([(ids[2].clone(), 1)])
        );
        assert_eq!(names(&pool, "m1").await.unwrap(), carried);
    }

    #[tokio::test]
    async fn names_go_when_the_meeting_is_deleted_and_imports_are_recognised() {
        let pool = pool().await;
        let ids = meeting(&pool).await;
        replace(
            &pool,
            "m1",
            &[(ids[1].clone(), 1)],
            &HashMap::from([(1, "A".to_string())]),
        )
        .await
        .unwrap();
        assert!(!is_import(&pool, "m1").await);
        crate::fork::export::store::ensure(&pool, "m1")
            .await
            .unwrap();
        sqlx::query("UPDATE fork_meeting_meta SET source = 'import' WHERE meeting_id = 'm1'")
            .execute(&pool)
            .await
            .unwrap();
        assert!(is_import(&pool, "m1").await);
        sqlx::query("PRAGMA foreign_keys = ON")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM meetings WHERE id = 'm1'")
            .execute(&pool)
            .await
            .unwrap();
        assert!(names(&pool, "m1").await.unwrap().is_empty());
    }
}
