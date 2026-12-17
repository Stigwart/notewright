//! FORK: RD-5, RD-31 - turns what I said into draft actions. The summary
//! model picks out the title, owner and due date; when it cannot be asked
//! (offline, none chosen, a bad answer) the built-in rules for typed actions
//! (RD-26) read each sentence instead. Pure logic: the words are private and
//! never logged.

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::fork::actions::model::{is_date, DUE_TEXT_MAX, OWNER_MAX, TASK_MAX};
use crate::fork::actions::quick;
use crate::fork::calendar::model::Event;
use crate::fork::people::resolve::resolve;
use crate::fork::people::store::Person;
use crate::fork::upcoming::history::{others, person_key, Me};

/// The most actions one recording gives.
pub const MAX_DRAFTS: usize = 20;
/// How far ahead the calendar is searched for a name I said (RD-31).
const SUGGEST_DAYS: i64 = 30;

/// Someone in an upcoming calendar event who fits a name I said.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suggestion {
    pub name: String,
    pub email: Option<String>,
    pub event_title: String,
    /// The event's local day, `YYYY-MM-DD`.
    pub event_day: String,
}

/// A name I said that is nobody in People.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unknown {
    pub name: String,
    pub suggestion: Option<Suggestion>,
}

/// One action in the preview, before it is saved.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Draft {
    pub task: String,
    pub owner_is_me: bool,
    /// The owner's name as shown; `None` for me with no name set.
    pub owner: Option<String>,
    pub person_id: Option<String>,
    /// `YYYY-MM-DD`.
    pub due: Option<String>,
    /// The due date as I said it ("Friday").
    pub due_text: Option<String>,
    #[serde(default)]
    pub unknown: Option<Unknown>,
}

/// What the rules and the model need to know about me and the people I know.
pub struct Known<'a> {
    pub today: NaiveDate,
    pub my_name: &'a str,
    pub people: &'a [Person],
    /// Upcoming calendar events, for names I have not met yet.
    pub events: &'a [Event],
    /// My calendar accounts.
    pub accounts: &'a [String],
    pub now: DateTime<Utc>,
}

pub const SYSTEM_PROMPT: &str = "You turn a short spoken note into a list of action items. \
Answer with JSON only, in exactly this shape: \
{\"actions\":[{\"task\":\"...\",\"owner\":\"...\",\"due\":\"YYYY-MM-DD\",\"due_text\":\"...\"}]}\n\
Rules:\n\
- One entry for each separate thing to do. Keep the order they were said in.\n\
- \"task\" is a short instruction that starts with a verb, without the owner's name and without the date.\n\
- \"owner\" is the name of the person who must do it, exactly as it was said. Use \"me\" when the speaker will do it or when nobody is named.\n\
- \"due\" is the date it is due, worked out from today's date, or null when no date was said. \"due_text\" is the words used for the date (\"Friday\", \"next week\"), or null.\n\
- Never invent an action, a name or a date. Fix obvious speech-to-text slips, nothing else.\n\
- If there is nothing to do, answer {\"actions\":[]}.";

/// The user prompt: today's date, my name and the words.
pub fn user_prompt(text: &str, today: NaiveDate, my_name: &str) -> String {
    let me = match my_name.trim() {
        "" => String::new(),
        name => format!(" The speaker's name is {}.", name),
    };
    format!(
        "Today is {} ({}).{}\n\nSpoken note:\n{}",
        today.format("%A %-d %B %Y"),
        today.format("%Y-%m-%d"),
        me,
        text.trim()
    )
}

#[derive(Debug, Deserialize)]
struct Item {
    #[serde(default)]
    task: Option<String>,
    #[serde(default)]
    owner: Option<String>,
    #[serde(default)]
    due: Option<String>,
    #[serde(default)]
    due_text: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Answer {
    actions: Vec<Item>,
}

fn one_line(text: &str, max: usize) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max)
        .collect()
}

