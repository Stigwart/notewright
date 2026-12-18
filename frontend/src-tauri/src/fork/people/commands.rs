//! FORK: RD-2 - commands for People as saved in `fork_people`. Errors are
//! plain sentences; names, emails and notes are never logged.

use chrono::Utc;
use serde::Deserialize;
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager, Runtime};

use super::service::{self, PersonCard, PersonPage};
use super::store::{self, Changed, Person};
use crate::fork::series::commands::announce;
use crate::state::AppState;

const NOT_LOADED: &str = "People could not be loaded.";
const NOT_SAVED: &str = "The change could not be saved.";
const NO_PERSON: &str = "This person is no longer in People.";
const NEEDS_NAME: &str = "A person needs a name.";
const NAME_TOO_LONG: &str = "That name is too long.";
const NAME_TAKEN: &str = "Someone with that name is already in People.";
const EMAIL_TAKEN: &str = "Someone with that email is already in People.";
const NOT_AN_EMAIL: &str = "That is not an email address.";
const FROM_CALENDAR: &str =
    "This person comes from your calendar, so they cannot be deleted: the calendar would add them again.";
/// Longest notes about a person, in characters.
const NOTES_MAX: usize = 10_000;

fn pool<R: Runtime>(app: &AppHandle<R>) -> Result<SqlitePool, String> {
    app.try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
        .ok_or_else(|| "The database is not ready yet.".to_string())
}

fn logged(what: &str, e: sqlx::Error, message: &str) -> String {
    log::error!("People: could not {}: {}", what, e);
    message.to_string()
}

async fn sync<R: Runtime>(app: &AppHandle<R>, pool: &SqlitePool) {
    let accounts = crate::fork::people::my_accounts(app);
    if let Err(e) = store::sync(pool, &accounts, None).await {
        log::warn!("Could not bring People up to date: {}", e);
    }
}

/// Everyone I can give an action to, by name.
#[tauri::command]
pub async fn fork_people_saved<R: Runtime>(app: AppHandle<R>) -> Result<Vec<Person>, String> {
    let pool = pool(&app)?;
    sync(&app, &pool).await;
    store::list(&pool)
        .await
        .map_err(|e| logged("read People", e, NOT_LOADED))
}

/// The People list: everyone saved, with their meetings and open actions.
#[tauri::command]
pub async fn fork_people_cards<R: Runtime>(app: AppHandle<R>) -> Result<Vec<PersonCard>, String> {
    let pool = pool(&app)?;
    sync(&app, &pool).await;
    let accounts = crate::fork::people::my_accounts(&app);
    service::cards(&pool, &accounts, Utc::now())
        .await
        .map_err(|e| logged("read the People list", e, NOT_LOADED))
}

/// One person's page.
#[tauri::command]
pub async fn fork_person_get<R: Runtime>(
    app: AppHandle<R>,
    person_id: String,
) -> Result<PersonPage, String> {
    let pool = pool(&app)?;
    let accounts = crate::fork::people::my_accounts(&app);
    service::page(&pool, &accounts, Utc::now(), &person_id)
        .await
        .map_err(|e| logged("read a person", e, NOT_LOADED))?
        .ok_or_else(|| NO_PERSON.to_string())
}

fn valid_name(name: &str) -> Result<String, String> {
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(NEEDS_NAME.to_string());
    }
    if name.chars().count() > 100 {
        return Err(NAME_TOO_LONG.to_string());
    }
    Ok(name)
}

/// An email as typed: empty means none; otherwise it needs one `@` with
/// something either side and no spaces.
fn valid_email(email: &str) -> Result<Option<String>, String> {
    let email = email.trim().to_lowercase();
    if email.is_empty() {
        return Ok(None);
    }
    let ok = email.chars().count() <= 254
        && !email.contains(char::is_whitespace)
        && email.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty() && domain.contains('.') && !domain.contains('@')
        });
    if ok {
        Ok(Some(email))
    } else {
        Err(NOT_AN_EMAIL.to_string())
    }
}

