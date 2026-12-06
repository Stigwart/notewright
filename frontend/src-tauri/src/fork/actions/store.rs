//! FORK: F10 - reads and writes `fork_actions`, `fork_decisions` and
//! `fork_action_runs`. Actions and decisions are private meeting content:
//! nothing here logs their text.
//!
//! Rows with `deleted = 1` (tombstones: extracted items I deleted) are never
//! returned, except by the functions named `*_including_deleted`.

use std::cmp::Ordering;

use chrono::{SecondsFormat, Utc};
use sqlx::{Sqlite, SqlitePool, Transaction};

use super::model::{
    Action, Decision, OpenAction, Run, Stored, ORIGIN_MANUAL, ORIGIN_MODEL, ORIGIN_NOTES,
    STATUS_FAILED, STATUS_RUNNING,
};
use crate::fork::export::gather::parse_db_time;
use crate::fork::templates::preview;

fn now() -> String {
    Utc::now().to_rfc3339()
}

const ACTION_COLUMNS: &str =
    "id, meeting_id, task, owner, owner_is_me, due, due_text, at_seconds, \
     done, done_at, origin, edited";
const DECISION_COLUMNS: &str = "id, meeting_id, decision, at_seconds, origin, edited";

type ActionRow = (
    String,
    String,
    String,
    Option<String>,
    bool,
    Option<String>,
    Option<String>,
    Option<f64>,
    bool,
    Option<String>,
    String,
    bool,
);
type ActionRowWithDeleted = (
    String,
    String,
    String,
    Option<String>,
    bool,
    Option<String>,
    Option<String>,
    Option<f64>,
    bool,
    Option<String>,
    String,
    bool,
    bool,
);
type DecisionRow = (String, String, String, Option<f64>, String, bool);
type DecisionRowWithDeleted = (String, String, String, Option<f64>, String, bool, bool);
/// An action row, then the meeting's title, stored start and save time.
type OpenRow = (
    String,
    String,
    String,
    Option<String>,
    bool,
    Option<String>,
    Option<String>,
    Option<f64>,
    bool,
    Option<String>,
    String,
    bool,
    String,
    Option<String>,
    String,
);
type RunRow = (
    String,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
);

fn action_from_row(row: ActionRow) -> Action {
    let (
        id,
        meeting_id,
        task,
        owner,
        owner_is_me,
        due,
        due_text,
        at_seconds,
        done,
        done_at,
        origin,
        edited,
    ) = row;
    Action {
        id,
        meeting_id,
        task,
        owner,
        owner_is_me,
        due,
        due_text,
        at_seconds,
        done,
        done_at,
        origin,
        edited,
    }
}

fn decision_from_row(row: DecisionRow) -> Decision {
    let (id, meeting_id, decision, at_seconds, origin, edited) = row;
    Decision {
        id,
        meeting_id,
        decision,
        at_seconds,
        origin,
        edited,
    }
}

// ---------------------------------------------------------------- actions

/// A meeting's actions in their order, without tombstones.
pub async fn actions(pool: &SqlitePool, meeting_id: &str) -> Result<Vec<Action>, sqlx::Error> {
    let rows: Vec<ActionRow> = sqlx::query_as(&format!(
        "SELECT {} FROM fork_actions WHERE meeting_id = ? AND deleted = 0 ORDER BY position, rowid",
        ACTION_COLUMNS
    ))
    .bind(meeting_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(action_from_row).collect())
}

/// Every stored action of a meeting in order, tombstones included and
/// marked: the input re-extraction merges against.
pub async fn actions_including_deleted(
    pool: &SqlitePool,
    meeting_id: &str,
) -> Result<Vec<Stored<Action>>, sqlx::Error> {
    let rows: Vec<ActionRowWithDeleted> = sqlx::query_as(&format!(
        "SELECT {}, deleted FROM fork_actions WHERE meeting_id = ? ORDER BY position, rowid",
        ACTION_COLUMNS
    ))
    .bind(meeting_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| Stored {
            item: action_from_row((r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9, r.10, r.11)),
            deleted: r.12,
        })
        .collect())
}

/// One action, or `None` if it does not exist or is a tombstone.
pub async fn action(pool: &SqlitePool, id: &str) -> Result<Option<Action>, sqlx::Error> {
    let row: Option<ActionRow> = sqlx::query_as(&format!(
        "SELECT {} FROM fork_actions WHERE id = ? AND deleted = 0",
        ACTION_COLUMNS
    ))
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(action_from_row))
}

/// The meeting's start for display and sorting: the stored start, else when
/// the meeting was saved. Returned as RFC 3339 UTC when it can be read.
fn started_at_text(started_at: Option<String>, created_at: String) -> String {
    let raw = started_at.unwrap_or(created_at);
    parse_db_time(&raw)
        .map(|t| t.to_rfc3339_opts(SecondsFormat::Secs, true))
        .unwrap_or(raw)
}

/// Due date ascending with undated last, then the meeting's start newest
/// first. Stable, so ties keep the order the query gave (position).
fn open_order(a: &OpenAction, b: &OpenAction) -> Ordering {
    let due = match (&a.action.due, &b.action.due) {
        (Some(x), Some(y)) => x.cmp(y),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    };
    due.then_with(|| {
        let start = |o: &OpenAction| parse_db_time(&o.meeting_started_at);
        start(b).cmp(&start(a))
    })
}

