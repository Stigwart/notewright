//! FORK: RD-26 - turns a typed sentence ("Ed to send the deck by Friday")
//! into an action: who owns it, when it is due, and what is left as the
//! task. Built-in rules only: instant and offline. Pure logic; the text is
//! private and never logged.

use chrono::{Datelike, Duration, NaiveDate, Weekday};

use super::model::{DUE_TEXT_MAX, TASK_MAX};
use crate::fork::people::resolve::resolve;
use crate::fork::people::store::Person;

/// A typed action, read.
#[derive(Debug, Clone, PartialEq)]
pub struct Typed {
    pub task: String,
    /// The owner's name; `None` when it is me and I have no name set.
    pub owner: Option<String>,
    pub owner_is_me: bool,
    pub person_id: Option<String>,
    /// `YYYY-MM-DD`.
    pub due: Option<String>,
    /// The due date as I wrote it ("Friday").
    pub due_text: Option<String>,
}

fn bare(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric() && c != '/' && c != '-')
        .to_lowercase()
}

fn weekday(word: &str) -> Option<Weekday> {
    Some(match word {
        "monday" | "mon" => Weekday::Mon,
        "tuesday" | "tue" | "tues" => Weekday::Tue,
        "wednesday" | "wed" => Weekday::Wed,
        "thursday" | "thu" | "thur" | "thurs" => Weekday::Thu,
        "friday" | "fri" => Weekday::Fri,
        "saturday" | "sat" => Weekday::Sat,
        "sunday" | "sun" => Weekday::Sun,
        _ => return None,
    })
}

fn month(word: &str) -> Option<u32> {
    const MONTHS: [&str; 12] = [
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
    ];
    MONTHS
        .iter()
        .position(|m| *m == word || (word.len() >= 3 && m.starts_with(word) && word.len() <= 4))
        .map(|i| i as u32 + 1)
}

/// "18", "18th", "1st".
fn day_number(word: &str) -> Option<u32> {
    let digits = word
        .strip_suffix("st")
        .or_else(|| word.strip_suffix("nd"))
        .or_else(|| word.strip_suffix("rd"))
        .or_else(|| word.strip_suffix("th"))
        .unwrap_or(word);
    let day: u32 = digits.parse().ok()?;
    (1..=31).contains(&day).then_some(day)
}

fn year_number(word: &str) -> Option<i32> {
    let year: i32 = word.parse().ok()?;
    (word.len() == 4 && (2000..2100).contains(&year)).then_some(year)
}

/// The first day on or after `today` that is this day and month.
fn coming(today: NaiveDate, day: u32, month: u32) -> Option<NaiveDate> {
    let this_year = NaiveDate::from_ymd_opt(today.year(), month, day);
    match this_year {
        Some(date) if date >= today => Some(date),
        _ => NaiveDate::from_ymd_opt(today.year() + 1, month, day).or(this_year),
    }
}

/// The next such weekday after `today` (never today itself).
fn next_weekday(today: NaiveDate, day: Weekday) -> NaiveDate {
    let ahead =
        (7 + day.num_days_from_monday() as i64 - today.weekday().num_days_from_monday() as i64) % 7;
    today + Duration::days(if ahead == 0 { 7 } else { ahead })
}

fn monday_of(date: NaiveDate) -> NaiveDate {
    date - Duration::days(date.weekday().num_days_from_monday() as i64)
}

/// "18/12", "18/12/26", "18/12/2026" (day first), "2026-12-18".
fn numeric_date(word: &str, today: NaiveDate) -> Option<NaiveDate> {
    if let Ok(date) = NaiveDate::parse_from_str(word, "%Y-%m-%d") {
        return Some(date);
    }
    let parts: Vec<&str> = word.split('/').collect();
    let number = |text: &str| text.parse::<u32>().ok();
    match parts.as_slice() {
        [d, m] => coming(today, number(d)?, number(m)?),
        [d, m, y] => {
            let year = match y.len() {
                2 => 2000 + number(y)? as i32,
                4 => number(y)? as i32,
                _ => return None,
            };
            NaiveDate::from_ymd_opt(year, number(m)?, number(d)?)
        }
        _ => None,
    }
}

