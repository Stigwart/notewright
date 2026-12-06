//! FORK: F11 - SQL for saved quick-action outputs (`fork_meeting_outputs`)
//! and the one-step undo of "Replace summary" (`fork_summary_undo`). Both
//! tables are deleted with their meeting. Their text is private: never logged.

use chrono::Utc;
use serde_json::Value;
use sqlx::SqlitePool;

use super::Output;
use crate::fork::db_lock::begin_write;

/// id, meeting_id, action_id, name, markdown, model, created_at, updated_at
type OutputRow = (
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    String,
    String,
);

const OUTPUT_COLUMNS: &str =
    "id, meeting_id, action_id, name, markdown, model, created_at, updated_at";

fn from_row(row: OutputRow) -> Output {
    let (id, meeting_id, action_id, name, markdown, model, created_at, updated_at) = row;
    Output {
        id,
        meeting_id,
        action_id,
        name,
        markdown,
        model,
        created_at,
        updated_at,
    }
}

fn now() -> String {
    Utc::now().to_rfc3339()
}

/// A meeting's saved outputs, by name (ignoring case).
pub async fn outputs(pool: &SqlitePool, meeting_id: &str) -> Result<Vec<Output>, sqlx::Error> {
    let rows: Vec<OutputRow> = sqlx::query_as(&format!(
        "SELECT {} FROM fork_meeting_outputs WHERE meeting_id = ? ORDER BY name COLLATE NOCASE, id",
        OUTPUT_COLUMNS
    ))
    .bind(meeting_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(from_row).collect())
}

pub async fn output(pool: &SqlitePool, id: &str) -> Result<Option<Output>, sqlx::Error> {
    let row: Option<OutputRow> = sqlx::query_as(&format!(
        "SELECT {} FROM fork_meeting_outputs WHERE id = ?",
        OUTPUT_COLUMNS
    ))
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(from_row))
}

/// What to save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewOutput<'a> {
    pub action_id: &'a str,
    pub name: &'a str,
    pub markdown: &'a str,
    pub model: Option<&'a str>,
}

/// Saves an output. An output with the same name (ignoring case) on the same
/// meeting is replaced: it keeps its id and creation time and takes the new
/// name, text, model and action. `None` when the meeting no longer exists.
pub async fn save_output(
    pool: &SqlitePool,
    meeting_id: &str,
    new: &NewOutput<'_>,
) -> Result<Option<Output>, sqlx::Error> {
    // Reads, then writes: the write lock is taken up front (see `db_lock`).
    let mut tx = begin_write(pool).await?;
    let exists = sqlx::query("SELECT 1 FROM meetings WHERE id = ?")
        .bind(meeting_id)
        .fetch_optional(&mut *tx)
        .await?
        .is_some();
    if !exists {
        tx.rollback().await?;
        return Ok(None);
    }
    let now = now();
    // Compared here rather than in SQL: COLLATE NOCASE folds ASCII only, and
    // "Résumé" and "RÉSUMÉ" would be two rows written to one file.
    let names: Vec<(String, String)> = sqlx::query_as(
        "SELECT id, name FROM fork_meeting_outputs WHERE meeting_id = ? ORDER BY id",
    )
    .bind(meeting_id)
    .fetch_all(&mut *tx)
    .await?;
    let existing = names
        .into_iter()
        .find(|(_, name)| super::settings::same_name(name, new.name));
    let id = match existing {
        Some((id, _)) => {
            sqlx::query(
                "UPDATE fork_meeting_outputs SET action_id = ?, name = ?, markdown = ?, model = ?, updated_at = ?
                 WHERE id = ?",
            )
            .bind(new.action_id)
            .bind(new.name)
            .bind(new.markdown)
            .bind(new.model)
            .bind(&now)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
            id
        }
        None => {
            let id = format!("output-{}", uuid::Uuid::new_v4());
            sqlx::query(
                "INSERT INTO fork_meeting_outputs (id, meeting_id, action_id, name, markdown, model, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&id)
            .bind(meeting_id)
            .bind(new.action_id)
            .bind(new.name)
            .bind(new.markdown)
            .bind(new.model)
            .bind(&now)
            .bind(&now)
            .execute(&mut *tx)
            .await?;
            id
        }
    };
    tx.commit().await?;
    output(pool, &id).await
}

/// Deletes an output. Returns its meeting's id, or `None` if it did not exist.
pub async fn delete_output(pool: &SqlitePool, id: &str) -> Result<Option<String>, sqlx::Error> {
    let row: Option<(String,)> =
        sqlx::query_as("DELETE FROM fork_meeting_outputs WHERE id = ? RETURNING meeting_id")
            .bind(id)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|r| r.0))
}

