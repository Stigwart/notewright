//! FORK: F10, RD-1 - reads and writes `fork_actions`, `fork_decisions` and
//! `fork_action_runs`. Actions and decisions are private meeting content:
//! nothing here logs their text.
//!
//! An action with no meeting is standalone: I typed or spoke it, and no
//! summary ever touches it. Rows with `deleted = 1` are meeting actions I
//! deleted (RD-27): never returned, kept so the summary does not bring them
//! back while it states the same wording.

use std::cmp::Ordering;

use chrono::{SecondsFormat, Utc};
use sqlx::{Sqlite, SqlitePool, Transaction};

use super::diff::{self, Match, Old};
use super::model::{
    new_action_id, new_decision_id, open_status, Action, Changes, Decision, ListedAction, Run,
    ACTION_DONE, ACTION_STATUSES, ORIGIN_SUMMARY, SOURCE_MEETING, STATUS_DONE, STATUS_FAILED,
    STATUS_RUNNING,
};
use super::summary::{normalise_text, Found, FoundAction};
use crate::fork::db_lock::begin_write;
use crate::fork::export::gather::parse_db_time;
use crate::fork::templates::preview;

fn now() -> String {
    Utc::now().to_rfc3339()
}

/// The columns of `Action`, for a query on `fork_actions a`.
const ACTION_COLUMNS: &str =
    "a.id, a.meeting_id, a.task, a.owner, a.owner_is_me, a.person_id, a.due, a.due_text, \
     a.at_seconds, a.done, a.done_at, a.status, a.notes, a.source, a.origin, a.edited, \
     COALESCE(a.owner_guess = 'default', 0) AS owner_check, a.created_at";
const DECISION_COLUMNS: &str = "id, meeting_id, decision, at_seconds, origin, edited";

type DecisionRow = (String, String, String, Option<f64>, String, bool);
type RunRow = (
    String,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
);

/// An action row with its meeting's title, stored start and save time, and
/// its owner's name in People.
#[derive(sqlx::FromRow)]
struct ListedRow {
    #[sqlx(flatten)]
    action: Action,
    meeting_title: Option<String>,
    meeting_started: Option<String>,
    meeting_saved: Option<String>,
    person_name: Option<String>,
    series_key: Option<String>,
    series_name: Option<String>,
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

/// A meeting's actions in their order, without the ones I deleted.
pub async fn actions(pool: &SqlitePool, meeting_id: &str) -> Result<Vec<Action>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {} FROM fork_actions a WHERE a.meeting_id = ? AND a.deleted = 0 ORDER BY a.position, a.rowid",
        ACTION_COLUMNS
    ))
    .bind(meeting_id)
    .fetch_all(pool)
    .await
}

/// One action, or `None` if it does not exist or I deleted it.
pub async fn action(pool: &SqlitePool, id: &str) -> Result<Option<Action>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {} FROM fork_actions a WHERE a.id = ? AND a.deleted = 0",
        ACTION_COLUMNS
    ))
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// The meeting's start for display and sorting: the stored start, else when
/// the meeting was saved. Returned as RFC 3339 UTC when it can be read.
fn started_at_text(started_at: Option<String>, created_at: String) -> String {
    let raw = started_at.unwrap_or(created_at);
    parse_db_time(&raw)
        .map(|t| t.to_rfc3339_opts(SecondsFormat::Secs, true))
        .unwrap_or(raw)
}

/// When the action was first seen: its meeting's start, else when I added it.
fn listed_time(a: &ListedAction) -> Option<chrono::DateTime<Utc>> {
    parse_db_time(
        a.meeting_started_at
            .as_deref()
            .unwrap_or(&a.action.created_at),
    )
}

/// Due date ascending with undated last, then newest first (by the meeting's
/// start, or when a standalone action was added). Stable, so ties keep the
/// order the query gave (position).
fn listed_order(a: &ListedAction, b: &ListedAction) -> Ordering {
    let due = match (&a.action.due, &b.action.due) {
        (Some(x), Some(y)) => x.cmp(y),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    };
    due.then_with(|| listed_time(b).cmp(&listed_time(a)))
}

/// Shared with the query-plan test, so the test checks exactly the SQL the
/// app runs. `{columns}` is `ACTION_COLUMNS`, `{filter}` one of the filters
/// below.
const LISTED_SQL: &str =
    "SELECT {columns}, m.title AS meeting_title, mm.started_at AS meeting_started,
            m.created_at AS meeting_saved, p.name AS person_name,
            COALESCE(a.series_key, c.series_key) AS series_key,
            COALESCE(NULLIF(TRIM(s.name), ''), NULLIF(TRIM(s.title), '')) AS series_name
     FROM fork_actions a
     LEFT JOIN meetings m ON m.id = a.meeting_id
     LEFT JOIN fork_meeting_meta mm ON mm.meeting_id = a.meeting_id
     LEFT JOIN fork_people p ON p.id = a.person_id
     LEFT JOIN fork_meeting_calendar c ON c.meeting_id = a.meeting_id
     LEFT JOIN fork_series s ON s.key = COALESCE(a.series_key, c.series_key)
     WHERE {filter}
     ORDER BY a.meeting_id, a.position, a.rowid";
/// Every action I can see: open and done, meeting and standalone.
const FILTER_ALL: &str = "a.deleted = 0";
const FILTER_OPEN: &str = "a.done = 0 AND a.deleted = 0";
/// Open actions of the meetings in a JSON array bound as the one parameter.
const FILTER_OPEN_FOR: &str =
    "a.done = 0 AND a.deleted = 0 AND a.meeting_id IN (SELECT value FROM json_each(?))";
/// Every action given to one person (RD-33), open and done.
const FILTER_PERSON: &str = "a.deleted = 0 AND a.person_id = ?";
/// The open actions of one series: its meetings', and mine put in it (RD-34).
const FILTER_SERIES: &str =
    "a.done = 0 AND a.deleted = 0 AND COALESCE(a.series_key, c.series_key) = ?";

fn listed_sql(filter: &str) -> String {
    LISTED_SQL
        .replace("{columns}", ACTION_COLUMNS)
        .replace("{filter}", filter)
}

/// The day the meeting started, on this Mac's clock, as `YYYY-MM-DD`.
pub async fn meeting_day(pool: &SqlitePool, meeting_id: &str) -> Option<String> {
    let (started_at, created_at): (Option<String>, String) = sqlx::query_as(
        "SELECT mm.started_at, m.created_at FROM meetings m
         LEFT JOIN fork_meeting_meta mm ON mm.meeting_id = m.id WHERE m.id = ?",
    )
    .bind(meeting_id)
    .fetch_optional(pool)
    .await
    .ok()??;
    let start = parse_db_time(&started_at.unwrap_or(created_at))?;
    Some(
        start
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d")
            .to_string(),
    )
}