/// The date these words name, if together they are a date.
fn date_of(words: &[String], today: NaiveDate) -> Option<NaiveDate> {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["today"] | ["tonight"] => Some(today),
        ["tomorrow"] => Some(today + Duration::days(1)),
        ["next", "week"] => Some(monday_of(today) + Duration::days(7)),
        ["this", "week"] | ["end", "of", "week"] => {
            let friday = monday_of(today) + Duration::days(4);
            Some(friday.max(today))
        }
        ["end", "of", "month"] => {
            let (year, month) = match today.month() {
                12 => (today.year() + 1, 1),
                m => (today.year(), m + 1),
            };
            Some(NaiveDate::from_ymd_opt(year, month, 1)? - Duration::days(1))
        }
        [day] => weekday(day)
            .map(|d| next_weekday(today, d))
            .or_else(|| numeric_date(day, today)),
        ["this", day] => weekday(day).map(|d| next_weekday(today, d)),
        // The day in next calendar week.
        ["next", day] => weekday(day)
            .map(|d| monday_of(today) + Duration::days(7 + d.num_days_from_monday() as i64)),
        [a, b] => match (day_number(a), month(b), month(a), day_number(b)) {
            (Some(day), Some(month), _, _) | (_, _, Some(month), Some(day)) => {
                coming(today, day, month)
            }
            _ => None,
        },
        [a, b, y] => {
            let year = year_number(y)?;
            match (day_number(a), month(b), month(a), day_number(b)) {
                (Some(day), Some(month), _, _) | (_, _, Some(month), Some(day)) => {
                    NaiveDate::from_ymd_opt(year, month, day)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

const BEFORE_A_DATE: [&str; 5] = ["by", "on", "before", "due", "until"];

/// The due date in the sentence: the words to drop (start, end) and the
/// date. Only a date that ends the sentence or follows "by", "on",
/// "before", "due" or "until" counts, so "Book Friday lunch" keeps its Friday.
fn find_due(words: &[&str], today: NaiveDate) -> Option<(usize, usize, NaiveDate)> {
    let bare_words: Vec<String> = words.iter().map(|w| bare(w)).collect();
    let before = |i: usize| BEFORE_A_DATE.contains(&bare_words[i].as_str());
    // The date nearest the end, and the longest wording of it ("next Friday"
    // rather than "Friday").
    for end in (1..=words.len()).rev() {
        for len in (1..=4.min(end)).rev() {
            let start = end - len;
            // "end of the week": the article is not part of the date.
            let phrase: Vec<String> = bare_words[start..end]
                .iter()
                .filter(|w| *w != "the")
                .cloned()
                .collect();
            let Some(date) = date_of(&phrase, today) else {
                continue;
            };
            let mut from = start;
            // "by the end of the month"
            if from > 1 && bare_words[from - 1] == "the" && before(from - 2) {
                from -= 1;
            }
            let marked = from > 0 && before(from - 1);
            while from > 0 && before(from - 1) {
                from -= 1;
            }
            if end == words.len() || marked {
                return Some((from, end, date));
            }
        }
    }
    None
}

/// Words that follow an owner's name: "Ed to send", "Ed will send".
const AFTER_AN_OWNER: [&[&str]; 6] = [
    &["needs", "to"],
    &["has", "to"],
    &["to"],
    &["will"],
    &["should"],
    &["must"],
];

/// "I will", "I'll", "I need to": the task is mine.
const MINE: [&[&str]; 9] = [
    &["i", "will"],
    &["i'll"],
    &["i\u{2019}ll"],
    &["i", "need", "to"],
    &["i", "have", "to"],
    &["i", "should"],
    &["i", "must"],
    &["me", "to"],
    &["i", "to"],
];

fn starts_with(words: &[String], prefix: &[&str]) -> bool {
    words.len() > prefix.len() && words.iter().zip(prefix).all(|(w, p)| w == p)
}

fn tidy(words: &[&str]) -> String {
    let text = words.join(" ");
    let text = text.trim_matches(|c: char| c.is_whitespace() || ",;:-–.".contains(c));
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn cut(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Reads a typed action. With no owner named it is mine. Only people in
/// `people` (and me, by `my_name`) are recognised as owners: a word that
/// merely comes before "to" is not ("Reply to Ed").
pub fn read(text: &str, today: NaiveDate, my_name: &str, people: &[Person]) -> Typed {
    let my_name = my_name.trim();
    let mine = |task: String| Typed {
        task,
        owner: (!my_name.is_empty()).then(|| my_name.to_string()),
        owner_is_me: true,
        person_id: None,
        due: None,
        due_text: None,
    };
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut rest: Vec<&str> = words.clone();
    let mut due = None;
    if let Some((from, end, date)) = find_due(&words, today) {
        let phrase_start = (from..end)
            .find(|i| !BEFORE_A_DATE.contains(&bare(words[*i]).as_str()))
            .unwrap_or(from);
        let written = tidy(&words[phrase_start..end]);
        due = Some((date, written));
        rest = [&words[..from], &words[end..]].concat();
    }

    let lower: Vec<String> = rest.iter().map(|w| w.to_lowercase()).collect();
    let mut typed = mine(String::new());
    let mut task_from = 0;
    if let Some(prefix) = MINE.iter().find(|p| starts_with(&lower, p)) {
        task_from = prefix.len();
    } else {
        // "<name> to ...": a name of one to three words I know.
        'names: for name_len in (1..=3).rev() {
            for link in AFTER_AN_OWNER {
                let after = name_len + link.len();
                if rest.len() <= after || lower[name_len..after] != *link {
                    continue;
                }
                let name = rest[..name_len].join(" ");
                if !my_name.is_empty() && name.eq_ignore_ascii_case(my_name) {
                    task_from = after;
                    break 'names;
                }
                if let Some(person) = resolve(&name, &[], people) {
                    typed.owner = person.name.clone().or_else(|| person.email.clone());
                    typed.owner_is_me = false;
                    typed.person_id = Some(person.id.clone());
                    task_from = after;
                    break 'names;
                }
            }
        }
    }
    let task = tidy(&rest[task_from..]);
    if task.is_empty() {
        // Nothing left to do: keep the sentence as I typed it, mine, undated.
        return mine(cut(&tidy(&words), TASK_MAX));
    }
    typed.task = cut(&task, TASK_MAX);
    if let Some((date, written)) = due {
        typed.due = Some(date.format("%Y-%m-%d").to_string());
        typed.due_text = Some(cut(&written, DUE_TEXT_MAX));
    }
    typed
}

/// RD-31: the name that starts the sentence as an owner would ("Kim to send
/// the deck") when it is nobody I know, with the task that is left. Any
/// capitalised word can come before "to" ("Reply to Ed"), so the caller must
/// check the name against something (the calendar) before believing it.
pub fn unknown_owner(
    text: &str,
    today: NaiveDate,
    my_name: &str,
    people: &[Person],
) -> Option<(String, String)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let rest: Vec<&str> = match find_due(&words, today) {
        Some((from, end, _)) => [&words[..from], &words[end..]].concat(),
        None => words,
    };
    let lower: Vec<String> = rest.iter().map(|w| w.to_lowercase()).collect();
    if MINE.iter().any(|p| starts_with(&lower, p)) {
        return None;
    }
    let capitalised = |word: &str| word.chars().next().is_some_and(char::is_uppercase);
    for name_len in (1..=2).rev() {
        if rest.len() <= name_len || !rest[..name_len].iter().all(|w| capitalised(w)) {
            continue;
        }
        let Some(link) = AFTER_AN_OWNER.iter().find(|link| {
            let after = name_len + link.len();
            rest.len() > after && lower[name_len..after] == ***link
        }) else {
            continue;
        };
        let name = rest[..name_len].join(" ");
        let name = name.trim_matches(|c: char| !c.is_alphanumeric());
        let me = my_name.trim();
        if name.is_empty()
            || (!me.is_empty() && name.eq_ignore_ascii_case(me))
            || resolve(name, &[], people).is_some()
        {
            return None;
        }
        let task = tidy(&rest[name_len + link.len()..]);
        return (!task.is_empty()).then(|| (name.to_string(), cut(&task, TASK_MAX)));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Thursday 17 December 2026.
    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 17).unwrap()
    }

    fn people() -> Vec<Person> {
        let person = |id: &str, name: &str| Person {
            id: id.into(),
            key: format!("{}@example.com", id),
            name: Some(name.into()),
            email: None,
        };
        vec![person("p-ed", "Ed Brooks"), person("p-ana", "Ana Ruiz")]
    }

    fn typed(text: &str) -> Typed {
        read(text, today(), "Stu", &people())
    }

    #[test]
    fn the_example_gives_owner_date_and_task() {
        let t = typed("Ed to send the deck by Friday");
        assert_eq!(t.task, "Send the deck");
        assert_eq!(t.owner.as_deref(), Some("Ed Brooks"));
        assert!(!t.owner_is_me);
        assert_eq!(t.person_id.as_deref(), Some("p-ed"));
        assert_eq!(t.due.as_deref(), Some("2026-12-18"));
        assert_eq!(t.due_text.as_deref(), Some("Friday"));
    }

    #[test]
    fn with_no_owner_named_it_is_mine() {
        for text in [
            "Book the room",
            "I will book the room",
            "I'll book the room.",
            "I need to book the room",
            "Stu to book the room",
        ] {
            let t = typed(text);
            assert_eq!(t.task, "Book the room", "{}", text);
            assert!(t.owner_is_me, "{}", text);
            assert_eq!(t.owner.as_deref(), Some("Stu"), "{}", text);
            assert_eq!(t.due, None, "{}", text);
        }
        assert_eq!(read("Call Ana", today(), " ", &[]).owner, None);
    }

    #[test]
    fn only_people_i_know_are_owners() {
        let t = typed("Reply to Ed about the invoice");
        assert_eq!(t.task, "Reply to Ed about the invoice");
        assert!(t.owner_is_me);
        let t = typed("Priya to export the data");
        assert_eq!(t.task, "Priya to export the data");
        assert!(t.owner_is_me, "not in People: the sentence is kept whole");
        let t = typed("ana ruiz will check the contract");
        assert_eq!(t.task, "Check the contract");
        assert_eq!(t.person_id.as_deref(), Some("p-ana"));
        let t = typed("Ana needs to check the contract");
        assert_eq!(t.task, "Check the contract");
    }

    #[test]
    fn dates_are_read_in_the_ways_i_write_them() {
        let due = |text: &str| typed(text).due;
        let day = |d: &str| Some(d.to_string());
        assert_eq!(due("Call the venue today"), day("2026-12-17"));
        assert_eq!(due("Call the venue tomorrow"), day("2026-12-18"));
        assert_eq!(due("Call the venue on Monday"), day("2026-12-21"));
        assert_eq!(
            due("Call the venue by thursday"),
            day("2026-12-24"),
            "never today"
        );
        assert_eq!(due("Call the venue next Friday"), day("2026-12-25"));
        assert_eq!(due("Call the venue next week"), day("2026-12-21"));
        assert_eq!(due("Call the venue by end of the week"), day("2026-12-18"));
        assert_eq!(
            due("Call the venue by the end of the month"),
            day("2026-12-31")
        );
        assert_eq!(due("Call the venue by 18 Dec"), day("2026-12-18"));
        assert_eq!(due("Call the venue by 4th January"), day("2027-01-04"));
        assert_eq!(due("Call the venue on Jan 4 2028"), day("2028-01-04"));
        assert_eq!(due("Call the venue by 21/12"), day("2026-12-21"));
        assert_eq!(due("Call the venue by 05/01/27"), day("2027-01-05"));
        assert_eq!(due("Call the venue due 2026-12-30."), day("2026-12-30"));
        assert_eq!(due("Call the venue by 31 Feb"), None);
        for text in [
            "Call the venue today",
            "Call the venue by end of the week",
            "Call the venue due 2026-12-30.",
            "Call the venue on Jan 4 2028",
        ] {
            assert_eq!(typed(text).task, "Call the venue", "{}", text);
        }
        assert_eq!(
            typed("Call the venue by the end of the month")
                .due_text
                .as_deref(),
            Some("The end of the month")
        );
    }

    #[test]
    fn a_day_inside_the_sentence_is_not_a_due_date() {
        let t = typed("Book Friday lunch for the team");
        assert_eq!(t.task, "Book Friday lunch for the team");
        assert_eq!(t.due, None);
        let t = typed("Send the May report");
        assert_eq!((t.task.as_str(), t.due), ("Send the May report", None));
        // The date can come first when "by" marks it.
        let t = typed("By Friday send the deck");
        assert_eq!(
            (t.task.as_str(), t.due.as_deref()),
            ("Send the deck", Some("2026-12-18"))
        );
    }

    #[test]
    fn a_sentence_that_is_only_a_date_or_an_owner_is_kept_whole() {
        let t = typed("Tomorrow");
        assert_eq!((t.task.as_str(), t.due), ("Tomorrow", None));
        let t = typed("Ed to");
        assert_eq!(t.task, "Ed to");
        assert!(t.owner_is_me);
        assert_eq!(typed("   ").task, "");
    }

    #[test]
    fn a_name_i_do_not_know_is_offered_with_the_task_that_is_left() {
        let unknown = |text: &str| unknown_owner(text, today(), "Stuart", &people());
        assert_eq!(
            unknown("Kim to send the deck by Friday"),
            Some(("Kim".to_string(), "Send the deck".to_string()))
        );
        assert_eq!(
            unknown("Kim Patel will book the room"),
            Some(("Kim Patel".to_string(), "Book the room".to_string()))
        );
        // People I know, me, and sentences with no owner are not unknown.
        assert_eq!(unknown("Ed to send the deck"), None);
        assert_eq!(unknown("Stuart to send the deck"), None);
        assert_eq!(unknown("I will send the deck"), None);
        assert_eq!(unknown("send the deck to Kim"), None);
        assert_eq!(unknown("Kim to"), None);
    }
}