/// Why "Replace summary" or "Undo replace" did nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The meeting no longer exists.
    NoMeeting,
    /// The meeting has no summary to replace.
    NoSummary,
    /// A summary is being generated for the meeting right now.
    Generating,
    /// Nothing to undo.
    NothingToUndo,
    /// The new text has no visible content or contains model reasoning: the
    /// summary editor could not save it afterwards.
    NotUsable,
}

impl Refused {
    pub fn message(self) -> &'static str {
        match self {
            Refused::NoMeeting => "This meeting no longer exists.",
            Refused::NoSummary => "This meeting has no summary yet.",
            Refused::Generating => "Wait for the summary to finish.",
            Refused::NothingToUndo => "There is nothing to undo.",
            Refused::NotUsable => "This text cannot be used as the summary: it has no visible content or still contains the model's reasoning.",
        }
    }
}

/// `summary_processes` status values meaning "being generated".
fn generating(status: &str) -> bool {
    matches!(status.to_lowercase().as_str(), "pending" | "processing")
}

/// The stored summary in the shape the app itself reads: what a generated
/// summary stores, `{ "markdown": ... }`. The summary editor shows it, and
/// the export and search read it, like any summary.
pub fn summary_result(markdown: &str) -> Value {
    serde_json::json!({ "markdown": markdown })
}

/// The check the app's own "save summary" command applies before it stores a
/// summary (`summary_is_renderable` in `summary/commands.rs`, private there),
/// for the shape written here, `{ "markdown": ... }`: no reasoning markers,
/// and visible text once cleaned like a generated summary. A summary that
/// fails it would show as an error and could not be edited and saved.
pub fn usable_as_summary(markdown: &str) -> bool {
    use crate::summary::processor::{clean_llm_markdown_detailed, contains_reasoning_marker};
    !contains_reasoning_marker(markdown)
        && !clean_llm_markdown_detailed(markdown).markdown.is_empty()
}