async fn open_query(
    pool: &SqlitePool,
    meeting_ids: Option<&[String]>,
) -> Result<Vec<OpenAction>, sqlx::Error> {
    let filter = if meeting_ids.is_some() {
        "AND a.meeting_id IN (SELECT value FROM json_each(?))"
    } else {
        ""
    };
    let sql = format!(
        "SELECT a.id, a.meeting_id, a.task, a.owner, a.owner_is_me, a.due, a.due_text, a.at_seconds,
                a.done, a.done_at, a.origin, a.edited, m.title, mm.started_at, m.created_at
         FROM fork_actions a
         JOIN meetings m ON m.id = a.meeting_id
         LEFT JOIN fork_meeting_meta mm ON mm.meeting_id = a.meeting_id
         WHERE a.done = 0 AND a.deleted = 0 {}
         ORDER BY a.meeting_id, a.position, a.rowid",
        filter
    );
    let mut query = sqlx::query_as::<_, OpenRow>(&sql);
    if let Some(ids) = meeting_ids {
        query = query.bind(serde_json::to_string(ids).unwrap_or_else(|_| "[]".into()));
    }
    let rows = query.fetch_all(pool).await?;
    let mut open: Vec<OpenAction> = rows
        .into_iter()
        .filter(|row| !preview::is_preview(&row.1))
        .map(|r| OpenAction {
            action: action_from_row((r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9, r.10, r.11)),
            meeting_title: r.12,
            meeting_started_at: started_at_text(r.13, r.14),
        })
        .collect();
    open.sort_by(open_order);
    Ok(open)
}

/// Every open action (not done, not deleted) across all meetings, with its
/// meeting's title and start. Sorted by due date (undated last), then by the
/// meeting's start, newest first; within a meeting by position.
pub async fn open_actions(pool: &SqlitePool) -> Result<Vec<OpenAction>, sqlx::Error> {
    open_query(pool, None).await
}

/// The open actions of the given meetings, sorted as `open_actions`.
pub async fn open_actions_for(
    pool: &SqlitePool,
    meeting_ids: &[String],
) -> Result<Vec<OpenAction>, sqlx::Error> {
    if meeting_ids.is_empty() {
        return Ok(Vec::new());
    }
    open_query(pool, Some(meeting_ids)).await
}

/// How many open actions a meeting has.
pub async fn open_count(pool: &SqlitePool, meeting_id: &str) -> Result<i64, sqlx::Error> {
    let (count,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM fork_actions WHERE meeting_id = ? AND done = 0 AND deleted = 0",
    )
    .bind(meeting_id)
    .fetch_one(pool)
    .await?;
    Ok(count)
}

async fn next_position(
    tx: &mut Transaction<'_, Sqlite>,
    table: &str,
    meeting_id: &str,
) -> Result<i64, sqlx::Error> {
    // `table` is one of two fixed names, never user text.
    let (next,): (i64,) = sqlx::query_as(&format!(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM {} WHERE meeting_id = ?",
        table
    ))
    .bind(meeting_id)
    .fetch_one(&mut **tx)
    .await?;
    Ok(next)
}

async fn insert_action_at(
    tx: &mut Transaction<'_, Sqlite>,
    action: &Action,
    edited: bool,
    position: i64,
) -> Result<(), sqlx::Error> {
    let stamp = now();
    let done_at = match (action.done, &action.done_at) {
        (false, _) => None,
        (true, Some(at)) => Some(at.clone()),
        (true, None) => Some(stamp.clone()),
    };
    sqlx::query(
        "INSERT INTO fork_actions (id, meeting_id, task, owner, owner_is_me, due, due_text, at_seconds,
            done, done_at, origin, edited, deleted, position, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, ?, ?, ?)",
    )
    .bind(&action.id)
    .bind(&action.meeting_id)
    .bind(&action.task)
    .bind(&action.owner)
    .bind(action.owner_is_me)
    .bind(&action.due)
    .bind(&action.due_text)
    .bind(action.at_seconds)
    .bind(action.done)
    .bind(done_at)
    .bind(&action.origin)
    .bind(edited)
    .bind(position)
    .bind(&stamp)
    .bind(&stamp)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Adds an action after the meeting's existing ones (tombstones count for
/// the position) and returns it as stored. The caller sets `id`, `origin`
/// and the fields; `done_at` is filled in when `done` is set without it.
pub async fn insert_action(pool: &SqlitePool, action: &Action) -> Result<Action, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let position = next_position(&mut tx, "fork_actions", &action.meeting_id).await?;
    insert_action_at(&mut tx, action, action.edited, position).await?;
    tx.commit().await?;
    action_or_missing(pool, &action.id).await
}

async fn action_or_missing(pool: &SqlitePool, id: &str) -> Result<Action, sqlx::Error> {
    action(pool, id).await?.ok_or(sqlx::Error::RowNotFound)
}

/// Saves my changes to an action's task, owner, "mine" and due date and
/// marks it `edited`. Returns the action as stored, or `None` if it does not
/// exist (or is a tombstone).
pub async fn update_action(
    pool: &SqlitePool,
    action: &Action,
) -> Result<Option<Action>, sqlx::Error> {
    let changed = sqlx::query(
        "UPDATE fork_actions SET task = ?, owner = ?, owner_is_me = ?, due = ?, due_text = ?,
            edited = 1, updated_at = ?
         WHERE id = ? AND deleted = 0",
    )
    .bind(&action.task)
    .bind(&action.owner)
    .bind(action.owner_is_me)
    .bind(&action.due)
    .bind(&action.due_text)
    .bind(now())
    .bind(&action.id)
    .execute(pool)
    .await?
    .rows_affected();
    if changed == 0 {
        return Ok(None);
    }
    self::action(pool, &action.id).await
}

