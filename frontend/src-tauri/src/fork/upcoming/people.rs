//! FORK: F12 - the people I have met: everyone who was another attendee of
//! a recorded meeting matched to a calendar event. Pure logic; names and
//! emails are private and never logged.

use std::collections::HashMap;

use chrono::{DateTime, SecondsFormat, Utc};
use serde::Serialize;

use super::history::{others, person_key, Me, PastMeeting};

/// One person and the meetings they were in, newest first.
#[derive(Debug, Clone, PartialEq)]
pub struct Met<'a> {
    pub key: String,
    /// The most recent non-empty name seen for this person.
    pub name: Option<String>,
    pub email: Option<String>,
    pub last_met: DateTime<Utc>,
    pub meetings: Vec<&'a PastMeeting>,
    /// When `name` was seen.
    name_seen: Option<DateTime<Utc>>,
}

/// A row of the People page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PersonRow {
    pub key: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub meetings: u32,
    /// RFC 3339.
    pub last_met: String,
}

pub fn rfc3339(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Secs, true)
}

impl Met<'_> {
    pub fn row(&self) -> PersonRow {
        PersonRow {
            key: self.key.clone(),
            name: self.name.clone(),
            email: self.email.clone(),
            meetings: self.meetings.len() as u32,
            last_met: rfc3339(self.last_met),
        }
    }
}

fn non_empty(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

/// Everyone met in the past meetings that have a calendar event, newest
/// meeting first (ties by key). I am never in the list.
pub fn aggregate<'a>(past: &'a [PastMeeting], me: &Me) -> Vec<Met<'a>> {
    let mut by_key: HashMap<String, Met<'a>> = HashMap::new();
    for meeting in past {
        let Some(event) = &meeting.event else {
            continue;
        };
        let when = meeting.started_at;
        for person in others(event, me) {
            let Some(key) = person_key(person) else {
                continue;
            };
            let entry = by_key.entry(key.clone()).or_insert_with(|| Met {
                key,
                name: None,
                email: None,
                last_met: when,
                meetings: Vec::new(),
                name_seen: None,
            });
            entry.meetings.push(meeting);
            if when >= entry.last_met {
                entry.last_met = when;
            }
            if let Some(name) = non_empty(person.name.as_deref()) {
                if entry.name_seen.map_or(true, |seen| when >= seen) {
                    entry.name = Some(name);
                    entry.name_seen = Some(when);
                }
            }
            if let Some(email) = non_empty(person.email.as_deref()) {
                if entry.meetings.len() == 1 || when >= entry.last_met {
                    entry.email = Some(email);
                }
            }
        }
    }
    let mut people: Vec<Met<'a>> = by_key.into_values().collect();
    for person in &mut people {
        person.meetings.sort_by(|a, b| {
            b.started_at
                .cmp(&a.started_at)
                .then_with(|| a.meeting_id.cmp(&b.meeting_id))
        });
    }
    people.sort_by(|a, b| b.last_met.cmp(&a.last_met).then_with(|| a.key.cmp(&b.key)));
    people
}

#[cfg(test)]
mod tests {
    use super::super::history::test_support::*;
    use super::*;

    fn me() -> Me {
        Me::new(&["me@acme.com"])
    }

    #[test]
    fn people_are_counted_with_their_last_meeting() {
        let ed = person(Some("Ed"), Some("ed@client.com"));
        let fay = person(Some("Fay"), Some("fay@client.com"));
        let list = [
            past(
                "m1",
                "x",
                at(1, 10),
                Some(event("a", "A", at(1, 10), &[ed.clone(), fay.clone()])),
            ),
            past(
                "m2",
                "x",
                at(5, 10),
                Some(event("b", "B", at(5, 10), &[ed.clone()])),
            ),
            past(
                "m3",
                "x",
                at(3, 10),
                Some(event("c", "C", at(3, 10), &[fay])),
            ),
            // No calendar event: nobody is known.
            past("m4", "x", at(7, 10), None),
        ];
        let people = aggregate(&list, &me());
        let rows: Vec<(String, u32, String)> = people
            .iter()
            .map(|p| (p.key.clone(), p.row().meetings, p.row().last_met))
            .collect();
        assert_eq!(
            rows,
            vec![
                ("ed@client.com".into(), 2, "2026-12-05T10:00:00Z".into()),
                ("fay@client.com".into(), 2, "2026-12-03T10:00:00Z".into()),
            ]
        );
        let ed_meetings: Vec<&str> = people[0]
            .meetings
            .iter()
            .map(|m| m.meeting_id.as_str())
            .collect();
        assert_eq!(ed_meetings, vec!["m2", "m1"], "newest first");
    }

    #[test]
    fn the_most_recent_non_empty_name_is_used() {
        let list = [
            past(
                "m1",
                "x",
                at(1, 10),
                Some(event(
                    "a",
                    "A",
                    at(1, 10),
                    &[person(Some("Edward"), Some("ED@client.com"))],
                )),
            ),
            past(
                "m3",
                "x",
                at(3, 10),
                Some(event(
                    "c",
                    "C",
                    at(3, 10),
                    &[person(Some(" "), Some("ed@client.com"))],
                )),
            ),
            past(
                "m2",
                "x",
                at(2, 10),
                Some(event(
                    "b",
                    "B",
                    at(2, 10),
                    &[person(Some("Ed"), Some("ed@client.com"))],
                )),
            ),
        ];
        let people = aggregate(&list, &me());
        assert_eq!(people.len(), 1);
        assert_eq!(people[0].name.as_deref(), Some("Ed"));
        assert_eq!(people[0].row().meetings, 3);
    }

    #[test]
    fn i_am_never_listed_and_keys_follow_the_rules() {
        let mut e = event(
            "a",
            "A",
            at(1, 10),
            &[
                person(Some("Me"), Some("Me@Acme.com")),
                person(Some(" Room 4 "), None),
                person(None, None),
                person(Some("Ed"), Some("ed@client.com")),
                person(Some("Ed again"), Some("ED@CLIENT.COM")),
            ],
        );
        e.organiser = Some(person(Some("Me"), Some("me@acme.com")));
        let list = [past("m1", "x", at(1, 10), Some(e))];
        let people = aggregate(&list, &me());
        let keys: Vec<&str> = people.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(keys, vec!["ed@client.com", "name:room 4"]);
        assert_eq!(
            people[0].row().meetings,
            1,
            "the same person twice in one event counts once"
        );
        assert_eq!(people[1].name.as_deref(), Some("Room 4"));
        assert_eq!(people[1].email, None);
    }
}