/// Writes `result` as the meeting's summary with the same two statements the
/// app's own "save summary" uses (`SummaryProcessesRepository::update_meeting_summary`):
/// the summary row's `result` and `updated_at`, then the meeting's `updated_at`.
async fn write_summary(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    meeting_id: &str,
    result: &str,
) -> Result<(), sqlx::Error> {
    let now = Utc::now();
    sqlx::query("UPDATE summary_processes SET result = ?, updated_at = ? WHERE meeting_id = ?")
        .bind(result)
        .bind(now)
        .bind(meeting_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("UPDATE meetings SET updated_at = ? WHERE id = ?")
        .bind(now)
        .bind(meeting_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Replaces the meeting's summary with `markdown`, keeping the summary as it
/// was in `fork_summary_undo` (replacing any earlier one). One transaction:
/// either both happen or neither.
pub async fn replace_summary(
    pool: &SqlitePool,
    meeting_id: &str,
    markdown: &str,
) -> Result<Result<(), Refused>, sqlx::Error> {
    if !usable_as_summary(markdown) {
        return Ok(Err(Refused::NotUsable));
    }
    // Reads, then writes: the write lock is taken up front (see `db_lock`).
    let mut tx = begin_write(pool).await?;
    let exists = sqlx::query("SELECT 1 FROM meetings WHERE id = ?")
        .bind(meeting_id)
        .fetch_optional(&mut *tx)
        .await?
        .is_some();
    if !exists {
        tx.rollback().await?;
        return Ok(Err(Refused::NoMeeting));
    }
    let row: Option<(String, Option<String>)> =
        sqlx::query_as("SELECT status, result FROM summary_processes WHERE meeting_id = ?")
            .bind(meeting_id)
            .fetch_optional(&mut *tx)
            .await?;
    let refused = match &row {
        Some((status, _)) if generating(status) => Some(Refused::Generating),
        Some((_, Some(result))) if has_summary(result) => None,
        _ => Some(Refused::NoSummary),
    };
    if let Some(refused) = refused {
        tx.rollback().await?;
        return Ok(Err(refused));
    }
    let previous = row.and_then(|(_, result)| result).unwrap_or_default();
    sqlx::query(
        "INSERT INTO fork_summary_undo (meeting_id, result, saved_at) VALUES (?, ?, ?)
         ON CONFLICT(meeting_id) DO UPDATE SET result = excluded.result, saved_at = excluded.saved_at",
    )
    .bind(meeting_id)
    .bind(&previous)
    .bind(now())
    .execute(&mut *tx)
    .await?;
    write_summary(&mut tx, meeting_id, &summary_result(markdown).to_string()).await?;
    tx.commit().await?;
    Ok(Ok(()))
}

fn has_summary(result: &str) -> bool {
    serde_json::from_str::<Value>(result)
        .ok()
        .and_then(|v| crate::fork::export::summary_md::extract(&v))
        .is_some()
}

/// True if the meeting's summary was replaced and can be put back.
pub async fn can_undo(pool: &SqlitePool, meeting_id: &str) -> Result<bool, sqlx::Error> {
    Ok(
        sqlx::query("SELECT 1 FROM fork_summary_undo WHERE meeting_id = ?")
            .bind(meeting_id)
            .fetch_optional(pool)
            .await?
            .is_some(),
    )
}

/// Puts back the summary kept by the last [`replace_summary`] and forgets
/// it, so undo works exactly once.
pub async fn undo_replace(
    pool: &SqlitePool,
    meeting_id: &str,
) -> Result<Result<(), Refused>, sqlx::Error> {
    // Reads, then writes: the write lock is taken up front (see `db_lock`).
    let mut tx = begin_write(pool).await?;
    let kept: Option<(String,)> =
        sqlx::query_as("SELECT result FROM fork_summary_undo WHERE meeting_id = ?")
            .bind(meeting_id)
            .fetch_optional(&mut *tx)
            .await?;
    let Some((previous,)) = kept else {
        tx.rollback().await?;
        return Ok(Err(Refused::NothingToUndo));
    };
    let status: Option<(String,)> =
        sqlx::query_as("SELECT status FROM summary_processes WHERE meeting_id = ?")
            .bind(meeting_id)
            .fetch_optional(&mut *tx)
            .await?;
    if status.as_ref().is_some_and(|(s,)| generating(s)) {
        tx.rollback().await?;
        return Ok(Err(Refused::Generating));
    }
    write_summary(&mut tx, meeting_id, &previous).await?;
    sqlx::query("DELETE FROM fork_summary_undo WHERE meeting_id = ?")
        .bind(meeting_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Ok(()))
}

/// Forgets the kept summary: a newly generated summary is the one to keep.
pub async fn clear_undo(pool: &SqlitePool, meeting_id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM fork_summary_undo WHERE meeting_id = ?")
        .bind(meeting_id)
        .execute(pool)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork::db_lock::test_support::FileDb;
    use crate::fork::export::store::test_support::*;

    fn new<'a>(name: &'a str, markdown: &'a str) -> NewOutput<'a> {
        NewOutput {
            action_id: "builtin-follow-up-email",
            name,
            markdown,
            model: Some("ollama:llama3.1"),
        }
    }

    async fn summary(pool: &SqlitePool, meeting_id: &str) -> Option<String> {
        sqlx::query_as::<_, (Option<String>,)>(
            "SELECT result FROM summary_processes WHERE meeting_id = ?",
        )
        .bind(meeting_id)
        .fetch_one(pool)
        .await
        .unwrap()
        .0
    }

    const GENERATED: &str = r###"{"markdown":"## Decisions\n- Long version","english_cache":{"source":{"template_id":"standard_meeting"}}}"###;

    async fn meeting_with_summary(pool: &SqlitePool, id: &str) {
        insert_meeting(pool, id, "Sync", "2026-12-03T10:00:00+00:00", None).await;
        insert_summary(pool, id, "completed", Some(GENERATED)).await;
    }

    #[tokio::test]
    async fn saving_the_same_name_again_replaces_the_output_ignoring_case() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-03T10:00:00+00:00", None).await;
        let first = save_output(&pool, "m1", &new("Follow-up email", "v1"))
            .await
            .unwrap()
            .unwrap();
        assert!(first.id.starts_with("output-"));
        assert_eq!(first.model.as_deref(), Some("ollama:llama3.1"));
        let second = save_output(
            &pool,
            "m1",
            &NewOutput {
                action_id: "prompt-9",
                name: "FOLLOW-UP EMAIL",
                markdown: "v2",
                model: None,
            },
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(second.id, first.id, "same output");
        assert_eq!(second.created_at, first.created_at);
        assert_eq!(second.name, "FOLLOW-UP EMAIL");
        assert_eq!(second.markdown, "v2");
        assert_eq!(second.action_id, "prompt-9");
        assert_eq!(second.model, None);
        assert_eq!(outputs(&pool, "m1").await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn names_that_differ_only_in_non_ascii_case_are_the_same_output() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-03T10:00:00+00:00", None).await;
        let first = save_output(&pool, "m1", &new("Résumé", "v1"))
            .await
            .unwrap()
            .unwrap();
        let second = save_output(&pool, "m1", &new("RÉSUMÉ", "v2"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(second.id, first.id);
        assert_eq!(second.name, "RÉSUMÉ");
        let third = save_output(&pool, "m1", &new("ärger", "v3"))
            .await
            .unwrap()
            .unwrap();
        save_output(&pool, "m1", &new("Ärger", "v4")).await.unwrap();
        let all = outputs(&pool, "m1").await.unwrap();
        assert_eq!(all.len(), 2);
        let umlaut = all.iter().find(|o| o.id == third.id).unwrap();
        assert_eq!(
            (umlaut.name.as_str(), umlaut.markdown.as_str()),
            ("Ärger", "v4")
        );
        // Another meeting's output of the same name is a different one.
        insert_meeting(&pool, "m2", "Other", "2026-12-03T11:00:00+00:00", None).await;
        let other = save_output(&pool, "m2", &new("résumé", "x"))
            .await
            .unwrap()
            .unwrap();
        assert_ne!(other.id, first.id);
    }

    #[tokio::test]
    async fn outputs_are_listed_by_name_per_meeting() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "A", "2026-12-03T10:00:00+00:00", None).await;
        insert_meeting(&pool, "m2", "B", "2026-12-03T11:00:00+00:00", None).await;
        for name in ["slack update", "Board pack", "Follow-up email"] {
            save_output(&pool, "m1", &new(name, "x")).await.unwrap();
        }
        save_output(&pool, "m2", &new("Other", "x")).await.unwrap();
        let names: Vec<String> = outputs(&pool, "m1")
            .await
            .unwrap()
            .into_iter()
            .map(|o| o.name)
            .collect();
        assert_eq!(names, vec!["Board pack", "Follow-up email", "slack update"]);
        assert!(outputs(&pool, "nope").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn saving_to_a_deleted_meeting_saves_nothing() {
        let pool = pool().await;
        assert_eq!(
            save_output(&pool, "gone", &new("Email", "x"))
                .await
                .unwrap(),
            None
        );
        let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM fork_meeting_outputs")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count.0, 0);
    }

    #[tokio::test]
    async fn delete_removes_one_output_and_says_which_meeting() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "A", "2026-12-03T10:00:00+00:00", None).await;
        let a = save_output(&pool, "m1", &new("A", "x"))
            .await
            .unwrap()
            .unwrap();
        save_output(&pool, "m1", &new("B", "x")).await.unwrap();
        assert_eq!(
            delete_output(&pool, &a.id).await.unwrap().as_deref(),
            Some("m1")
        );
        assert_eq!(delete_output(&pool, &a.id).await.unwrap(), None);
        assert_eq!(outputs(&pool, "m1").await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn outputs_and_undo_go_with_the_meeting() {
        let pool = pool().await;
        meeting_with_summary(&pool, "m1").await;
        save_output(&pool, "m1", &new("A", "x")).await.unwrap();
        replace_summary(&pool, "m1", "Short")
            .await
            .unwrap()
            .unwrap();
        sqlx::query("DELETE FROM meetings WHERE id = 'm1'")
            .execute(&pool)
            .await
            .unwrap();
        assert!(outputs(&pool, "m1").await.unwrap().is_empty());
        assert!(!can_undo(&pool, "m1").await.unwrap());
    }

    #[tokio::test]
    async fn replace_keeps_the_old_summary_and_undo_restores_it_exactly_once() {
        let pool = pool().await;
        meeting_with_summary(&pool, "m1").await;
        assert!(!can_undo(&pool, "m1").await.unwrap());

        replace_summary(&pool, "m1", "## Decisions\n- Short")
            .await
            .unwrap()
            .unwrap();
        let replaced: Value = serde_json::from_str(&summary(&pool, "m1").await.unwrap()).unwrap();
        assert_eq!(
            replaced,
            serde_json::json!({"markdown": "## Decisions\n- Short"})
        );
        assert_eq!(
            crate::fork::export::summary_md::extract(&replaced).as_deref(),
            Some("## Decisions\n- Short"),
            "the export reads it like any summary"
        );
        assert!(can_undo(&pool, "m1").await.unwrap());

        undo_replace(&pool, "m1").await.unwrap().unwrap();
        assert_eq!(summary(&pool, "m1").await.as_deref(), Some(GENERATED));
        assert!(!can_undo(&pool, "m1").await.unwrap());
        assert_eq!(
            undo_replace(&pool, "m1").await.unwrap(),
            Err(Refused::NothingToUndo)
        );
        assert_eq!(summary(&pool, "m1").await.as_deref(), Some(GENERATED));
    }

    #[tokio::test]
    async fn a_second_replace_keeps_only_the_summary_just_before_it() {
        let pool = pool().await;
        meeting_with_summary(&pool, "m1").await;
        replace_summary(&pool, "m1", "first")
            .await
            .unwrap()
            .unwrap();
        replace_summary(&pool, "m1", "second")
            .await
            .unwrap()
            .unwrap();
        undo_replace(&pool, "m1").await.unwrap().unwrap();
        assert_eq!(
            summary(&pool, "m1").await.as_deref(),
            Some(r#"{"markdown":"first"}"#)
        );
        assert!(!can_undo(&pool, "m1").await.unwrap());
    }

    #[tokio::test]
    async fn clearing_forgets_the_kept_summary() {
        let pool = pool().await;
        meeting_with_summary(&pool, "m1").await;
        replace_summary(&pool, "m1", "Short")
            .await
            .unwrap()
            .unwrap();
        clear_undo(&pool, "m1").await.unwrap();
        assert!(!can_undo(&pool, "m1").await.unwrap());
        assert_eq!(
            undo_replace(&pool, "m1").await.unwrap(),
            Err(Refused::NothingToUndo)
        );
        assert_eq!(
            summary(&pool, "m1").await.as_deref(),
            Some(r#"{"markdown":"Short"}"#)
        );
    }

    #[tokio::test]
    async fn replace_is_refused_without_a_summary_or_while_one_is_generated() {
        let pool = pool().await;
        assert_eq!(
            replace_summary(&pool, "gone", "x").await.unwrap(),
            Err(Refused::NoMeeting)
        );
        insert_meeting(&pool, "m1", "A", "2026-12-03T10:00:00+00:00", None).await;
        assert_eq!(
            replace_summary(&pool, "m1", "x").await.unwrap(),
            Err(Refused::NoSummary)
        );
        insert_summary(&pool, "m1", "failed", None).await;
        assert_eq!(
            replace_summary(&pool, "m1", "x").await.unwrap(),
            Err(Refused::NoSummary)
        );
        insert_summary(&pool, "m1", "PENDING", Some(GENERATED)).await;
        assert_eq!(
            replace_summary(&pool, "m1", "x").await.unwrap(),
            Err(Refused::Generating)
        );
        insert_summary(&pool, "m1", "processing", Some(GENERATED)).await;
        assert_eq!(
            replace_summary(&pool, "m1", "x").await.unwrap(),
            Err(Refused::Generating)
        );
        assert!(!can_undo(&pool, "m1").await.unwrap());
        assert_eq!(summary(&pool, "m1").await.as_deref(), Some(GENERATED));
    }

    #[tokio::test]
    async fn text_the_summary_editor_could_not_save_is_refused() {
        let pool = pool().await;
        meeting_with_summary(&pool, "m1").await;
        // The cases the upstream save check refuses (its own tests, plus markers).
        for bad in [
            "   ",
            "```\r\n```",
            "<think>private</think>",
            "Visible\n<think>private</think>",
            "Visible <think> never closed",
            "Visible</thinking>",
        ] {
            assert_eq!(
                replace_summary(&pool, "m1", bad).await.unwrap(),
                Err(Refused::NotUsable),
                "{:?}",
                bad
            );
        }
        assert!(!can_undo(&pool, "m1").await.unwrap());
        assert_eq!(summary(&pool, "m1").await.as_deref(), Some(GENERATED));
    }

    #[tokio::test]
    async fn a_replaced_summary_passes_the_editor_s_save_check() {
        let pool = pool().await;
        meeting_with_summary(&pool, "m1").await;
        replace_summary(&pool, "m1", "## Decisions\n- Short")
            .await
            .unwrap()
            .unwrap();
        let stored: Value = serde_json::from_str(&summary(&pool, "m1").await.unwrap()).unwrap();
        let markdown = stored["markdown"].as_str().unwrap();
        assert_eq!(markdown, "## Decisions\n- Short");
        assert!(usable_as_summary(markdown));
        assert_eq!(
            stored.as_object().unwrap().keys().collect::<Vec<_>>(),
            vec!["markdown"],
            "only keys the editor's check reads"
        );
    }

    /// Every column of the meeting's `summary_processes` row (SQL-quoted,
    /// by name) and the meeting's `updated_at`.
    async fn summary_row(pool: &SqlitePool, meeting_id: &str) -> (Vec<(String, String)>, String) {
        let columns: Vec<(String,)> =
            sqlx::query_as("SELECT name FROM pragma_table_info('summary_processes') ORDER BY cid")
                .fetch_all(pool)
                .await
                .unwrap();
        let mut row = Vec::new();
        for (column,) in columns {
            let (value,): (String,) = sqlx::query_as(&format!(
                "SELECT quote(\"{}\") FROM summary_processes WHERE meeting_id = ?",
                column
            ))
            .bind(meeting_id)
            .fetch_one(pool)
            .await
            .unwrap();
            row.push((column, value));
        }
        let (meeting_updated,): (String,) =
            sqlx::query_as("SELECT quote(updated_at) FROM meetings WHERE id = ?")
                .bind(meeting_id)
                .fetch_one(pool)
                .await
                .unwrap();
        (row, meeting_updated)
    }

    /// Pins "Replace summary" to the app's own save: if upstream changes what
    /// `update_meeting_summary` writes, this fails and F11 must follow.
    #[tokio::test]
    async fn replace_writes_what_the_app_s_own_summary_save_writes() {
        use crate::database::repositories::summary::SummaryProcessesRepository;
        let markdown = "## Decisions\n- Short, with \"quotes\" and é";
        let (upstream, ours) = (pool().await, pool().await);
        for pool in [&upstream, &ours] {
            meeting_with_summary(pool, "m1").await;
        }
        let before = summary_row(&upstream, "m1").await;
        assert!(SummaryProcessesRepository::update_meeting_summary(
            &upstream,
            "m1",
            &serde_json::json!({ "markdown": markdown })
        )
        .await
        .unwrap());
        replace_summary(&ours, "m1", markdown)
            .await
            .unwrap()
            .unwrap();
        let (theirs, theirs_meeting) = summary_row(&upstream, "m1").await;
        let (mine, mine_meeting) = summary_row(&ours, "m1").await;
        let names: Vec<&str> = theirs.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            mine.iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>()
        );
        for ((name, a), (_, b)) in theirs.iter().zip(&mine) {
            if name == "updated_at" {
                // Both write the time of the save, as text in the same form.
                let time = |quoted: &str| {
                    let text = quoted.trim_matches('\'');
                    assert!(quoted.starts_with('\''), "{} is text", quoted);
                    crate::fork::export::gather::parse_db_time(text)
                        .unwrap_or_else(|| panic!("{} is a time", text))
                };
                let earlier = &before.0.iter().find(|(n, _)| n == "updated_at").unwrap().1;
                assert!(time(a) > time(earlier) && time(b) > time(earlier));
            } else {
                assert_eq!(a, b, "column {}", name);
            }
        }
        assert_ne!(theirs_meeting, before.1, "upstream touches the meeting");
        assert_ne!(mine_meeting, before.1, "so does Replace summary");
    }

    #[tokio::test]
    async fn undo_is_refused_while_a_summary_is_generated() {
        let pool = pool().await;
        meeting_with_summary(&pool, "m1").await;
        replace_summary(&pool, "m1", "Short")
            .await
            .unwrap()
            .unwrap();
        sqlx::query("UPDATE summary_processes SET status = 'PENDING' WHERE meeting_id = 'm1'")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            undo_replace(&pool, "m1").await.unwrap(),
            Err(Refused::Generating)
        );
        assert!(can_undo(&pool, "m1").await.unwrap());
    }

    #[tokio::test]
    async fn replace_is_one_transaction() {
        let pool = pool().await;
        meeting_with_summary(&pool, "m1").await;
        // Make the summary write fail after the undo row has been written.
        sqlx::query(
            "CREATE TRIGGER fail_summary_write BEFORE UPDATE ON summary_processes
             BEGIN SELECT RAISE(ABORT, 'disk full'); END",
        )
        .execute(&pool)
        .await
        .unwrap();
        assert!(replace_summary(&pool, "m1", "Short").await.is_err());
        assert!(
            !can_undo(&pool, "m1").await.unwrap(),
            "no undo row left behind"
        );
        assert_eq!(summary(&pool, "m1").await.as_deref(), Some(GENERATED));
    }

    /// Runs `write` while another connection holds the write lock for 200 ms:
    /// it must wait for the lock and succeed, not fail at once.
    async fn while_another_writes<T, F>(db: &FileDb, write: F) -> T
    where
        F: std::future::Future<Output = Result<T, sqlx::Error>>,
    {
        let holder = db.hold_write_lock("m1").await;
        let committing = holder.committing();
        let release = holder.release_after(std::time::Duration::from_millis(200));
        let result = write.await.expect("waits instead of failing");
        assert!(committing.load(std::sync::atomic::Ordering::SeqCst));
        release.await.unwrap();
        result
    }

    #[tokio::test]
    async fn saving_replacing_and_undoing_wait_for_another_writer() {
        let db = FileDb::new().await;
        meeting_with_summary(&db.pool, "m1").await;
        let pool = &db.pool;
        let saved = while_another_writes(&db, save_output(pool, "m1", &new("Email", "Hi"))).await;
        assert!(saved.is_some());
        while_another_writes(&db, replace_summary(pool, "m1", "Short"))
            .await
            .unwrap();
        while_another_writes(&db, undo_replace(pool, "m1"))
            .await
            .unwrap();
        assert_eq!(summary(pool, "m1").await.as_deref(), Some(GENERATED));
    }
}