fn first_word(name: &str) -> String {
    name.split_whitespace().next().unwrap_or("").to_lowercase()
}

/// The one person in an upcoming event who fits `name` and is not in People
/// yet: by full name, else by first name. Two different people who fit give
/// nothing: it never guesses.
pub fn suggest(name: &str, known: &Known) -> Option<Suggestion> {
    let wanted = one_line(name, OWNER_MAX).to_lowercase();
    if wanted.is_empty() {
        return None;
    }
    let me = Me::new(known.accounts);
    let saved: std::collections::HashSet<&str> =
        known.people.iter().map(|p| p.key.as_str()).collect();
    let until = known.now + Duration::days(SUGGEST_DAYS);
    let mut events: Vec<&Event> = known
        .events
        .iter()
        .filter(|e| !e.cancelled && !e.declined && e.end >= known.now && e.start <= until)
        .collect();
    events.sort_by_key(|e| e.start);
    let mut found: Option<(String, Suggestion)> = None;
    for event in events {
        for person in others(event, &me) {
            let Some(person_name) = person.name.as_deref().map(|n| one_line(n, OWNER_MAX)) else {
                continue;
            };
            let lower = person_name.to_lowercase();
            let fits = lower == wanted
                || ((!wanted.contains(' ') || !lower.contains(' '))
                    && first_word(&lower) == first_word(&wanted));
            let Some(key) = person_key(person) else {
                continue;
            };
            if !fits || saved.contains(key.as_str()) {
                continue;
            }
            match &found {
                Some((found_key, _)) if *found_key != key => return None,
                Some(_) => {}
                None => {
                    found = Some((
                        key,
                        Suggestion {
                            name: person_name,
                            email: person.email.clone().filter(|e| !e.trim().is_empty()),
                            event_title: one_line(&event.title, 120),
                            event_day: event
                                .start
                                .with_timezone(&Local)
                                .format("%Y-%m-%d")
                                .to_string(),
                        },
                    ));
                }
            }
        }
    }
    found.map(|(_, suggestion)| suggestion)
}

fn is_me(owner: &str, my_name: &str) -> bool {
    let owner = owner.trim().to_lowercase();
    let me = my_name.trim().to_lowercase();
    matches!(
        owner.as_str(),
        "" | "me" | "i" | "myself" | "the speaker" | "speaker" | "unknown" | "none" | "null"
    ) || (!me.is_empty() && (owner == me || owner == first_word(&me)))
}

fn mine(my_name: &str) -> (bool, Option<String>) {
    let name = my_name.trim();
    (true, (!name.is_empty()).then(|| name.to_string()))
}

/// A draft for an owner as said: me, someone in People, or a name nobody
/// in People has (RD-31).
fn with_owner(task: String, owner: &str, known: &Known) -> Draft {
    let mut draft = Draft {
        task,
        ..Draft::default()
    };
    if is_me(owner, known.my_name) {
        (draft.owner_is_me, draft.owner) = mine(known.my_name);
    } else if let Some(person) = resolve(owner, &[], known.people) {
        draft.owner = person.name.clone().or_else(|| person.email.clone());
        draft.person_id = Some(person.id.clone());
    } else {
        let name = one_line(owner, OWNER_MAX);
        draft.unknown = Some(Unknown {
            suggestion: suggest(&name, known),
            name: name.clone(),
        });
        draft.owner = Some(name);
    }
    draft
}

