//! FORK: RD-2 - reads and writes `fork_people`.

use std::collections::HashMap;

use chrono::Utc;
use serde::Serialize;
use sqlx::SqlitePool;

use super::resolve::resolve;
use crate::fork::actions::store as actions;
use crate::fork::db_lock::begin_write;
use crate::fork::upcoming::history::{others, person_key, Me};
use crate::fork::upcoming::people::aggregate;
use crate::fork::upcoming::store::past_meetings;

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
pub struct Person {
    /// `person-<uuid v4>`
    pub id: String,
    /// The lower-cased email, else `name:<lower-cased name>`.
    pub key: String,
    pub name: Option<String>,
    pub email: Option<String>,
}

pub fn new_person_id() -> String {
    format!("person-{}", uuid::Uuid::new_v4())
}

/// Everyone saved, by name (people without one last), then by key.
pub async fn list(pool: &SqlitePool) -> Result<Vec<Person>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, key, name, email FROM fork_people
         ORDER BY name IS NULL, LOWER(name), key",
    )
    .fetch_all(pool)
    .await
}

pub async fn get(pool: &SqlitePool, id: &str) -> Result<Option<Person>, sqlx::Error> {
    sqlx::query_as("SELECT id, key, name, email FROM fork_people WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// RD-31: adds someone I named before meeting them. With an email (a
/// calendar attendee) the calendar keeps their details up to date later;
/// with only a name they are mine to keep. Someone already saved under the
/// same email or name is returned as they are.
pub async fn add(
    pool: &SqlitePool,
    name: &str,
    email: Option<&str>,
) -> Result<Option<Person>, sqlx::Error> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let email = email
        .map(|e| e.trim().to_lowercase())
        .filter(|e| !e.is_empty());
    let key = match (&email, name.is_empty()) {
        (Some(email), _) => email.clone(),
        (None, false) => format!("name:{}", name.to_lowercase()),
        (None, true) => return Ok(None),
    };
    let origin = if email.is_some() {
        "calendar"
    } else {
        "manual"
    };
    let stamp = Utc::now().to_rfc3339();
    let mut tx = begin_write(pool).await?;
    sqlx::query(
        "INSERT INTO fork_people (id, key, name, email, origin, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(key) DO NOTHING",
    )
    .bind(new_person_id())
    .bind(&key)
    .bind((!name.is_empty()).then_some(&name))
    .bind(&email)
    .bind(origin)
    .bind(&stamp)
    .bind(&stamp)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    sqlx::query_as("SELECT id, key, name, email FROM fork_people WHERE key = ?")
        .bind(&key)
        .fetch_optional(pool)
        .await
}

/// A person with everything saved about them, for the People pages.
#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
pub struct Saved {
    pub id: String,
    pub key: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub notes: Option<String>,
    pub pinned: bool,
    pub pin_position: Option<i64>,
    /// `calendar` | `manual`
    pub origin: String,
}

const SAVED_COLUMNS: &str = "id, key, name, email, notes, pinned, pin_position, origin";

/// Everyone saved with all their details, by name (people without one last).
pub async fn all_saved(pool: &SqlitePool) -> Result<Vec<Saved>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {} FROM fork_people ORDER BY name IS NULL, LOWER(name), key",
        SAVED_COLUMNS
    ))
    .fetch_all(pool)
    .await
}

pub async fn saved(pool: &SqlitePool, id: &str) -> Result<Option<Saved>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {} FROM fork_people WHERE id = ?",
        SAVED_COLUMNS
    ))
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// The saved notes and id of the people with these keys.
pub async fn by_keys(
    pool: &SqlitePool,
    keys: &[String],
) -> Result<HashMap<String, Saved>, sqlx::Error> {
    if keys.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<Saved> = sqlx::query_as(&format!(
        "SELECT {} FROM fork_people WHERE key IN (SELECT value FROM json_each(?))",
        SAVED_COLUMNS
    ))
    .bind(serde_json::to_string(keys).unwrap_or_else(|_| "[]".into()))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|p| (p.key.clone(), p)).collect())
}

