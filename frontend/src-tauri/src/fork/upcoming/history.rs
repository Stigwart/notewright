//! FORK: F12 - which earlier meetings belong with an upcoming event. Pure
//! logic over plain structs: no database, no clock, no logging (titles and
//! attendees are private).
//!
//! A past meeting matches by the strongest rule that applies:
//! 1. same series (same non-empty `recurring_event_id`, same account),
//! 2. shared attendees (other people in common),
//! 3. similar title (equal after normalising, and not trivial).
//!
//! The last meeting is chosen by rule, then date (decision F12-8); the
//! earlier meetings keep the ranked order.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::fork::calendar::matching::without_prefix;
use crate::fork::calendar::model::{Event, Person};

/// Earlier meetings shown below the last one.
pub const EARLIER_MAX: usize = 10;
/// Longest `first_line`, in characters.
pub const FIRST_LINE_MAX: usize = 160;

/// A recorded meeting as history sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct PastMeeting {
    pub meeting_id: String,
    pub title: String,
    pub started_at: DateTime<Utc>,
    /// The matched calendar event, if any.
    pub event: Option<Event>,
    pub has_summary: bool,
}

/// Why a past meeting was matched, strongest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Reason {
    #[serde(rename = "same series")]
    SameSeries,
    #[serde(rename = "shared attendees")]
    SharedAttendees,
    #[serde(rename = "similar title")]
    SimilarTitle,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::SameSeries => "same series",
            Reason::SharedAttendees => "shared attendees",
            Reason::SimilarTitle => "similar title",
        }
    }

    /// Rules 1 and 2; title-only matches rank after them.
    fn strong(self) -> bool {
        self != Reason::SimilarTitle
    }
}

/// My addresses: the connected calendar accounts (lowercased). An event's own
/// account is also me for that event.
#[derive(Debug, Clone, Default)]
pub struct Me {
    emails: HashSet<String>,
}

impl Me {
    pub fn new<S: AsRef<str>>(accounts: &[S]) -> Self {
        Self {
            emails: accounts
                .iter()
                .map(|a| a.as_ref().trim().to_lowercase())
                .filter(|a| !a.is_empty())
                .collect(),
        }
    }

    /// The person is me in an event of `account`.
    pub fn is(&self, person: &Person, account: &str) -> bool {
        let Some(email) = person
            .email
            .as_deref()
            .map(|e| e.trim().to_lowercase())
            .filter(|e| !e.is_empty())
        else {
            return false;
        };
        email == account.trim().to_lowercase() || self.emails.contains(&email)
    }
}

fn clean(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_lowercase)
}

/// A person's key: the lowercased email, or `name:<lowercased trimmed name>`
/// without an email. `None` for a person with neither.
pub fn person_key(person: &Person) -> Option<String> {
    clean(person.email.as_deref())
        .or_else(|| clean(person.name.as_deref()).map(|name| format!("name:{}", name)))
}

/// The other attendees of an event: attendees and organiser that are not me
/// and have a key, each once, in the event's order (organiser last).
pub fn others<'a>(event: &'a Event, me: &Me) -> Vec<&'a Person> {
    let mut seen = HashSet::new();
    event
        .attendees
        .iter()
        .chain(event.organiser.iter())
        .filter(|p| !me.is(p, &event.account))
        .filter(|p| person_key(p).is_some_and(|key| seen.insert(key)))
        .collect()
}

/// No other attendee has an email domain different from the account's own
/// (so an event with nobody else is internal; people without an email do not
/// make it external).
pub fn is_internal(event: &Event, me: &Me) -> bool {
    let domain = |email: &str| email.trim().rsplit_once('@').map(|(_, d)| d.to_lowercase());
    let own = domain(&event.account);
    others(event, me).iter().all(
        |p| match p.email.as_deref().filter(|e| !e.trim().is_empty()) {
            Some(email) => domain(email) == own,
            None => true,
        },
    )
}

/// What two people are compared by.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Who {
    email: Option<String>,
    name: Option<String>,
}

impl Who {
    fn of(person: &Person) -> Self {
        Self {
            email: clean(person.email.as_deref()),
            name: clean(person.name.as_deref()),
        }
    }

    /// Same email; by name only when either side has no email.
    fn same(&self, other: &Who) -> bool {
        match (&self.email, &other.email) {
            (Some(a), Some(b)) => a == b,
            _ => matches!((&self.name, &other.name), (Some(a), Some(b)) if a == b),
        }
    }
}

const MONTHS_AND_DAYS: &[&str] = &[
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "jan",
    "feb",
    "mar",
    "apr",
    "jun",
    "jul",
    "aug",
    "sep",
    "sept",
    "oct",
    "nov",
    "dec",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "mon",
    "tue",
    "tues",
    "wed",
    "thu",
    "thur",
    "thurs",
    "fri",
    "sat",
    "sun",
];

/// "am" / "pm": removed only next to a number ("10 am"), or as part of one ("10am").
const AM_PM: &[&str] = &["am", "pm"];

