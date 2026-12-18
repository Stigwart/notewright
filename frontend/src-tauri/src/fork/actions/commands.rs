//! FORK: F10, RD-1 - commands for the meeting page's actions, the All
//! actions page and its drawer. A meeting's actions come from its summary
//! (AM-1); here I tick them, set their status, owner, due date and notes,
//! delete them, add standalone ones by typing, and answer the "Summary
//! updated" banner. Every change emits `fork-actions` with status `changed`
//! and writes the export files again. Errors are plain sentences; the log
//! gets the id and the technical cause, never the text.

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager, Runtime};

use super::model::{
    is_date, new_action_id, open_status, Action, Changes, Decision, ListedAction, Run, ACTION_DONE,
    ACTION_STATUSES, NOTES_MAX, ORIGIN_MANUAL, SOURCE_ADDED, TASK_MAX,
};
use super::{quick, service, store};
use crate::fork::people;
use crate::fork::templates::preview;
use crate::state::AppState;

const NO_ACTION: &str = "This action no longer exists.";
const NOT_SAVED: &str = "The change could not be saved.";
const NOT_LOADED: &str = "The actions could not be loaded.";
const NO_TEXT: &str = "Type what needs doing first.";
const NOT_A_DATE: &str = "That is not a date.";
const NOT_A_STATUS: &str = "That is not a status.";
const NO_PERSON: &str = "That person is no longer in People.";
const SUMMARY_DECIDES: &str =
    "This action comes from the meeting's summary. To reword it, edit the summary.";
const MEETING_SERIES: &str = "A meeting's action belongs to its meeting's series.";
const NO_SERIES: &str = "That series no longer exists.";
const NOTHING_WAITING: &str = "There is no updated list to choose from any more.";

fn pool<R: Runtime>(app: &AppHandle<R>) -> Result<SqlitePool, String> {
    app.try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
        .ok_or_else(|| "The database is not ready yet.".to_string())
}

/// A meeting's actions and decisions, how the last read of its summary
/// went, and what a changed summary would change (RD-11).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ActionsView {
    pub actions: Vec<Action>,
    pub decisions: Vec<Decision>,
    pub run: Option<Run>,
    pub pending: Option<Changes>,
}

fn logged(what: &str, id: &str, e: sqlx::Error, message: &str) -> String {
    log::error!("Could not {} ({}): {}", what, id, e);
    message.to_string()
}

pub(crate) async fn get(pool: &SqlitePool, meeting_id: &str) -> Result<ActionsView, String> {
    if preview::is_preview(meeting_id) {
        return Ok(ActionsView::default());
    }
    let read = async {
        Ok::<_, sqlx::Error>(ActionsView {
            actions: store::actions(pool, meeting_id).await?,
            decisions: store::decisions(pool, meeting_id).await?,
            run: store::run(pool, meeting_id).await?,
            pending: store::pending_changes(pool, meeting_id).await?,
        })
    };
    read.await
        .map_err(|e| logged("read the actions of meeting", meeting_id, e, NOT_LOADED))
}

/// Ticks or unticks an action.
pub(crate) async fn set_done(pool: &SqlitePool, id: &str, done: bool) -> Result<Action, String> {
    store::set_done(pool, id, done)
        .await
        .map_err(|e| logged("tick action", id, e, NOT_SAVED))?
        .ok_or_else(|| NO_ACTION.to_string())
}

/// Who I give an action to.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum OwnerChoice {
    Me,
    /// Someone in People, by id.
    Person {
        id: String,
    },
    /// Nobody yet.
    None,
}

/// What I changed in the drawer; a field left out stays as it is.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct Change {
    pub task: Option<String>,
    pub status: Option<String>,
    pub owner: Option<OwnerChoice>,
    /// `YYYY-MM-DD`; empty clears the due date.
    pub due: Option<String>,
    /// Empty clears the notes.
    pub notes: Option<String>,
    /// RD-34: the key of the series an action of my own goes in; empty
    /// takes it out.
    pub series: Option<String>,
}