/// Ticks or unticks an action; `done_at` is set to now or cleared. Returns
/// the action as stored, or `None` if it does not exist (or is a tombstone).
pub async fn set_done(
    pool: &SqlitePool,
    id: &str,
    done: bool,
) -> Result<Option<Action>, sqlx::Error> {
    let stamp = now();
    let changed = sqlx::query(
        "UPDATE fork_actions SET done = ?, done_at = ?, updated_at = ? WHERE id = ? AND deleted = 0",
    )
    .bind(done)
    .bind(done.then(|| stamp.clone()))
    .bind(&stamp)
    .bind(id)
    .execute(pool)
    .await?
    .rows_affected();
    if changed == 0 {
        return Ok(None);
    }
    action(pool, id).await
}

/// Deletes an action. One I added (`manual`) is removed; an extracted one
/// (`model` or `notes`) becomes a tombstone so re-extraction does not bring
/// it back. Returns false if there was nothing to delete.
pub async fn delete_action(pool: &SqlitePool, id: &str) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let removed = sqlx::query("DELETE FROM fork_actions WHERE id = ? AND origin = ?")
        .bind(id)
        .bind(ORIGIN_MANUAL)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    let tombstoned = sqlx::query(
        "UPDATE fork_actions SET deleted = 1, updated_at = ? WHERE id = ? AND deleted = 0",
    )
    .bind(now())
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(removed + tombstoned > 0)
}

/// Undoes deleting an extracted action: clears its tombstone and returns it
/// exactly as it was (origin, done state, transcript time and position
/// unchanged). `None` if the id is unknown or the row is not a tombstone. An
/// action I added (`manual`) leaves no tombstone: re-insert it with
/// [`insert_action`] instead.
pub async fn restore_action(pool: &SqlitePool, id: &str) -> Result<Option<Action>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let changed = sqlx::query(
        "UPDATE fork_actions SET deleted = 0, updated_at = ? WHERE id = ? AND deleted = 1",
    )
    .bind(now())
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if changed == 0 {
        return Ok(None);
    }
    let row: Option<ActionRow> = sqlx::query_as(&format!(
        "SELECT {} FROM fork_actions WHERE id = ?",
        ACTION_COLUMNS
    ))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(row.map(action_from_row))
}

// -------------------------------------------------------------- decisions

/// A meeting's decisions in their order, without tombstones.
pub async fn decisions(pool: &SqlitePool, meeting_id: &str) -> Result<Vec<Decision>, sqlx::Error> {
    let rows: Vec<DecisionRow> = sqlx::query_as(&format!(
        "SELECT {} FROM fork_decisions WHERE meeting_id = ? AND deleted = 0 ORDER BY position, rowid",
        DECISION_COLUMNS
    ))
    .bind(meeting_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(decision_from_row).collect())
}

/// Every stored decision of a meeting in order, tombstones included and
/// marked: the input re-extraction merges against.
pub async fn decisions_including_deleted(
    pool: &SqlitePool,
    meeting_id: &str,
) -> Result<Vec<Stored<Decision>>, sqlx::Error> {
    let rows: Vec<DecisionRowWithDeleted> = sqlx::query_as(&format!(
        "SELECT {}, deleted FROM fork_decisions WHERE meeting_id = ? ORDER BY position, rowid",
        DECISION_COLUMNS
    ))
    .bind(meeting_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| Stored {
            item: decision_from_row((r.0, r.1, r.2, r.3, r.4, r.5)),
            deleted: r.6,
        })
        .collect())
}

/// One decision, or `None` if it does not exist or is a tombstone.
pub async fn decision(pool: &SqlitePool, id: &str) -> Result<Option<Decision>, sqlx::Error> {
    let row: Option<DecisionRow> = sqlx::query_as(&format!(
        "SELECT {} FROM fork_decisions WHERE id = ? AND deleted = 0",
        DECISION_COLUMNS
    ))
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(decision_from_row))
}

async fn insert_decision_at(
    tx: &mut Transaction<'_, Sqlite>,
    decision: &Decision,
    edited: bool,
    position: i64,
) -> Result<(), sqlx::Error> {
    let stamp = now();
    sqlx::query(
        "INSERT INTO fork_decisions (id, meeting_id, decision, at_seconds, origin, edited, deleted,
            position, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, 0, ?, ?, ?)",
    )
    .bind(&decision.id)
    .bind(&decision.meeting_id)
    .bind(&decision.decision)
    .bind(decision.at_seconds)
    .bind(&decision.origin)
    .bind(edited)
    .bind(position)
    .bind(&stamp)
    .bind(&stamp)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Adds a decision after the meeting's existing ones and returns it as
/// stored. The caller sets `id`, `origin` and the text.
pub async fn insert_decision(
    pool: &SqlitePool,
    decision: &Decision,
) -> Result<Decision, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let position = next_position(&mut tx, "fork_decisions", &decision.meeting_id).await?;
    insert_decision_at(&mut tx, decision, decision.edited, position).await?;
    tx.commit().await?;
    self::decision(pool, &decision.id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// Saves my change to a decision's text and marks it `edited`. Returns the
/// decision as stored, or `None` if it does not exist (or is a tombstone).
pub async fn update_decision(
    pool: &SqlitePool,
    decision: &Decision,
) -> Result<Option<Decision>, sqlx::Error> {
    let changed = sqlx::query(
        "UPDATE fork_decisions SET decision = ?, edited = 1, updated_at = ? WHERE id = ? AND deleted = 0",
    )
    .bind(&decision.decision)
    .bind(now())
    .bind(&decision.id)
    .execute(pool)
    .await?
    .rows_affected();
    if changed == 0 {
        return Ok(None);
    }
    self::decision(pool, &decision.id).await
}

/// Deletes a decision: removed if I added it, a tombstone if extracted.
/// Returns false if there was nothing to delete.
pub async fn delete_decision(pool: &SqlitePool, id: &str) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let removed = sqlx::query("DELETE FROM fork_decisions WHERE id = ? AND origin = ?")
        .bind(id)
        .bind(ORIGIN_MANUAL)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    let tombstoned = sqlx::query(
        "UPDATE fork_decisions SET deleted = 1, updated_at = ? WHERE id = ? AND deleted = 0",
    )
    .bind(now())
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(removed + tombstoned > 0)
}

