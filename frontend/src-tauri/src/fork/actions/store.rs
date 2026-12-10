//! FORK: F10 - reads and writes `fork_actions`, `fork_decisions` and
//! `fork_action_runs`. Actions and decisions are private meeting content:
//! nothing here logs their text.
//!
//! Rows with `deleted = 1` (items deleted by hand in versions before AM-1)
//! are never returned; reading a summary again removes them.

use std::cmp::Ordering;

use chrono::{SecondsFormat, Utc};
use sqlx::{Sqlite, SqlitePool, Transaction};

use super::model::{
    new_action_id, new_decision_id, Action, Decision, OpenAction, Run, ORIGIN_SUMMARY, STATUS_DONE,
    STATUS_FAILED, STATUS_RUNNING,
};
use super::summary::{normalise_text, Found};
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
type DecisionRow = (String, String, String, Option<f64>, String, bool);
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
    .bind(None::<&str>)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Adds an action after the meeting's existing ones (tombstones count for
/// the position) and returns it as stored. The caller sets `id`, `origin`
/// and the fields; `done_at` is filled in when `done` is set without it.
#[cfg(test)]
pub async fn insert_action(pool: &SqlitePool, action: &Action) -> Result<Action, sqlx::Error> {
    // Reads, then writes: the write lock is taken up front (see `db_lock`).
    let mut tx = begin_write(pool).await?;
    let position = next_position(&mut tx, "fork_actions", &action.meeting_id).await?;
    insert_action_at(&mut tx, action, action.edited, position).await?;
    tx.commit().await?;
    self::action(pool, &action.id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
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

/// An action a summary replaces: id, task (then its normalised form), done, done_at.
type OldAction = (String, String, bool, Option<String>);

/// Makes the meeting's actions and decisions exactly what its summary
/// states (`found`), in the summary's order, in one transaction. Every row
/// the meeting had is replaced, whatever its origin. An action whose wording
/// is unchanged (see `normalise_text`) keeps its id and its tick; a decision
/// whose wording is unchanged keeps its id.
///
/// Returns false, writing nothing, if the meeting no longer exists.
pub async fn replace_from_summary(
    pool: &SqlitePool,
    meeting_id: &str,
    found: &Found,
) -> Result<bool, sqlx::Error> {
    // Reads, then writes: the write lock is taken up front (see `db_lock`).
    let mut tx = begin_write(pool).await?;
    if !meeting_exists(&mut tx, meeting_id).await? {
        return Ok(false);
    }
    let old_actions: Vec<OldAction> = sqlx::query_as(
        "SELECT id, task, done, done_at FROM fork_actions
         WHERE meeting_id = ? AND deleted = 0 ORDER BY position, rowid",
    )
    .bind(meeting_id)
    .fetch_all(&mut *tx)
    .await?;
    let old_decisions: Vec<(String, String)> = sqlx::query_as(
        "SELECT id, decision FROM fork_decisions
         WHERE meeting_id = ? AND deleted = 0 ORDER BY position, rowid",
    )
    .bind(meeting_id)
    .fetch_all(&mut *tx)
    .await?;
    for table in ["fork_actions", "fork_decisions"] {
        // `table` is one of two fixed names, never user text.
        sqlx::query(&format!("DELETE FROM {} WHERE meeting_id = ?", table))
            .bind(meeting_id)
            .execute(&mut *tx)
            .await?;
    }

    let mut old_actions: Vec<Option<OldAction>> = old_actions
        .into_iter()
        .map(|(id, task, done, done_at)| Some((id, normalise_text(&task), done, done_at)))
        .collect();
    for (position, new) in found.actions.iter().enumerate() {
        let key = normalise_text(&new.task);
        let same = old_actions
            .iter_mut()
            .find(|old| old.as_ref().is_some_and(|old| old.1 == key))
            .and_then(Option::take);
        let (id, done, done_at) = match same {
            Some((id, _, done, done_at)) => (id, done, done_at),
            None => (new_action_id(), false, None),
        };
        let action = Action {
            id,
            meeting_id: meeting_id.to_string(),
            task: new.task.clone(),
            owner: new.owner.clone(),
            owner_is_me: new.owner_is_me,
            due: new.due.clone(),
            due_text: new.due_text.clone(),
            at_seconds: new.at_seconds,
            done,
            done_at,
            origin: ORIGIN_SUMMARY.to_string(),
            edited: false,
        };
        insert_action_at(&mut tx, &action, false, position as i64).await?;
    }
    let mut old_decisions: Vec<Option<(String, String)>> = old_decisions
        .into_iter()
        .map(|(id, text)| Some((id, normalise_text(&text))))
        .collect();
    for (position, new) in found.decisions.iter().enumerate() {
        let key = normalise_text(&new.decision);
        let id = old_decisions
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
        insert_decision_at(&mut tx, &decision, false, position as i64).await?;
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
    use super::super::model::ORIGIN_MODEL;
    use super::*;
    use crate::fork::export::store::test_support::*;

    async fn meeting(pool: &SqlitePool, id: &str, created_at: &str) {
        insert_meeting(pool, id, id, created_at, None).await;
    }

    fn tasks(list: &[Action]) -> Vec<&str> {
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
        assert_eq!(
            tasks(&list),
            vec!["Book a room", "send the proposal.", "Deleted"]
        );
        assert!(list.iter().all(|a| a.origin == ORIGIN_SUMMARY && !a.edited));
        // Same wording (case and punctuation apart): same id, still ticked.
        assert_eq!(list[1].id, ticked.id);
        assert!(list[1].done && list[1].done_at.is_some());
        assert!(!list[0].done && !list[2].done);
        // The tombstone is gone, not matched.
        assert_ne!(list[2].id, gone.id);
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
}