async fn owner_of(
    pool: &SqlitePool,
    choice: &OwnerChoice,
    my_name: &str,
) -> Result<store::Owner, String> {
    Ok(match choice {
        OwnerChoice::Me => store::Owner {
            name: Some(my_name.trim().to_string()).filter(|n| !n.is_empty()),
            is_me: true,
            person_id: None,
        },
        OwnerChoice::None => store::Owner {
            name: None,
            is_me: false,
            person_id: None,
        },
        OwnerChoice::Person { id } => {
            let person = people::store::get(pool, id)
                .await
                .map_err(|e| logged("read person", id, e, NOT_SAVED))?
                .ok_or_else(|| NO_PERSON.to_string())?;
            store::Owner {
                name: person.name.or(person.email),
                is_me: false,
                person_id: Some(person.id),
            }
        }
    })
}

/// Saves what I changed about an action and returns it as the lists show it.
pub(crate) async fn change(
    pool: &SqlitePool,
    id: &str,
    change: &Change,
    my_name: &str,
) -> Result<ListedAction, String> {
    let current = store::action(pool, id)
        .await
        .map_err(|e| logged("read action", id, e, NOT_SAVED))?
        .ok_or_else(|| NO_ACTION.to_string())?;
    let mut edit = store::Edit::default();
    if let Some(task) = &change.task {
        let task: String = task.split_whitespace().collect::<Vec<_>>().join(" ");
        if task != current.task {
            if current.meeting_id.is_some() {
                return Err(SUMMARY_DECIDES.to_string());
            }
            if task.is_empty() {
                return Err(NO_TEXT.to_string());
            }
            edit.task = Some(task.chars().take(TASK_MAX).collect());
        }
    }
    if let Some(status) = &change.status {
        if !ACTION_STATUSES.contains(&status.as_str()) {
            return Err(NOT_A_STATUS.to_string());
        }
    }
    if let Some(choice) = &change.owner {
        edit.owner = Some(owner_of(pool, choice, my_name).await?);
    }
    if let Some(due) = &change.due {
        let due = due.trim();
        if !due.is_empty() && !is_date(due) {
            return Err(NOT_A_DATE.to_string());
        }
        edit.due = Some((!due.is_empty()).then(|| due.to_string()));
    }
    if let Some(notes) = &change.notes {
        let notes: String = notes.trim().chars().take(NOTES_MAX).collect();
        edit.notes = Some((!notes.is_empty()).then_some(notes));
    }
    if let Some(series) = &change.series {
        let series = series.trim();
        if current.meeting_id.is_some() {
            return Err(MEETING_SERIES.to_string());
        }
        if !series.is_empty() {
            crate::fork::series::store::get(pool, series)
                .await
                .map_err(|e| logged("read series for action", id, e, NOT_SAVED))?
                .ok_or_else(|| NO_SERIES.to_string())?;
        }
        edit.series = Some((!series.is_empty()).then(|| series.to_string()));
    }
    let saved = async {
        let found = store::edit(pool, id, &edit).await?.is_some();
        // The status last: an owner change may move it, and my choice wins.
        if let (true, Some(status)) = (found, &change.status) {
            store::set_status(pool, id, status).await?;
        }
        store::listed(pool, id).await
    };
    saved
        .await
        .map_err(|e| logged("change action", id, e, NOT_SAVED))?
        .ok_or_else(|| NO_ACTION.to_string())
}