/// How many open actions one meeting has.
const OPEN_COUNT_SQL: &str =
    "SELECT COUNT(*) FROM fork_actions WHERE meeting_id = ? AND done = 0 AND deleted = 0";

async fn listed_query(
    pool: &SqlitePool,
    filter: &str,
    param: Option<String>,
) -> Result<Vec<ListedAction>, sqlx::Error> {
    let sql = listed_sql(filter);
    let mut query = sqlx::query_as::<_, ListedRow>(&sql);
    if let Some(param) = param {
        query = query.bind(param);
    }
    let rows = query.fetch_all(pool).await?;
    let mut listed: Vec<ListedAction> = rows
        .into_iter()
        .filter(|row| {
            !row.action
                .meeting_id
                .as_deref()
                .is_some_and(preview::is_preview)
        })
        .map(|row| ListedAction {
            meeting_started_at: row
                .meeting_saved
                .map(|saved| started_at_text(row.meeting_started, saved)),
            action: row.action,
            meeting_title: row.meeting_title,
            person_name: row.person_name,
            series_key: row.series_key,
            series_name: row.series_name,
        })
        .collect();
    listed.sort_by(listed_order);
    Ok(listed)
}

/// Every action I can see, open and done, from meetings and standalone.
/// Sorted by due date (undated last), then newest first; within a meeting by
/// position.
pub async fn all_actions(pool: &SqlitePool) -> Result<Vec<ListedAction>, sqlx::Error> {
    listed_query(pool, FILTER_ALL, None).await
}

/// Every open action (not done, not deleted), sorted as `all_actions`.
pub async fn open_actions(pool: &SqlitePool) -> Result<Vec<ListedAction>, sqlx::Error> {
    listed_query(pool, FILTER_OPEN, None).await
}

/// The open actions of the given meetings, sorted as `all_actions`.
pub async fn open_actions_for(
    pool: &SqlitePool,
    meeting_ids: &[String],
) -> Result<Vec<ListedAction>, sqlx::Error> {
    if meeting_ids.is_empty() {
        return Ok(Vec::new());
    }
    let ids = serde_json::to_string(meeting_ids).unwrap_or_else(|_| "[]".into());
    listed_query(pool, FILTER_OPEN_FOR, Some(ids)).await
}

/// Every action given to one person, open and done, sorted as `all_actions`.
pub async fn person_actions(
    pool: &SqlitePool,
    person_id: &str,
) -> Result<Vec<ListedAction>, sqlx::Error> {
    listed_query(pool, FILTER_PERSON, Some(person_id.to_string())).await
}

/// The open actions of one series, sorted as `all_actions`.
pub async fn series_actions(
    pool: &SqlitePool,
    series_key: &str,
) -> Result<Vec<ListedAction>, sqlx::Error> {
    listed_query(pool, FILTER_SERIES, Some(series_key.to_string())).await
}

/// How many open actions each person has, by person id.
pub async fn open_counts_by_person(
    pool: &SqlitePool,
) -> Result<std::collections::HashMap<String, i64>, sqlx::Error> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT person_id, COUNT(*) FROM fork_actions
         WHERE done = 0 AND deleted = 0 AND person_id IS NOT NULL GROUP BY person_id",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().collect())
}

/// One action as the lists show it.
pub async fn listed(pool: &SqlitePool, id: &str) -> Result<Option<ListedAction>, sqlx::Error> {
    let sql = listed_sql("a.id = ? AND a.deleted = 0");
    let row: Option<ListedRow> = sqlx::query_as(&sql).bind(id).fetch_optional(pool).await?;
    Ok(row.map(|row| ListedAction {
        meeting_started_at: row
            .meeting_saved
            .map(|saved| started_at_text(row.meeting_started, saved)),
        action: row.action,
        meeting_title: row.meeting_title,
        person_name: row.person_name,
        series_key: row.series_key,
        series_name: row.series_name,
    }))
}

/// How many open actions a meeting has.
pub async fn open_count(pool: &SqlitePool, meeting_id: &str) -> Result<i64, sqlx::Error> {
    let (count,): (i64,) = sqlx::query_as(OPEN_COUNT_SQL)
        .bind(meeting_id)
        .fetch_one(pool)
        .await?;
    Ok(count)
}

#[cfg(test)]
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

/// What a row holds beside the `Action` the screens see.
#[derive(Debug, Clone, Default)]
struct Kept {
    position: i64,
    deleted: bool,
    /// RD-10: I chose the owner, or the due date.
    owner_set: bool,
    due_set: bool,
    /// RD-33: `model` | `default` when the owner was filled in for the summary.
    owner_guess: Option<String>,
    /// When the row was first written; `None` = now.
    created_at: Option<String>,
}

async fn insert_action_at(
    tx: &mut Transaction<'_, Sqlite>,
    action: &Action,
    kept: &Kept,
) -> Result<(), sqlx::Error> {
    let stamp = now();
    let done_at = match (action.done, &action.done_at) {
        (false, _) => None,
        (true, Some(at)) => Some(at.clone()),
        (true, None) => Some(stamp.clone()),
    };
    // `done` and `status` always agree.
    let status = match (action.done, action.status.as_str()) {
        (true, _) => ACTION_DONE,
        (false, ACTION_DONE) => open_status(action.owner.as_deref(), action.owner_is_me),
        (false, other) => other,
    };
    sqlx::query(
        "INSERT INTO fork_actions (id, meeting_id, task, owner, owner_is_me, person_id, due, due_text,
            at_seconds, done, done_at, status, notes, source, origin, edited, deleted, owner_set,
            due_set, owner_guess, position, created_at, updated_at, source_text)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL)",
    )
    .bind(&action.id)
    .bind(&action.meeting_id)
    .bind(&action.task)
    .bind(&action.owner)
    .bind(action.owner_is_me)
    .bind(&action.person_id)
    .bind(&action.due)
    .bind(&action.due_text)
    .bind(action.at_seconds)
    .bind(action.done)
    .bind(done_at)
    .bind(status)
    .bind(&action.notes)
    .bind(&action.source)
    .bind(&action.origin)
    .bind(action.edited)
    .bind(kept.deleted)
    .bind(kept.owner_set)
    .bind(kept.due_set)
    .bind(&kept.owner_guess)
    .bind(kept.position)
    .bind(kept.created_at.as_deref().unwrap_or(&stamp))
    .bind(&stamp)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Adds an action and returns it as stored: after the meeting's existing