/// One word of a title, by what it can be part of.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    /// Digits, or a time ("10am").
    Number,
    /// Ordinal: "3rd", "21st". Part of a date only next to a month or weekday.
    Ordinal,
    /// A month or weekday name, "am" or "pm": part of a date or time only
    /// next to a number.
    DateWord,
    Other,
}

fn part(token: &str) -> Part {
    let letters = token.trim_start_matches(|c: char| c.is_ascii_digit());
    let has_digits = letters.len() < token.len();
    if has_digits && (letters.is_empty() || AM_PM.contains(&letters)) {
        Part::Number
    } else if has_digits && matches!(letters, "st" | "nd" | "rd" | "th") {
        Part::Ordinal
    } else if MONTHS_AND_DAYS.contains(&token) || AM_PM.contains(&token) {
        Part::DateWord
    } else {
        Part::Other
    }
}

/// Titles too generic to match on.
const STOP_TITLES: &[&str] = &["meeting", "call", "catch up", "sync", "1:1", "chat"];

/// Lowercase; digits, dates, times and punctuation removed; spaces collapsed.
/// A month or weekday name, "am" or "pm" is removed only as part of a date
/// or time, that is in a run of such words that holds a number ("3 Dec 2026",
/// "Monday 21st", "10 am"); on its own it is a word ("Coffee with June", "AM
/// team sync"). An ordinal is removed only in a run with a month or weekday
/// ("Monday 21st"), so "3rd party review" keeps "3rd".
pub fn normalise_title(title: &str) -> String {
    let lower = title.to_lowercase().replace(['\'', '’'], "");
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();
    let parts: Vec<Part> = tokens.iter().map(|t| part(t)).collect();
    let mut words = Vec::new();
    let mut start = 0;
    while start < tokens.len() {
        if parts[start] == Part::Other {
            let word: String = tokens[start]
                .chars()
                .filter(|c| !c.is_ascii_digit())
                .collect();
            if !word.is_empty() {
                words.push(word);
            }
            start += 1;
            continue;
        }
        // A run of numbers, ordinals and date words.
        let end = (start..tokens.len())
            .find(|&i| parts[i] == Part::Other)
            .unwrap_or(tokens.len());
        let run = &parts[start..end];
        let has_number = run
            .iter()
            .any(|p| matches!(p, Part::Number | Part::Ordinal));
        let has_date_word = run.contains(&Part::DateWord);
        for i in start..end {
            let keep = match parts[i] {
                Part::Number => false,
                Part::Ordinal => !has_date_word,
                Part::DateWord => !has_number,
                Part::Other => unreachable!(),
            };
            if keep {
                words.push(tokens[i].to_string());
            }
        }
        start = end;
    }
    words.join(" ")
}

/// Fewer than 2 words and fewer than 8 characters, or a stop-list title.
pub fn is_trivial(normalised: &str) -> bool {
    let words = normalised.split(' ').filter(|w| !w.is_empty()).count();
    (words < 2 && normalised.chars().count() < 8)
        || STOP_TITLES
            .iter()
            .any(|stop| normalise_title(stop) == normalised)
}

/// The normalised title when it is good enough to match on.
pub fn title_key(title: &str) -> Option<String> {
    let normalised = normalise_title(title);
    (!is_trivial(&normalised)).then_some(normalised)
}

/// One past meeting that matched, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct Found<'a> {
    pub meeting: &'a PastMeeting,
    pub reason: Reason,
    /// Other attendees in common (rule 2's score; 0 for the other rules).
    pub shared: usize,
}

/// Every match, ranked: rules 1-2 newest first, then rule 3 newest first.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct History<'a> {
    pub matches: Vec<Found<'a>>,
}

impl<'a> History<'a> {
    /// Where the last meeting is in `matches` (decision F12-8): the most
    /// recent same-series match, else the most recent shared-attendees
    /// match, else the most recent title match. `matches` is newest first
    /// within each reason, so the first of a reason is its most recent.
    fn last_index(&self) -> Option<usize> {
        [
            Reason::SameSeries,
            Reason::SharedAttendees,
            Reason::SimilarTitle,
        ]
        .into_iter()
        .find_map(|reason| self.matches.iter().position(|f| f.reason == reason))
    }

    /// The meeting shown in full as "Last meeting" (see `last_index`).
    pub fn last(&self) -> Option<&Found<'a>> {
        self.last_index().map(|i| &self.matches[i])
    }

    /// The other matches in ranked order, at most [`EARLIER_MAX`].
    pub fn earlier(&self) -> Vec<&Found<'a>> {
        let last = self.last_index();
        self.matches
            .iter()
            .enumerate()
            .filter(|(i, _)| Some(*i) != last)
            .map(|(_, f)| f)
            .take(EARLIER_MAX)
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.matches.is_empty()
    }
}

/// A past meeting with what matching needs worked out once.
struct Entry<'a> {
    meeting: &'a PastMeeting,
    event_id: Option<&'a str>,
    series: Option<(String, &'a str)>,
    people: Vec<Who>,
    title: Option<String>,
}

