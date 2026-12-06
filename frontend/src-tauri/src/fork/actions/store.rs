//! FORK: F10 - reads and writes `fork_actions`, `fork_decisions` and
//! `fork_action_runs`. Actions and decisions are private meeting content:
//! nothing here logs their text.
//!
//! Rows with `deleted = 1` (tombstones: extracted items I deleted) are never
//! returned, except by the functions named `*_including_deleted`.

use std::cmp::Ordering;
use std::collections::HashMap;

use chrono::{SecondsFormat, Utc};
use sqlx::{Sqlite, SqlitePool, Transaction};

use super::model::{
    Action, Decision, OpenAction, Run, Stored, ORIGIN_MANUAL, ORIGIN_MODEL, ORIGIN_NOTES,
    STATUS_DONE, STATUS_FAILED, STATUS_RUNNING,
};
use crate::fork::db_lock::begin_write;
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
    Option<String>,
);
type DecisionRow = (String, String, String, Option<f64>, String, bool);
type DecisionRowWithDeleted = (
    String,
    String,
    String,
    Option<f64>,
    String,
    bool,
    bool,
    Option<String>,
);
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

/// `source_text` of a new row: its text as extracted, or `None` for an item
/// I added. Edits never change it, so re-extraction still recognises an item
/// I reworded.
fn source_text<'a>(origin: &str, text: &'a str) -> Option<&'a str> {
    (origin != ORIGIN_MANUAL).then_some(text)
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
        "SELECT {}, deleted, source_text FROM fork_actions WHERE meeting_id = ? ORDER BY position, rowid",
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
            source_text: r.13,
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

/// Open actions across all meetings. Shared with the query-plan test, so the
/// test checks exactly the SQL the app runs.
const OPEN_ACTIONS_SQL: &str =
    "SELECT a.id, a.meeting_id, a.task, a.owner, a.owner_is_me, a.due, a.due_text, a.at_seconds,
            a.done, a.done_at, a.origin, a.edited, m.title, mm.started_at, m.created_at
     FROM fork_actions a
     JOIN meetings m ON m.id = a.meeting_id
     LEFT JOIN fork_meeting_meta mm ON mm.meeting_id = a.meeting_id
     WHERE a.done = 0 AND a.deleted = 0
     ORDER BY a.meeting_id, a.position, a.rowid";

/// Open actions of the meetings in a JSON array bound as the one parameter.
const OPEN_ACTIONS_FOR_SQL: &str =
    "SELECT a.id, a.meeting_id, a.task, a.owner, a.owner_is_me, a.due, a.due_text, a.at_seconds,
            a.done, a.done_at, a.origin, a.edited, m.title, mm.started_at, m.created_at
     FROM fork_actions a
     JOIN meetings m ON m.id = a.meeting_id
     LEFT JOIN fork_meeting_meta mm ON mm.meeting_id = a.meeting_id
     WHERE a.done = 0 AND a.deleted = 0
       AND a.meeting_id IN (SELECT value FROM json_each(?))
     ORDER BY a.meeting_id, a.position, a.rowid";

/// How many open actions one meeting has.
const OPEN_COUNT_SQL: &str =
    "SELECT COUNT(*) FROM fork_actions WHERE meeting_id = ? AND done = 0 AND deleted = 0";

async fn open_query(
    pool: &SqlitePool,
    meeting_ids: Option<&[String]>,
) -> Result<Vec<OpenAction>, sqlx::Error> {
    let sql = if meeting_ids.is_some() {
        OPEN_ACTIONS_FOR_SQL
    } else {
        OPEN_ACTIONS_SQL
    };
    let mut query = sqlx::query_as::<_, OpenRow>(sql);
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
    let (count,): (i64,) = sqlx::query_as(OPEN_COUNT_SQL)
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
            done, done_at, origin, edited, deleted, position, created_at, updated_at, source_text)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, ?, ?, ?, ?)",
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
    .bind(source_text(&action.origin, &action.task))
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Adds an action after the meeting's existing ones (tombstones count for
/// the position) and returns it as stored. The caller sets `id`, `origin`
/// and the fields; `done_at` is filled in when `done` is set without it.
pub async fn insert_action(pool: &SqlitePool, action: &Action) -> Result<Action, sqlx::Error> {
    // Reads, then writes: the write lock is taken up front (see `db_lock`).
    let mut tx = begin_write(pool).await?;
    let position = next_position(&mut tx, "fork_actions", &action.meeting_id).await?;
    insert_action_at(&mut tx, action, action.edited, position).await?;
    tx.commit().await?;
    action_or_missing(pool, &action.id).await
}

async fn action_or_missing(pool: &SqlitePool, id: &str) -> Result<Action, sqlx::Error> {
    action(pool, id).await?.ok_or(sqlx::Error::RowNotFound)
}

/// Saves my changes to an action's task, owner, "mine" and due date and
/// marks it `edited`; `source_text` (the task as extracted) is kept. Returns the action as stored, or `None` if it does not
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