/// Reads the model's answer. `None` when it is not the JSON asked for, so
/// the caller falls back to the rules; `Some(vec![])` when it found nothing
/// to do.
pub fn from_model(answer: &str, known: &Known) -> Option<Vec<Draft>> {
    let json = crate::fork::llm::extract_json(answer)?;
    let items = serde_json::from_str::<Answer>(json).ok()?.actions;
    let mut drafts = Vec::new();
    for item in items.into_iter().take(MAX_DRAFTS) {
        let task = one_line(item.task.as_deref().unwrap_or(""), TASK_MAX);
        if task.is_empty() {
            continue;
        }
        let mut draft = with_owner(task, item.owner.as_deref().unwrap_or(""), known);
        // A date years away is a slip of the model, not something I said.
        draft.due = item.due.map(|d| d.trim().to_string()).filter(|d| {
            is_date(d)
                && NaiveDate::parse_from_str(d, "%Y-%m-%d")
                    .is_ok_and(|date| (date.year() - known.today.year()).abs() <= 5)
        });
        draft.due_text = draft
            .due
            .as_ref()
            .and(item.due_text)
            .map(|t| one_line(&t, DUE_TEXT_MAX))
            .filter(|t| !t.is_empty());
        drafts.push(draft);
    }
    Some(drafts)
}

/// The sentences of what I said. "and then" also starts a new one.
fn sentences(text: &str) -> Vec<String> {
    let text = text.replace(" and then ", ". ").replace(" And then ", ". ");
    text.split(['.', '?', '!', ';', '\n'])
        .map(|s| s.trim().to_string())
        .filter(|s| s.chars().any(char::is_alphanumeric))
        .collect()
}

/// The built-in rules (RD-26), one action for each sentence.
pub fn from_rules(text: &str, known: &Known) -> Vec<Draft> {
    sentences(text)
        .into_iter()
        .take(MAX_DRAFTS)
        .filter_map(|sentence| {
            let typed = quick::read(&sentence, known.today, known.my_name, known.people);
            if typed.task.is_empty() {
                return None;
            }
            let mut draft = Draft {
                task: typed.task,
                owner_is_me: typed.owner_is_me,
                owner: typed.owner,
                person_id: typed.person_id,
                due: typed.due,
                due_text: typed.due_text,
                unknown: None,
            };
            // A name that starts the sentence is believed only when the
            // calendar has someone of that name.
            if draft.owner_is_me {
                if let Some((name, task)) =
                    quick::unknown_owner(&sentence, known.today, known.my_name, known.people)
                {
                    if let Some(suggestion) = suggest(&name, known) {
                        draft.task = task;
                        draft.owner_is_me = false;
                        draft.owner = Some(name.clone());
                        draft.unknown = Some(Unknown {
                            name,
                            suggestion: Some(suggestion),
                        });
                    }
                }
            }
            Some(draft)
        })
        .collect()
}