/// Adds a standalone action from a typed sentence (RD-26). `status` is the
/// board column it was typed into; without one it starts where an open
/// action of its owner starts. `person_id` is the person whose page it was
/// typed on: the action is theirs, whoever the sentence names.
pub(crate) async fn add(
    pool: &SqlitePool,
    text: &str,
    status: Option<&str>,
    person_id: Option<&str>,
    my_name: &str,
    today: chrono::NaiveDate,
) -> Result<ListedAction, String> {
    if let Some(status) = status {
        if !ACTION_STATUSES.contains(&status) {
            return Err(NOT_A_STATUS.to_string());
        }
    }
    let known = people::store::list(pool)
        .await
        .map_err(|e| logged("read people", "all", e, NOT_SAVED))?;
    let mut typed = quick::read(text, today, my_name, &known);
    if typed.task.is_empty() {
        return Err(NO_TEXT.to_string());
    }
    if let Some(person_id) = person_id {
        let choice = OwnerChoice::Person {
            id: person_id.to_string(),
        };
        let owner = owner_of(pool, &choice, my_name).await?;
        typed.owner = owner.name;
        typed.owner_is_me = owner.is_me;
        typed.person_id = owner.person_id;
    }
    let status = status.unwrap_or_else(|| open_status(typed.owner.as_deref(), typed.owner_is_me));
    let action = Action {
        id: new_action_id(),
        meeting_id: None,
        task: typed.task,
        owner: typed.owner,
        owner_is_me: typed.owner_is_me,
        person_id: typed.person_id,
        due: typed.due,
        due_text: typed.due_text,
        at_seconds: None,
        done: status == ACTION_DONE,
        done_at: None,
        status: status.to_string(),
        notes: None,
        source: SOURCE_ADDED.to_string(),
        origin: ORIGIN_MANUAL.to_string(),
        edited: false,
        owner_check: false,
        created_at: String::new(),
    };
    let saved = async {
        store::insert_action(pool, &action).await?;
        store::listed(pool, &action.id).await
    };
    saved
        .await
        .map_err(|e| logged("add action", &action.id, e, NOT_SAVED))?
        .ok_or_else(|| NOT_SAVED.to_string())
}

fn my_name<R: Runtime>(app: &AppHandle<R>) -> String {
    crate::fork::speakers::settings::load(app).my_name
}

#[tauri::command]
pub async fn fork_actions_get<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
) -> Result<ActionsView, String> {
    get(&pool(&app)?, &meeting_id).await
}

#[tauri::command]
pub async fn fork_actions_set_done<R: Runtime>(
    app: AppHandle<R>,
    id: String,
    done: bool,
) -> Result<Action, String> {
    let saved = set_done(&pool(&app)?, &id, done).await?;
    service::changed(&app, saved.meeting_id.as_deref());
    Ok(saved)
}

/// Every open action, from meetings and standalone.
#[tauri::command]
pub async fn fork_actions_open<R: Runtime>(app: AppHandle<R>) -> Result<Vec<ListedAction>, String> {
    store::open_actions(&pool(&app)?)
        .await
        .map_err(|e| logged("read open actions", "all", e, NOT_LOADED))
}

/// Every action I can see, open and done: the All actions page.
#[tauri::command]
pub async fn fork_actions_all<R: Runtime>(app: AppHandle<R>) -> Result<Vec<ListedAction>, String> {
    store::all_actions(&pool(&app)?)
        .await
        .map_err(|e| logged("read actions", "all", e, NOT_LOADED))
}

#[tauri::command]
pub async fn fork_actions_change<R: Runtime>(
    app: AppHandle<R>,
    id: String,
    change: Change,
) -> Result<ListedAction, String> {
    let saved = self::change(&pool(&app)?, &id, &change, &my_name(&app)).await?;
    service::changed(&app, saved.action.meeting_id.as_deref());
    Ok(saved)
}

#[tauri::command]
pub async fn fork_actions_add<R: Runtime>(
    app: AppHandle<R>,
    text: String,
    status: Option<String>,
    person_id: Option<String>,
) -> Result<ListedAction, String> {
    let today = chrono::Local::now().date_naive();
    let saved = add(
        &pool(&app)?,
        &text,
        status.as_deref(),
        person_id.as_deref(),
        &my_name(&app),
        today,
    )
    .await?;
    service::changed(&app, None);
    Ok(saved)
}

/// Deletes an action (RD-27): a meeting's is hidden, a standalone one removed.
#[tauri::command]
pub async fn fork_actions_delete<R: Runtime>(app: AppHandle<R>, id: String) -> Result<(), String> {
    let gone = store::delete(&pool(&app)?, &id)
        .await
        .map_err(|e| logged("delete action", &id, e, NOT_SAVED))?
        .ok_or_else(|| NO_ACTION.to_string())?;
    service::changed(&app, gone.meeting_id.as_deref());
    Ok(())
}