/// Removes a row I added (`manual`), or makes an extracted one a tombstone,
/// in one transaction. `table` is one of two fixed names, never user text.
/// Returns the row's meeting id, or `None` if there was nothing to delete.
async fn delete_item(
    pool: &SqlitePool,
    table: &str,
    id: &str,
) -> Result<Option<String>, sqlx::Error> {
    // Reads, then writes: the write lock is taken up front (see `db_lock`).
    let mut tx = begin_write(pool).await?;
    let row: Option<(String, String)> = sqlx::query_as(&format!(
        "SELECT meeting_id, origin FROM {} WHERE id = ? AND deleted = 0",
        table
    ))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((meeting_id, origin)) = row else {
        return Ok(None);
    };
    if origin == ORIGIN_MANUAL {
        sqlx::query(&format!("DELETE FROM {} WHERE id = ?", table))
            .bind(id)
            .execute(&mut *tx)
            .await?;
    } else {
        sqlx::query(&format!(
            "UPDATE {} SET deleted = 1, updated_at = ? WHERE id = ?",
            table
        ))
        .bind(now())
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(Some(meeting_id))
}

/// Deletes an action. One I added (`manual`) is removed; an extracted one
/// (`model` or `notes`) becomes a tombstone so re-extraction does not bring
/// it back. Returns the meeting id of the deleted action (to re-export that
/// meeting), or `None` if there was nothing to delete.
pub async fn delete_action(pool: &SqlitePool, id: &str) -> Result<Option<String>, sqlx::Error> {
    delete_item(pool, "fork_actions", id).await
}

/// Undoes deleting an extracted action: clears its tombstone and returns it
/// exactly as it was (origin, done state, transcript time and position
/// unchanged); its `meeting_id` names the meeting to re-export. `None` if the
/// id is unknown or the row is not a tombstone. An
/// action I added (`manual`) leaves no tombstone: re-insert it with
/// [`insert_action`] instead.
pub async fn restore_action(pool: &SqlitePool, id: &str) -> Result<Option<Action>, sqlx::Error> {
    // Writes first, so a plain BEGIN waits for the lock (see `db_lock`).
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
        "SELECT {}, deleted, source_text FROM fork_decisions WHERE meeting_id = ? ORDER BY position, rowid",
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
            source_text: r.7,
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
            position, created_at, updated_at, source_text)
         VALUES (?, ?, ?, ?, ?, ?, 0, ?, ?, ?, ?)",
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
    .bind(source_text(&decision.origin, &decision.decision))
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
    // Reads, then writes: the write lock is taken up front (see `db_lock`).
    let mut tx = begin_write(pool).await?;
    let position = next_position(&mut tx, "fork_decisions", &decision.meeting_id).await?;
    insert_decision_at(&mut tx, decision, decision.edited, position).await?;
    tx.commit().await?;
    self::decision(pool, &decision.id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// Saves my change to a decision's text and marks it `edited`;
/// `source_text` (the text as extracted) is kept. Returns the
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
/// Returns the meeting id of the deleted decision, or `None` if there was
/// nothing to delete.
pub async fn delete_decision(pool: &SqlitePool, id: &str) -> Result<Option<String>, sqlx::Error> {
    delete_item(pool, "fork_decisions", id).await
}

/// Undoes deleting an extracted decision, as [`restore_action`] does for an
/// action: returns it unchanged (with its `meeting_id`), or `None` if the id
/// is unknown or the row is not a tombstone.
pub async fn restore_decision(
    pool: &SqlitePool,
    id: &str,
) -> Result<Option<Decision>, sqlx::Error> {
    // Writes first, so a plain BEGIN waits for the lock (see `db_lock`).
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
//
// F10 saves an extraction in two steps, each its own transaction:
//
// 1. [`replace_notes_actions`] with the checkbox lines of my notes, before
//    the model is called, so they exist even when the call fails;
// 2. [`replace_model_items`] with the model's actions and decisions, only
//    once the model has answered. When the call fails, step 2 is skipped and
//    the previous run's model items stay exactly as they were.
//
// Both apply the F10 merge rules to their own origin only. A row is **kept**
// (never removed or changed by either function, other than its position, see
// below) when the pure functions
// [`super::model::action_is_kept`] / [`super::model::decision_is_kept`] say
// so: an action that is a tombstone, `edited`, `done` or `manual`; a decision
// that is a tombstone, `edited` or `manual`. Every other row is
// **replaceable**, and belongs to the function for its origin: `notes`
// actions to the first, `model` actions and decisions to the second.
//
// Ordering rule (decision P-13: an item I added never moves). Each function
// puts its new items, as one group in the order given, where the first
// replaceable row of its own origin was before the call; every other row
// keeps its order. `replace_model_items` does this separately for model
// actions and for model decisions (decisions have no `notes` origin). When
// the meeting had no replaceable model action (or decision) before the call
// (the first extraction, or one after a run that found none) the new ones go
// after every row.
//
// `replace_notes_actions` lists my notes actions in the order of their lines
// in the notes (decision P-12): the new ones and the kept notes actions still
// on a line (ticked, or reworded by me) form one group in that order. The
// group keeps its place in the list (decision P-13): it goes where the first
// notes action, kept or not and not deleted, was before the call, so an item
// I added stays where it was whether or not a notes line is ticked. When the
// meeting has no notes action (most meetings: no checkbox lines in the
// notes), the group, if any, goes where the first replaceable model action
// was, just before the model's, or after every row when there is none. Every
// other row, model actions included, always keeps its order: a call with no
// notes actions to place moves nothing. So, called one after the other in
// either order, the two give the same order (the notes group just before the
// model's when both are new).
// Only positions change, never content, and the meeting's actions are then
// numbered from 0 with no gaps.

/// The `WHERE` condition, after `meeting_id = ?`, of a replaceable action.
const REPLACEABLE_ACTION: &str = "deleted = 0 AND edited = 0 AND done = 0 AND origin = ?";
/// The `WHERE` condition, after `meeting_id = ?`, of a replaceable decision.
const REPLACEABLE_DECISION: &str = "deleted = 0 AND edited = 0 AND origin = ?";

fn wrong_origin(kind: &str, expected: &str, found: &str) -> sqlx::Error {
    sqlx::Error::InvalidArgument(format!(
        "a new {} must have origin `{}`, not `{}`",
        kind, expected, found
    ))
}

async fn meeting_exists(
    tx: &mut Transaction<'_, Sqlite>,
    meeting_id: &str,
) -> Result<bool, sqlx::Error> {
    let exists: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM meetings WHERE id = ?")
        .bind(meeting_id)
        .fetch_optional(&mut **tx)
        .await?;
    Ok(exists.is_some())
}

/// Every action row of the meeting, tombstones included, in list order:
/// `(id, origin, deleted, edited, done, position)`.
async fn action_rows(
    tx: &mut Transaction<'_, Sqlite>,
    meeting_id: &str,
) -> Result<Vec<(String, String, bool, bool, bool, i64)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, origin, deleted, edited, done, position FROM fork_actions
         WHERE meeting_id = ? ORDER BY position, rowid",
    )
    .bind(meeting_id)
    .fetch_all(&mut **tx)
    .await
}

/// Inserts `actions` for `meeting_id` from `position` on, as new extracted
/// items (`edited = 0`). Returns the next free position.
async fn append_actions(
    tx: &mut Transaction<'_, Sqlite>,
    meeting_id: &str,
    actions: &[Action],
    mut position: i64,
) -> Result<i64, sqlx::Error> {
    for action in actions {
        let action = Action {
            meeting_id: meeting_id.to_string(),
            ..action.clone()
        };
        insert_action_at(tx, &action, false, position).await?;
        position += 1;
    }
    Ok(position)
}

/// Step 1 of saving an extraction: replaces the meeting's replaceable
/// `notes` actions with `actions`, in one transaction (see the section
/// comment above for the kept rule and the ordering rule).
///
/// The caller passes the **already merged** new items (duplicates of kept
/// rows and tombstones dropped). Every item must have origin `notes` and an
/// id that is new, or that of a replaceable notes action this call removes;
/// it is stored for `meeting_id` with `edited = 0`, `deleted = 0`,
/// `source_text` set to its task, and `done_at` filled in if `done` is set
/// without one. Model actions and all decisions keep their content and their
/// order: no row other than a notes action ever moves.
///
/// `order` lists notes action ids in the order of the lines in my notes
/// (`extract::notes_order`): new items and kept notes actions. The notes
/// actions it names, then any new item it does not name, are ordered and
/// placed as the ordering rule above says (P-12, P-13); an id that is not a
/// notes action of the meeting is ignored.
///
/// Returns false, writing nothing, if the meeting no longer exists. Returns
/// an error, writing nothing, if an item has another origin or its id is
/// taken by a row that stays.
pub async fn replace_notes_actions(
    pool: &SqlitePool,
    meeting_id: &str,
    actions: &[Action],
    order: &[String],
) -> Result<bool, sqlx::Error> {
    if let Some(a) = actions.iter().find(|a| a.origin != ORIGIN_NOTES) {
        return Err(wrong_origin("notes action", ORIGIN_NOTES, &a.origin));
    }
    // Reads, then writes: the write lock is taken up front (see `db_lock`).
    let mut tx = begin_write(pool).await?;
    if !meeting_exists(&mut tx, meeting_id).await? {
        return Ok(false);
    }
    let rows = action_rows(&mut tx, meeting_id).await?;
    // P-13: where the first notes action (kept or not) was before this call;
    // with none, where the first replaceable model action was (the notes
    // group then comes just before the model's); with neither, last. Every
    // row above it stays, since only notes actions are removed below.
    let anchor = rows
        .iter()
        .position(|(_, origin, deleted, ..)| origin == ORIGIN_NOTES && !deleted)
        .or_else(|| {
            rows.iter()
                .position(|(_, origin, deleted, edited, done, _)| {
                    origin == ORIGIN_MODEL && !deleted && !edited && !done
                })
        });
    sqlx::query(&format!(
        "DELETE FROM fork_actions WHERE meeting_id = ? AND {}",
        REPLACEABLE_ACTION
    ))
    .bind(meeting_id)
    .bind(ORIGIN_NOTES)
    .execute(&mut *tx)
    .await?;
    let position = next_position(&mut tx, "fork_actions", meeting_id).await?;
    append_actions(&mut tx, meeting_id, actions, position).await?;

    // Every row of the meeting in its current order, then the new order (see
    // the ordering rule above), numbered from 0.
    let rows = action_rows(&mut tx, meeting_id).await?;
    let is_notes = |id: &str| {
        rows.iter()
            .any(|(row, origin, deleted, ..)| row == id && origin == ORIGIN_NOTES && !deleted)
    };
    let mut group: Vec<&str> = Vec::new();
    for id in order
        .iter()
        .map(String::as_str)
        .chain(actions.iter().map(|a| a.id.as_str()))
    {
        if is_notes(id) && !group.contains(&id) {
            group.push(id);
        }
    }
    // Every other row, in its order: no row other than a notes action moves.
    let others: Vec<&str> = rows
        .iter()
        .map(|(id, ..)| id.as_str())
        .filter(|id| !group.contains(id))
        .collect();
    // The rows above the anchor are the first rows of `others`, unchanged.
    let ordered = with_group_at(&others, &group, anchor);
    let current = rows
        .iter()
        .map(|(id, .., position)| (id.as_str(), *position));
    renumber(&mut tx, "fork_actions", current, ordered).await?;
    tx.commit().await?;
    Ok(true)
}

/// `others` in their order with `group` put in at index `at`, or after them
/// all when `at` is `None`.
fn with_group_at<'a>(others: &[&'a str], group: &[&'a str], at: Option<usize>) -> Vec<&'a str> {
    let at = at.unwrap_or(others.len()).min(others.len());
    let mut ordered = others[..at].to_vec();
    ordered.extend_from_slice(group);
    ordered.extend_from_slice(&others[at..]);
    ordered
}

/// Numbers the rows of `table` from 0 in the order of `ordered` (every row of
/// one meeting), writing only the rows whose position in `current` changes.
async fn renumber<'a>(
    tx: &mut Transaction<'_, Sqlite>,
    table: &str,
    current: impl IntoIterator<Item = (&'a str, i64)>,
    ordered: Vec<&'a str>,
) -> Result<(), sqlx::Error> {
    let current: HashMap<&str, i64> = current.into_iter().collect();
    for (new_position, id) in ordered.into_iter().enumerate() {
        let new_position = new_position as i64;
        if current.get(id) != Some(&new_position) {
            // `table` is one of two fixed names, never user text.
            sqlx::query(&format!("UPDATE {} SET position = ? WHERE id = ?", table))
                .bind(new_position)
                .bind(id)
                .execute(&mut **tx)
                .await?;
        }
    }
    Ok(())
}

/// Where in `table`'s list for the meeting the first row matching
/// `replaceable` (a `REPLACEABLE_*` condition, bound to `origin`) is: the
/// number of rows above it, or `None` if there is none.
async fn first_replaceable(
    tx: &mut Transaction<'_, Sqlite>,
    table: &str,
    replaceable: &str,
    meeting_id: &str,
    origin: &str,
) -> Result<Option<usize>, sqlx::Error> {
    // `table` and `replaceable` are fixed strings, never user text.
    let rows: Vec<(bool,)> = sqlx::query_as(&format!(
        "SELECT CASE WHEN {} THEN 1 ELSE 0 END FROM {} WHERE meeting_id = ? ORDER BY position, rowid",
        replaceable, table
    ))
    .bind(origin)
    .bind(meeting_id)
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows.iter().position(|(replaceable,)| *replaceable))
}