fn series_of(event: &Event) -> Option<(String, &str)> {
    event
        .recurring_event_id
        .as_deref()
        .filter(|id| !id.trim().is_empty())
        .map(|id| (event.account.trim().to_lowercase(), id))
}

/// Past meetings prepared once, then matched against many upcoming events.
pub struct Index<'a> {
    entries: Vec<Entry<'a>>,
}

impl<'a> Index<'a> {
    pub fn new(past: &'a [PastMeeting], me: &Me) -> Self {
        let entries = past
            .iter()
            .map(|meeting| {
                let event = meeting.event.as_ref();
                let title = match event {
                    Some(event) => event.title.as_str(),
                    None => without_prefix(&meeting.title),
                };
                Entry {
                    meeting,
                    event_id: event.map(|e| e.id.as_str()),
                    series: event.and_then(series_of),
                    people: event
                        .map(|e| others(e, me).into_iter().map(Who::of).collect())
                        .unwrap_or_default(),
                    title: title_key(title),
                }
            })
            .collect();
        Self { entries }
    }

    /// The earlier meetings that belong with `upcoming`, ranked.
    pub fn find(&self, upcoming: &Event, me: &Me) -> History<'a> {
        let series = series_of(upcoming);
        let people: Vec<Who> = others(upcoming, me).into_iter().map(Who::of).collect();
        let title = title_key(&upcoming.title);
        let mut matches: Vec<Found<'a>> = self
            .entries
            .iter()
            .filter(|e| e.meeting.started_at < upcoming.start)
            .filter(|e| e.event_id != Some(upcoming.id.as_str()))
            .filter_map(|e| {
                let found = |reason, shared| Found {
                    meeting: e.meeting,
                    reason,
                    shared,
                };
                if series.is_some() && e.series == series {
                    return Some(found(Reason::SameSeries, 0));
                }
                let shared = people
                    .iter()
                    .filter(|p| e.people.iter().any(|q| p.same(q)))
                    .count();
                if shared > 0 {
                    return Some(found(Reason::SharedAttendees, shared));
                }
                (title.is_some() && e.title == title).then(|| found(Reason::SimilarTitle, 0))
            })
            .collect();
        matches.sort_by(|a, b| {
            b.reason
                .strong()
                .cmp(&a.reason.strong())
                .then_with(|| b.meeting.started_at.cmp(&a.meeting.started_at))
                .then_with(|| a.meeting.meeting_id.cmp(&b.meeting.meeting_id))
        });
        History { matches }
    }
}

/// [`Index::find`] for a single upcoming event.
pub fn find<'a>(upcoming: &Event, past: &'a [PastMeeting], me: &Me) -> History<'a> {
    Index::new(past, me).find(upcoming, me)
}

/// Lines that are only list markers, rules or table borders.
fn marker_only(line: &str) -> bool {
    line.chars().all(|c| {
        matches!(c, '-' | '*' | '+' | '_' | '=' | '|' | '>' | ':' | '.' | ' ') || c.is_ascii_digit()
    })
}