/// How a change to a person went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changed {
    Saved,
    /// The person is no longer in People.
    Gone,
    /// Someone else in People already has that name or email.
    Taken,
    /// Only a person I added by hand can be deleted (RD-35).
    FromCalendar,
}

fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

async fn key_taken(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    key: &str,
    id: &str,
) -> Result<bool, sqlx::Error> {
    let other: Option<(String,)> =
        sqlx::query_as("SELECT id FROM fork_people WHERE key = ? AND id <> ?")
            .bind(key)
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?;
    Ok(other.is_some())
}

/// RD-35: gives a person the name I typed; the calendar no longer changes
/// it. A person known only by name is found by it, so two cannot share one.
pub async fn rename(pool: &SqlitePool, id: &str, name: &str) -> Result<Changed, sqlx::Error> {
    let name = tidy(name);
    let mut tx = begin_write(pool).await?;
    let current: Option<(String,)> = sqlx::query_as("SELECT key FROM fork_people WHERE id = ?")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    let Some((key,)) = current else {
        return Ok(Changed::Gone);
    };
    let key = if key.starts_with("name:") {
        let key = format!("name:{}", name.to_lowercase());
        if key_taken(&mut tx, &key, id).await? {
            return Ok(Changed::Taken);
        }
        key
    } else {
        key
    };
    sqlx::query(
        "UPDATE fork_people SET name = ?, key = ?, name_set = 1, updated_at = ? WHERE id = ?",
    )
    .bind(&name)
    .bind(&key)
    .bind(Utc::now().to_rfc3339())
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Changed::Saved)
}

/// RD-35: changes the email shown for a person (`None` clears it); the
/// calendar no longer changes it. A person known only by name becomes known
/// by the email, so the calendar finds them under it. The address someone
/// else is known by cannot be used.
pub async fn set_email(
    pool: &SqlitePool,
    id: &str,
    email: Option<&str>,
) -> Result<Changed, sqlx::Error> {
    let email = email
        .map(|e| e.trim().to_lowercase())
        .filter(|e| !e.is_empty());
    let mut tx = begin_write(pool).await?;
    let current: Option<(String,)> = sqlx::query_as("SELECT key FROM fork_people WHERE id = ?")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    let Some((mut key,)) = current else {
        return Ok(Changed::Gone);
    };
    if let Some(email) = &email {
        if key_taken(&mut tx, email, id).await? {
            return Ok(Changed::Taken);
        }
        if key.starts_with("name:") {
            key = email.clone();
        }
    }
    sqlx::query(
        "UPDATE fork_people SET email = ?, key = ?, email_set = 1, updated_at = ? WHERE id = ?",
    )
    .bind(&email)
    .bind(&key)
    .bind(Utc::now().to_rfc3339())
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Changed::Saved)
}

/// Saves my notes about a person (`None` clears them).
pub async fn set_notes(
    pool: &SqlitePool,
    id: &str,
    notes: Option<&str>,
) -> Result<Changed, sqlx::Error> {
    let done = sqlx::query("UPDATE fork_people SET notes = ?, updated_at = ? WHERE id = ?")
        .bind(notes)
        .bind(Utc::now().to_rfc3339())
        .bind(id)
        .execute(pool)
        .await?;
    Ok(if done.rows_affected() > 0 {
        Changed::Saved
    } else {
        Changed::Gone
    })
}