/// RD-31 for a typed action: the calendar attendee its first word names, and
/// the task without the name.
pub fn typed_suggestion(text: &str, known: &Known) -> Option<(String, String, Suggestion)> {
    let (name, task) = quick::unknown_owner(text, known.today, known.my_name, known.people)?;
    let suggestion = suggest(&name, known)?;
    Some((name, task, suggestion))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork::calendar::model::Person as Attendee;
    use chrono::TimeZone;

    /// Thursday 17 December 2026.
    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 17).unwrap()
    }

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 17, 12, 0, 0).unwrap()
    }

    fn people() -> Vec<Person> {
        vec![Person {
            id: "p-ed".into(),
            key: "ed@example.com".into(),
            name: Some("Ed Brooks".into()),
            email: Some("ed@example.com".into()),
        }]
    }

    fn event(id: &str, title: &str, days_ahead: i64, attendees: &[(&str, &str)]) -> Event {
        Event {
            id: id.into(),
            account: "me@example.com".into(),
            title: title.into(),
            start: now() + Duration::days(days_ahead),
            end: now() + Duration::days(days_ahead) + Duration::hours(1),
            all_day: false,
            declined: false,
            cancelled: false,
            description: None,
            organiser: None,
            attendees: attendees
                .iter()
                .map(|(name, email)| Attendee {
                    name: Some((*name).into()),
                    email: Some((*email).into()),
                })
                .collect(),
            links: vec![],
            attachments: vec![],
            recurring_event_id: None,
        }
    }

    fn events() -> Vec<Event> {
        vec![event(
            "e1",
            "Intro with Kim",
            1,
            &[
                ("Kim Patel", "kim@example.com"),
                ("Me Myself", "me@example.com"),
                ("Ed Brooks", "ed@example.com"),
            ],
        )]
    }

    fn known<'a>(people: &'a [Person], events: &'a [Event], accounts: &'a [String]) -> Known<'a> {
        Known {
            today: today(),
            my_name: "Stuart Davis",
            people,
            events,
            accounts,
            now: now(),
        }
    }

    fn accounts() -> Vec<String> {
        vec!["me@example.com".to_string()]
    }

    #[test]
    fn the_prompt_gives_the_day_my_name_and_the_words() {
        let prompt = user_prompt("  send the deck  ", today(), "Stuart");
        assert!(prompt.starts_with("Today is Thursday 17 December 2026 (2026-12-17)."));
        assert!(prompt.contains("The speaker's name is Stuart."));
        assert!(prompt.ends_with("Spoken note:\nsend the deck"));
        assert!(!user_prompt("x", today(), " ").contains("speaker's name"));
    }

    #[test]
    fn the_models_answer_becomes_drafts() {
        let (people, events, accounts) = (people(), events(), accounts());
        let known = known(&people, &events, &accounts);
        let answer = r#"Here you go:
{"actions":[
 {"task":"Send the deck","owner":"Ed","due":"2026-12-18","due_text":"Friday"},
 {"task":"Book   the room","owner":"me","due":null,"due_text":null},
 {"task":"Share the notes","owner":"Kim","due":"next week"},
 {"task":"  ","owner":"me"}
]}"#;
        let drafts = from_model(answer, &known).unwrap();
        assert_eq!(drafts.len(), 3);
        assert_eq!(drafts[0].task, "Send the deck");
        assert_eq!(drafts[0].person_id.as_deref(), Some("p-ed"));
        assert_eq!(drafts[0].owner.as_deref(), Some("Ed Brooks"));
        assert!(!drafts[0].owner_is_me);
        assert_eq!(drafts[0].due.as_deref(), Some("2026-12-18"));
        assert_eq!(drafts[0].due_text.as_deref(), Some("Friday"));
        assert_eq!(drafts[1].task, "Book the room");
        assert!(drafts[1].owner_is_me);
        assert_eq!(drafts[1].owner.as_deref(), Some("Stuart Davis"));
        assert_eq!(drafts[1].due, None);
        // Kim is nobody in People, but tomorrow's event has a Kim; a due
        // date that is not a date is dropped.
        let kim = drafts[2].unknown.as_ref().unwrap();
        assert_eq!(kim.name, "Kim");
        let suggestion = kim.suggestion.as_ref().unwrap();
        assert_eq!(suggestion.name, "Kim Patel");
        assert_eq!(suggestion.email.as_deref(), Some("kim@example.com"));
        assert_eq!(suggestion.event_title, "Intro with Kim");
        assert_eq!(drafts[2].owner.as_deref(), Some("Kim"));
        assert!(!drafts[2].owner_is_me && drafts[2].person_id.is_none());
        assert_eq!(drafts[2].due, None);
    }

    #[test]
    fn my_own_name_and_no_owner_are_me() {
        let (people, events, accounts) = (people(), events(), accounts());
        let known = known(&people, &events, &accounts);
        for owner in ["Stuart", "stuart davis", "I", "", "Me"] {
            let answer = format!(r#"{{"actions":[{{"task":"Do it","owner":"{}"}}]}}"#, owner);
            let drafts = from_model(&answer, &known).unwrap();
            assert!(drafts[0].owner_is_me, "{}", owner);
            assert!(drafts[0].unknown.is_none());
        }
    }

    #[test]
    fn an_answer_that_is_not_the_json_asked_for_is_refused() {
        let (people, events, accounts) = (people(), events(), accounts());
        let known = known(&people, &events, &accounts);
        assert_eq!(from_model("I could not find any actions.", &known), None);
        assert_eq!(from_model(r#"{"items":[]}"#, &known), None);
        assert_eq!(from_model(r#"[{"task":"Do it"}]"#, &known), None);
        assert_eq!(from_model(r#"{"actions":[]}"#, &known), Some(vec![]));
        // A date far from today is not believed.
        let far = from_model(
            r#"{"actions":[{"task":"Do it","owner":"me","due":"1999-01-01"}]}"#,
            &known,
        );
        assert_eq!(far.unwrap()[0].due, None);
    }

    #[test]
    fn the_rules_read_each_sentence() {
        let (people, events, accounts) = (people(), events(), accounts());
        let known = known(&people, &events, &accounts);
        let drafts = from_rules(
            "Ed to send the deck by Friday. I will book the room and then Kim to share the notes next week",
            &known,
        );
        assert_eq!(drafts.len(), 3);
        assert_eq!(drafts[0].task, "Send the deck");
        assert_eq!(drafts[0].person_id.as_deref(), Some("p-ed"));
        assert_eq!(drafts[0].due.as_deref(), Some("2026-12-18"));
        assert_eq!(drafts[1].task, "Book the room");
        assert!(drafts[1].owner_is_me);
        assert_eq!(drafts[2].task, "Share the notes");
        assert_eq!(drafts[2].owner.as_deref(), Some("Kim"));
        assert_eq!(drafts[2].due.as_deref(), Some("2026-12-21"));
        assert!(drafts[2].unknown.as_ref().unwrap().suggestion.is_some());
        assert!(from_rules(" ... ", &known).is_empty());
    }

    #[test]
    fn a_word_before_to_is_not_a_person_unless_the_calendar_has_them() {
        let (people, events, accounts) = (people(), events(), accounts());
        let known = known(&people, &events, &accounts);
        let drafts = from_rules("Reply to Ed about the venue", &known);
        assert_eq!(drafts.len(), 1);
        assert!(drafts[0].owner_is_me);
        assert_eq!(drafts[0].task, "Reply to Ed about the venue");
        assert_eq!(typed_suggestion("Reply to Ed", &known), None);
        let (name, task, suggestion) =
            typed_suggestion("Kim to send the deck by Friday", &known).unwrap();
        assert_eq!((name.as_str(), task.as_str()), ("Kim", "Send the deck"));
        assert_eq!(suggestion.name, "Kim Patel");
    }

    #[test]
    fn a_suggestion_never_guesses_between_two_people() {
        let people = people();
        let accounts = accounts();
        let two = vec![
            event("e1", "Intro", 1, &[("Kim Patel", "kim@example.com")]),
            event("e2", "Review", 2, &[("Kim Jones", "kj@example.com")]),
        ];
        assert_eq!(suggest("Kim", &known(&people, &two, &accounts)), None);
        // The full name settles it.
        let named = suggest("Kim Jones", &known(&people, &two, &accounts)).unwrap();
        assert_eq!(named.email.as_deref(), Some("kj@example.com"));
        // The same person in two events is one person: the sooner event.
        let twice = vec![
            event("e2", "Review", 2, &[("Kim Patel", "kim@example.com")]),
            event("e1", "Intro", 1, &[("Kim Patel", "kim@example.com")]),
        ];
        let kim = suggest("kim", &known(&people, &twice, &accounts)).unwrap();
        assert_eq!(kim.event_title, "Intro");
        // Someone already in People, an event that is over, and one too far
        // ahead give nothing.
        assert_eq!(suggest("Ed", &known(&people, &events(), &accounts)), None);
        let past = vec![event("e0", "Old", -2, &[("Kim Patel", "kim@example.com")])];
        assert_eq!(suggest("Kim", &known(&people, &past, &accounts)), None);
        let far = vec![event("e9", "Far", 60, &[("Kim Patel", "kim@example.com")])];
        assert_eq!(suggest("Kim", &known(&people, &far, &accounts)), None);
    }
}