/// Markdown markers taken off a line: list and quote markers, task boxes,
/// emphasis and code marks, and link syntax (the link text is kept).
fn strip_markers(line: &str) -> String {
    let mut text = line.trim();
    loop {
        let before = text;
        for marker in ["> ", "- ", "* ", "+ ", "[ ] ", "[x] ", "[X] "] {
            if let Some(rest) = text.strip_prefix(marker) {
                text = rest.trim_start();
            }
        }
        let digits = text.chars().take_while(char::is_ascii_digit).count();
        if digits > 0 {
            if let Some(rest) = text[digits..]
                .strip_prefix(". ")
                .or_else(|| text[digits..].strip_prefix(") "))
            {
                text = rest.trim_start();
            }
        }
        if text == before {
            break;
        }
    }
    // [text](url) -> text
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        match after.find("](") {
            Some(close) if after[close + 2..].contains(')') => {
                out.push_str(&rest[..open]);
                out.push_str(&after[..close]);
                let tail = &after[close + 2..];
                rest = &tail[tail.find(')').map_or(tail.len(), |i| i + 1)..];
            }
            _ => {
                out.push_str(&rest[..=open]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    let out = out.replace("**", "").replace("__", "").replace('`', "");
    out.trim_matches(|c: char| c == '*' || c == '_' || c.is_whitespace())
        .to_string()
}

/// The first line of a summary that says something: not blank, not a
/// heading, not only a list marker; Markdown markers stripped; at most
/// [`FIRST_LINE_MAX`] characters. The app's own "Meeting details" section
/// (the same facts in every summary) is skipped.
pub fn first_line(markdown: &str) -> Option<String> {
    let details = crate::fork::calendar::details::SECTION_HEADING;
    let mut in_details = false;
    for raw in markdown.lines() {
        let line = raw.trim();
        if line.starts_with('#') {
            in_details = line.eq_ignore_ascii_case(details);
            continue;
        }
        // The details section is a list; it ends at the first line that is
        // not one of its items (some templates follow it with a bold label
        // and no heading).
        let item = ["- ", "* ", "+ "].iter().any(|m| line.starts_with(m));
        if in_details && !line.is_empty() && !item {
            in_details = false;
        }
        // A line that is only a bold label ("**Summary**") is a heading too.
        let label = line.len() > 4
            && line.starts_with("**")
            && line.ends_with("**")
            && !line[2..line.len() - 2].contains("**");
        if in_details || line.is_empty() || marker_only(line) || label {
            continue;
        }
        let text = strip_markers(line);
        if text.is_empty() {
            continue;
        }
        if text.chars().count() <= FIRST_LINE_MAX {
            return Some(text);
        }
        let cut: String = text.chars().take(FIRST_LINE_MAX - 1).collect();
        return Some(format!("{}…", cut.trim_end()));
    }
    None
}

#[cfg(test)]
mod first_line_tests {
    use super::first_line;

    #[test]
    fn the_details_list_and_a_bold_label_are_skipped() {
        let summary = "## Meeting details\n\n- **Date:** Thu 10 Dec\n- **Recorded from:** Zoom\n\n**Summary**\n\nThe team agreed **the plan**.\n\n## Key Decisions\n";
        assert_eq!(
            first_line(summary).as_deref(),
            Some("The team agreed the plan.")
        );
        assert_eq!(
            first_line("**Bold start** then words").as_deref(),
            Some("Bold start then words")
        );
        assert_eq!(first_line("## Meeting details\n\n- **Date:** x\n"), None);
        // An edited summary is saved with "*" list items.
        let edited = "## Meeting details\n\n* **Date:** Thu\n\n* **Recorded from:** Zoom\n\n**Summary**\n\nWe met.";
        assert_eq!(first_line(edited).as_deref(), Some("We met."));
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use chrono::TimeZone;

    pub fn at(day: u32, hour: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, day, hour, 0, 0).unwrap()
    }

    pub fn person(name: Option<&str>, email: Option<&str>) -> Person {
        Person {
            name: name.map(Into::into),
            email: email.map(Into::into),
        }
    }

    pub fn event(id: &str, title: &str, start: DateTime<Utc>, attendees: &[Person]) -> Event {
        Event {
            id: id.into(),
            account: "me@acme.com".into(),
            title: title.into(),
            start,
            end: start + chrono::Duration::minutes(30),
            all_day: false,
            declined: false,
            cancelled: false,
            description: None,
            organiser: None,
            attendees: attendees.to_vec(),
            links: vec![],
            attachments: vec![],
            recurring_event_id: None,
        }
    }

    pub fn past(
        id: &str,
        title: &str,
        started_at: DateTime<Utc>,
        event: Option<Event>,
    ) -> PastMeeting {
        PastMeeting {
            meeting_id: id.into(),
            title: title.into(),
            started_at,
            event,
            has_summary: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    fn me() -> Me {
        Me::new(&["me@acme.com", "Stuart@Home.example"])
    }

    fn ed() -> Person {
        person(Some("Ed"), Some("ed@client.com"))
    }

    fn ids(history: &History) -> Vec<(String, Reason)> {
        history
            .matches
            .iter()
            .map(|f| (f.meeting.meeting_id.clone(), f.reason))
            .collect()
    }

    fn series(mut e: Event, id: &str) -> Event {
        e.recurring_event_id = Some(id.into());
        e
    }

    #[test]
    fn same_series_alone_matches() {
        let upcoming = series(event("w_9", "Weekly", at(9, 10), &[]), "w");
        let old = past(
            "m1",
            "Weekly",
            at(2, 10),
            Some(series(event("w_2", "Renamed", at(2, 10), &[]), "w")),
        );
        let other = past(
            "m2",
            "x",
            at(3, 10),
            Some(series(event("v_3", "Other", at(3, 10), &[]), "v")),
        );
        let list = [old, other];
        let history = find(&upcoming, &list, &me());
        assert_eq!(ids(&history), vec![("m1".into(), Reason::SameSeries)]);
    }

    #[test]
    fn series_requires_the_same_account() {
        let upcoming = series(event("w_9", "Planning", at(9, 10), &[]), "w");
        let mut elsewhere = series(event("w_2", "Budget", at(2, 10), &[]), "w");
        elsewhere.account = "stuart@home.example".into();
        let list = [past("m1", "x", at(2, 10), Some(elsewhere))];
        let history = find(&upcoming, &list, &me());
        assert!(history.is_empty());
        // Account case does not matter.
        let mut shouty = series(event("w_3", "Q", at(3, 10), &[]), "w");
        shouty.account = "ME@ACME.COM".into();
        let list = [past("m2", "x", at(3, 10), Some(shouty))];
        let history = find(&upcoming, &list, &me());
        assert_eq!(ids(&history), vec![("m2".into(), Reason::SameSeries)]);
    }

    #[test]
    fn an_empty_series_id_is_not_a_series() {
        let upcoming = series(event("a", "Alpha review", at(9, 10), &[]), " ");
        let old = past(
            "m1",
            "x",
            at(2, 10),
            Some(series(event("b", "Beta", at(2, 10), &[]), " ")),
        );
        assert!(find(&upcoming, &[old], &me()).is_empty());
    }

    #[test]
    fn shared_attendees_alone_match_and_count() {
        let fay = person(Some("Fay"), Some("fay@client.com"));
        let upcoming = event("e", "Kick-off", at(9, 10), &[ed(), fay.clone()]);
        let both = past(
            "m1",
            "x",
            at(2, 10),
            Some(event("p1", "Other topic", at(2, 10), &[ed(), fay])),
        );
        let one = past(
            "m2",
            "x",
            at(3, 10),
            Some(event(
                "p2",
                "Different",
                at(3, 10),
                &[person(None, Some("ED@client.com"))],
            )),
        );
        let none = past(
            "m3",
            "x",
            at(4, 10),
            Some(event(
                "p3",
                "Unrelated",
                at(4, 10),
                &[person(Some("Gus"), Some("gus@x.com"))],
            )),
        );
        let past_list = [both, one, none];
        let history = find(&upcoming, &past_list, &me());
        assert_eq!(
            ids(&history),
            vec![
                ("m2".into(), Reason::SharedAttendees),
                ("m1".into(), Reason::SharedAttendees)
            ]
        );
        assert_eq!(history.matches[0].shared, 1);
        assert_eq!(history.matches[1].shared, 2);
    }

    #[test]
    fn names_match_only_when_an_email_is_missing() {
        let upcoming = event(
            "e",
            "Kick-off",
            at(9, 10),
            &[person(Some("Ed Jones"), Some("ed@client.com"))],
        );
        // The other side has no email: the name decides.
        let by_name = past(
            "m1",
            "x",
            at(2, 10),
            Some(event(
                "p1",
                "A",
                at(2, 10),
                &[person(Some(" ed jones "), None)],
            )),
        );
        // Both have emails and they differ: same name is not enough.
        let other_ed = past(
            "m2",
            "x",
            at(3, 10),
            Some(event(
                "p2",
                "B",
                at(3, 10),
                &[person(Some("Ed Jones"), Some("ed@elsewhere.com"))],
            )),
        );
        let list = [by_name, other_ed];
        let history = find(&upcoming, &list, &me());
        assert_eq!(ids(&history), vec![("m1".into(), Reason::SharedAttendees)]);
    }

    #[test]
    fn my_own_address_never_counts_as_shared() {
        let mut upcoming = event(
            "e",
            "Kick-off",
            at(9, 10),
            &[
                person(Some("Me"), Some("ME@acme.com")),
                person(None, Some("stuart@home.example")),
            ],
        );
        upcoming.organiser = Some(person(Some("Me"), Some("me@acme.com")));
        let mut old = event(
            "p",
            "Something else",
            at(2, 10),
            &[
                person(None, Some("me@acme.com")),
                person(None, Some("stuart@home.example")),
            ],
        );
        old.account = "stuart@home.example".into();
        let list = [past("m1", "x", at(2, 10), Some(old))];
        let history = find(&upcoming, &list, &me());
        assert!(history.is_empty());
        // The event's own account is me even when it is not connected.
        let mut unconnected = event(
            "e2",
            "Kick-off",
            at(9, 10),
            &[person(None, Some("old@former.com"))],
        );
        unconnected.account = "old@former.com".into();
        assert!(others(&unconnected, &me()).is_empty());
    }

    #[test]
    fn similar_title_alone_matches() {
        let upcoming = event("e", "Budget review – 9 Dec", at(9, 10), &[]);
        let with_event = past(
            "m1",
            "x",
            at(2, 10),
            Some(event("p", "budget review (2 December)", at(2, 10), &[])),
        );
        // No calendar event: the meeting title without its stamp.
        let stamped = past("m2", "021226 10:00 Budget Review", at(3, 10), None);
        let different = past("m3", "021226 10:00 Budget planning", at(4, 10), None);
        let list = [with_event, stamped, different];
        let history = find(&upcoming, &list, &me());
        assert_eq!(
            ids(&history),
            vec![
                ("m2".into(), Reason::SimilarTitle),
                ("m1".into(), Reason::SimilarTitle)
            ]
        );
    }

    #[test]
    fn trivial_titles_never_match() {
        for title in [
            "Meeting", "Call", "Catch-up", "Sync", "1:1", "Chat", "Standup", "Mon 3rd",
        ] {
            let upcoming = event("e", title, at(9, 10), &[]);
            let old = past(
                "m1",
                "x",
                at(2, 10),
                Some(event("p", title, at(2, 10), &[])),
            );
            assert!(find(&upcoming, &[old], &me()).is_empty(), "{}", title);
        }
    }

    #[test]
    fn the_strongest_rule_wins() {
        let upcoming = series(event("w_9", "Design review", at(9, 10), &[ed()]), "w");
        let all_three = past(
            "m1",
            "x",
            at(2, 10),
            Some(series(
                event("w_2", "Design review", at(2, 10), &[ed()]),
                "w",
            )),
        );
        let people_and_title = past(
            "m2",
            "x",
            at(3, 10),
            Some(event("p", "Design review", at(3, 10), &[ed()])),
        );
        let list = [all_three, people_and_title];
        let history = find(&upcoming, &list, &me());
        // Each meeting is labelled by its strongest rule; the ranked list
        // keeps rules 1-2 together by date.
        assert_eq!(
            ids(&history),
            vec![
                ("m2".into(), Reason::SharedAttendees),
                ("m1".into(), Reason::SameSeries)
            ]
        );
        // F12-8: the same series is the last meeting even though the
        // shared-attendees one is newer; it moves to Earlier.
        let last = history.last().unwrap();
        assert_eq!(
            (last.meeting.meeting_id.as_str(), last.reason),
            ("m1", Reason::SameSeries)
        );
        assert_eq!(earlier_ids(&history), vec!["m2"]);
    }

    fn earlier_ids<'a>(history: &History<'a>) -> Vec<&'a str> {
        history
            .earlier()
            .into_iter()
            .map(|f| f.meeting)
            .map(|m| m.meeting_id.as_str())
            .collect()
    }

    fn last_id<'a>(history: &History<'a>) -> Option<(&'a str, Reason)> {
        history
            .last()
            .map(|f| (f.meeting.meeting_id.as_str(), f.reason))
    }

    /// F12-8's example: a weekly 1:1 with Ed; on Thursday Ed was one of many
    /// at a recorded all-hands. Last week's 1:1 is still the last meeting.
    #[test]
    fn the_last_meeting_is_the_same_series_before_a_newer_shared_one() {
        let crowd: Vec<Person> = (0..40)
            .map(|i| person(None, Some(&format!("p{}@acme.com", i))))
            .chain([ed()])
            .collect();
        let upcoming = series(event("w_14", "Ed / Me 1:1", at(14, 10), &[ed()]), "w");
        let last_week = past(
            "one_to_one",
            "x",
            at(7, 10),
            Some(series(event("w_7", "Ed / Me 1:1", at(7, 10), &[ed()]), "w")),
        );
        let all_hands = past(
            "all_hands",
            "x",
            at(10, 15),
            Some(event("ah", "All hands", at(10, 15), &crowd)),
        );
        let two_weeks_ago = past(
            "older_one_to_one",
            "x",
            at(1, 10),
            Some(series(event("w_1", "Ed / Me 1:1", at(1, 10), &[ed()]), "w")),
        );
        let list = [two_weeks_ago, all_hands, last_week];
        let history = find(&upcoming, &list, &me());
        assert_eq!(last_id(&history), Some(("one_to_one", Reason::SameSeries)));
        assert_eq!(
            earlier_ids(&history),
            vec!["all_hands", "older_one_to_one"],
            "Earlier keeps the ranked order without the last meeting"
        );
        assert_eq!(
            history.matches.len(),
            3,
            "every match is kept for the actions"
        );
    }

    #[test]
    fn without_a_series_match_the_last_meeting_shares_attendees() {
        let upcoming = series(event("w_9", "Design review", at(9, 10), &[ed()]), "w");
        let other_series = past(
            "v",
            "x",
            at(8, 12),
            Some(series(event("v_8", "Unrelated", at(8, 12), &[]), "v")),
        );
        let title_newest = past(
            "t",
            "x",
            at(8, 10),
            Some(event("p1", "Design review", at(8, 10), &[])),
        );
        let people_newer = past(
            "p_new",
            "x",
            at(4, 10),
            Some(event("p2", "Other", at(4, 10), &[ed()])),
        );
        let people_older = past(
            "p_old",
            "x",
            at(2, 10),
            Some(event("p3", "Else", at(2, 10), &[ed()])),
        );
        let list = [people_older, title_newest, other_series, people_newer];
        let history = find(&upcoming, &list, &me());
        assert_eq!(last_id(&history), Some(("p_new", Reason::SharedAttendees)));
        assert_eq!(earlier_ids(&history), vec!["p_old", "t"]);
    }

    #[test]
    fn without_an_attendee_match_the_last_meeting_shares_the_title() {
        let upcoming = series(event("w_9", "Design review", at(9, 10), &[ed()]), "w");
        let stranger = past(
            "s",
            "x",
            at(8, 10),
            Some(event(
                "p0",
                "Something else",
                at(8, 10),
                &[person(Some("Gus"), Some("gus@x.com"))],
            )),
        );
        let title_older = past(
            "t_old",
            "x",
            at(2, 10),
            Some(event("p1", "Design review", at(2, 10), &[])),
        );
        let title_newer = past("t_new", "051226 10:00 Design Review", at(5, 10), None);
        let list = [title_older, stranger, title_newer];
        let history = find(&upcoming, &list, &me());
        assert_eq!(last_id(&history), Some(("t_new", Reason::SimilarTitle)));
        assert_eq!(earlier_ids(&history), vec!["t_old"]);
    }

    #[test]
    fn with_no_match_there_is_no_last_meeting() {
        let upcoming = series(event("w_9", "Design review", at(9, 10), &[ed()]), "w");
        let list = [past(
            "s",
            "x",
            at(8, 10),
            Some(series(
                event(
                    "v_8",
                    "Something else",
                    at(8, 10),
                    &[person(Some("Gus"), Some("gus@x.com"))],
                ),
                "v",
            )),
        )];
        let history = find(&upcoming, &list, &me());
        assert_eq!(last_id(&history), None);
        assert!(history.earlier().is_empty());
    }

    #[test]
    fn an_older_series_match_is_last_and_earlier_still_holds_ten() {
        let upcoming = series(event("w_30", "Weekly", at(30, 10), &[ed()]), "w");
        let mut list = vec![past(
            "series",
            "x",
            at(1, 10),
            Some(series(event("w_1", "Weekly", at(1, 10), &[]), "w")),
        )];
        for day in 2..=13 {
            list.push(past(
                &format!("p{:02}", day),
                "x",
                at(day, 10),
                Some(event(&format!("pp{}", day), "Other", at(day, 10), &[ed()])),
            ));
        }
        let history = find(&upcoming, &list, &me());
        assert_eq!(last_id(&history), Some(("series", Reason::SameSeries)));
        assert_eq!(
            earlier_ids(&history),
            vec!["p13", "p12", "p11", "p10", "p09", "p08", "p07", "p06", "p05", "p04"],
            "ten at most, newest first, the last meeting not repeated"
        );
    }

    #[test]
    fn later_meetings_and_the_same_event_are_left_out() {
        let upcoming = event("e9", "Design review", at(9, 10), &[ed()]);
        let later = past(
            "m1",
            "x",
            at(10, 10),
            Some(event("p1", "Design review", at(10, 10), &[ed()])),
        );
        let same_time = past(
            "m2",
            "x",
            at(9, 10),
            Some(event("p2", "Design review", at(9, 10), &[ed()])),
        );
        let already_recorded = past(
            "m3",
            "x",
            at(8, 10),
            Some(event("e9", "Design review", at(8, 10), &[ed()])),
        );
        let earlier = past(
            "m4",
            "x",
            at(8, 9),
            Some(event("p4", "Design review", at(8, 9), &[ed()])),
        );
        let list = [later, same_time, already_recorded, earlier];
        let history = find(&upcoming, &list, &me());
        assert_eq!(ids(&history), vec![("m4".into(), Reason::SharedAttendees)]);
    }

    #[test]
    fn the_last_meeting_prefers_rules_one_and_two_then_title() {
        let upcoming = event("e", "Design review", at(9, 10), &[ed()]);
        let title_newest = past(
            "t",
            "x",
            at(8, 10),
            Some(event("p1", "Design review", at(8, 10), &[])),
        );
        let people_older = past(
            "p",
            "x",
            at(2, 10),
            Some(event("p2", "Other", at(2, 10), &[ed()])),
        );
        let past_list = [title_newest.clone(), people_older];
        let history = find(&upcoming, &past_list, &me());
        assert_eq!(history.last().unwrap().meeting.meeting_id, "p");
        assert_eq!(history.earlier()[0].meeting.meeting_id, "t");

        let only_title = [title_newest];
        let history = find(&upcoming, &only_title, &me());
        assert_eq!(history.last().unwrap().reason, Reason::SimilarTitle);
        assert!(history.earlier().is_empty());
    }

    #[test]
    fn earlier_is_ordered_and_capped_at_ten() {
        let upcoming = event("e", "Design review", at(30, 10), &[ed()]);
        let mut list = Vec::new();
        for day in 1..=8 {
            list.push(past(
                &format!("t{:02}", day),
                "x",
                at(day + 20, 10),
                Some(event(
                    &format!("pt{}", day),
                    "Design review",
                    at(day + 20, 10),
                    &[],
                )),
            ));
            list.push(past(
                &format!("p{:02}", day),
                "x",
                at(day, 10),
                Some(event(&format!("pp{}", day), "Other", at(day, 10), &[ed()])),
            ));
        }
        let history = find(&upcoming, &list, &me());
        assert_eq!(
            history.matches.len(),
            16,
            "every match is kept for the actions"
        );
        assert_eq!(history.last().unwrap().meeting.meeting_id, "p08");
        let earlier: Vec<&str> = history
            .earlier()
            .iter()
            .map(|f| f.meeting.meeting_id.as_str())
            .collect();
        assert_eq!(
            earlier,
            vec!["p07", "p06", "p05", "p04", "p03", "p02", "p01", "t08", "t07", "t06"],
            "people first, newest first; then titles, newest first; ten at most"
        );
    }

    #[test]
    fn old_events_without_a_series_id_match_by_attendees_or_title() {
        let upcoming = series(event("w_9", "Pricing workshop", at(9, 10), &[ed()]), "w");
        let mut stored = serde_json::to_value(event("p1", "Other", at(2, 10), &[ed()])).unwrap();
        stored.as_object_mut().unwrap().remove("recurring_event_id");
        let old_people: Event = serde_json::from_value(stored).unwrap();
        let mut stored =
            serde_json::to_value(event("p2", "Pricing Workshop!", at(3, 10), &[])).unwrap();
        stored.as_object_mut().unwrap().remove("recurring_event_id");
        let old_title: Event = serde_json::from_value(stored).unwrap();
        let list = [
            past("m1", "x", at(2, 10), Some(old_people)),
            past("m2", "x", at(3, 10), Some(old_title)),
        ];
        let history = find(&upcoming, &list, &me());
        assert_eq!(
            ids(&history),
            vec![
                ("m1".into(), Reason::SharedAttendees),
                ("m2".into(), Reason::SimilarTitle)
            ]
        );
    }

    #[test]
    fn titles_are_normalised() {
        for (title, normalised) in [
            ("Budget Review", "budget review"),
            ("Budget review – 3 Dec 2026", "budget review"),
            ("budget-review (2026-12-03)", "budget review"),
            ("Q4 Planning: Monday 21st", "q planning"),
            ("  Ed's   1:1  ", "eds"),
            ("Weekly sync, 10am", "weekly sync"),
            ("Thursday 3 December", ""),
            ("Revue d’équipe", "revue déquipe"),
        ] {
            assert_eq!(normalise_title(title), normalised, "{}", title);
        }
    }

    #[test]
    fn month_and_day_words_stay_unless_part_of_a_date_or_time() {
        for (title, normalised) in [
            ("Coffee with June", "coffee with june"),
            ("Coffee with Jan", "coffee with jan"),
            ("Interview – April Smith", "interview april smith"),
            ("AM team sync", "am team sync"),
            ("3rd party review", "3rd party review"),
            ("May I ask: pricing", "may i ask pricing"),
            // Real dates and times are still removed.
            ("Project kick-off – 3 June", "project kick off"),
            ("Team sync 10 am", "team sync"),
            ("Team sync, 9.30pm", "team sync"),
            ("Board review Monday December 7th", "board review"),
            ("Board review, Mon 7 Dec", "board review"),
            ("Board review Dec 2026", "board review"),
        ] {
            assert_eq!(normalise_title(title), normalised, "{}", title);
        }
        assert_ne!(
            title_key("Coffee with June"),
            title_key("Coffee with Jan"),
            "first names that are months do not match each other"
        );
        assert_ne!(title_key("AM team sync"), title_key("Team sync"));
        assert_ne!(title_key("3rd party review"), title_key("Party review"));
    }

    #[test]
    fn trivial_titles_are_recognised() {
        for title in [
            "", "standup", "meeting", "call", "catch up", "sync", "chat", "eds",
        ] {
            assert!(is_trivial(title), "{}", title);
        }
        for title in ["retrospective", "budget review", "ed jones", "weekly sync"] {
            assert!(!is_trivial(title), "{}", title);
        }
        assert_eq!(title_key("1:1 – 3 Dec"), None);
        assert_eq!(title_key("Board prep"), Some("board prep".into()));
    }

    #[test]
    fn person_keys_follow_the_rules() {
        assert_eq!(
            person_key(&person(Some("Ed"), Some(" Ed@Client.com "))),
            Some("ed@client.com".into())
        );
        assert_eq!(
            person_key(&person(Some("  Ed Jones "), None)),
            Some("name:ed jones".into())
        );
        assert_eq!(person_key(&person(Some(" "), Some(""))), None);
    }

    #[test]
    fn internal_events_are_recognised() {
        let m = me();
        let colleague = person(Some("Al"), Some("al@ACME.com"));
        assert!(is_internal(
            &event("a", "x", at(9, 10), &[colleague.clone()]),
            &m
        ));
        assert!(
            is_internal(&event("b", "x", at(9, 10), &[]), &m),
            "nobody else"
        );
        assert!(
            is_internal(
                &event(
                    "c",
                    "x",
                    at(9, 10),
                    &[person(Some("Room 4"), None), colleague.clone()]
                ),
                &m
            ),
            "no email"
        );
        assert!(
            !is_internal(&event("d", "x", at(9, 10), &[colleague, ed()]), &m),
            "mixed domains"
        );
        let mut external_organiser = event("e", "x", at(9, 10), &[]);
        external_organiser.organiser = Some(ed());
        assert!(!is_internal(&external_organiser, &m));
        // My other connected address is me, not an outsider.
        assert!(is_internal(
            &event(
                "f",
                "x",
                at(9, 10),
                &[person(None, Some("stuart@home.example"))]
            ),
            &m
        ));
    }

    #[test]
    fn first_lines_are_found() {
        assert_eq!(
            first_line("# Title\n\n## Summary\n\nWe agreed **the plan**.\nMore"),
            Some("We agreed the plan.".into())
        );
        assert_eq!(first_line("## Meeting details\n\n- **Date:** Thu\n- **Recorded from:** Zoom\n\n## Notes\n- [x] Send the [deck](https://x.y/z)"), Some("Send the deck".into()));
        assert_eq!(
            first_line("-\n*\n1.\n---\n\n> Quoted `code`"),
            Some("Quoted code".into())
        );
        assert_eq!(first_line("## Only headings\n\n"), None);
        assert_eq!(first_line(""), None);
        let long = "word ".repeat(100);
        let line = first_line(&long).unwrap();
        assert_eq!(line.chars().count(), FIRST_LINE_MAX);
        assert!(line.ends_with('…'));
        assert_eq!(first_line("1. First point"), Some("First point".into()));
    }
}