/// Pins a person to the sidebar, after the ones pinned before, or unpins them.
pub async fn set_pinned(pool: &SqlitePool, id: &str, pinned: bool) -> Result<Changed, sqlx::Error> {
    let mut tx = begin_write(pool).await?;
    let done = sqlx::query(
        "UPDATE fork_people SET pinned = ?1,
            pin_position = CASE WHEN ?1 = 0 THEN NULL WHEN pinned = 1 THEN pin_position
                ELSE (SELECT COALESCE(MAX(pin_position) + 1, 0) FROM fork_people WHERE pinned = 1) END,
            updated_at = ?2
         WHERE id = ?3",
    )
    .bind(pinned)
    .bind(Utc::now().to_rfc3339())
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(if done.rows_affected() > 0 {
        Changed::Saved
    } else {
        Changed::Gone
    })
}

/// Puts the pinned people in this order (ids not pinned are ignored).
pub async fn reorder_pins(pool: &SqlitePool, ids: &[String]) -> Result<(), sqlx::Error> {
    let mut tx = begin_write(pool).await?;
    for (position, id) in ids.iter().enumerate() {
        sqlx::query("UPDATE fork_people SET pin_position = ? WHERE id = ? AND pinned = 1")
            .bind(position as i64)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}

/// RD-35: deletes a person I added by hand. Their actions keep the name as
/// text. Someone from the calendar stays: the calendar would add them again.
pub async fn delete_manual(pool: &SqlitePool, id: &str) -> Result<Changed, sqlx::Error> {
    let mut tx = begin_write(pool).await?;
    let current: Option<(String,)> = sqlx::query_as("SELECT origin FROM fork_people WHERE id = ?")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    match current.as_ref().map(|c| c.0.as_str()) {
        None => return Ok(Changed::Gone),
        Some("manual") => {}
        Some(_) => return Ok(Changed::FromCalendar),
    }
    // `person_id` is cleared by the foreign key where it is enforced; done
    // here too so it never depends on that.
    sqlx::query("UPDATE fork_actions SET person_id = NULL WHERE person_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM fork_people WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Changed::Saved)
}

/// Saves a person seen in the calendar, or updates the name and email of
/// one saved from the calendar before.
async fn upsert(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    key: &str,
    name: Option<&str>,
    email: Option<&str>,
) -> Result<(), sqlx::Error> {
    let stamp = Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO fork_people (id, key, name, email, origin, created_at, updated_at)
         VALUES (?, ?, ?, ?, 'calendar', ?, ?)
         ON CONFLICT(key) DO UPDATE SET
            name = CASE WHEN name_set = 1 THEN name ELSE COALESCE(excluded.name, name) END,
            email = CASE WHEN email_set = 1 THEN email ELSE COALESCE(excluded.email, email) END,
            updated_at = excluded.updated_at
         WHERE origin = 'calendar'
           AND ((name_set = 0 AND name IS NOT COALESCE(excluded.name, name))
             OR (email_set = 0 AND email IS NOT COALESCE(excluded.email, email)))",
    )
    .bind(new_person_id())
    .bind(key)
    .bind(name)
    .bind(email)
    .bind(&stamp)
    .bind(&stamp)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Brings People up to date with the calendar attendees of recorded
/// meetings, then links the meeting actions (of one meeting, or all) whose
/// owner is a name not linked to a person yet (RD-3). `accounts` are my
/// calendar accounts: I am never a person.
pub async fn sync(
    pool: &SqlitePool,
    accounts: &[String],
    meeting_id: Option<&str>,
) -> Result<(), sqlx::Error> {
    let past = past_meetings(pool).await?;
    let me = Me::new(accounts);
    let met = aggregate(&past, &me);
    let mut tx = begin_write(pool).await?;
    for person in &met {
        upsert(
            &mut tx,
            &person.key,
            person.name.as_deref(),
            person.email.as_deref(),
        )
        .await?;
    }
    tx.commit().await?;

    let unlinked = actions::unlinked(pool, meeting_id).await?;
    if unlinked.is_empty() {
        return Ok(());
    }
    let everyone = list(pool).await?;
    let by_key: HashMap<&str, &Person> = everyone.iter().map(|p| (p.key.as_str(), p)).collect();
    let mut links = Vec::new();
    for (action_id, action_meeting, owner) in &unlinked {
        let attendees: Vec<&Person> = past
            .iter()
            .find(|m| &m.meeting_id == action_meeting)
            .and_then(|m| m.event.as_ref())
            .map(|event| {
                others(event, &me)
                    .into_iter()
                    .filter_map(person_key)
                    .filter_map(|key| by_key.get(key.as_str()).copied())
                    .collect()
            })
            .unwrap_or_default();
        if let Some(person) = resolve(owner, &attendees, &everyone) {
            links.push((action_id.clone(), person.id.clone()));
        }
    }
    actions::link_people(pool, &links).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork::actions::model::test_support::sample_action;
    use crate::fork::actions::model::ORIGIN_SUMMARY;
    use crate::fork::export::store::test_support::{insert_meeting, pool};

    async fn with_event(pool: &SqlitePool, meeting_id: &str, attendees: &[(&str, &str)]) {
        let list: Vec<serde_json::Value> = attendees
            .iter()
            .map(|(name, email)| serde_json::json!({ "name": name, "email": email }))
            .collect();
        let event = serde_json::json!({
            "id": format!("evt-{}", meeting_id), "account": "me@example.com", "title": "Sync",
            "start": "2026-12-04T10:00:00Z", "end": "2026-12-04T10:30:00Z",
            "all_day": false, "declined": false, "cancelled": false, "description": null,
            "organiser": null, "attendees": list, "links": [],
        });
        sqlx::query(
            "INSERT INTO fork_meeting_calendar (meeting_id, status, event_json, updated_at)
             VALUES (?, 'matched', ?, 'x')",
        )
        .bind(meeting_id)
        .bind(event.to_string())
        .execute(pool)
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn attendees_are_saved_once_and_owners_linked_by_name() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04T10:00:00+00:00", None).await;
        insert_meeting(&pool, "m2", "Other", "2026-12-05T10:00:00+00:00", None).await;
        with_event(
            &pool,
            "m1",
            &[("Ed Brooks", "ed@example.com"), ("Me", "me@example.com")],
        )
        .await;
        with_event(&pool, "m2", &[("Ana Ruiz", "ana@example.com")]).await;
        let owned = |meeting: &str, owner: &str| {
            let mut a = sample_action(meeting, "Do it", ORIGIN_SUMMARY);
            a.owner = Some(owner.into());
            a
        };
        let eds = actions::insert_action(&pool, &owned("m1", "Ed"))
            .await
            .unwrap();
        let anas = actions::insert_action(&pool, &owned("m1", "ana ruiz"))
            .await
            .unwrap();
        let unknown = actions::insert_action(&pool, &owned("m1", "Priya"))
            .await
            .unwrap();
        let accounts = vec!["me@example.com".to_string()];

        sync(&pool, &accounts, None).await.unwrap();
        sync(&pool, &accounts, Some("m1")).await.unwrap();
        let people = list(&pool).await.unwrap();
        let names: Vec<_> = people.iter().map(|p| p.name.as_deref().unwrap()).collect();
        assert_eq!(names, ["Ana Ruiz", "Ed Brooks"], "I am not a person");

        let person_of = |id: String| {
            let pool = pool.clone();
            async move {
                actions::action(&pool, &id)
                    .await
                    .unwrap()
                    .unwrap()
                    .person_id
            }
        };
        let ed = people.iter().find(|p| p.key == "ed@example.com").unwrap();
        let ana = people.iter().find(|p| p.key == "ana@example.com").unwrap();
        assert_eq!(person_of(eds.id).await.as_ref(), Some(&ed.id));
        // Not at that meeting, but the only Ana Ruiz in People.
        assert_eq!(person_of(anas.id).await.as_ref(), Some(&ana.id));
        assert_eq!(person_of(unknown.id).await, None);
        assert_eq!(get(&pool, &ed.id).await.unwrap().as_ref(), Some(ed));
    }

    #[tokio::test]
    async fn a_person_i_name_is_added_once() {
        let pool = pool().await;
        let kim = add(&pool, "  Kim   Patel ", Some(" Kim@Example.com "))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(kim.key, "kim@example.com");
        assert_eq!(kim.name.as_deref(), Some("Kim Patel"));
        assert_eq!(kim.email.as_deref(), Some("kim@example.com"));
        // The same email again is the same person, whatever name is given.
        let again = add(&pool, "Kimberley", Some("kim@example.com"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(again, kim);
        // By name only.
        let jo = add(&pool, "Jo", None).await.unwrap().unwrap();
        assert_eq!(jo.key, "name:jo");
        assert_eq!(jo.email, None);
        assert_eq!(
            add(&pool, "JO", Some(" ")).await.unwrap().unwrap().id,
            jo.id
        );
        assert_eq!(add(&pool, " ", None).await.unwrap(), None);
        assert_eq!(list(&pool).await.unwrap().len(), 2);
        let origins: Vec<(String, String)> =
            sqlx::query_as("SELECT key, origin FROM fork_people ORDER BY key")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            origins,
            vec![
                ("kim@example.com".to_string(), "calendar".to_string()),
                ("name:jo".to_string(), "manual".to_string())
            ]
        );
    }
    #[tokio::test]
    async fn my_rename_and_email_survive_the_calendar_and_keep_the_person_found() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04 10:00:00", None).await;
        with_event(
            &pool,
            "m1",
            &[("Ed", "ed@client.com"), ("Fay", "fay@client.com")],
        )
        .await;
        let accounts = vec!["me@example.com".to_string()];
        sync(&pool, &accounts, None).await.unwrap();
        let ed = list(&pool)
            .await
            .unwrap()
            .into_iter()
            .find(|p| p.key == "ed@client.com")
            .unwrap();

        assert_eq!(
            rename(&pool, &ed.id, " Edward   Brooks ").await.unwrap(),
            Changed::Saved
        );
        assert_eq!(
            set_email(&pool, &ed.id, Some("Edward@Work.com"))
                .await
                .unwrap(),
            Changed::Saved
        );
        // Fay's address is how Fay is known: Ed cannot have it.
        assert_eq!(
            set_email(&pool, &ed.id, Some("fay@client.com"))
                .await
                .unwrap(),
            Changed::Taken
        );
        sync(&pool, &accounts, None).await.unwrap();
        let after = saved(&pool, &ed.id).await.unwrap().unwrap();
        assert_eq!(after.name.as_deref(), Some("Edward Brooks"));
        assert_eq!(after.email.as_deref(), Some("edward@work.com"));
        assert_eq!(
            after.key, "ed@client.com",
            "still found by the calendar's address"
        );
        assert_eq!(
            list(&pool).await.unwrap().len(),
            2,
            "the calendar adds no second Ed"
        );

        assert_eq!(
            set_email(&pool, &ed.id, None).await.unwrap(),
            Changed::Saved
        );
        assert_eq!(saved(&pool, &ed.id).await.unwrap().unwrap().email, None);
        assert_eq!(
            rename(&pool, "person-nobody", "X").await.unwrap(),
            Changed::Gone
        );
    }

    #[tokio::test]
    async fn a_person_added_by_hand_can_be_renamed_given_an_email_and_deleted() {
        let pool = pool().await;
        let jo = add(&pool, "Jo Lee", None).await.unwrap().unwrap();
        let sam = add(&pool, "Sam", None).await.unwrap().unwrap();
        assert_eq!(jo.key, "name:jo lee");
        // Two people known only by name cannot share one.
        assert_eq!(
            rename(&pool, &sam.id, "jo  LEE").await.unwrap(),
            Changed::Taken
        );
        assert_eq!(
            rename(&pool, &jo.id, "Jordan Lee").await.unwrap(),
            Changed::Saved
        );
        assert_eq!(
            saved(&pool, &jo.id).await.unwrap().unwrap().key,
            "name:jordan lee"
        );
        // With an email they are known by it, so the calendar finds them.
        assert_eq!(
            set_email(&pool, &jo.id, Some("jo@client.com"))
                .await
                .unwrap(),
            Changed::Saved
        );
        assert_eq!(
            saved(&pool, &jo.id).await.unwrap().unwrap().key,
            "jo@client.com"
        );

        assert_eq!(
            set_notes(&pool, &jo.id, Some("Prefers decks a day ahead."))
                .await
                .unwrap(),
            Changed::Saved
        );
        assert_eq!(
            saved(&pool, &jo.id)
                .await
                .unwrap()
                .unwrap()
                .notes
                .as_deref(),
            Some("Prefers decks a day ahead.")
        );
        assert_eq!(
            by_keys(&pool, &["jo@client.com".to_string()])
                .await
                .unwrap()["jo@client.com"]
                .id,
            jo.id
        );

        // Their action keeps the name as text when they are deleted.
        insert_meeting(&pool, "m1", "Sync", "2026-12-04 10:00:00", None).await;
        let mut action = sample_action("m1", "Send the deck", ORIGIN_SUMMARY);
        action.meeting_id = None;
        action.owner = Some("Jordan Lee".into());
        action.person_id = Some(jo.id.clone());
        let action = actions::insert_action(&pool, &action).await.unwrap();
        assert_eq!(delete_manual(&pool, &jo.id).await.unwrap(), Changed::Saved);
        assert_eq!(saved(&pool, &jo.id).await.unwrap(), None);
        let kept = actions::action(&pool, &action.id).await.unwrap().unwrap();
        assert_eq!(kept.owner.as_deref(), Some("Jordan Lee"));
        assert_eq!(kept.person_id, None);
        assert_eq!(delete_manual(&pool, &jo.id).await.unwrap(), Changed::Gone);
    }

    #[tokio::test]
    async fn someone_from_the_calendar_cannot_be_deleted_and_pins_keep_their_order() {
        let pool = pool().await;
        insert_meeting(&pool, "m1", "Sync", "2026-12-04 10:00:00", None).await;
        with_event(
            &pool,
            "m1",
            &[("Ed", "ed@client.com"), ("Fay", "fay@client.com")],
        )
        .await;
        sync(&pool, &["me@example.com".to_string()], None)
            .await
            .unwrap();
        let people = list(&pool).await.unwrap();
        let (ed, fay) = (&people[0], &people[1]);
        assert_eq!(
            delete_manual(&pool, &ed.id).await.unwrap(),
            Changed::FromCalendar
        );

        assert_eq!(
            set_pinned(&pool, &ed.id, true).await.unwrap(),
            Changed::Saved
        );
        assert_eq!(
            set_pinned(&pool, &fay.id, true).await.unwrap(),
            Changed::Saved
        );
        // Pinning again keeps the place.
        assert_eq!(
            set_pinned(&pool, &ed.id, true).await.unwrap(),
            Changed::Saved
        );
        let place = |all: &[Saved], id: &str| all.iter().find(|p| p.id == id).unwrap().pin_position;
        let all = all_saved(&pool).await.unwrap();
        assert_eq!(
            (place(&all, &ed.id), place(&all, &fay.id)),
            (Some(0), Some(1))
        );
        reorder_pins(&pool, &[fay.id.clone(), ed.id.clone()])
            .await
            .unwrap();
        let all = all_saved(&pool).await.unwrap();
        assert_eq!(
            (place(&all, &ed.id), place(&all, &fay.id)),
            (Some(1), Some(0))
        );
        assert_eq!(
            set_pinned(&pool, &ed.id, false).await.unwrap(),
            Changed::Saved
        );
        let all = all_saved(&pool).await.unwrap();
        assert_eq!(place(&all, &ed.id), None);
        assert!(!all.iter().find(|p| p.id == ed.id).unwrap().pinned);
    }
}
