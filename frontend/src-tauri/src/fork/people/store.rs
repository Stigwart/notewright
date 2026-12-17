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
            name = COALESCE(excluded.name, name), email = COALESCE(excluded.email, email),
            updated_at = excluded.updated_at
         WHERE origin = 'calendar'
           AND (name IS NOT COALESCE(excluded.name, name) OR email IS NOT COALESCE(excluded.email, email))",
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
}