/// Puts the rows `group` of `table` (new, just inserted) at index `at` of the
/// meeting's list (P-13), or last when `at` is `None`; every other row keeps
/// its order. Numbers the meeting's rows from 0.
async fn place_group(
    tx: &mut Transaction<'_, Sqlite>,
    table: &str,
    meeting_id: &str,
    group: &[&str],
    at: Option<usize>,
) -> Result<(), sqlx::Error> {
    // `table` is one of two fixed names, never user text.
    let rows: Vec<(String, i64)> = sqlx::query_as(&format!(
        "SELECT id, position FROM {} WHERE meeting_id = ? ORDER BY position, rowid",
        table
    ))
    .bind(meeting_id)
    .fetch_all(&mut **tx)
    .await?;
    let others: Vec<&str> = rows
        .iter()
        .map(|(id, _)| id.as_str())
        .filter(|id| !group.contains(id))
        .collect();
    let ordered = with_group_at(&others, group, at);
    let current = rows.iter().map(|(id, position)| (id.as_str(), *position));
    renumber(tx, table, current, ordered).await
}

/// Step 2 of saving an extraction, called only when the model answered:
/// replaces the meeting's replaceable `model` actions and decisions with
/// `actions` and `decisions`, in one transaction, putting each where the
/// first replaceable model row of its kind was, or after every row if there
/// was none (see the section comment above for the kept rule and the ordering
/// rule).
///
/// The caller passes the **already merged** new items. Every item must have
/// origin `model` and an id that is new, or that of a replaceable model row
/// this call removes; it is stored as [`replace_notes_actions`] stores its
/// items. Notes actions and kept rows are left exactly as they are.
///
/// Returns false, writing nothing, if the meeting no longer exists. Returns
/// an error, writing nothing, if an item has another origin or its id is
/// taken by a row that stays.
pub async fn replace_model_items(
    pool: &SqlitePool,
    meeting_id: &str,
    actions: &[Action],
    decisions: &[Decision],
) -> Result<bool, sqlx::Error> {
    if let Some(a) = actions.iter().find(|a| a.origin != ORIGIN_MODEL) {
        return Err(wrong_origin("model action", ORIGIN_MODEL, &a.origin));
    }
    if let Some(d) = decisions.iter().find(|d| d.origin != ORIGIN_MODEL) {
        return Err(wrong_origin("model decision", ORIGIN_MODEL, &d.origin));
    }
    // Reads, then writes: the write lock is taken up front (see `db_lock`).
    let mut tx = begin_write(pool).await?;
    if !meeting_exists(&mut tx, meeting_id).await? {
        return Ok(false);
    }
    // P-13: where the first replaceable model row was before this call. Every
    // row above it stays, since only replaceable model rows are removed below.
    let action_anchor = first_replaceable(
        &mut tx,
        "fork_actions",
        REPLACEABLE_ACTION,
        meeting_id,
        ORIGIN_MODEL,
    )
    .await?;
    let decision_anchor = first_replaceable(
        &mut tx,
        "fork_decisions",
        REPLACEABLE_DECISION,
        meeting_id,
        ORIGIN_MODEL,
    )
    .await?;
    sqlx::query(&format!(
        "DELETE FROM fork_actions WHERE meeting_id = ? AND {}",
        REPLACEABLE_ACTION
    ))
    .bind(meeting_id)
    .bind(ORIGIN_MODEL)
    .execute(&mut *tx)
    .await?;
    sqlx::query(&format!(
        "DELETE FROM fork_decisions WHERE meeting_id = ? AND {}",
        REPLACEABLE_DECISION
    ))
    .bind(meeting_id)
    .bind(ORIGIN_MODEL)
    .execute(&mut *tx)
    .await?;

    let position = next_position(&mut tx, "fork_actions", meeting_id).await?;
    append_actions(&mut tx, meeting_id, actions, position).await?;
    let mut position = next_position(&mut tx, "fork_decisions", meeting_id).await?;
    for decision in decisions {
        let decision = Decision {
            meeting_id: meeting_id.to_string(),
            ..decision.clone()
        };
        insert_decision_at(&mut tx, &decision, false, position).await?;
        position += 1;
    }
    let ids: Vec<&str> = actions.iter().map(|a| a.id.as_str()).collect();
    place_group(&mut tx, "fork_actions", meeting_id, &ids, action_anchor).await?;
    let ids: Vec<&str> = decisions.iter().map(|d| d.id.as_str()).collect();
    place_group(&mut tx, "fork_decisions", meeting_id, &ids, decision_anchor).await?;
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
/// one stored. Any other status is an error and nothing is written.
pub async fn set_run(
    pool: &SqlitePool,
    meeting_id: &str,
    status: &str,
    error: Option<&str>,
    model: Option<&str>,
) -> Result<(), sqlx::Error> {
    if ![STATUS_RUNNING, STATUS_DONE, STATUS_FAILED].contains(&status) {
        return Err(sqlx::Error::InvalidArgument(format!(
            "unknown extraction status `{}`",
            status
        )));
    }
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
        let m1 = Some("m1".to_string());
        assert_eq!(delete_action(&pool, &extracted.id).await.unwrap(), m1);
        assert_eq!(delete_action(&pool, &mine.id).await.unwrap(), m1);
        assert_eq!(delete_action(&pool, &mine.id).await.unwrap(), None);
        assert_eq!(
            delete_action(&pool, &extracted.id).await.unwrap(),
            None,
            "already a tombstone"
        );
        assert_eq!(delete_action(&pool, "action-unknown").await.unwrap(), None);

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
        assert_eq!(delete_decision(&pool, &d.id).await.unwrap(), m1);
        assert_eq!(delete_decision(&pool, &manual.id).await.unwrap(), m1);
        assert_eq!(delete_decision(&pool, &d.id).await.unwrap(), None);
        assert_eq!(delete_decision(&pool, &manual.id).await.unwrap(), None);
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
        // Read first by the query (ids sort before "new"), so only the
        // tie-break on the meeting's start can put "new soon" before it.
        meeting(&pool, "aaa-oldest", "2026-10-01T10:00:00+00:00").await;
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
            add("aaa-oldest", "oldest same day", Some("2026-12-08")),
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
                "oldest same day",
                "old late",
                "new undated",
                "old undated 1",
                "old undated 2"
            ]
        );
        assert_eq!(open[0].meeting_title, "new");
        assert_eq!(open[0].meeting_started_at, "2026-12-01T10:00:00Z");
        assert_eq!(open[1].meeting_started_at, "2026-10-01T10:00:00Z");
        assert_eq!(open[2].meeting_started_at, "2026-11-01T08:00:00Z");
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
        // Speed is checked through the query plan, not the clock: a wall-clock
        // limit failed whenever the machine was busy. Each open-actions query
        // must find its rows through the open index and look meetings up by
        // key; a SCAN of any table (other than the json_each id list) would
        // mean reading every row, which gets slower as the table grows.
        for sql in [OPEN_ACTIONS_SQL, OPEN_ACTIONS_FOR_SQL, OPEN_COUNT_SQL] {
            let plan = query_plan(&pool, sql).await;
            assert!(
                plan.iter()
                    .any(|step| step.contains("USING INDEX idx_fork_actions_open")),
                "open actions not found through idx_fork_actions_open: {:?}\n{}",
                plan,
                sql
            );
            assert!(
                !plan
                    .iter()
                    .any(|step| step.starts_with("SCAN ") && !step.starts_with("SCAN json_each")),
                "full table scan: {:?}\n{}",
                plan,
                sql
            );
        }

        let started = std::time::Instant::now();
        let open = open_actions(&pool).await.unwrap();
        let took = started.elapsed();
        assert_eq!(open.len(), 2_000);
        assert_eq!(
            open_actions_for(&pool, &["m7".to_string()])
                .await
                .unwrap()
                .len(),
            10
        );
        assert_eq!(open_count(&pool, "m7").await.unwrap(), 10);
        // Secondary guard only, deliberately generous (normal is well under
        // 100 ms): catches a gross regression without failing on a busy machine.
        assert!(took.as_secs() < 5, "took {:?}", took);
    }

    /// The detail column of `EXPLAIN QUERY PLAN` for one of the store's
    /// queries, with a meeting-id parameter bound if it takes one.
    async fn query_plan(pool: &SqlitePool, sql: &str) -> Vec<String> {
        let explain = format!("EXPLAIN QUERY PLAN {}", sql);
        let mut query = sqlx::query_as::<_, (i64, i64, i64, String)>(&explain);
        match sql.matches('?').count() {
            0 => {}
            1 if sql.contains("json_each") => query = query.bind("[\"m7\"]"),
            1 => query = query.bind("m7"),
            n => panic!("unexpected {} parameters in {}", n, sql),
        }
        let rows = query.fetch_all(pool).await.unwrap();
        rows.into_iter().map(|r| r.3).collect()
    }

    /// A meeting with one row of every kind: replaceable model and notes
    /// actions, and kept ones (edited, done, manual, tombstone); a replaceable
    /// model decision and kept ones (edited, manual, tombstone).
    async fn mixed_meeting(pool: &SqlitePool, id: &str) {
        meeting(pool, id, "2026-12-05T10:00:00+00:00").await;
        insert_action(pool, &sample_action(id, "plain model", ORIGIN_MODEL))
            .await
            .unwrap();
        insert_action(pool, &sample_action(id, "plain notes", ORIGIN_NOTES))
            .await
            .unwrap();
        let edited = insert_action(pool, &sample_action(id, "edited", ORIGIN_MODEL))
            .await
            .unwrap();
        update_action(pool, &edited).await.unwrap();
        let done = insert_action(pool, &sample_action(id, "done", ORIGIN_NOTES))
            .await
            .unwrap();
        set_done(pool, &done.id, true).await.unwrap();
        insert_action(pool, &sample_action(id, "manual", ORIGIN_MANUAL))
            .await
            .unwrap();
        let tomb = insert_action(pool, &sample_action(id, "tombstone", ORIGIN_MODEL))
            .await
            .unwrap();
        delete_action(pool, &tomb.id).await.unwrap();

        insert_decision(pool, &sample_decision(id, "plain", ORIGIN_MODEL))
            .await
            .unwrap();
        let edited = insert_decision(pool, &sample_decision(id, "edited", ORIGIN_MODEL))
            .await
            .unwrap();
        update_decision(pool, &edited).await.unwrap();
        insert_decision(pool, &sample_decision(id, "manual", ORIGIN_MANUAL))
            .await
            .unwrap();
        let tomb = insert_decision(pool, &sample_decision(id, "tomb", ORIGIN_MODEL))
            .await
            .unwrap();
        delete_decision(pool, &tomb.id).await.unwrap();
    }

    fn stored_tasks(list: &[Stored<Action>]) -> Vec<&str> {
        list.iter().map(|s| s.item.task.as_str()).collect()
    }

    fn stored_decisions(list: &[Stored<Decision>]) -> Vec<&str> {
        list.iter().map(|s| s.item.decision.as_str()).collect()
    }

    fn find<'a>(list: &'a [Stored<Action>], task: &str) -> &'a Stored<Action> {
        list.iter().find(|s| s.item.task == task).unwrap()
    }

    async fn all_rows(pool: &SqlitePool, id: &str) -> (Vec<Stored<Action>>, Vec<Stored<Decision>>) {
        (
            actions_including_deleted(pool, id).await.unwrap(),
            decisions_including_deleted(pool, id).await.unwrap(),
        )
    }

    #[tokio::test]
    async fn notes_actions_are_replaced_alone_and_model_items_survive_a_failed_model_call() {
        let pool = pool().await;
        mixed_meeting(&pool, "m1").await;
        let (before, decisions_before) = all_rows(&pool, "m1").await;

        let mut ticked = sample_action("other", "new note 2", ORIGIN_NOTES);
        ticked.done = true;
        let new = [sample_action("m1", "new note 1", ORIGIN_NOTES), ticked];
        assert!(replace_notes_actions(&pool, "m1", &new, &[]).await.unwrap());
        // The model call then fails: replace_model_items is never called.

        // P-13: the notes group takes the place of "plain notes", the first
        // notes action before the call; every other row keeps its order.
        let (after, decisions_after) = all_rows(&pool, "m1").await;
        assert_eq!(
            stored_tasks(&after),
            [
                "plain model",
                "new note 1",
                "new note 2",
                "edited",
                "done",
                "manual",
                "tombstone"
            ]
        );
        for kept in before.iter().filter(|s| s.is_kept()) {
            assert_eq!(find(&after, &kept.item.task), kept, "kept row untouched");
        }
        assert_eq!(
            find(&after, "plain model"),
            find(&before, "plain model"),
            "the previous model action is still there, unchanged"
        );
        assert_eq!(decisions_after, decisions_before, "decisions untouched");
        let new_rows = &after[1..3];
        assert!(new_rows
            .iter()
            .all(|s| !s.deleted && !s.item.edited && s.item.meeting_id == "m1"));
        assert!(new_rows[1].item.done_at.is_some());
    }

    #[tokio::test]
    async fn model_items_are_replaced_alone_and_notes_actions_stay() {
        let pool = pool().await;
        mixed_meeting(&pool, "m1").await;
        let (before, decisions_before) = all_rows(&pool, "m1").await;

        assert!(replace_model_items(
            &pool,
            "m1",
            &[sample_action("m1", "new model", ORIGIN_MODEL)],
            &[sample_decision("m1", "new decision", ORIGIN_MODEL)],
        )
        .await
        .unwrap());

        // P-13: the new model items go where "plain model" and "plain" (the
        // first replaceable model action and decision) were.
        let (after, decisions_after) = all_rows(&pool, "m1").await;
        assert_eq!(
            stored_tasks(&after),
            [
                "new model",
                "plain notes",
                "edited",
                "done",
                "manual",
                "tombstone"
            ]
        );
        assert_eq!(&after[1..], &before[1..], "notes and kept rows untouched");
        assert!(!after[0].item.edited && !after[0].deleted);
        assert_eq!(
            stored_decisions(&decisions_after),
            ["new decision", "edited", "manual", "tomb"]
        );
        assert_eq!(&decisions_after[1..], &decisions_before[1..]);
    }

    #[tokio::test]
    async fn model_items_go_where_the_first_replaceable_one_was() {
        // P-13. A kept model action ("edited") and my own items around the
        // replaceable ones: the new ones take the place of the first
        // replaceable one; every other row keeps its order. With none left,
        // the next ones go last.
        let pool = pool().await;
        meeting(&pool, "m1", "2026-12-05T10:00:00+00:00").await;
        for (task, origin) in [
            ("mine above", ORIGIN_MANUAL),
            ("edited", ORIGIN_MODEL),
            ("old 1", ORIGIN_MODEL),
            ("mine between", ORIGIN_MANUAL),
            ("old 2", ORIGIN_MODEL),
            ("mine below", ORIGIN_MANUAL),
        ] {
            let a = insert_action(&pool, &sample_action("m1", task, origin))
                .await
                .unwrap();
            if task == "edited" {
                update_action(&pool, &a).await.unwrap();
            }
        }
        for (text, origin) in [
            ("my decision", ORIGIN_MANUAL),
            ("old decision", ORIGIN_MODEL),
            ("my later decision", ORIGIN_MANUAL),
        ] {
            insert_decision(&pool, &sample_decision("m1", text, origin))
                .await
                .unwrap();
        }
        let replace = |tasks: &[&str], decided: &[&str]| {
            let actions: Vec<Action> = tasks
                .iter()
                .map(|t| sample_action("m1", t, ORIGIN_MODEL))
                .collect();
            let decisions: Vec<Decision> = decided
                .iter()
                .map(|d| sample_decision("m1", d, ORIGIN_MODEL))
                .collect();
            let pool = pool.clone();
            async move {
                assert!(replace_model_items(&pool, "m1", &actions, &decisions)
                    .await
                    .unwrap());
            }
        };
        let positions = |table: &'static str| {
            let pool = pool.clone();
            async move {
                sqlx::query_as::<_, (i64,)>(&format!(
                    "SELECT position FROM {} WHERE meeting_id = 'm1' ORDER BY position",
                    table
                ))
                .fetch_all(&pool)
                .await
                .unwrap()
                .into_iter()
                .map(|p| p.0)
                .collect::<Vec<i64>>()
            }
        };

        replace(&["new 1", "new 2", "new 3"], &["new decision"]).await;
        let (after, decisions_after) = all_rows(&pool, "m1").await;
        assert_eq!(
            stored_tasks(&after),
            [
                "mine above",
                "edited",
                "new 1",
                "new 2",
                "new 3",
                "mine between",
                "mine below"
            ]
        );
        assert_eq!(
            stored_decisions(&decisions_after),
            ["my decision", "new decision", "my later decision"]
        );
        assert_eq!(positions("fork_actions").await, (0..7).collect::<Vec<_>>());
        assert_eq!(positions("fork_decisions").await, [0, 1, 2]);

        replace(&[], &[]).await;
        replace(&["later"], &["later decision"]).await;
        let (after, decisions_after) = all_rows(&pool, "m1").await;
        assert_eq!(
            stored_tasks(&after),
            [
                "mine above",
                "edited",
                "mine between",
                "mine below",
                "later"
            ],
            "no replaceable model action left to mark the place: last"
        );
        assert_eq!(
            stored_decisions(&decisions_after),
            ["my decision", "my later decision", "later decision"]
        );
        assert_eq!(positions("fork_actions").await, (0..5).collect::<Vec<_>>());
        assert_eq!(positions("fork_decisions").await, [0, 1, 2]);
    }

    #[tokio::test]
    async fn both_steps_in_either_order_give_the_same_order() {
        let pool = pool().await;
        let notes = |m: &str| {
            [
                sample_action(m, "new note 1", ORIGIN_NOTES),
                sample_action(m, "new note 2", ORIGIN_NOTES),
            ]
        };
        let model = |m: &str| {
            [
                sample_action(m, "new model 1", ORIGIN_MODEL),
                sample_action(m, "new model 2", ORIGIN_MODEL),
            ]
        };
        let decision = |m: &str| [sample_decision(m, "new decision", ORIGIN_MODEL)];

        mixed_meeting(&pool, "notes-first").await;
        assert!(
            replace_notes_actions(&pool, "notes-first", &notes("notes-first"), &[])
                .await
                .unwrap()
        );
        assert!(replace_model_items(
            &pool,
            "notes-first",
            &model("notes-first"),
            &decision("notes-first")
        )
        .await
        .unwrap());

        mixed_meeting(&pool, "model-first").await;
        assert!(replace_model_items(
            &pool,
            "model-first",
            &model("model-first"),
            &decision("model-first")
        )
        .await
        .unwrap());
        assert!(
            replace_notes_actions(&pool, "model-first", &notes("model-first"), &[])
                .await
                .unwrap()
        );

        // P-13: each group where its first replaceable row was, the model
        // actions where "plain model" was, the notes group where "plain
        // notes" was; every other row keeps its order.
        let expected = [
            "new model 1",
            "new model 2",
            "new note 1",
            "new note 2",
            "edited",
            "done",
            "manual",
            "tombstone",
        ];
        for m in ["notes-first", "model-first"] {
            let (after, decisions_after) = all_rows(&pool, m).await;
            assert_eq!(stored_tasks(&after), expected, "{}", m);
            assert_eq!(
                stored_decisions(&decisions_after),
                ["new decision", "edited", "manual", "tomb"],
                "{}",
                m
            );
            let positions: Vec<(i64,)> = sqlx::query_as(
                "SELECT position FROM fork_actions WHERE meeting_id = ? ORDER BY position",
            )
            .bind(m)
            .fetch_all(&pool)
            .await
            .unwrap();
            let mut unique: Vec<i64> = positions.iter().map(|p| p.0).collect();
            let count = unique.len();
            unique.dedup();
            assert_eq!(unique.len(), count, "no two rows share a position");
        }
    }

    #[tokio::test]
    async fn notes_actions_follow_the_given_order_where_the_first_was() {
        // P-12. "done" is a kept notes action (ticked in the app) still on a
        // line of my notes, between the two new lines. P-13: the group goes
        // where "plain notes", the first notes action before the call, was.
        let pool = pool().await;
        mixed_meeting(&pool, "m1").await;
        let (before, _) = all_rows(&pool, "m1").await;
        let done_id = find(&before, "done").item.id.clone();
        let manual_id = find(&before, "manual").item.id.clone();
        let new = [
            sample_action("m1", "new note 1", ORIGIN_NOTES),
            sample_action("m1", "new note 2", ORIGIN_NOTES),
        ];
        let order = [
            new[0].id.clone(),
            done_id,
            manual_id,
            "unknown".to_string(),
            new[1].id.clone(),
        ];
        assert!(replace_notes_actions(&pool, "m1", &new, &order)
            .await
            .unwrap());

        let (after, _) = all_rows(&pool, "m1").await;
        assert_eq!(
            stored_tasks(&after),
            [
                "plain model",
                "new note 1",
                "done",
                "new note 2",
                "edited",
                "manual",
                "tombstone"
            ],
            "the notes group where \"plain notes\" was; my item is not a notes action"
        );
        for kept in before.iter().filter(|s| s.is_kept()) {
            assert_eq!(find(&after, &kept.item.task), kept, "kept row's content");
        }
        let positions: Vec<i64> = sqlx::query_as::<_, (i64,)>(
            "SELECT position FROM fork_actions WHERE meeting_id = 'm1' ORDER BY position",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.0)
        .collect();
        assert_eq!(positions, (0..7).collect::<Vec<i64>>());
    }

    #[tokio::test]
    async fn the_notes_group_keeps_its_place_with_no_kept_notes_action() {
        // P-13. No earlier notes actions: the first ones go where the first
        // replaceable model action was, and no other row moves (SF-1). Then
        // my own item goes after them, and a second call, with nothing
        // ticked, leaves the group where it was.
        let pool = pool().await;
        meeting(&pool, "m1", "2026-12-05T10:00:00+00:00").await;
        insert_action(&pool, &sample_action("m1", "plain model", ORIGIN_MODEL))
            .await
            .unwrap();
        insert_action(&pool, &sample_action("m1", "early mine", ORIGIN_MANUAL))
            .await
            .unwrap();
        let first = [
            sample_action("m1", "note 1", ORIGIN_NOTES),
            sample_action("m1", "note 2", ORIGIN_NOTES),
        ];
        assert!(replace_notes_actions(&pool, "m1", &first, &[])
            .await
            .unwrap());
        let (after, _) = all_rows(&pool, "m1").await;
        assert_eq!(
            stored_tasks(&after),
            ["note 1", "note 2", "plain model", "early mine"]
        );
        insert_action(&pool, &sample_action("m1", "late mine", ORIGIN_MANUAL))
            .await
            .unwrap();

        let again = [
            sample_action("m1", "note 0", ORIGIN_NOTES),
            sample_action("m1", "note 2", ORIGIN_NOTES),
        ];
        let order: Vec<String> = again.iter().map(|a| a.id.clone()).collect();
        assert!(replace_notes_actions(&pool, "m1", &again, &order)
            .await
            .unwrap());
        let (after, _) = all_rows(&pool, "m1").await;
        assert_eq!(
            stored_tasks(&after),
            ["note 0", "note 2", "plain model", "early mine", "late mine"],
            "the group where \"note 1\" was; the other rows keep their order"
        );
        let positions: Vec<i64> = sqlx::query_as::<_, (i64,)>(
            "SELECT position FROM fork_actions WHERE meeting_id = 'm1' ORDER BY position",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.0)
        .collect();
        assert_eq!(positions, (0..5).collect::<Vec<i64>>());
    }

    #[tokio::test]
    async fn a_notes_replace_never_moves_another_row() {
        // SF-1 / P-13. No notes action before the call: the first notes
        // group goes where the first replaceable model action was (or last),
        // and an empty group moves nothing. Every other row keeps its order.
        let pool = pool().await;
        meeting(&pool, "m1", "2026-12-05T10:00:00+00:00").await;
        for (task, origin) in [
            ("mine above", ORIGIN_MANUAL),
            ("model A", ORIGIN_MODEL),
            ("mine", ORIGIN_MANUAL),
            ("model B", ORIGIN_MODEL),
        ] {
            insert_action(&pool, &sample_action("m1", task, origin))
                .await
                .unwrap();
        }
        let tomb = insert_action(&pool, &sample_action("m1", "tombstone", ORIGIN_NOTES))
            .await
            .unwrap();
        delete_action(&pool, &tomb.id).await.unwrap();
        let (before, _) = all_rows(&pool, "m1").await;

        assert!(replace_notes_actions(&pool, "m1", &[], &[]).await.unwrap());
        assert_eq!(all_rows(&pool, "m1").await.0, before, "empty group");

        let first = [sample_action("m1", "note 1", ORIGIN_NOTES)];
        assert!(replace_notes_actions(&pool, "m1", &first, &[])
            .await
            .unwrap());
        let (after, _) = all_rows(&pool, "m1").await;
        assert_eq!(
            stored_tasks(&after),
            [
                "mine above",
                "note 1",
                "model A",
                "mine",
                "model B",
                "tombstone"
            ]
        );
        let positions: Vec<i64> = sqlx::query_as::<_, (i64,)>(
            "SELECT position FROM fork_actions WHERE meeting_id = 'm1' ORDER BY position",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.0)
        .collect();
        assert_eq!(positions, (0..6).collect::<Vec<i64>>());

        // No replaceable model action: the first notes group goes last.
        meeting(&pool, "m2", "2026-12-05T10:00:00+00:00").await;
        let mine = insert_action(&pool, &sample_action("m2", "mine", ORIGIN_MANUAL))
            .await
            .unwrap();
        let kept = insert_action(&pool, &sample_action("m2", "ticked model", ORIGIN_MODEL))
            .await
            .unwrap();
        set_done(&pool, &kept.id, true).await.unwrap();
        let first = [sample_action("m2", "note 1", ORIGIN_NOTES)];
        assert!(replace_notes_actions(&pool, "m2", &first, &[])
            .await
            .unwrap());
        let (after, _) = all_rows(&pool, "m2").await;
        assert_eq!(stored_tasks(&after), ["mine", "ticked model", "note 1"]);
        assert_eq!(after[0].item.id, mine.id);
    }

    #[tokio::test]
    async fn an_item_with_the_wrong_origin_is_rejected_and_nothing_written() {
        let pool = pool().await;
        mixed_meeting(&pool, "m1").await;
        let before = all_rows(&pool, "m1").await;

        let model_in_notes = [
            sample_action("m1", "fine", ORIGIN_NOTES),
            sample_action("m1", "wrong", ORIGIN_MODEL),
        ];
        assert!(replace_notes_actions(&pool, "m1", &model_in_notes, &[])
            .await
            .is_err());
        for (actions, decisions) in [
            (vec![sample_action("m1", "wrong", ORIGIN_NOTES)], vec![]),
            (vec![sample_action("m1", "wrong", ORIGIN_MANUAL)], vec![]),
            (vec![], vec![sample_decision("m1", "wrong", ORIGIN_MANUAL)]),
        ] {
            assert!(replace_model_items(&pool, "m1", &actions, &decisions)
                .await
                .is_err());
        }
        assert_eq!(all_rows(&pool, "m1").await, before);
    }

    #[tokio::test]
    async fn an_id_taken_by_a_row_that_stays_is_rejected_atomically() {
        let pool = pool().await;
        mixed_meeting(&pool, "m1").await;
        let before = all_rows(&pool, "m1").await;
        let manual_id = find(&before.0, "manual").item.id.clone();
        let model_id = find(&before.0, "plain model").item.id.clone();
        let tomb_decision_id = before.1[3].item.id.clone();

        // The second new item reuses a kept row's id: nothing of the call is
        // applied, not even the removal of the old rows.
        let mut clash = sample_action("m1", "clash", ORIGIN_MODEL);
        clash.id = manual_id;
        let result = replace_model_items(
            &pool,
            "m1",
            &[sample_action("m1", "new", ORIGIN_MODEL), clash],
            &[],
        )
        .await;
        assert!(result.is_err());
        assert_eq!(all_rows(&pool, "m1").await, before);

        let mut clash = sample_decision("m1", "clash", ORIGIN_MODEL);
        clash.id = tomb_decision_id;
        assert!(replace_model_items(&pool, "m1", &[], &[clash])
            .await
            .is_err());
        assert_eq!(all_rows(&pool, "m1").await, before);

        // A model action stays when notes are replaced, so its id is taken.
        let mut clash = sample_action("m1", "clash", ORIGIN_NOTES);
        clash.id = model_id;
        assert!(replace_notes_actions(&pool, "m1", &[clash], &[])
            .await
            .is_err());
        assert_eq!(all_rows(&pool, "m1").await, before);
    }

    #[tokio::test]
    async fn replacing_for_a_deleted_meeting_writes_nothing() {
        let pool = pool().await;
        assert!(!replace_notes_actions(
            &pool,
            "gone",
            &[sample_action("gone", "t", ORIGIN_NOTES)],
            &[]
        )
        .await
        .unwrap());
        assert!(!replace_model_items(
            &pool,
            "gone",
            &[sample_action("gone", "t", ORIGIN_MODEL)],
            &[sample_decision("gone", "d", ORIGIN_MODEL)]
        )
        .await
        .unwrap());
        for table in ["fork_actions", "fork_decisions"] {
            let (n,): (i64,) = sqlx::query_as(&format!("SELECT COUNT(*) FROM {}", table))
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(n, 0, "{}", table);
        }
    }

    #[tokio::test]
    async fn the_extracted_text_is_kept_through_edits_deletes_and_restores() {
        let pool = pool().await;
        meeting(&pool, "m1", "2026-12-05T10:00:00+00:00").await;
        assert!(replace_notes_actions(
            &pool,
            "m1",
            &[sample_action("m1", "Book room", ORIGIN_NOTES)],
            &[]
        )
        .await
        .unwrap());
        assert!(replace_model_items(
            &pool,
            "m1",
            &[sample_action("m1", "Send the deck", ORIGIN_MODEL)],
            &[sample_decision("m1", "Keep the price", ORIGIN_MODEL)],
        )
        .await
        .unwrap());
        insert_action(&pool, &sample_action("m1", "Mine", ORIGIN_MANUAL))
            .await
            .unwrap();
        insert_decision(&pool, &sample_decision("m1", "Mine too", ORIGIN_MANUAL))
            .await
            .unwrap();
        let (actions, decisions) = all_rows(&pool, "m1").await;
        let sources: Vec<Option<&str>> = actions.iter().map(|s| s.source_text.as_deref()).collect();
        assert_eq!(sources, [Some("Book room"), Some("Send the deck"), None]);
        let sources: Vec<Option<&str>> =
            decisions.iter().map(|s| s.source_text.as_deref()).collect();
        assert_eq!(sources, [Some("Keep the price"), None]);

        let mut model = find(&actions, "Send the deck").item.clone();
        model.task = "Send the pricing deck".into();
        update_action(&pool, &model).await.unwrap().unwrap();
        set_done(&pool, &model.id, true).await.unwrap().unwrap();
        delete_action(&pool, &model.id).await.unwrap();
        restore_action(&pool, &model.id).await.unwrap().unwrap();
        let mut decision = decisions[0].item.clone();
        decision.decision = "Keep the annual price".into();
        update_decision(&pool, &decision).await.unwrap().unwrap();
        delete_decision(&pool, &decision.id).await.unwrap();
        restore_decision(&pool, &decision.id)
            .await
            .unwrap()
            .unwrap();

        let (actions, decisions) = all_rows(&pool, "m1").await;
        let row = find(&actions, "Send the pricing deck");
        assert!(row.item.edited && row.item.done && !row.deleted);
        assert_eq!(row.source_text.as_deref(), Some("Send the deck"));
        assert_eq!(decisions[0].item.decision, "Keep the annual price");
        assert_eq!(decisions[0].source_text.as_deref(), Some("Keep the price"));
        // A tombstone keeps it too.
        delete_action(&pool, &model.id).await.unwrap();
        let (actions, _) = all_rows(&pool, "m1").await;
        let row = find(&actions, "Send the pricing deck");
        assert!(row.deleted);
        assert_eq!(row.source_text.as_deref(), Some("Send the deck"));

        // Internal only: what the screens get has no source text.
        let shown = serde_json::to_value(&actions[0].item).unwrap();
        assert!(shown.get("source_text").is_none());

        // Deleting the meeting takes every row with it.
        sqlx::query("DELETE FROM meetings WHERE id = 'm1'")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(all_rows(&pool, "m1").await, (Vec::new(), Vec::new()));
    }

    #[tokio::test]
    async fn an_unknown_run_status_is_rejected_and_nothing_written() {
        let pool = pool().await;
        meeting(&pool, "m1", "2026-12-05T10:00:00+00:00").await;
        for status in ["finished", "", "Running"] {
            assert!(set_run(&pool, "m1", status, None, None).await.is_err());
        }
        assert_eq!(run(&pool, "m1").await.unwrap(), None);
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

    // The extraction's saves while another connection is writing (the
    // export at the end of a recording): they wait for the write lock
    // instead of failing at once with "database is locked".

    #[tokio::test]
    async fn notes_save_waits_for_another_writer() {
        let db = crate::fork::db_lock::test_support::FileDb::new().await;
        meeting(&db.pool, "m1", "2026-12-05T10:00:00+00:00").await;
        let holder = db.hold_write_lock("m1").await;
        let committing = holder.committing();
        let release = holder.release_after(std::time::Duration::from_millis(200));

        let new = vec![sample_action("m1", "Ticket the bug", ORIGIN_NOTES)];
        let saved = replace_notes_actions(&db.pool, "m1", &new, &[]).await;
        assert!(saved.expect("the save waits instead of failing"));
        assert!(
            committing.load(std::sync::atomic::Ordering::SeqCst),
            "the save could only finish after the other writer let go"
        );
        release.await.unwrap();
        let stored = actions(&db.pool, "m1").await.unwrap();
        assert_eq!(tasks(&stored), ["Ticket the bug"]);
        assert_eq!(action_positions(&db.pool, "m1").await, [0]);
    }

    #[tokio::test]
    async fn model_save_waits_for_another_writer() {
        let db = crate::fork::db_lock::test_support::FileDb::new().await;
        meeting(&db.pool, "m1", "2026-12-05T10:00:00+00:00").await;
        let holder = db.hold_write_lock("m1").await;
        let committing = holder.committing();
        let release = holder.release_after(std::time::Duration::from_millis(200));

        let new = vec![sample_action("m1", "Send the deck", ORIGIN_MODEL)];
        let decided = vec![sample_decision("m1", "Ship on Friday", ORIGIN_MODEL)];
        let saved = replace_model_items(&db.pool, "m1", &new, &decided).await;
        assert!(saved.expect("the save waits instead of failing"));
        assert!(
            committing.load(std::sync::atomic::Ordering::SeqCst),
            "the save could only finish after the other writer let go"
        );
        release.await.unwrap();
        assert_eq!(
            tasks(&actions(&db.pool, "m1").await.unwrap()),
            ["Send the deck"]
        );
        assert_eq!(decisions(&db.pool, "m1").await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn adding_and_deleting_wait_for_another_writer() {
        let db = crate::fork::db_lock::test_support::FileDb::new().await;
        meeting(&db.pool, "m1", "2026-12-05T10:00:00+00:00").await;
        let pool = &db.pool;
        let wait = std::time::Duration::from_millis(200);

        let holder = db.hold_write_lock("m1").await;
        let release = holder.release_after(wait);
        let added = insert_action(pool, &sample_action("m1", "Mine", ORIGIN_MANUAL)).await;
        release.await.unwrap();
        let added = added.expect("adding an action waits instead of failing");

        let holder = db.hold_write_lock("m1").await;
        let release = holder.release_after(wait);
        let decided = insert_decision(pool, &sample_decision("m1", "Ship", ORIGIN_MANUAL)).await;
        release.await.unwrap();
        decided.expect("adding a decision waits instead of failing");

        let holder = db.hold_write_lock("m1").await;
        let release = holder.release_after(wait);
        let deleted = delete_action(pool, &added.id).await;
        release.await.unwrap();
        assert_eq!(
            deleted.expect("deleting waits instead of failing"),
            Some("m1".to_string())
        );
        assert!(actions(pool, "m1").await.unwrap().is_empty());
    }

    async fn action_positions(pool: &SqlitePool, meeting_id: &str) -> Vec<i64> {
        sqlx::query_as::<_, (i64,)>(
            "SELECT position FROM fork_actions WHERE meeting_id = ? ORDER BY position",
        )
        .bind(meeting_id)
        .fetch_all(pool)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.0)
        .collect()
    }
}