/// Undoes deleting an extracted decision, as [`restore_action`] does for an
/// action: returns it unchanged, or `None` if the id is unknown or the row is
/// not a tombstone.
pub async fn restore_decision(
    pool: &SqlitePool,
    id: &str,
) -> Result<Option<Decision>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let changed = sqlx::query(
        "UPDATE fork_decisions SET deleted = 0, updated_at = ? WHERE id = ? AND deleted = 1",
    )
    .bind(now())
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if changed == 0 {
        return Ok(None);
    }
    let row: Option<DecisionRow> = sqlx::query_as(&format!(
        "SELECT {} FROM fork_decisions WHERE id = ?",
        DECISION_COLUMNS
    ))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(row.map(decision_from_row))
}

// ------------------------------------------------------------ re-extraction

/// The storage side of the F10 merge rules, in one transaction.
///
/// Removes the meeting's **replaceable** rows and inserts `actions` and
/// `decisions` after the remaining ones, in the order given. Every **kept**
/// row is left exactly as it is, tombstones included. The rules are the
/// pure functions [`super::model::action_is_kept`] and
/// [`super::model::decision_is_kept`]:
///
/// - an action is kept when `deleted`, `edited` or `done` is set, or its
///   origin is not `model`/`notes` (i.e. `manual`); every other action is
///   replaceable;
/// - a decision is kept when `deleted` or `edited` is set, or its origin is
///   not `model`; every other decision is replaceable.
///
/// The caller passes the **already merged** new items: the result of
/// merging the new run against [`actions_including_deleted`] /
/// [`decisions_including_deleted`], with duplicates of kept rows and
/// tombstones dropped. Each new item needs a fresh `id` (or the id of a
/// replaceable row, which is removed first) and origin `model` or `notes`;
/// it is stored with `edited = 0`, `deleted = 0`, and `done_at` filled in if
/// `done` is set without one.
///
/// Returns false, writing nothing, if the meeting no longer exists.
pub async fn replace_extracted(
    pool: &SqlitePool,
    meeting_id: &str,
    actions: &[Action],
    decisions: &[Decision],
) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let exists: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM meetings WHERE id = ?")
        .bind(meeting_id)
        .fetch_optional(&mut *tx)
        .await?;
    if exists.is_none() {
        return Ok(false);
    }
    sqlx::query(
        "DELETE FROM fork_actions
         WHERE meeting_id = ? AND deleted = 0 AND edited = 0 AND done = 0 AND origin IN (?, ?)",
    )
    .bind(meeting_id)
    .bind(ORIGIN_MODEL)
    .bind(ORIGIN_NOTES)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM fork_decisions WHERE meeting_id = ? AND deleted = 0 AND edited = 0 AND origin = ?",
    )
    .bind(meeting_id)
    .bind(ORIGIN_MODEL)
    .execute(&mut *tx)
    .await?;

    let mut position = next_position(&mut tx, "fork_actions", meeting_id).await?;
    for action in actions {
        let action = Action {
            meeting_id: meeting_id.to_string(),
            ..action.clone()
        };
        insert_action_at(&mut tx, &action, false, position).await?;
        position += 1;
    }
    let mut position = next_position(&mut tx, "fork_decisions", meeting_id).await?;
    for decision in decisions {
        let decision = Decision {
            meeting_id: meeting_id.to_string(),
            ..decision.clone()
        };
        insert_decision_at(&mut tx, &decision, false, position).await?;
        position += 1;
    }
    tx.commit().await?;
    Ok(true)
}

// ------------------------------------------------------------------- runs

/// The meeting's last extraction, if there was one.
pub async fn run(pool: &SqlitePool, meeting_id: &str) -> Result<Option<Run>, sqlx::Error> {
    let row: Option<RunRow> =
        sqlx::query_as(
            "SELECT status, error, model, started_at, finished_at FROM fork_action_runs WHERE meeting_id = ?",
        )
        .bind(meeting_id)
        .fetch_optional(pool)
        .await?;
    Ok(
        row.map(|(status, error, model, started_at, finished_at)| Run {
            status,
            error,
            model,
            started_at,
            finished_at,
        }),
    )
}