/// My answer to the "Summary updated" banner: `replace` takes the summary's
/// list, otherwise the current one is kept (RD-11).
#[tauri::command]
pub async fn fork_actions_resolve<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
    replace: bool,
) -> Result<ActionsView, String> {
    let pool = pool(&app)?;
    let answered = store::resolve_pending(&pool, &meeting_id, replace)
        .await
        .map_err(|e| {
            logged(
                "answer the updated actions of meeting",
                &meeting_id,
                e,
                NOT_SAVED,
            )
        })?;
    if !answered {
        return Err(NOTHING_WAITING.to_string());
    }
    if replace {
        let accounts = crate::fork::people::my_accounts(&app);
        if let Err(e) = people::store::sync(&pool, &accounts, Some(&meeting_id)).await {
            log::warn!("Could not link action owners to people: {}", e);
        }
        // RD-33: the new actions the summary named no owner for get one. The
        // summary model may be asked, so this runs after the answer is shown.
        let (app, pool, meeting) = (app.clone(), pool.clone(), meeting_id.clone());
        tauri::async_runtime::spawn(async move {
            service::fill_owners(&app, &pool, &meeting).await;
        });
    }
    service::changed(&app, Some(&meeting_id));
    get(&pool, &meeting_id).await
}

/// "Rebuild actions": reads the meeting's summary again.
#[tauri::command]
pub async fn fork_actions_reread<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
) -> Result<ActionsView, String> {
    service::reread(&app, &meeting_id).await;
    get(&pool(&app)?, &meeting_id).await
}

#[cfg(test)]
mod tests {
    use super::super::model::test_support::sample_action;
    use super::super::model::{ACTION_WAITING, ORIGIN_SUMMARY, STATUS_DONE};
    use super::*;
    use crate::fork::export::store::test_support::{insert_meeting, pool};