/// RD-31: adds someone I named in an action before meeting them, by name and
/// (for a calendar attendee) email.
#[tauri::command]
pub async fn fork_people_add<R: Runtime>(
    app: AppHandle<R>,
    name: String,
    email: Option<String>,
) -> Result<Person, String> {
    let pool = pool(&app)?;
    let name = valid_name(&name)?;
    let email = match &email {
        Some(email) => valid_email(email)?,
        None => None,
    };
    let person = store::add(&pool, &name, email.as_deref())
        .await
        .map_err(|e| logged("add a person", e, "The person could not be added."))?
        .ok_or_else(|| "The person could not be added.".to_string())?;
    announce(&app);
    Ok(person)
}

/// What I changed about a person; a field left out stays as it is.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct PersonChange {
    pub name: Option<String>,
    /// Empty clears the email.
    pub email: Option<String>,
    /// Empty clears the notes.
    pub notes: Option<String>,
    pub pinned: Option<bool>,
}

fn outcome(changed: Changed, taken: &str) -> Result<(), String> {
    match changed {
        Changed::Saved => Ok(()),
        Changed::Gone => Err(NO_PERSON.to_string()),
        Changed::Taken => Err(taken.to_string()),
        Changed::FromCalendar => Err(FROM_CALENDAR.to_string()),
    }
}

/// RD-35: renames a person, changes their email or my notes about them, or
/// pins them to the sidebar.
#[tauri::command]
pub async fn fork_person_update<R: Runtime>(
    app: AppHandle<R>,
    person_id: String,
    change: PersonChange,
) -> Result<(), String> {
    let pool = pool(&app)?;
    let failed = |e| logged("change a person", e, NOT_SAVED);
    if let Some(name) = &change.name {
        let name = valid_name(name)?;
        outcome(
            store::rename(&pool, &person_id, &name)
                .await
                .map_err(failed)?,
            NAME_TAKEN,
        )?;
    }
    if let Some(email) = &change.email {
        let email = valid_email(email)?;
        outcome(
            store::set_email(&pool, &person_id, email.as_deref())
                .await
                .map_err(failed)?,
            EMAIL_TAKEN,
        )?;
    }
    if let Some(notes) = &change.notes {
        let notes: String = notes.trim().chars().take(NOTES_MAX).collect();
        outcome(
            store::set_notes(&pool, &person_id, (!notes.is_empty()).then_some(&notes))
                .await
                .map_err(failed)?,
            NOT_SAVED,
        )?;
    }
    if let Some(pinned) = change.pinned {
        outcome(
            store::set_pinned(&pool, &person_id, pinned)
                .await
                .map_err(failed)?,
            NOT_SAVED,
        )?;
    }
    announce(&app);
    if change.name.is_some() {
        // Lists and `actions.json` show the owner's name.
        crate::fork::actions::service::changed(&app, None);
    }
    Ok(())
}

/// RD-35: deletes a person I added by hand; their actions keep the name.
#[tauri::command]
pub async fn fork_person_delete<R: Runtime>(
    app: AppHandle<R>,
    person_id: String,
) -> Result<(), String> {
    let pool = pool(&app)?;
    outcome(
        store::delete_manual(&pool, &person_id)
            .await
            .map_err(|e| logged("delete a person", e, NOT_SAVED))?,
        NOT_SAVED,
    )?;
    announce(&app);
    crate::fork::actions::service::changed(&app, None);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_tidied_and_must_not_be_empty_or_too_long() {
        assert_eq!(valid_name("  Ed   Example ").unwrap(), "Ed Example");
        assert_eq!(valid_name("   ").unwrap_err(), NEEDS_NAME);
        assert_eq!(valid_name(&"x".repeat(101)).unwrap_err(), NAME_TOO_LONG);
    }

    #[test]
    fn an_email_is_lower_cased_and_checked_for_shape_only() {
        assert_eq!(
            valid_email(" Ed@Client.com ").unwrap().as_deref(),
            Some("ed@client.com")
        );
        assert_eq!(valid_email("  ").unwrap(), None);
        for bad in [
            "ed",
            "ed@",
            "@client.com",
            "ed@client",
            "ed x@client.com",
            "a@b@c.com",
        ] {
            assert_eq!(valid_email(bad).unwrap_err(), NOT_AN_EMAIL, "{}", bad);
        }
    }
}