/// Records the extraction's status. `running` starts a new run (start time
/// now, no finish time, no error); `done` and `failed` finish it (finish time
/// now, the start time kept). `model` is `provider:model`; a `None` keeps the
/// one stored.
pub async fn set_run(
    pool: &SqlitePool,
    meeting_id: &str,
    status: &str,
    error: Option<&str>,
    model: Option<&str>,
) -> Result<(), sqlx::Error> {
    let stamp = now();
    if status == STATUS_RUNNING {
        sqlx::query(
            "INSERT INTO fork_action_runs (meeting_id, status, error, model, started_at, finished_at)
             VALUES (?, ?, NULL, ?, ?, NULL)
             ON CONFLICT(meeting_id) DO UPDATE SET
                status = excluded.status, error = NULL, model = COALESCE(excluded.model, model),
                started_at = excluded.started_at, finished_at = NULL",
        )
        .bind(meeting_id)
        .bind(status)
        .bind(model)
        .bind(&stamp)
        .execute(pool)
        .await?;
    } else {
        sqlx::query(
            "INSERT INTO fork_action_runs (meeting_id, status, error, model, started_at, finished_at)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT(meeting_id) DO UPDATE SET
                status = excluded.status, error = excluded.error,
                model = COALESCE(excluded.model, model), finished_at = excluded.finished_at",
        )
        .bind(meeting_id)
        .bind(status)
        .bind(error)
        .bind(model)
        .bind(&stamp)
        .bind(&stamp)
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// Marks every run still `running` as `failed` with `error`: called once at
/// launch, when no extraction can be running yet. Returns how many changed.
pub async fn fail_running(pool: &SqlitePool, error: &str) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query(
        "UPDATE fork_action_runs SET status = ?, error = ?, finished_at = ? WHERE status = ?",
    )
    .bind(STATUS_FAILED)
    .bind(error)
    .bind(now())
    .bind(STATUS_RUNNING)
    .execute(pool)
    .await?
    .rows_affected())
}

#[cfg(test)]
mod tests {
    use super::super::model::test_support::{sample_action, sample_decision};
    use super::super::model::{STATUS_DONE, STATUS_FAILED};
    use super::*;
    use crate::fork::export::store::test_support::*;

    async fn meeting(pool: &SqlitePool, id: &str, created_at: &str) {
        insert_meeting(pool, id, id, created_at, None).await;
    }

    fn tasks(list: &[Action]) -> Vec<&str> {
        list.iter().map(|a| a.task.as_str()).collect()
    }

    #[tokio::test]
    async fn actions_insert_update_tick_and_read_back() {
        let pool = pool().await;
        meeting(&pool, "m1", "2026-12-05T10:00:00+00:00").await;
        let mut first = sample_action("m1", "Send the deck", ORIGIN_MANUAL);
        first.owner = Some("Ed".into());
        first.at_seconds = Some(754.0);
        let stored = insert_action(&pool, &first).await.unwrap();
        assert_eq!(stored, first);
        insert_action(&pool, &sample_action("m1", "Book the room", ORIGIN_MODEL))
            .await
            .unwrap();
        assert_eq!(
            tasks(&actions(&pool, "m1").await.unwrap()),
            ["Send the deck", "Book the room"]
        );

        let mut changed = first.clone();
        changed.task = "Send the pricing deck".into();
        changed.due = Some("2026-12-11".into());
        changed.owner_is_me = true;
        let updated = update_action(&pool, &changed).await.unwrap().unwrap();
        assert_eq!(updated.task, "Send the pricing deck");
        assert_eq!(updated.due.as_deref(), Some("2026-12-11"));
        assert!(updated.owner_is_me);
        assert!(updated.edited, "a change by hand marks it edited");
        assert_eq!(
            updated.at_seconds,
            Some(754.0),
            "the transcript link is kept"
        );

        let ticked = set_done(&pool, &first.id, true).await.unwrap().unwrap();
        assert!(ticked.done && ticked.done_at.is_some());
        let unticked = set_done(&pool, &first.id, false).await.unwrap().unwrap();
        assert!(!unticked.done && unticked.done_at.is_none());

        let mut missing = first.clone();
        missing.id = "action-missing".into();
        assert_eq!(update_action(&pool, &missing).await.unwrap(), None);
        assert_eq!(set_done(&pool, "action-missing", true).await.unwrap(), None);
    }

