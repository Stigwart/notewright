//! FORK: RD-2, RD-33 - what the People list and a person's page show:
//! everyone saved in People (met, about to be met, or added by hand) with
//! their meetings and the actions given to them.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::SqlitePool;

use super::store::{self, Saved};
use crate::fork::actions::model::ListedAction;
use crate::fork::actions::store as actions;
use crate::fork::meetings_list::{self, ListedMeeting};
use crate::fork::upcoming::history::{others, person_key, Me};
use crate::fork::upcoming::people::{aggregate, rfc3339};
use crate::fork::upcoming::service::usable;
use crate::fork::upcoming::store as upcoming;

/// Mail providers anyone can have an address at: their domain says nothing
/// about where a person works, so it is not shown (RD-36).
const PERSONAL_DOMAINS: [&str; 22] = [
    "gmail.com",
    "googlemail.com",
    "outlook.com",
    "hotmail.com",
    "hotmail.co.uk",
    "live.com",
    "live.co.uk",
    "msn.com",
    "yahoo.com",
    "yahoo.co.uk",
    "ymail.com",
    "icloud.com",
    "me.com",
    "mac.com",
    "aol.com",
    "proton.me",
    "protonmail.com",
    "pm.me",
    "gmx.com",
    "fastmail.com",
    "btinternet.com",
    "hey.com",
];

/// The part of an email after the `@`, unless it is a personal mail provider.
pub fn domain_of(email: Option<&str>) -> Option<String> {
    let domain = email?.trim().rsplit_once('@')?.1.to_lowercase();
    (!domain.is_empty() && domain.contains('.') && !PERSONAL_DOMAINS.contains(&domain.as_str()))
        .then_some(domain)
}

/// A row of the People list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PersonCard {
    #[serde(flatten)]
    pub saved: Saved,
    /// Their email's domain, standing in for a company (RD-36).
    pub domain: Option<String>,
    /// Recorded meetings they were in.
    pub meetings: u32,
    /// RFC 3339.
    pub last_met: Option<String>,
    /// Open actions given to them.
    pub open_actions: i64,
    /// When the next calendar event with them starts (RFC 3339), from the
    /// last calendar fetch.
    pub next_meeting: Option<String>,
}

/// What `fork_person_get` returns.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PersonPage {
    #[serde(flatten)]
    pub card: PersonCard,
    /// The recorded meetings they were in, newest first.
    pub recorded: Vec<ListedMeeting>,
    /// Every action given to them, open and done.
    pub actions: Vec<ListedAction>,
}

/// Everyone in People, in the order they are saved (by name).
pub async fn cards(
    pool: &SqlitePool,
    accounts: &[String],
    now: DateTime<Utc>,
) -> Result<Vec<PersonCard>, sqlx::Error> {
    let me = Me::new(accounts);
    let past = upcoming::past_meetings(pool).await?;
    let met = aggregate(&past, &me);
    let met: HashMap<&str, _> = met.iter().map(|m| (m.key.as_str(), m)).collect();
    let open = actions::open_counts_by_person(pool).await?;
    let mut next: HashMap<String, DateTime<Utc>> = HashMap::new();
    if let Some(cached) = upcoming::cache(pool).await? {
        for event in cached.events.iter().filter(|e| usable(e) && e.end > now) {
            for key in others(event, &me).into_iter().filter_map(person_key) {
                let start = next.entry(key).or_insert(event.start);
                if event.start < *start {
                    *start = event.start;
                }
            }
        }
    }
    Ok(store::all_saved(pool)
        .await?
        .into_iter()
        .map(|saved| {
            let seen = met.get(saved.key.as_str());
            PersonCard {
                domain: domain_of(saved.email.as_deref()),
                meetings: seen.map_or(0, |m| m.meetings.len() as u32),
                last_met: seen.map(|m| rfc3339(m.last_met)),
                open_actions: open.get(&saved.id).copied().unwrap_or(0),
                next_meeting: next.get(&saved.key).map(|start| rfc3339(*start)),
                saved,
            }
        })
        .collect())
}

/// One person's page; `None` when they are not in People any more.
pub async fn page(
    pool: &SqlitePool,
    accounts: &[String],
    now: DateTime<Utc>,
    id: &str,
) -> Result<Option<PersonPage>, sqlx::Error> {
    let Some(card) = cards(pool, accounts, now)
        .await?
        .into_iter()
        .find(|card| card.saved.id == id)
    else {
        return Ok(None);
    };
    let meetings = meetings_list::list(pool, accounts)
        .await?
        .into_iter()
        .filter(|m| m.people.iter().any(|p| p.key == card.saved.key))
        .collect();
    Ok(Some(PersonPage {
        recorded: meetings,
        actions: actions::person_actions(pool, id).await?,
        card,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_work_domain_is_shown_and_a_personal_one_is_not() {
        assert_eq!(
            domain_of(Some(" Ed@Brightpath.com ")).as_deref(),
            Some("brightpath.com")
        );
        assert_eq!(domain_of(Some("ed@gmail.com")), None);
        assert_eq!(domain_of(Some("ed@localhost")), None);
        assert_eq!(domain_of(Some("not an email")), None);
        assert_eq!(domain_of(None), None);
    }
}