    #[tokio::test]
    async fn the_view_carries_the_last_run_and_a_preview_has_none() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04T10:00:00+00:00", None).await;
        assert_eq!(get(&pool, "m1").await.unwrap(), ActionsView::default());
        store::set_run(&pool, "m1", STATUS_DONE, None, None)
            .await
            .unwrap();
        assert_eq!(
            get(&pool, "m1").await.unwrap().run.unwrap().status,
            STATUS_DONE
        );
        assert_eq!(
            get(&pool, "fork-preview-1").await.unwrap(),
            ActionsView::default()
        );
    }

    #[tokio::test]
    async fn ticking_is_saved_and_a_missing_action_says_so() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04T10:00:00+00:00", None).await;
        let action = store::insert_action(&pool, &sample_action("m1", "Send it", ORIGIN_SUMMARY))
            .await
            .unwrap();
        let ticked = set_done(&pool, &action.id, true).await.unwrap();
        assert!(ticked.done && ticked.done_at.is_some());
        assert_eq!(get(&pool, "m1").await.unwrap().actions, vec![ticked]);
        let unticked = set_done(&pool, &action.id, false).await.unwrap();
        assert!(!unticked.done && unticked.done_at.is_none());
        assert_eq!(
            set_done(&pool, "action-missing", true).await.unwrap_err(),
            NO_ACTION
        );
    }

    fn today() -> chrono::NaiveDate {
        chrono::NaiveDate::from_ymd_opt(2026, 12, 17).unwrap()
    }

    async fn ed(pool: &SqlitePool) -> String {
        sqlx::query(
            "INSERT INTO fork_people (id, key, name, email, created_at, updated_at)
             VALUES ('person-ed', 'ed@example.com', 'Ed Brooks', 'ed@example.com', 'x', 'x')",
        )
        .execute(pool)
        .await
        .unwrap();
        "person-ed".to_string()
    }

    #[tokio::test]
    async fn a_typed_action_is_standalone_with_its_owner_and_date() {
        let pool = pool().await;
        let ed = ed(&pool).await;
        let added = add(
            &pool,
            "Ed to send the deck by Friday",
            None,
            None,
            "Stu",
            today(),
        )
        .await
        .unwrap();
        assert_eq!(added.action.meeting_id, None);
        assert_eq!(added.meeting_title, None);
        assert_eq!(added.action.task, "Send the deck");
        assert_eq!(added.action.person_id.as_deref(), Some(ed.as_str()));
        assert_eq!(added.person_name.as_deref(), Some("Ed Brooks"));
        assert_eq!(added.action.due.as_deref(), Some("2026-12-18"));
        assert_eq!(added.action.status, ACTION_WAITING);
        assert_eq!(added.action.source, SOURCE_ADDED);
        assert!(!added.action.created_at.is_empty());

        let mine = add(&pool, "Call the venue", Some("doing"), None, "Stu", today())
            .await
            .unwrap();
        assert!(mine.action.owner_is_me);
        assert_eq!(mine.action.status, "doing", "typed into a board column");
        let done = add(&pool, "Already did it", Some("done"), None, "Stu", today())
            .await
            .unwrap();
        assert!(done.action.done && done.action.done_at.is_some());

        assert_eq!(
            add(&pool, "  ", None, None, "Stu", today())
                .await
                .unwrap_err(),
            NO_TEXT
        );
        assert_eq!(
            add(&pool, "x", Some("later"), None, "Stu", today())
                .await
                .unwrap_err(),
            NOT_A_STATUS
        );
        let all = store::all_actions(&pool).await.unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(store::open_actions(&pool).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn the_drawer_changes_status_owner_due_and_notes() {
        let pool = pool().await;
        let ed = ed(&pool).await;
        let added = add(&pool, "Call the venue", None, None, "Stu", today())
            .await
            .unwrap();
        let id = added.action.id.clone();
        let give = Change {
            owner: Some(OwnerChoice::Person { id: ed.clone() }),
            due: Some("2026-12-20".into()),
            notes: Some("  Ask about parking  ".into()),
            task: Some("Call  the venue about catering".into()),
            ..Default::default()
        };
        let saved = change(&pool, &id, &give, "Stu").await.unwrap();
        assert_eq!(saved.action.task, "Call the venue about catering");
        assert_eq!(saved.action.owner.as_deref(), Some("Ed Brooks"));
        assert_eq!(saved.action.person_id.as_deref(), Some(ed.as_str()));
        assert_eq!(
            saved.action.status, ACTION_WAITING,
            "given away: waiting on Ed"
        );
        assert_eq!(saved.action.due.as_deref(), Some("2026-12-20"));
        assert_eq!(saved.action.notes.as_deref(), Some("Ask about parking"));

        // My own status wins over the one the owner change would give.
        let back = Change {
            owner: Some(OwnerChoice::Me),
            status: Some("doing".into()),
            due: Some("".into()),
            notes: Some(" ".into()),
            ..Default::default()
        };
        let saved = change(&pool, &id, &back, "Stu").await.unwrap();
        assert!(saved.action.owner_is_me);
        assert_eq!(saved.action.person_id, None);
        assert_eq!(saved.action.status, "doing");
        assert_eq!((saved.action.due, saved.action.notes), (None, None));

        let done = Change {
            status: Some("done".into()),
            ..Default::default()
        };
        let saved = change(&pool, &id, &done, "Stu").await.unwrap();
        assert!(saved.action.done && saved.action.done_at.is_some());

        for (bad, message) in [
            (
                Change {
                    due: Some("Friday".into()),
                    ..Default::default()
                },
                NOT_A_DATE,
            ),
            (
                Change {
                    status: Some("later".into()),
                    ..Default::default()
                },
                NOT_A_STATUS,
            ),
            (
                Change {
                    task: Some(" ".into()),
                    ..Default::default()
                },
                NO_TEXT,
            ),
            (
                Change {
                    owner: Some(OwnerChoice::Person {
                        id: "person-x".into(),
                    }),
                    ..Default::default()
                },
                NO_PERSON,
            ),
        ] {
            assert_eq!(change(&pool, &id, &bad, "Stu").await.unwrap_err(), message);
        }
        assert_eq!(
            change(&pool, "action-missing", &done, "Stu")
                .await
                .unwrap_err(),
            NO_ACTION
        );
    }

    #[tokio::test]
    async fn a_meeting_action_cannot_be_reworded_and_deleting_hides_it() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04T10:00:00+00:00", None).await;
        let action = store::insert_action(&pool, &sample_action("m1", "Send it", ORIGIN_SUMMARY))
            .await
            .unwrap();
        let reword = Change {
            task: Some("Send it tomorrow".into()),
            ..Default::default()
        };
        assert_eq!(
            change(&pool, &action.id, &reword, "Stu").await.unwrap_err(),
            SUMMARY_DECIDES
        );
        // The same wording sent back with another field is not a rewording.
        let note = Change {
            task: Some("Send it".into()),
            notes: Some("By post".into()),
            ..Default::default()
        };
        let saved = change(&pool, &action.id, &note, "Stu").await.unwrap();
        assert_eq!(saved.action.notes.as_deref(), Some("By post"));
        assert_eq!(saved.meeting_title.as_deref(), Some("Sync"));

        store::delete(&pool, &action.id).await.unwrap().unwrap();
        assert!(get(&pool, "m1").await.unwrap().actions.is_empty());
        let (rows,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM fork_actions WHERE deleted = 1")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            rows, 1,
            "kept, hidden, so the summary does not bring it back"
        );

        let alone = add(&pool, "Call the venue", None, None, "Stu", today())
            .await
            .unwrap();
        store::delete(&pool, &alone.action.id)
            .await
            .unwrap()
            .unwrap();
        let (rows,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM fork_actions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(rows, 1, "a standalone action is removed outright");
        assert_eq!(store::delete(&pool, &alone.action.id).await.unwrap(), None);
    }
    #[tokio::test]
    async fn an_action_typed_on_a_persons_page_is_theirs() {
        let pool = pool().await;
        let ed = ed(&pool).await;
        let added = add(
            &pool,
            "Send the deck by Friday",
            None,
            Some(&ed),
            "Stu",
            today(),
        )
        .await
        .unwrap();
        assert_eq!(added.action.person_id.as_deref(), Some(ed.as_str()));
        assert_eq!(added.action.owner.as_deref(), Some("Ed Brooks"));
        assert!(!added.action.owner_is_me);
        assert_eq!(added.action.status, "waiting");
        assert_eq!(added.action.meeting_id, None);
        assert_eq!(
            add(
                &pool,
                "Call them",
                None,
                Some("person-nobody"),
                "Stu",
                today()
            )
            .await
            .unwrap_err(),
            NO_PERSON
        );
    }

    #[tokio::test]
    async fn only_an_action_of_my_own_can_be_put_in_a_series_that_exists() {
        let pool = pool().await;
        sqlx::query(
            "INSERT INTO fork_series (key, title, created_at, updated_at)
             VALUES ('me@acme.com|s1', 'Ed / Me weekly', 'x', 'x')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let own = add(&pool, "Call the venue", None, None, "Stu", today())
            .await
            .unwrap();
        let into = Change {
            series: Some("me@acme.com|s1".into()),
            ..Default::default()
        };
        let saved = change(&pool, &own.action.id, &into, "Stu").await.unwrap();
        assert_eq!(saved.series_key.as_deref(), Some("me@acme.com|s1"));
        assert_eq!(saved.series_name.as_deref(), Some("Ed / Me weekly"));
        let nowhere = Change {
            series: Some("me@acme.com|gone".into()),
            ..Default::default()
        };
        assert_eq!(
            change(&pool, &own.action.id, &nowhere, "Stu")
                .await
                .unwrap_err(),
            NO_SERIES
        );
        let out = Change {
            series: Some(" ".into()),
            ..Default::default()
        };
        let saved = change(&pool, &own.action.id, &out, "Stu").await.unwrap();
        assert_eq!(saved.series_key, None);

        // A meeting's action belongs to its meeting's series.
        insert_meeting(&pool, "m1", "Sync", "2026-12-04 10:00:00", None).await;
        let of_meeting = store::insert_action(
            &pool,
            &crate::fork::actions::model::test_support::sample_action("m1", "Send it", "summary"),
        )
        .await
        .unwrap();
        assert_eq!(
            change(&pool, &of_meeting.id, &into, "Stu")
                .await
                .unwrap_err(),
            MEETING_SERIES
        );
    }
}