    #[tokio::test]
    async fn deleting_an_extracted_item_leaves_a_tombstone_and_a_manual_one_goes() {
        let pool = pool().await;
        meeting(&pool, "m1", "2026-12-05T10:00:00+00:00").await;
        let extracted = insert_action(&pool, &sample_action("m1", "From the model", ORIGIN_MODEL))
            .await
            .unwrap();
        let mine = insert_action(&pool, &sample_action("m1", "Mine", ORIGIN_MANUAL))
            .await
            .unwrap();
        assert!(delete_action(&pool, &extracted.id).await.unwrap());
        assert!(delete_action(&pool, &mine.id).await.unwrap());
        assert!(!delete_action(&pool, &mine.id).await.unwrap());
        assert!(
            !delete_action(&pool, &extracted.id).await.unwrap(),
            "already a tombstone"
        );

        assert!(actions(&pool, "m1").await.unwrap().is_empty());
        assert_eq!(action(&pool, &extracted.id).await.unwrap(), None);
        let all = actions_including_deleted(&pool, "m1").await.unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].item.id, extracted.id);
        assert!(all[0].deleted && all[0].is_kept());
        assert_eq!(update_action(&pool, &extracted).await.unwrap(), None);
        assert_eq!(set_done(&pool, &extracted.id, true).await.unwrap(), None);
        assert_eq!(open_count(&pool, "m1").await.unwrap(), 0);

        let d = insert_decision(
            &pool,
            &sample_decision("m1", "Keep the price", ORIGIN_MODEL),
        )
        .await
        .unwrap();
        let manual = insert_decision(&pool, &sample_decision("m1", "Mine", ORIGIN_MANUAL))
            .await
            .unwrap();
        assert!(delete_decision(&pool, &d.id).await.unwrap());
        assert!(delete_decision(&pool, &manual.id).await.unwrap());
        assert!(decisions(&pool, "m1").await.unwrap().is_empty());
        let all = decisions_including_deleted(&pool, "m1").await.unwrap();
        assert_eq!(all.len(), 1);
        assert!(all[0].deleted && all[0].is_kept());
    }

    #[tokio::test]
    async fn restoring_a_deleted_extracted_action_gives_it_back_unchanged() {
        let pool = pool().await;
        meeting(&pool, "m1", "2026-12-05T10:00:00+00:00").await;
        insert_action(&pool, &sample_action("m1", "before", ORIGIN_MODEL))
            .await
            .unwrap();
        let mut item = sample_action("m1", "Send the deck", ORIGIN_NOTES);
        item.owner = Some("Ed".into());
        item.at_seconds = Some(754.5);
        item.due = Some("2026-12-11".into());
        let item = insert_action(&pool, &item).await.unwrap();
        let item = set_done(&pool, &item.id, true).await.unwrap().unwrap();
        insert_action(&pool, &sample_action("m1", "after", ORIGIN_MODEL))
            .await
            .unwrap();

        delete_action(&pool, &item.id).await.unwrap();
        let restored = restore_action(&pool, &item.id).await.unwrap();
        assert_eq!(restored, Some(item.clone()), "origin, done and time kept");
        assert_eq!(
            tasks(&actions(&pool, "m1").await.unwrap()),
            ["before", "Send the deck", "after"],
            "back in its place"
        );
        assert!(actions_including_deleted(&pool, "m1")
            .await
            .unwrap()
            .iter()
            .all(|s| !s.deleted));

        assert_eq!(
            restore_action(&pool, &item.id).await.unwrap(),
            None,
            "not a tombstone"
        );
        assert_eq!(restore_action(&pool, "action-unknown").await.unwrap(), None);
        let manual = insert_action(&pool, &sample_action("m1", "mine", ORIGIN_MANUAL))
            .await
            .unwrap();
        delete_action(&pool, &manual.id).await.unwrap();
        assert_eq!(
            restore_action(&pool, &manual.id).await.unwrap(),
            None,
            "a manual item leaves no tombstone"
        );
    }

    #[tokio::test]
    async fn restoring_a_deleted_extracted_decision_gives_it_back_unchanged() {
        let pool = pool().await;
        meeting(&pool, "m1", "2026-12-05T10:00:00+00:00").await;
        let mut d = sample_decision("m1", "Keep the price", ORIGIN_MODEL);
        d.at_seconds = Some(1312.0);
        let d = insert_decision(&pool, &d).await.unwrap();
        insert_decision(&pool, &sample_decision("m1", "after", ORIGIN_MODEL))
            .await
            .unwrap();
        delete_decision(&pool, &d.id).await.unwrap();
        assert_eq!(
            restore_decision(&pool, &d.id).await.unwrap(),
            Some(d.clone())
        );
        let texts: Vec<String> = decisions(&pool, "m1")
            .await
            .unwrap()
            .into_iter()
            .map(|d| d.decision)
            .collect();
        assert_eq!(texts, ["Keep the price", "after"]);
        assert_eq!(restore_decision(&pool, &d.id).await.unwrap(), None);
        assert_eq!(
            restore_decision(&pool, "decision-unknown").await.unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn decisions_insert_update_and_read_back_in_order() {
        let pool = pool().await;
        meeting(&pool, "m1", "2026-12-05T10:00:00+00:00").await;
        let first = insert_decision(
            &pool,
            &sample_decision("m1", "Keep the price", ORIGIN_MODEL),
        )
        .await
        .unwrap();
        insert_decision(
            &pool,
            &sample_decision("m1", "Ship on Friday", ORIGIN_MANUAL),
        )
        .await
        .unwrap();
        let mut changed = first.clone();
        changed.decision = "Keep the annual price".into();
        let updated = update_decision(&pool, &changed).await.unwrap().unwrap();
        assert!(updated.edited);
        let texts: Vec<String> = decisions(&pool, "m1")
            .await
            .unwrap()
            .into_iter()
            .map(|d| d.decision)
            .collect();
        assert_eq!(texts, ["Keep the annual price", "Ship on Friday"]);
        assert_eq!(decision(&pool, &first.id).await.unwrap(), Some(updated));
    }

    #[tokio::test]
    async fn deleting_the_meeting_deletes_its_actions_decisions_and_run() {
        let pool = pool().await;
        meeting(&pool, "m1", "2026-12-05T10:00:00+00:00").await;
        insert_action(&pool, &sample_action("m1", "t", ORIGIN_MODEL))
            .await
            .unwrap();
        insert_decision(&pool, &sample_decision("m1", "d", ORIGIN_MODEL))
            .await
            .unwrap();
        set_run(&pool, "m1", STATUS_RUNNING, None, Some("ollama:llama3.1"))
            .await
            .unwrap();
        sqlx::query("DELETE FROM meetings WHERE id = 'm1'")
            .execute(&pool)
            .await
            .unwrap();
        for table in ["fork_actions", "fork_decisions", "fork_action_runs"] {
            let (n,): (i64,) = sqlx::query_as(&format!("SELECT COUNT(*) FROM {}", table))
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(n, 0, "{}", table);
        }
    }

    #[tokio::test]
    async fn open_actions_sort_by_due_date_then_newest_meeting() {
        let pool = pool().await;
        meeting(&pool, "old", "2026-11-01T10:00:00+00:00").await;
        meeting(&pool, "new", "2026-12-01T10:00:00+00:00").await;
        // A stored start wins over the save time, whatever its offset.
        sqlx::query("INSERT INTO fork_meeting_meta (meeting_id, started_at, created_at, updated_at) VALUES ('old', '2026-11-01T09:00:00+01:00', 'x', 'x')")
            .execute(&pool)
            .await
            .unwrap();
        let add = |meeting_id: &'static str, task: &'static str, due: Option<&str>| {
            let mut a = sample_action(meeting_id, task, ORIGIN_MODEL);
            a.due = due.map(str::to_string);
            a
        };
        let items = [
            add("old", "old undated 1", None),
            add("old", "old late", Some("2026-12-20")),
            add("new", "new undated", None),
            add("new", "new soon", Some("2026-12-08")),
            add("old", "old undated 2", None),
            add("old", "old done", Some("2026-12-01")),
            add("new", "new deleted", Some("2026-12-02")),
        ];
        for item in &items {
            insert_action(&pool, item).await.unwrap();
        }
        set_done(&pool, &items[5].id, true).await.unwrap();
        delete_action(&pool, &items[6].id).await.unwrap();

        let open = open_actions(&pool).await.unwrap();
        let order: Vec<&str> = open.iter().map(|o| o.action.task.as_str()).collect();
        assert_eq!(
            order,
            [
                "new soon",
                "old late",
                "new undated",
                "old undated 1",
                "old undated 2"
            ]
        );
        assert_eq!(open[0].meeting_title, "new");
        assert_eq!(open[0].meeting_started_at, "2026-12-01T10:00:00Z");
        assert_eq!(open[1].meeting_started_at, "2026-11-01T08:00:00Z");
        assert_eq!(open_count(&pool, "old").await.unwrap(), 3);
        assert_eq!(open_count(&pool, "new").await.unwrap(), 2);

        let only_old = open_actions_for(&pool, &["old".to_string()]).await.unwrap();
        assert_eq!(
            only_old
                .iter()
                .map(|o| o.action.task.as_str())
                .collect::<Vec<_>>(),
            ["old late", "old undated 1", "old undated 2"]
        );
        assert!(open_actions_for(&pool, &[]).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn open_actions_skip_preview_meetings() {
        let pool = pool().await;
        let preview_id = format!("{}abc", preview::ID_PREFIX);
        meeting(&pool, &preview_id, "2026-12-05T10:00:00+00:00").await;
        insert_action(&pool, &sample_action(&preview_id, "t", ORIGIN_MODEL))
            .await
            .unwrap();
        assert!(open_actions(&pool).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn open_actions_stay_fast_with_two_thousand_rows() {
        let pool = pool().await;
        for m in 0..200 {
            let id = format!("m{}", m);
            meeting(
                &pool,
                &id,
                &format!("2026-11-{:02}T10:00:00+00:00", m % 28 + 1),
            )
            .await;
            for n in 0..10 {
                let mut a = sample_action(&id, &format!("task {}", n), ORIGIN_MODEL);
                if n % 2 == 0 {
                    a.due = Some(format!("2026-12-{:02}", n + 1));
                }
                insert_action(&pool, &a).await.unwrap();
            }
        }
        let started = std::time::Instant::now();
        let open = open_actions(&pool).await.unwrap();
        let took = started.elapsed();
        assert_eq!(open.len(), 2_000);
        assert!(took.as_millis() < 100, "took {:?}", took);
    }

    #[tokio::test]
    async fn re_extraction_replaces_only_untouched_extracted_items() {
        let pool = pool().await;
        meeting(&pool, "m1", "2026-12-05T10:00:00+00:00").await;
        let plain_model = insert_action(&pool, &sample_action("m1", "plain model", ORIGIN_MODEL))
            .await
            .unwrap();
        let plain_notes = insert_action(&pool, &sample_action("m1", "plain notes", ORIGIN_NOTES))
            .await
            .unwrap();
        let edited = insert_action(&pool, &sample_action("m1", "edited", ORIGIN_MODEL))
            .await
            .unwrap();
        update_action(&pool, &edited).await.unwrap();
        let done = insert_action(&pool, &sample_action("m1", "done", ORIGIN_NOTES))
            .await
            .unwrap();
        set_done(&pool, &done.id, true).await.unwrap();
        let manual = insert_action(&pool, &sample_action("m1", "manual", ORIGIN_MANUAL))
            .await
            .unwrap();
        let tomb = insert_action(&pool, &sample_action("m1", "tombstone", ORIGIN_MODEL))
            .await
            .unwrap();
        delete_action(&pool, &tomb.id).await.unwrap();

        let plain_decision = insert_decision(&pool, &sample_decision("m1", "plain", ORIGIN_MODEL))
            .await
            .unwrap();
        let edited_decision =
            insert_decision(&pool, &sample_decision("m1", "edited", ORIGIN_MODEL))
                .await
                .unwrap();
        update_decision(&pool, &edited_decision).await.unwrap();
        let manual_decision =
            insert_decision(&pool, &sample_decision("m1", "manual", ORIGIN_MANUAL))
                .await
                .unwrap();
        let tomb_decision = insert_decision(&pool, &sample_decision("m1", "tomb", ORIGIN_MODEL))
            .await
            .unwrap();
        delete_decision(&pool, &tomb_decision.id).await.unwrap();

        let before_actions = actions_including_deleted(&pool, "m1").await.unwrap();
        let before_decisions = decisions_including_deleted(&pool, "m1").await.unwrap();
        let kept_actions: Vec<_> = before_actions
            .iter()
            .filter(|s| s.is_kept())
            .cloned()
            .collect();
        let kept_decisions: Vec<_> = before_decisions
            .iter()
            .filter(|s| s.is_kept())
            .cloned()
            .collect();
        assert_eq!(kept_actions.len(), 4);
        assert_eq!(kept_decisions.len(), 3);

        let mut ticked_in_notes = sample_action("other", "new ticked note", ORIGIN_NOTES);
        ticked_in_notes.done = true;
        let new_actions = [
            sample_action("m1", "new one", ORIGIN_MODEL),
            ticked_in_notes,
        ];
        let new_decisions = [sample_decision("m1", "new decision", ORIGIN_MODEL)];
        assert!(replace_extracted(&pool, "m1", &new_actions, &new_decisions)
            .await
            .unwrap());

        let after_actions = actions_including_deleted(&pool, "m1").await.unwrap();
        let after_decisions = decisions_including_deleted(&pool, "m1").await.unwrap();
        // Kept rows are untouched, in their order, followed by the new ones.
        assert_eq!(&after_actions[..4], &kept_actions[..]);
        assert_eq!(
            after_actions[4..]
                .iter()
                .map(|s| s.item.task.as_str())
                .collect::<Vec<_>>(),
            ["new one", "new ticked note"]
        );
        assert!(after_actions[4..]
            .iter()
            .all(|s| !s.deleted && !s.item.edited && s.item.meeting_id == "m1"));
        assert!(after_actions[5].item.done_at.is_some());
        assert_eq!(&after_decisions[..3], &kept_decisions[..]);
        assert_eq!(after_decisions[3].item.decision, "new decision");
        for gone in [&plain_model.id, &plain_notes.id] {
            assert!(after_actions.iter().all(|s| &s.item.id != gone));
        }
        assert!(after_decisions
            .iter()
            .all(|s| s.item.id != plain_decision.id));
        assert!(after_actions.iter().any(|s| s.item.id == manual.id));
        assert!(after_decisions
            .iter()
            .any(|s| s.item.id == manual_decision.id));

        let positions: Vec<(i64,)> = sqlx::query_as(
            "SELECT position FROM fork_actions WHERE meeting_id = 'm1' ORDER BY position",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        let positions: Vec<i64> = positions.into_iter().map(|p| p.0).collect();
        let mut unique = positions.clone();
        unique.dedup();
        assert_eq!(positions, unique, "no two rows share a position");
    }

    #[tokio::test]
    async fn re_extraction_is_all_or_nothing() {
        let pool = pool().await;
        meeting(&pool, "m1", "2026-12-05T10:00:00+00:00").await;
        let kept = insert_action(&pool, &sample_action("m1", "manual", ORIGIN_MANUAL))
            .await
            .unwrap();
        let old = insert_action(&pool, &sample_action("m1", "old", ORIGIN_MODEL))
            .await
            .unwrap();
        // The second new item reuses a kept row's id: the insert fails and
        // nothing of the run is applied.
        let mut clash = sample_action("m1", "clash", ORIGIN_MODEL);
        clash.id = kept.id.clone();
        let result = replace_extracted(
            &pool,
            "m1",
            &[sample_action("m1", "new", ORIGIN_MODEL), clash],
            &[],
        )
        .await;
        assert!(result.is_err());
        assert_eq!(
            actions(&pool, "m1").await.unwrap(),
            vec![kept.clone(), old.clone()]
        );
    }

    #[tokio::test]
    async fn re_extraction_for_a_deleted_meeting_writes_nothing() {
        let pool = pool().await;
        assert!(!replace_extracted(
            &pool,
            "gone",
            &[sample_action("gone", "t", ORIGIN_MODEL)],
            &[]
        )
        .await
        .unwrap());
        let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM fork_actions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(n, 0);
    }

    #[tokio::test]
    async fn run_status_starts_finishes_and_recovers_after_a_restart() {
        let pool = pool().await;
        meeting(&pool, "m1", "2026-12-05T10:00:00+00:00").await;
        meeting(&pool, "m2", "2026-12-05T10:00:00+00:00").await;
        assert_eq!(run(&pool, "m1").await.unwrap(), None);

        set_run(&pool, "m1", STATUS_RUNNING, None, Some("ollama:llama3.1"))
            .await
            .unwrap();
        let running = run(&pool, "m1").await.unwrap().unwrap();
        assert_eq!(running.status, STATUS_RUNNING);
        assert_eq!(running.model.as_deref(), Some("ollama:llama3.1"));
        assert_eq!(running.finished_at, None);

        set_run(
            &pool,
            "m1",
            STATUS_FAILED,
            Some("The model did not answer."),
            None,
        )
        .await
        .unwrap();
        let failed = run(&pool, "m1").await.unwrap().unwrap();
        assert_eq!(failed.status, STATUS_FAILED);
        assert_eq!(failed.error.as_deref(), Some("The model did not answer."));
        assert_eq!(failed.started_at, running.started_at);
        assert_eq!(failed.model.as_deref(), Some("ollama:llama3.1"));
        assert!(failed.finished_at.is_some());

        set_run(&pool, "m1", STATUS_RUNNING, None, None)
            .await
            .unwrap();
        let again = run(&pool, "m1").await.unwrap().unwrap();
        assert_eq!(again.error, None, "a new run clears the old error");
        assert_eq!(again.finished_at, None);
        set_run(&pool, "m1", STATUS_DONE, None, Some("claude:sonnet"))
            .await
            .unwrap();
        assert_eq!(
            run(&pool, "m1").await.unwrap().unwrap().model.as_deref(),
            Some("claude:sonnet")
        );

        set_run(&pool, "m2", STATUS_RUNNING, None, None)
            .await
            .unwrap();
        assert_eq!(
            fail_running(&pool, "Stopped when the app quit.")
                .await
                .unwrap(),
            1
        );
        let m2 = run(&pool, "m2").await.unwrap().unwrap();
        assert_eq!(m2.status, STATUS_FAILED);
        assert_eq!(m2.error.as_deref(), Some("Stopped when the app quit."));
        assert_eq!(run(&pool, "m1").await.unwrap().unwrap().status, STATUS_DONE);
    }
}