/// ones (deleted ones count for the position), or standalone when it has no
/// meeting. The caller sets `id`, `origin`, `source` and the fields;
/// `done_at` is filled in when `done` is set without it.
pub async fn insert_action(pool: &SqlitePool, action: &Action) -> Result<Action, sqlx::Error> {
    // Reads, then writes: the write lock is taken up front (see `db_lock`).
    let mut tx = begin_write(pool).await?;
    let position = match &action.meeting_id {
        Some(meeting_id) => {
            let (next,): (i64,) = sqlx::query_as(
                "SELECT COALESCE(MAX(position) + 1, 0) FROM fork_actions WHERE meeting_id = ?",
            )
            .bind(meeting_id)
            .fetch_one(&mut *tx)
            .await?;
            next
        }
        None => 0,
    };
    let kept = Kept {
        position,
        ..Default::default()
    };
    insert_action_at(&mut tx, action, &kept).await?;
    tx.commit().await?;
    self::action(pool, &action.id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// Sets an action's status; `done` ticks it (`done_at` now) and any other
/// status unticks it. Returns the action as stored, or `None` if it does not
/// exist (or I deleted it). An unknown status is an error.
pub async fn set_status(
    pool: &SqlitePool,
    id: &str,
    status: &str,
) -> Result<Option<Action>, sqlx::Error> {
    if !ACTION_STATUSES.contains(&status) {
        return Err(sqlx::Error::InvalidArgument(format!(
            "unknown action status `{}`",
            status
        )));
    }
    let stamp = now();
    let done = status == ACTION_DONE;
    // A done action keeps the time it was first ticked.
    let changed = sqlx::query(
        "UPDATE fork_actions SET status = ?, done = ?,
            done_at = CASE WHEN ? THEN COALESCE(done_at, ?) ELSE NULL END, updated_at = ?
         WHERE id = ? AND deleted = 0",
    )
    .bind(status)
    .bind(done)
    .bind(done)
    .bind(&stamp)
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

/// Ticks or unticks an action. Unticked, it goes back to the status an open
/// action of its owner starts in (RD-4). Returns the action as stored, or
/// `None` if it does not exist (or I deleted it).
pub async fn set_done(
    pool: &SqlitePool,
    id: &str,
    done: bool,
) -> Result<Option<Action>, sqlx::Error> {
    let Some(current) = action(pool, id).await? else {
        return Ok(None);
    };
    if current.done == done {
        return Ok(Some(current));
    }
    let status = if done {
        ACTION_DONE
    } else {
        open_status(current.owner.as_deref(), current.owner_is_me)
    };
    set_status(pool, id, status).await
}

/// Who owns an action, as I choose it.
#[derive(Debug, Clone, PartialEq)]
pub struct Owner {
    pub name: Option<String>,
    pub is_me: bool,
    pub person_id: Option<String>,
}

/// What I changed about an action; `None` leaves a field as it is.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Edit {
    /// New wording (standalone actions only: a meeting's wording is its summary's).
    pub task: Option<String>,
    pub owner: Option<Owner>,
    /// `Some(None)` clears the due date.
    pub due: Option<Option<String>>,
    /// `Some(None)` clears the notes.
    pub notes: Option<Option<String>>,
    /// RD-34: the series of an action of my own; `Some(None)` takes it out.
    pub series: Option<Option<String>>,
}

/// Saves my changes to an action in one transaction. Choosing the owner or
/// the due date marks it as mine, so the summary no longer changes it
/// (RD-10); an open action given to someone else waits on them, and one
/// taken back from waiting is to do (RD-4). Returns the action as stored, or
/// `None` if it does not exist (or I deleted it).
pub async fn edit(pool: &SqlitePool, id: &str, edit: &Edit) -> Result<Option<Action>, sqlx::Error> {
    let mut tx = begin_write(pool).await?;
    let current: Option<Action> = sqlx::query_as(&format!(
        "SELECT {} FROM fork_actions a WHERE a.id = ? AND a.deleted = 0",
        ACTION_COLUMNS
    ))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(current) = current else {
        return Ok(None);
    };
    let stamp = now();
    if let Some(task) = &edit.task {
        sqlx::query("UPDATE fork_actions SET task = ?, edited = 1, updated_at = ? WHERE id = ?")
            .bind(task)
            .bind(&stamp)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(owner) = &edit.owner {
        let was = open_status(current.owner.as_deref(), current.owner_is_me);
        let becomes = open_status(owner.name.as_deref(), owner.is_me);
        // Only a status that simply followed the old owner follows the new one.
        let status = if !current.done && current.status == was {
            becomes
        } else {
            current.status.as_str()
        };
        sqlx::query(
            "UPDATE fork_actions SET owner = ?, owner_is_me = ?, person_id = ?, owner_set = 1,
                owner_guess = NULL, status = ?, updated_at = ? WHERE id = ?",
        )
        .bind(&owner.name)
        .bind(owner.is_me)
        .bind(&owner.person_id)
        .bind(status)
        .bind(&stamp)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    if let Some(due) = &edit.due {
        sqlx::query(
            "UPDATE fork_actions SET due = ?, due_text = NULL, due_set = 1, updated_at = ? WHERE id = ?",
        )
        .bind(due)
        .bind(&stamp)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    if let Some(notes) = &edit.notes {
        sqlx::query("UPDATE fork_actions SET notes = ?, updated_at = ? WHERE id = ?")
            .bind(notes)
            .bind(&stamp)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(series) = &edit.series {
        sqlx::query("UPDATE fork_actions SET series_key = ?, updated_at = ? WHERE id = ?")
            .bind(series)
            .bind(&stamp)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    action(pool, id).await
}

/// Deletes an action (RD-27): a standalone one is removed; a meeting's is
/// hidden and kept, so the summary does not bring it back. Returns the
/// action as it was, or `None` if it does not exist (or was deleted before).
pub async fn delete(pool: &SqlitePool, id: &str) -> Result<Option<Action>, sqlx::Error> {
    let Some(current) = action(pool, id).await? else {
        return Ok(None);
    };
    if current.meeting_id.is_some() {
        sqlx::query("UPDATE fork_actions SET deleted = 1, updated_at = ? WHERE id = ?")
            .bind(now())
            .bind(id)
            .execute(pool)
            .await?;
    } else {
        sqlx::query("DELETE FROM fork_actions WHERE id = ?")
            .bind(id)
            .execute(pool)
            .await?;
    }
    Ok(Some(current))
}

/// Links actions to people: `(action id, person id)` pairs. Only actions
/// whose owner I did not choose are changed.
pub async fn link_people(pool: &SqlitePool, links: &[(String, String)]) -> Result<(), sqlx::Error> {
    if links.is_empty() {
        return Ok(());
    }
    let mut tx = begin_write(pool).await?;
    for (action_id, person_id) in links {
        sqlx::query("UPDATE fork_actions SET person_id = ? WHERE id = ? AND owner_set = 0")
            .bind(person_id)
            .bind(action_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}

/// Meeting actions owned by someone named but not linked to a person yet:
/// `(action id, meeting id, owner)`.
pub async fn unlinked(
    pool: &SqlitePool,
    meeting_id: Option<&str>,
) -> Result<Vec<(String, String, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, meeting_id, owner FROM fork_actions
         WHERE meeting_id IS NOT NULL AND person_id IS NULL AND owner_is_me = 0 AND owner_set = 0
           AND owner IS NOT NULL AND TRIM(owner) <> '' AND (?1 IS NULL OR meeting_id = ?1)",
    )
    .bind(meeting_id)
    .fetch_all(pool)
    .await
}

/// RD-33: a meeting's actions the summary named no owner for, and nobody
/// has been given yet: `(action id, meeting id, task)`, in the meeting's order.
pub async fn unowned(
    pool: &SqlitePool,
    meeting_id: Option<&str>,
) -> Result<Vec<(String, String, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, meeting_id, task FROM fork_actions
         WHERE meeting_id IS NOT NULL AND deleted = 0 AND owner_set = 0 AND owner_guess IS NULL
           AND owner_is_me = 0 AND (owner IS NULL OR TRIM(owner) = '')
           AND (?1 IS NULL OR meeting_id = ?1)
         ORDER BY meeting_id, position, rowid",
    )
    .bind(meeting_id)
    .fetch_all(pool)
    .await
}

/// An owner filled in for an action the summary named none for (RD-33).
#[derive(Debug, Clone, PartialEq)]
pub struct Assigned {
    pub action_id: String,
    pub owner: Owner,
    /// `GUESS_MODEL` or `GUESS_DEFAULT`.
    pub guess: &'static str,
}

/// Gives each action its filled-in owner. Only an action that still has
/// none, and whose owner I did not choose, is changed; an open one given to
/// someone else waits on them (RD-4).
pub async fn assign(pool: &SqlitePool, assigned: &[Assigned]) -> Result<(), sqlx::Error> {
    if assigned.is_empty() {
        return Ok(());
    }
    let stamp = now();
    let mut tx = begin_write(pool).await?;
    for a in assigned {
        let status = open_status(a.owner.name.as_deref(), a.owner.is_me);
        sqlx::query(
            "UPDATE fork_actions SET owner = ?, owner_is_me = ?, person_id = ?, owner_guess = ?,
                status = CASE WHEN done = 0 AND status = 'todo' THEN ? ELSE status END,
                updated_at = ?
             WHERE id = ? AND owner_set = 0 AND owner_guess IS NULL
               AND owner_is_me = 0 AND (owner IS NULL OR TRIM(owner) = '')",
        )
        .bind(&a.owner.name)
        .bind(a.owner.is_me)
        .bind(&a.owner.person_id)
        .bind(a.guess)
        .bind(status)
        .bind(&stamp)
        .bind(&a.action_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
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
    .bind(None::<&str>)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Adds a decision after the meeting's existing ones and returns it as
/// stored. The caller sets `id`, `origin` and the text.
#[cfg(test)]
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

// ------------------------------------------------------- from the summary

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

/// A stored action of a meeting, with what a changed summary must not lose.
#[derive(sqlx::FromRow)]
struct OldRow {
    id: String,
    task: String,
    owner: Option<String>,
    owner_is_me: bool,
    person_id: Option<String>,
    due: Option<String>,
    due_text: Option<String>,
    done: bool,
    done_at: Option<String>,
    status: String,
    notes: Option<String>,
    deleted: bool,
    owner_set: bool,
    due_set: bool,
    owner_guess: Option<String>,
    created_at: String,
}

async fn old_rows(
    tx: &mut Transaction<'_, Sqlite>,
    meeting_id: &str,
) -> Result<Vec<OldRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, task, owner, owner_is_me, person_id, due, due_text, done, done_at, status,
                notes, deleted, owner_set, due_set, owner_guess, created_at
         FROM fork_actions WHERE meeting_id = ? ORDER BY position, rowid",
    )
    .bind(meeting_id)
    .fetch_all(&mut **tx)
    .await
}

fn olds(rows: &[OldRow]) -> Vec<Old<'_>> {
    rows.iter()
        .map(|row| Old {
            task: &row.task,
            deleted: row.deleted,
        })
        .collect()
}

fn tasks(found: &[FoundAction]) -> Vec<&str> {
    found.iter().map(|a| a.task.as_str()).collect()
}

fn same_name(a: Option<&str>, b: Option<&str>) -> bool {
    let clean = |t: Option<&str>| t.map(|t| t.trim().to_lowercase()).unwrap_or_default();
    clean(a) == clean(b)
}

/// The row a stated action becomes: new, or the stored action it continues.
/// What I set on a stored action is kept (RD-10): its tick, status and
/// notes always; its owner and due date when I chose them.
fn carried(
    meeting_id: &str,
    new: &FoundAction,
    old: Option<&OldRow>,
    position: i64,
) -> (Action, Kept) {
    let mut action = Action {
        id: new_action_id(),
        meeting_id: Some(meeting_id.to_string()),
        task: new.task.clone(),
        owner: new.owner.clone(),
        owner_is_me: new.owner_is_me,
        person_id: None,
        due: new.due.clone(),
        due_text: new.due_text.clone(),
        at_seconds: new.at_seconds,
        done: false,
        done_at: None,
        status: open_status(new.owner.as_deref(), new.owner_is_me).to_string(),
        notes: None,
        source: SOURCE_MEETING.to_string(),
        origin: ORIGIN_SUMMARY.to_string(),
        edited: false,
        owner_check: false,
        created_at: String::new(),
    };
    let mut kept = Kept {
        position,
        ..Default::default()
    };
    let Some(old) = old else {
        return (action, kept);
    };
    action.id = old.id.clone();
    action.done = old.done;
    action.done_at = old.done_at.clone();
    action.notes = old.notes.clone();
    // A status that simply followed the old owner follows the new one.
    let followed = old.status == open_status(old.owner.as_deref(), old.owner_is_me);
    if old.done || !followed {
        action.status = old.status.clone();
    }
    if old.owner_set {
        action.owner = old.owner.clone();
        action.owner_is_me = old.owner_is_me;
        action.person_id = old.person_id.clone();
        action.status = old.status.clone();
    } else if new.owner.is_none() && old.owner_guess.is_some() {
        // RD-33: the summary still names nobody, so the owner filled in
        // before stays (and the model is not asked again).
        action.owner = old.owner.clone();
        action.owner_is_me = old.owner_is_me;
        action.person_id = old.person_id.clone();
        action.status = old.status.clone();
        kept.owner_guess = old.owner_guess.clone();
    } else if same_name(old.owner.as_deref(), new.owner.as_deref()) {
        action.person_id = old.person_id.clone();
    }
    if old.due_set {
        action.due = old.due.clone();
        action.due_text = old.due_text.clone();
    }
    kept.deleted = old.deleted;
    kept.owner_set = old.owner_set;
    kept.due_set = old.due_set;
    kept.created_at = Some(old.created_at.clone());
    (action, kept)
}

/// Makes the meeting's actions exactly what the summary states, in its
/// order: every stored row is replaced, and a stated action that continues a
/// stored one (`plan`) keeps its id and what I set on it.
async fn write_actions(
    tx: &mut Transaction<'_, Sqlite>,
    meeting_id: &str,
    old: &[OldRow],
    found: &[FoundAction],
    plan: &[Match],
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM fork_actions WHERE meeting_id = ?")
        .bind(meeting_id)
        .execute(&mut **tx)
        .await?;
    for (position, (new, m)) in found.iter().zip(plan).enumerate() {
        let stored = m.old().map(|o| &old[o]);
        let (action, kept) = carried(meeting_id, new, stored, position as i64);
        insert_action_at(tx, &action, &kept).await?;
    }
    Ok(())
}

/// Makes the meeting's decisions exactly what the summary states. A decision
/// whose wording is unchanged keeps its id.
async fn write_decisions(
    tx: &mut Transaction<'_, Sqlite>,
    meeting_id: &str,
    found: &Found,
) -> Result<(), sqlx::Error> {
    let old: Vec<(String, String)> = sqlx::query_as(
        "SELECT id, decision FROM fork_decisions
         WHERE meeting_id = ? AND deleted = 0 ORDER BY position, rowid",
    )
    .bind(meeting_id)
    .fetch_all(&mut **tx)
    .await?;
    sqlx::query("DELETE FROM fork_decisions WHERE meeting_id = ?")
        .bind(meeting_id)
        .execute(&mut **tx)
        .await?;
    let mut old: Vec<Option<(String, String)>> = old
        .into_iter()
        .map(|(id, text)| Some((id, normalise_text(&text))))
        .collect();
    for (position, new) in found.decisions.iter().enumerate() {
        let key = normalise_text(&new.decision);
        let id = old
            .iter_mut()
            .find(|old| old.as_ref().is_some_and(|old| old.1 == key))
            .and_then(Option::take)
            .map(|(id, _)| id)
            .unwrap_or_else(new_decision_id);
        let decision = Decision {
            id,
            meeting_id: meeting_id.to_string(),
            decision: new.decision.clone(),
            at_seconds: new.at_seconds,
            origin: ORIGIN_SUMMARY.to_string(),
            edited: false,
        };
        insert_decision_at(tx, &decision, false, position as i64).await?;
    }
    Ok(())
}

/// Stores the list waiting for my choice (`None` = nothing waits) and,
/// when `kept_key` is given, the list I chose to keep instead.
async fn set_pending(
    tx: &mut Transaction<'_, Sqlite>,
    meeting_id: &str,
    pending: Option<&[FoundAction]>,
    kept_key: Option<Option<&str>>,
) -> Result<(), sqlx::Error> {
    let json = pending.map(|list| serde_json::to_string(list).unwrap_or_else(|_| "[]".into()));
    let stamp = now();
    sqlx::query(
        "INSERT INTO fork_action_runs (meeting_id, status, started_at, finished_at, pending_json)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT(meeting_id) DO UPDATE SET pending_json = excluded.pending_json",
    )
    .bind(meeting_id)
    .bind(STATUS_DONE)
    .bind(&stamp)
    .bind(&stamp)
    .bind(json)
    .execute(&mut **tx)
    .await?;
    if let Some(key) = kept_key {
        sqlx::query("UPDATE fork_action_runs SET kept_key = ? WHERE meeting_id = ?")
            .bind(key)
            .bind(meeting_id)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

async fn pending_and_kept(
    tx: &mut Transaction<'_, Sqlite>,
    meeting_id: &str,
) -> Result<(Option<Vec<FoundAction>>, Option<String>), sqlx::Error> {
    let row: Option<(Option<String>, Option<String>)> =
        sqlx::query_as("SELECT pending_json, kept_key FROM fork_action_runs WHERE meeting_id = ?")
            .bind(meeting_id)
            .fetch_optional(&mut **tx)
            .await?;
    let (json, kept) = row.unwrap_or((None, None));
    Ok((json.and_then(|j| serde_json::from_str(&j).ok()), kept))
}

/// How reading a summary ended for the meeting's actions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SummaryRead {
    /// The meeting no longer exists; nothing was written.
    Gone,
    /// The stored actions are what the summary states.
    Applied,
    /// The summary states a different list: it waits for "Replace with new"
    /// or "Keep current" and the stored actions are untouched (RD-11).
    Waiting,
    /// The summary states the list I already chose not to take.
    Kept,
}

/// A summary was written: its decisions replace the stored ones, and its
/// actions replace the stored ones when that loses nothing - the meeting
/// shows no actions yet, or every action carries over with its wording
/// (RD-25). Otherwise the stated list waits for my choice.
pub async fn read_summary(
    pool: &SqlitePool,
    meeting_id: &str,
    found: &Found,
) -> Result<SummaryRead, sqlx::Error> {
    // Reads, then writes: the write lock is taken up front (see `db_lock`).
    let mut tx = begin_write(pool).await?;
    if !meeting_exists(&mut tx, meeting_id).await? {
        return Ok(SummaryRead::Gone);
    }
    write_decisions(&mut tx, meeting_id, found).await?;
    let old = old_rows(&mut tx, meeting_id).await?;
    let new = tasks(&found.actions);
    let plan = diff::plan(&olds(&old), &new);
    let nothing_to_lose =
        old.iter().all(|row| row.deleted) || diff::changes(&olds(&old), &new, &plan).is_empty();
    let outcome = if nothing_to_lose {
        write_actions(&mut tx, meeting_id, &old, &found.actions, &plan).await?;
        set_pending(&mut tx, meeting_id, None, Some(None)).await?;
        SummaryRead::Applied
    } else {
        let (_, kept) = pending_and_kept(&mut tx, meeting_id).await?;
        if kept.as_deref() == Some(diff::list_key(&new).as_str()) {
            set_pending(&mut tx, meeting_id, None, None).await?;
            SummaryRead::Kept
        } else {
            set_pending(&mut tx, meeting_id, Some(&found.actions), None).await?;
            SummaryRead::Waiting
        }
    };
    tx.commit().await?;
    Ok(outcome)
}

/// The summary's actions and decisions could not be read: the decisions are
/// cleared, nothing waits, and the stored actions stay as they are (they
/// hold my ticks and notes). False if the meeting no longer exists.
pub async fn summary_unreadable(pool: &SqlitePool, meeting_id: &str) -> Result<bool, sqlx::Error> {
    let mut tx = begin_write(pool).await?;
    if !meeting_exists(&mut tx, meeting_id).await? {
        return Ok(false);
    }
    write_decisions(&mut tx, meeting_id, &Found::default()).await?;
    set_pending(&mut tx, meeting_id, None, None).await?;
    tx.commit().await?;
    Ok(true)
}

/// What "Replace with new" would change, or `None` when nothing waits.
pub async fn pending_changes(
    pool: &SqlitePool,
    meeting_id: &str,
) -> Result<Option<Changes>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let (Some(pending), _) = pending_and_kept(&mut tx, meeting_id).await? else {
        return Ok(None);
    };
    let old = old_rows(&mut tx, meeting_id).await?;
    let new = tasks(&pending);
    let changes = diff::changes(&olds(&old), &new, &diff::plan(&olds(&old), &new));
    Ok((!changes.is_empty()).then_some(changes))
}

/// My answer to the waiting list (RD-11). "Replace with new" makes the
/// meeting's actions what the summary states, keeping what I set on the
/// ones that carry over; "Keep current" leaves them and remembers the list,
/// so the same list does not ask again. False when nothing was waiting.
pub async fn resolve_pending(
    pool: &SqlitePool,
    meeting_id: &str,
    replace: bool,
) -> Result<bool, sqlx::Error> {
    let mut tx = begin_write(pool).await?;
    let (Some(pending), _) = pending_and_kept(&mut tx, meeting_id).await? else {
        return Ok(false);
    };
    if replace {
        let old = old_rows(&mut tx, meeting_id).await?;
        let plan = diff::plan(&olds(&old), &tasks(&pending));
        write_actions(&mut tx, meeting_id, &old, &pending, &plan).await?;
        set_pending(&mut tx, meeting_id, None, Some(None)).await?;
    } else {
        let key = diff::list_key(&tasks(&pending));
        set_pending(&mut tx, meeting_id, None, Some(Some(&key))).await?;
    }
    tx.commit().await?;
    Ok(true)
}

/// Makes the meeting's actions and decisions exactly what `found` states,
/// whatever would be lost. False, writing nothing, if the meeting is gone.
#[cfg(test)]
pub async fn replace_from_summary(
    pool: &SqlitePool,
    meeting_id: &str,
    found: &Found,
) -> Result<bool, sqlx::Error> {
    let mut tx = begin_write(pool).await?;
    if !meeting_exists(&mut tx, meeting_id).await? {
        return Ok(false);
    }
    write_decisions(&mut tx, meeting_id, found).await?;
    let old = old_rows(&mut tx, meeting_id).await?;
    let plan = diff::plan(&olds(&old), &tasks(&found.actions));
    write_actions(&mut tx, meeting_id, &old, &found.actions, &plan).await?;
    set_pending(&mut tx, meeting_id, None, Some(None)).await?;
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
    use super::super::model::{ACTION_TODO, ACTION_WAITING, ORIGIN_MODEL};
    use super::*;
    use crate::fork::export::store::test_support::*;

    async fn meeting(pool: &SqlitePool, id: &str, created_at: &str) {
        insert_meeting(pool, id, id, created_at, None).await;
    }

    fn task_list(list: &[Action]) -> Vec<&str> {
        list.iter().map(|a| a.task.as_str()).collect()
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
        // Deleted by hand in a version before AM-1.
        sqlx::query("UPDATE fork_actions SET deleted = 1 WHERE id = ?")
            .bind(&items[6].id)
            .execute(&pool)
            .await
            .unwrap();

        let open = open_actions(&pool).await.unwrap();
        let order: Vec<&str> = open.iter().map(|o| o.action.task.as_str()).collect();
        let started = |i: usize| open[i].meeting_started_at.as_deref();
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
        assert_eq!(open[0].meeting_title.as_deref(), Some("new"));
        assert_eq!(started(0), Some("2026-12-01T10:00:00Z"));
        assert_eq!(started(1), Some("2026-10-01T10:00:00Z"));
        assert_eq!(started(2), Some("2026-11-01T08:00:00Z"));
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
        for sql in [
            listed_sql(FILTER_OPEN),
            listed_sql(FILTER_OPEN_FOR),
            OPEN_COUNT_SQL.to_string(),
        ] {
            let sql = sql.as_str();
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

    fn found(actions: &[&str], decisions: &[&str]) -> Found {
        Found {
            actions: actions
                .iter()
                .map(|task| crate::fork::actions::summary::FoundAction {
                    task: task.to_string(),
                    ..Default::default()
                })
                .collect(),
            decisions: decisions
                .iter()
                .map(|text| crate::fork::actions::summary::FoundDecision {
                    decision: text.to_string(),
                    at_seconds: None,
                })
                .collect(),
        }
    }

    #[tokio::test]
    async fn the_summary_replaces_every_row_and_keeps_ticks_by_wording() {
        let pool = pool().await;
        meeting(&pool, "m1", "2026-12-03 10:00:00").await;
        // Rows of every older kind: extracted, from notes, added by hand,
        // and one deleted by hand (a tombstone).
        let ticked = insert_action(&pool, &sample_action("m1", "Send the proposal", "model"))
            .await
            .unwrap();
        set_done(&pool, &ticked.id, true).await.unwrap();
        insert_action(&pool, &sample_action("m1", "From my notes", "notes"))
            .await
            .unwrap();
        insert_action(&pool, &sample_action("m1", "Added by hand", "manual"))
            .await
            .unwrap();
        let gone = insert_action(&pool, &sample_action("m1", "Deleted", "model"))
            .await
            .unwrap();
        sqlx::query("UPDATE fork_actions SET deleted = 1 WHERE id = ?")
            .bind(&gone.id)
            .execute(&pool)
            .await
            .unwrap();
        let kept = insert_decision(&pool, &sample_decision("m1", "Ship on Friday", "model"))
            .await
            .unwrap();
        insert_decision(&pool, &sample_decision("m1", "Old decision", "manual"))
            .await
            .unwrap();

        let new = found(
            &["Book a room", "send the proposal.", "Deleted"],
            &["New decision", "Ship on Friday."],
        );
        assert!(replace_from_summary(&pool, "m1", &new).await.unwrap());

        let list = actions(&pool, "m1").await.unwrap();
        // RD-27: the action I deleted stays hidden while the summary states it.
        assert_eq!(task_list(&list), vec!["Book a room", "send the proposal."]);
        assert!(list.iter().all(|a| a.origin == ORIGIN_SUMMARY && !a.edited));
        // Same wording (case and punctuation apart): same id, still ticked.
        assert_eq!(list[1].id, ticked.id);
        assert!(list[1].done && list[1].done_at.is_some());
        assert_eq!(list[1].status, "done");
        assert!(!list[0].done);
        let (hidden,): (String,) =
            sqlx::query_as("SELECT id FROM fork_actions WHERE meeting_id = 'm1' AND deleted = 1")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(hidden, gone.id);
        let (rows,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM fork_actions WHERE meeting_id = 'm1'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(rows, 3);

        let list = decisions(&pool, "m1").await.unwrap();
        let texts: Vec<&str> = list.iter().map(|d| d.decision.as_str()).collect();
        assert_eq!(texts, vec!["New decision", "Ship on Friday."]);
        assert_eq!(list[1].id, kept.id);

        // Reading the same summary again changes nothing.
        let before = actions(&pool, "m1").await.unwrap();
        assert!(replace_from_summary(&pool, "m1", &new).await.unwrap());
        assert_eq!(actions(&pool, "m1").await.unwrap(), before);

        // A summary with nothing clears the lists.
        assert!(replace_from_summary(&pool, "m1", &Found::default())
            .await
            .unwrap());
        assert!(actions(&pool, "m1").await.unwrap().is_empty());
        assert!(decisions(&pool, "m1").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn two_actions_with_the_same_wording_each_keep_their_own_tick() {
        let pool = pool().await;
        meeting(&pool, "m1", "2026-12-03 10:00:00").await;
        let new = found(&["Follow up", "Follow up"], &[]);
        replace_from_summary(&pool, "m1", &new).await.unwrap();
        let list = actions(&pool, "m1").await.unwrap();
        set_done(&pool, &list[1].id, true).await.unwrap();
        replace_from_summary(&pool, "m1", &new).await.unwrap();
        let again = actions(&pool, "m1").await.unwrap();
        assert_eq!(
            again.iter().map(|a| a.done).collect::<Vec<_>>(),
            vec![false, true]
        );
        assert_eq!(again[0].id, list[0].id);
        assert_eq!(again[1].id, list[1].id);
    }

    #[tokio::test]
    async fn reading_a_summary_for_a_deleted_meeting_writes_nothing() {
        let pool = pool().await;
        assert!(!replace_from_summary(&pool, "gone", &found(&["x"], &["y"]))
            .await
            .unwrap());
        let (rows,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM fork_actions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(rows, 0);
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
    async fn the_migration_keeps_every_action_and_gives_it_a_status() {
        // The table as it was before redesign phase 3, with rows of each kind.
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        for sql in [
            "CREATE TABLE meetings (id TEXT PRIMARY KEY, title TEXT)",
            "CREATE TABLE fork_action_runs (meeting_id TEXT PRIMARY KEY, status TEXT NOT NULL,
                error TEXT, model TEXT, started_at TEXT NOT NULL, finished_at TEXT)",
            "CREATE TABLE fork_actions (id TEXT PRIMARY KEY,
                meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
                task TEXT NOT NULL, owner TEXT, owner_is_me INTEGER NOT NULL DEFAULT 0, due TEXT,
                due_text TEXT, at_seconds REAL, done INTEGER NOT NULL DEFAULT 0, done_at TEXT,
                origin TEXT NOT NULL, edited INTEGER NOT NULL DEFAULT 0,
                deleted INTEGER NOT NULL DEFAULT 0, position INTEGER NOT NULL,
                created_at TEXT NOT NULL, updated_at TEXT NOT NULL, source_text TEXT)",
            "CREATE INDEX idx_fork_actions_meeting ON fork_actions(meeting_id)",
            "CREATE INDEX idx_fork_actions_open ON fork_actions(done, deleted)",
            "INSERT INTO meetings VALUES ('m1', 'Sync')",
            "INSERT INTO fork_actions VALUES ('a1', 'm1', 'Mine', 'Stu', 1, '2026-12-18', 'Friday', 32.0, 0, NULL, 'summary', 0, 0, 0, 'c1', 'u1', 'Mine')",
            "INSERT INTO fork_actions VALUES ('a2', 'm1', 'Hers', 'Claire', 0, NULL, NULL, NULL, 0, NULL, 'summary', 0, 0, 1, 'c2', 'u2', NULL)",
            "INSERT INTO fork_actions VALUES ('a3', 'm1', 'Done', 'Claire', 0, NULL, NULL, NULL, 1, 'd3', 'model', 1, 0, 2, 'c3', 'u3', NULL)",
            "INSERT INTO fork_actions VALUES ('a4', 'm1', 'Nobody', NULL, 0, NULL, NULL, NULL, 0, NULL, 'notes', 0, 1, 3, 'c4', 'u4', NULL)",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        let migration = include_str!("../../../migrations/20261217000000_fork_actions_db.sql");
        sqlx::raw_sql(migration).execute(&pool).await.unwrap();

        let rows: Vec<(String, String, String, String, bool, bool, String, i64)> = sqlx::query_as(
            "SELECT id, task, status, source, done, deleted, created_at, position
             FROM fork_actions ORDER BY id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        let row = |id: &str, task: &str, status: &str, done, deleted, created: &str, position| {
            (
                id.into(),
                task.into(),
                status.into(),
                "meeting".into(),
                done,
                deleted,
                created.into(),
                position,
            )
        };
        assert_eq!(
            rows,
            vec![
                row("a1", "Mine", "todo", false, false, "c1", 0),
                row("a2", "Hers", "waiting", false, false, "c2", 1),
                row("a3", "Done", "done", true, false, "c3", 2),
                row("a4", "Nobody", "todo", false, true, "c4", 3),
            ]
        );
        let (due, at, source_text): (Option<String>, Option<f64>, Option<String>) =
            sqlx::query_as("SELECT due, at_seconds, source_text FROM fork_actions WHERE id = 'a1'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(
            (due.as_deref(), at, source_text.as_deref()),
            (Some("2026-12-18"), Some(32.0), Some("Mine"))
        );
        // A standalone action can now be stored, and the indexes are back.
        sqlx::query("INSERT INTO fork_actions (id, task, origin, position, created_at, updated_at) VALUES ('a5', 'Alone', 'manual', 0, 'c', 'u')")
            .execute(&pool)
            .await
            .unwrap();
        let (indexes,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name LIKE 'idx_fork_actions_%'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(indexes, 2);
    }

    #[tokio::test]
    async fn standalone_actions_are_listed_with_no_meeting_and_newest_first() {
        let pool = pool().await;
        meeting(&pool, "m1", "2026-12-01T10:00:00+00:00").await;
        let mut alone = sample_action("x", "Alone", "manual");
        alone.meeting_id = None;
        alone.source = "added".into();
        let alone = insert_action(&pool, &alone).await.unwrap();
        insert_action(
            &pool,
            &sample_action("m1", "From the meeting", ORIGIN_MODEL),
        )
        .await
        .unwrap();
        let open = open_actions(&pool).await.unwrap();
        // Both undated: the one added just now is newer than the meeting.
        assert_eq!(
            open.iter()
                .map(|o| o.action.task.as_str())
                .collect::<Vec<_>>(),
            ["Alone", "From the meeting"]
        );
        assert_eq!(
            (
                open[0].meeting_title.clone(),
                open[0].meeting_started_at.clone()
            ),
            (None, None)
        );
        set_done(&pool, &alone.id, true).await.unwrap();
        assert_eq!(open_actions(&pool).await.unwrap().len(), 1);
        assert_eq!(all_actions(&pool).await.unwrap().len(), 2);
        assert!(
            open_actions_for(&pool, &["m1".to_string()])
                .await
                .unwrap()
                .len()
                == 1
        );
        // Unticked, it is to do again; an unknown status is refused.
        assert_eq!(
            set_done(&pool, &alone.id, false)
                .await
                .unwrap()
                .unwrap()
                .status,
            "todo"
        );
        assert!(set_status(&pool, &alone.id, "later").await.is_err());
        assert_eq!(
            set_status(&pool, "action-none", "doing").await.unwrap(),
            None
        );
    }
    #[tokio::test]
    async fn an_action_without_an_owner_is_given_one_and_keeps_it_when_the_summary_is_read_again() {
        use crate::fork::actions::model::{GUESS_DEFAULT, GUESS_MODEL};
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04 10:00:00", None).await;
        read_summary(
            &pool,
            "m1",
            &found(&["Send the deck", "Book the room"], &[]),
        )
        .await
        .unwrap();
        let unowned_rows = unowned(&pool, Some("m1")).await.unwrap();
        let tasks: Vec<&str> = unowned_rows.iter().map(|r| r.2.as_str()).collect();
        assert_eq!(tasks, vec!["Send the deck", "Book the room"]);
        assert!(unowned(&pool, Some("other")).await.unwrap().is_empty());

        let ed = Owner {
            name: Some("Ed".into()),
            is_me: false,
            person_id: None,
        };
        let me = Owner {
            name: Some("Stu".into()),
            is_me: true,
            person_id: None,
        };
        let given = [
            Assigned {
                action_id: unowned_rows[0].0.clone(),
                owner: ed,
                guess: GUESS_MODEL,
            },
            Assigned {
                action_id: unowned_rows[1].0.clone(),
                owner: me,
                guess: GUESS_DEFAULT,
            },
        ];
        assign(&pool, &given).await.unwrap();
        assert!(unowned(&pool, None).await.unwrap().is_empty());
        let stored = actions(&pool, "m1").await.unwrap();
        assert_eq!(stored[0].owner.as_deref(), Some("Ed"));
        assert_eq!(
            stored[0].status, ACTION_WAITING,
            "someone else's waits on them"
        );
        assert!(!stored[0].owner_check, "the model picked: nothing to check");
        assert_eq!(stored[1].owner.as_deref(), Some("Stu"));
        assert!(stored[1].owner_is_me && stored[1].owner_check);
        assert_eq!(stored[1].status, ACTION_TODO);

        // The summary is read again and still names nobody: both stay.
        read_summary(
            &pool,
            "m1",
            &found(&["Send the deck", "Book the room"], &[]),
        )
        .await
        .unwrap();
        let again = actions(&pool, "m1").await.unwrap();
        assert_eq!(again, stored);
        assert!(unowned(&pool, None).await.unwrap().is_empty());

        // Choosing the owner myself clears the mark.
        let edit = Edit {
            owner: Some(Owner {
                name: Some("Stu".into()),
                is_me: true,
                person_id: None,
            }),
            ..Default::default()
        };
        let mine = self::edit(&pool, &stored[1].id, &edit)
            .await
            .unwrap()
            .unwrap();
        assert!(!mine.owner_check);
    }

    #[tokio::test]
    async fn an_owner_the_summary_names_later_replaces_a_filled_in_one() {
        use crate::fork::actions::model::GUESS_DEFAULT;
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04 10:00:00", None).await;
        read_summary(&pool, "m1", &found(&["Send the deck"], &[]))
            .await
            .unwrap();
        let id = actions(&pool, "m1").await.unwrap()[0].id.clone();
        let given = [Assigned {
            action_id: id.clone(),
            owner: Owner {
                name: None,
                is_me: true,
                person_id: None,
            },
            guess: GUESS_DEFAULT,
        }];
        assign(&pool, &given).await.unwrap();
        assert!(actions(&pool, "m1").await.unwrap()[0].owner_check);

        let mut named = found(&["Send the deck"], &[]);
        named.actions[0].owner = Some("Ed".into());
        read_summary(&pool, "m1", &named).await.unwrap();
        let now = &actions(&pool, "m1").await.unwrap()[0];
        assert_eq!(now.id, id);
        assert_eq!(now.owner.as_deref(), Some("Ed"));
        assert!(!now.owner_is_me && !now.owner_check);
        assert_eq!(now.status, ACTION_WAITING);
    }

    #[tokio::test]
    async fn an_action_of_my_own_can_be_put_in_a_series_and_a_meetings_follows_its_meeting() {
        use crate::fork::calendar::store::{self as calendar_store, Row, STATUS_MATCHED};
        use crate::fork::upcoming::history::test_support::{at, event};
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Weekly", "2026-12-04 10:00:00", None).await;
        let mut weekly = event("e1", "Ed / Me weekly", at(4, 10), &[]);
        weekly.recurring_event_id = Some("s1".into());
        let row = Row {
            status: STATUS_MATCHED.into(),
            event: Some(weekly),
            ..Default::default()
        };
        calendar_store::save(&pool, "m1", &row).await.unwrap();
        crate::fork::series::store::sync(&pool).await.unwrap();
        let key = "me@acme.com|s1";

        insert_action(
            &pool,
            &sample_action("m1", "From the meeting", ORIGIN_MODEL),
        )
        .await
        .unwrap();
        let mut own = sample_action("m1", "My own", ORIGIN_MODEL);
        own.meeting_id = None;
        let own = insert_action(&pool, &own).await.unwrap();
        assert_eq!(
            listed(&pool, &own.id).await.unwrap().unwrap().series_key,
            None
        );

        let into = Edit {
            series: Some(Some(key.to_string())),
            ..Default::default()
        };
        edit(&pool, &own.id, &into).await.unwrap().unwrap();
        let in_series = series_actions(&pool, key).await.unwrap();
        let mut tasks: Vec<&str> = in_series.iter().map(|a| a.action.task.as_str()).collect();
        tasks.sort();
        assert_eq!(tasks, vec!["From the meeting", "My own"]);
        assert!(in_series
            .iter()
            .all(|a| a.series_name.as_deref() == Some("Ed / Me weekly")));

        let out = Edit {
            series: Some(None),
            ..Default::default()
        };
        edit(&pool, &own.id, &out).await.unwrap().unwrap();
        assert_eq!(series_actions(&pool, key).await.unwrap().len(), 1);
    }
}
