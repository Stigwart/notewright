//! FORK: F12 - the Upcoming list (fetch, cache, throttle), the prep page for
//! one event and the People pages. The calendar fetch and the clock are
//! passed in, so all of this runs in tests without Google or Tauri.

use std::collections::HashSet;
use std::future::Future;

use chrono::{DateTime, Days, Duration, TimeZone, Utc};
use once_cell::sync::Lazy;
use serde::Serialize;
use sqlx::SqlitePool;

use super::history::{first_line, is_internal, person_key, Found, Index, Me, PastMeeting};
use super::people::{self, rfc3339, Met};
use super::store::{self, Cached};
use crate::fork::actions::model::ListedAction;
use crate::fork::actions::store as actions_store;
use crate::fork::calendar::matching::{self, Recording};
use crate::fork::calendar::model::{is_call_link, Event, Person};

/// How far ahead the list looks: to the end of the 7th day from today.
pub const DAYS_AHEAD: u64 = 7;
/// The list is fetched again when the cache is older than this.
pub const REFRESH_AFTER: Duration = Duration::minutes(5);
/// At most one fetch in this time, whoever asks.
pub const MIN_GAP: Duration = Duration::seconds(60);
/// Older than this, the list is marked out of date.
pub const STALE_AFTER: Duration = Duration::minutes(15);
/// Shown for an event without a title.
pub const NO_TITLE: &str = "(No title)";

/// What `fork_upcoming_list` returns.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Upcoming {
    /// A calendar account is connected. When false nothing is shown.
    pub connected: bool,
    pub events: Vec<UpcomingRow>,
    /// When the shown events were fetched (RFC 3339), if ever.
    pub fetched_at: Option<String>,
    /// The last fetch failed, or the cache is old: the list may be out of date.
    pub stale: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UpcomingRow {
    /// `<account>|<event id>`.
    pub key: String,
    pub title: String,
    pub start: String,
    pub end: String,
    /// Other attendees (not me).
    pub attendee_count: u32,
    pub met_before: bool,
    pub no_record: bool,
    /// `https:` call link, if any.
    pub conference_url: Option<String>,
    /// RD-17: the recurring series it belongs to, if any.
    pub series_key: Option<String>,
    /// The People keys of the other attendees.
    pub attendee_keys: Vec<String>,
}

/// One person on the prep page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PersonSeen {
    pub key: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub is_me: bool,
    /// Recorded meetings they were in.
    pub met_count: u32,
    pub last_met: Option<String>,
    /// Their id in People, when they are saved there.
    pub person_id: Option<String>,
    /// My notes about them (RD-2).
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LastMeeting {
    pub meeting_id: String,
    pub title: String,
    pub started_at: String,
    pub summary_markdown: Option<String>,
    /// `same series` | `shared attendees` | `similar title`
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EarlierMeeting {
    pub meeting_id: String,
    pub title: String,
    pub started_at: String,
    pub first_line: Option<String>,
    pub reason: String,
}

/// What `fork_upcoming_get` returns: built from the cached event.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UpcomingDetail {
    pub key: String,
    pub title: String,
    pub start: String,
    pub end: String,
    pub duration_minutes: i64,
    pub organiser: Option<PersonSeen>,
    pub attendees: Vec<PersonSeen>,
    pub description: Option<String>,
    pub conference_url: Option<String>,
    pub no_record: bool,
    pub last_meeting: Option<LastMeeting>,
    pub actions_mine: Vec<ListedAction>,
    pub actions_theirs: Vec<ListedAction>,
    pub earlier: Vec<EarlierMeeting>,
}

/// `<account>|<event id>`.
pub fn event_key(event: &Event) -> String {
    format!("{}|{}", event.account, event.id)
}

fn title_of(event: &Event) -> String {
    let title = event.title.trim();
    if title.is_empty() {
        NO_TITLE.to_string()
    } else {
        title.to_string()
    }
}

/// The hosts of the call providers [`is_call_link`] recognises. A Join link
/// must be on one of these, or a subdomain of one (`us02web.zoom.us`).
const CALL_HOSTS: [&str; 3] = ["meet.google.com", "zoom.us", "slack.com"];

/// True for a link that is really a call on a known provider: `https`, no
/// user name or password, the default port, a host that is (or is under) a
/// [`CALL_HOSTS`] entry, and the call pattern in the host and path, not in
/// the query. Anyone can send an invite, so a link that only mentions a call
/// host (`https://phish.example/zoom.us/j/1`) is refused.
fn is_genuine_call_link(link: &str) -> bool {
    if link.is_empty() || link.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Ok(url) = url::Url::parse(link) else {
        return false;
    };
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return false;
    }
    let Some(url::Host::Domain(host)) = url.host() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    let known = CALL_HOSTS
        .iter()
        .any(|call| host == *call || host.ends_with(&format!(".{}", call)));
    known && is_call_link(&format!("{}{}", host, url.path()))
}

/// The call link for the Join button: the first of the event's links that is
/// a genuine call link ([`is_genuine_call_link`]).
fn join_url(event: &Event) -> Option<String> {
    event
        .links
        .iter()
        .find(|link| is_genuine_call_link(link))
        .cloned()
}

/// Not all-day, declined or cancelled: exactly the events calendar matching
/// will consider (its own test, applied to this one event).
pub fn usable(event: &Event) -> bool {
    let recording = Recording {
        start: event.start,
        end: Some(event.end),
        meet_code: None,
    };
    matching::find(std::slice::from_ref(event), &recording).is_some()
}

/// The end of the list's range: local midnight at the end of the 7th day
/// from today, in the zone `now` is in (so it follows clock and zone changes).
pub fn range_end<Tz: TimeZone>(now: &DateTime<Tz>) -> DateTime<Utc> {
    let zone = now.timezone();
    let fallback = now.with_timezone(&Utc) + Duration::days(DAYS_AHEAD as i64 + 1);
    let Some(day) = now.date_naive().checked_add_days(Days::new(DAYS_AHEAD + 1)) else {
        return fallback;
    };
    let Some(midnight) = day.and_hms_opt(0, 0, 0) else {
        return fallback;
    };
    // A zone may skip midnight when the clocks change: take the next hour.
    zone.from_local_datetime(&midnight)
        .earliest()
        .or_else(|| {
            zone.from_local_datetime(&(midnight + Duration::hours(1)))
                .earliest()
        })
        .map(|t| t.with_timezone(&Utc))
        .unwrap_or(fallback)
}

/// The time and settings one request runs with.
#[derive(Debug, Clone)]
pub struct Context {
    /// Connected calendar accounts.
    pub accounts: Vec<String>,
    pub hide_internal: bool,
    pub now: DateTime<Utc>,
    /// [`range_end`] of `now` in the local zone.
    pub range_end: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct LastFetch {
    at: DateTime<Utc>,
    complete: bool,
}

/// One fetch at a time, at most one per [`MIN_GAP`]. Callers that arrive
/// while a fetch runs wait for it and use its result.
#[derive(Debug, Default)]
pub struct Throttle {
    last: tokio::sync::Mutex<Option<LastFetch>>,
    /// The last fetch failed: the list stays marked out of date until one
    /// works, however long ago that was. Read without waiting for the lock.
    last_failed: std::sync::atomic::AtomicBool,
}

/// The app's throttle.
pub static THROTTLE: Lazy<Throttle> = Lazy::new(Throttle::default);

/// The list, and whether this call replaced the cache (to tell the UI).
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub upcoming: Upcoming,
    pub refreshed: bool,
}

/// The Upcoming list. Fetches (through `fetch(from, to)`, which returns the
/// events and whether every account was read) when asked to or when the
/// cache is older than [`REFRESH_AFTER`], within the throttle. A complete
/// fetch replaces the cache; an incomplete one keeps it and marks the list
/// stale. With no account connected nothing is fetched.
pub async fn list<F, Fut>(
    pool: &SqlitePool,
    throttle: &Throttle,
    context: &Context,
    refresh: bool,
    fetch: F,
) -> Result<Listed, sqlx::Error>
where
    F: FnOnce(DateTime<Utc>, DateTime<Utc>) -> Fut,
    Fut: Future<Output = (Vec<Event>, bool)>,
{
    if context.accounts.is_empty() {
        return Ok(Listed {
            upcoming: Upcoming {
                connected: false,
                events: Vec::new(),
                fetched_at: None,
                stale: false,
            },
            refreshed: false,
        });
    }
    let now = context.now;
    let due = |cached: &Option<Cached>| {
        refresh
            || cached
                .as_ref()
                .map_or(true, |c| now - c.fetched_at >= REFRESH_AFTER)
    };
    let mut cached = store::cache(pool).await?;
    let mut failed = false;
    let mut refreshed = false;
    if due(&cached) {
        let mut last = throttle.last.lock().await;
        // Another caller may have fetched while this one waited.
        cached = store::cache(pool).await?;
        match *last {
            Some(previous) if now - previous.at < MIN_GAP => failed = !previous.complete,
            _ if due(&cached) => {
                let (events, complete) = fetch(now, context.range_end).await;
                *last = Some(LastFetch { at: now, complete });
                throttle
                    .last_failed
                    .store(!complete, std::sync::atomic::Ordering::SeqCst);
                if complete {
                    store::replace_cache(pool, &events, now).await?;
                    log::info!("Upcoming: calendar read, {} events cached", events.len());
                    cached = Some(Cached {
                        events,
                        fetched_at: now,
                    });
                    refreshed = true;
                } else {
                    log::warn!("Upcoming: the calendar could not be read; showing the last fetch");
                    failed = true;
                }
            }
            _ => {}
        }
    }
    let stale = failed
        || throttle
            .last_failed
            .load(std::sync::atomic::Ordering::SeqCst)
        || cached
            .as_ref()
            .map_or(true, |c| now - c.fetched_at > STALE_AFTER);
    let events = match &cached {
        Some(c) => {
            let past = store::past_meetings(pool).await?;
            rows(&c.events, &past, context)
        }
        None => Vec::new(),
    };
    Ok(Listed {
        upcoming: Upcoming {
            connected: true,
            events,
            fetched_at: cached.map(|c| rfc3339(c.fetched_at)),
            stale,
        },
        refreshed,
    })
}

/// The events to list: usable, not over, starting before the range end, each
/// once (same id and start: the first account wins), internal ones left out
/// when the setting says so; sorted by start.
pub fn rows(events: &[Event], past: &[PastMeeting], context: &Context) -> Vec<UpcomingRow> {
    let me = Me::new(&context.accounts);
    let index = Index::new(past, &me);
    let mut seen = HashSet::new();
    let mut kept: Vec<&Event> = events
        .iter()
        .filter(|e| usable(e) && e.end > context.now && e.start < context.range_end)
        .filter(|e| seen.insert((e.id.clone(), e.start)))
        .filter(|e| !(context.hide_internal && is_internal(e, &me)))
        .collect();
    kept.sort_by_key(|e| e.start);
    kept.into_iter()
        .map(|event| UpcomingRow {
            key: event_key(event),
            title: title_of(event),
            start: rfc3339(event.start),
            end: rfc3339(event.end),
            attendee_count: super::history::others(event, &me).len() as u32,
            met_before: !index.find(event, &me).is_empty(),
            no_record: event.no_record(),
            conference_url: join_url(event),
            series_key: crate::fork::series::key_of(event),
            attendee_keys: super::history::others(event, &me)
                .into_iter()
                .filter_map(person_key)
                .collect(),
        })
        .collect()
}

fn seen_person(person: &Person, event: &Event, me: &Me, people: &[Met]) -> Option<PersonSeen> {
    let key = person_key(person)?;
    let is_me = me.is(person, &event.account);
    let met = (!is_me)
        .then(|| people.iter().find(|p| p.key == key))
        .flatten();
    Some(PersonSeen {
        key,
        name: person
            .name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string),
        email: person
            .email
            .as_deref()
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .map(str::to_string),
        is_me,
        met_count: met.map_or(0, |m| m.meetings.len() as u32),
        last_met: met.map(|m| rfc3339(m.last_met)),
        person_id: None,
        notes: None,
    })
}

fn split(actions: Vec<ListedAction>) -> (Vec<ListedAction>, Vec<ListedAction>) {
    actions.into_iter().partition(|a| a.action.owner_is_me)
}

/// The prep page for a cached event; `None` when the event is not in the
/// cache any more.
pub async fn detail(
    pool: &SqlitePool,
    accounts: &[String],
    key: &str,
) -> Result<Option<UpcomingDetail>, sqlx::Error> {
    let Some(cached) = store::cache(pool).await? else {
        return Ok(None);
    };
    let Some(event) = cached.events.iter().find(|e| event_key(e) == key) else {
        return Ok(None);
    };
    let me = Me::new(accounts);
    let past = store::past_meetings(pool).await?;
    let history = Index::new(&past, &me).find(event, &me);
    let met = people::aggregate(&past, &me);

    let mut keys = HashSet::new();
    let mut attendees: Vec<PersonSeen> = event
        .attendees
        .iter()
        .filter_map(|p| seen_person(p, event, &me, &met))
        .filter(|p| keys.insert(p.key.clone()))
        .collect();
    let mut organiser = event
        .organiser
        .as_ref()
        .and_then(|p| seen_person(p, event, &me, &met));
    // What People holds about them: their page and my notes.
    let others: Vec<String> = attendees
        .iter()
        .chain(organiser.iter())
        .filter(|p| !p.is_me)
        .map(|p| p.key.clone())
        .collect();
    store::count_query();
    let saved = crate::fork::people::store::by_keys(pool, &others).await?;
    for person in attendees.iter_mut().chain(organiser.iter_mut()) {
        if let Some(saved) = saved.get(&person.key).filter(|_| !person.is_me) {
            person.person_id = Some(saved.id.clone());
            person.notes = saved.notes.clone();
        }
    }

    let shown: Vec<&Found> = history
        .last()
        .into_iter()
        .chain(history.earlier())
        .collect();
    let shown_ids: Vec<String> = shown.iter().map(|f| f.meeting.meeting_id.clone()).collect();
    let summaries = store::summaries(pool, &shown_ids).await?;
    let all_ids: Vec<String> = history
        .matches
        .iter()
        .map(|f| f.meeting.meeting_id.clone())
        .collect();
    let (actions_mine, actions_theirs) = split(open_actions_for(pool, &all_ids).await?);

    let last_meeting = history.last().map(|f| LastMeeting {
        meeting_id: f.meeting.meeting_id.clone(),
        title: f.meeting.title.clone(),
        started_at: rfc3339(f.meeting.started_at),
        summary_markdown: summaries.get(&f.meeting.meeting_id).cloned(),
        reason: f.reason.as_str().to_string(),
    });
    let earlier = history
        .earlier()
        .iter()
        .map(|f| EarlierMeeting {
            meeting_id: f.meeting.meeting_id.clone(),
            title: f.meeting.title.clone(),
            started_at: rfc3339(f.meeting.started_at),
            first_line: summaries
                .get(&f.meeting.meeting_id)
                .and_then(|s| first_line(s)),
            reason: f.reason.as_str().to_string(),
        })
        .collect();

    Ok(Some(UpcomingDetail {
        key: event_key(event),
        title: title_of(event),
        start: rfc3339(event.start),
        end: rfc3339(event.end),
        duration_minutes: (event.end - event.start).num_minutes().max(0),
        organiser,
        attendees,
        description: event.trimmed_description(),
        conference_url: join_url(event),
        no_record: event.no_record(),
        last_meeting,
        actions_mine,
        actions_theirs,
        earlier,
    }))
}

/// The open actions of these meetings, counted as one query (see
/// [`store::count_query`]); none is run for no meetings.
async fn open_actions_for(
    pool: &SqlitePool,
    meeting_ids: &[String],
) -> Result<Vec<ListedAction>, sqlx::Error> {
    if !meeting_ids.is_empty() {
        store::count_query();
    }
    actions_store::open_actions_for(pool, meeting_ids).await
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use chrono::offset::LocalResult;
    use chrono::{FixedOffset, NaiveDate, NaiveDateTime};

    use super::super::history::test_support::{at, event, person};
    use super::*;
    use crate::fork::actions::model::test_support::sample_action;
    use crate::fork::actions::model::ORIGIN_MANUAL;
    use crate::fork::calendar::store::{self as calendar_store, Row, STATUS_MATCHED};
    use crate::fork::export::store::test_support::{insert_meeting, insert_summary, pool};

    /// A zone with a clock change: GMT until 01:00 UTC on 28 March 2027,
    /// then BST (UTC+1), like Europe/London.
    #[derive(Debug, Clone, Copy)]
    struct London;

    fn switch() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2027, 3, 28)
            .unwrap()
            .and_hms_opt(1, 0, 0)
            .unwrap()
    }

    fn offset(summer: bool) -> FixedOffset {
        FixedOffset::east_opt(if summer { 3600 } else { 0 }).unwrap()
    }

    impl TimeZone for London {
        type Offset = FixedOffset;
        fn from_offset(_: &FixedOffset) -> Self {
            London
        }
        fn offset_from_local_date(&self, local: &NaiveDate) -> LocalResult<FixedOffset> {
            self.offset_from_local_datetime(&local.and_hms_opt(0, 0, 0).unwrap())
        }
        fn offset_from_local_datetime(&self, local: &NaiveDateTime) -> LocalResult<FixedOffset> {
            if *local < switch() {
                LocalResult::Single(offset(false))
            } else if *local >= switch() + Duration::hours(1) {
                LocalResult::Single(offset(true))
            } else {
                LocalResult::None
            }
        }
        fn offset_from_utc_date(&self, utc: &NaiveDate) -> FixedOffset {
            self.offset_from_utc_datetime(&utc.and_hms_opt(0, 0, 0).unwrap())
        }
        fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> FixedOffset {
            offset(*utc >= switch())
        }
    }

    fn utc(text: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(text)
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn the_range_ends_at_local_midnight_after_the_seventh_day() {
        let plus_one = FixedOffset::east_opt(3600).unwrap();
        let late = plus_one.with_ymd_and_hms(2026, 12, 6, 23, 59, 0).unwrap();
        assert_eq!(range_end(&late), utc("2026-12-14T00:00:00+01:00"));
        let after_midnight = plus_one.with_ymd_and_hms(2026, 12, 7, 0, 1, 0).unwrap();
        assert_eq!(range_end(&after_midnight), utc("2026-12-15T00:00:00+01:00"));
        // Across a month end.
        let month_end = plus_one.with_ymd_and_hms(2026, 12, 28, 9, 0, 0).unwrap();
        assert_eq!(range_end(&month_end), utc("2027-01-05T00:00:00+01:00"));
    }

    #[test]
    fn the_range_follows_a_clock_change() {
        // Thursday 25 March 2027 in GMT; the range ends in BST.
        let before = London.with_ymd_and_hms(2027, 3, 25, 10, 0, 0).unwrap();
        assert_eq!(range_end(&before), utc("2027-04-01T23:00:00Z"));
        let winter = London.with_ymd_and_hms(2027, 3, 12, 10, 0, 0).unwrap();
        assert_eq!(range_end(&winter), utc("2027-03-20T00:00:00Z"));
    }

    fn context(now: DateTime<Utc>) -> Context {
        Context {
            accounts: vec!["me@acme.com".into()],
            hide_internal: false,
            now,
            range_end: now + Duration::days(7),
        }
    }

    #[test]
    fn rows_leave_out_what_matching_would_not_use() {
        let now = at(6, 12);
        let mut all_day = event("all", "Holiday", at(7, 0), &[]);
        all_day.all_day = true;
        all_day.end = at(8, 0);
        let mut declined = event("dec", "Declined", at(7, 10), &[]);
        declined.declined = true;
        let mut cancelled = event("can", "Cancelled", at(7, 11), &[]);
        cancelled.cancelled = true;
        let over = event("over", "Over", at(6, 10), &[]);
        let mut in_progress = event("now", "Going on", at(6, 11), &[]);
        in_progress.end = at(6, 13);
        let later = event("later", "Later", at(7, 9), &[]);
        let too_far = event("far", "Too far", at(13, 12), &[]);
        let events = [
            later,
            too_far,
            all_day,
            declined,
            cancelled,
            over,
            in_progress,
        ];
        let rows = rows(&events, &[], &context(now));
        let keys: Vec<&str> = rows.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(
            keys,
            vec!["me@acme.com|now", "me@acme.com|later"],
            "sorted by start"
        );
    }

    #[test]
    fn rows_show_counts_badges_and_safe_links() {
        let now = at(6, 12);
        let mut e = event(
            "a",
            "  ",
            at(7, 10),
            &[
                person(Some("Me"), Some("me@acme.com")),
                person(Some("Ed"), Some("ed@client.com")),
                person(Some("Room"), None),
            ],
        );
        e.description = Some("Private #norecord".into());
        e.links = vec!["https://meet.google.com/abc-defg-hij".into()];
        let mut plain_http = event("b", "Solo", at(7, 11), &[person(None, Some("me@acme.com"))]);
        plain_http.links = vec!["http://zoom.us/j/1".into()];
        let rows = rows(&[e, plain_http], &[], &context(now));
        assert_eq!(rows[0].title, NO_TITLE);
        assert_eq!(rows[0].attendee_count, 2);
        assert!(rows[0].no_record);
        assert_eq!(
            rows[0].conference_url.as_deref(),
            Some("https://meet.google.com/abc-defg-hij")
        );
        assert_eq!(rows[0].start, "2026-12-07T10:00:00Z");
        assert_eq!(rows[1].attendee_count, 0, "just me");
        assert_eq!(
            rows[1].conference_url, None,
            "only https links get a Join button"
        );
        assert!(!rows[1].no_record);
    }

    fn with_links(links: &[&str]) -> Event {
        let mut e = event("j", "Call", at(7, 10), &[]);
        e.links = links.iter().map(|l| l.to_string()).collect();
        e
    }

    #[test]
    fn only_a_genuine_call_link_gets_a_join_button() {
        let refused = [
            "https://phish.example/zoom.us/j/1",
            "https://user@evil.example/meet.google.com/x",
            "https://user:pw@evil.example/meet.google.com/abc",
            "https://user@meet.google.com/abc-defg-hij",
            "https://evil.example/?u=meet.google.com/abc",
            "https://zoom.us.evil.example/j/1",
            "https://evilzoom.us/j/1",
            "https://notmeet.google.com/abc",
            "https://evilslack.com/huddle/T1/C1",
            "http://zoom.us/j/1",
            "https://zoom.us:8443/j/1",
            "javascript:alert(1)//zoom.us/j/1",
            " https://zoom.us/j/1",
            "https://zoom.us/j/1 ",
            "https://zoom.us/j/1\nhttps://evil.example",
            "https://zoom.us/x?next=zoom.us/j/1",
            "ftp://zoom.us/j/1",
        ];
        for link in refused {
            assert_eq!(join_url(&with_links(&[link])), None, "{:?} refused", link);
        }
        let accepted = [
            "https://meet.google.com/abc-defg-hij",
            "https://zoom.us/j/123456789?pwd=abc",
            "https://us02web.zoom.us/j/1",
            "https://US02WEB.Zoom.US/j/1",
            "https://zoom.us:443/j/1",
            "https://acme.zoom.us/my/ed",
            "https://app.slack.com/huddle/T123/C456",
            "https://acme.slack.com/huddle/T123/C456",
        ];
        for link in accepted {
            assert_eq!(
                join_url(&with_links(&[link])).as_deref(),
                Some(link),
                "{:?} accepted",
                link
            );
        }
        // A fake call-like link first, the real one second: the real one wins.
        let both = with_links(&[
            "https://phish.example/zoom.us/j/1",
            "https://us02web.zoom.us/j/2",
        ]);
        assert_eq!(
            join_url(&both).as_deref(),
            Some("https://us02web.zoom.us/j/2")
        );
        // A genuine host that is not a call link: no button.
        assert_eq!(join_url(&with_links(&["https://zoom.us/pricing"])), None);
    }

    #[test]
    fn the_same_event_on_two_accounts_is_listed_once() {
        let now = at(6, 12);
        let first = event("a", "Board", at(7, 10), &[]);
        let mut second = first.clone();
        second.account = "stuart@home.example".into();
        let mut moved = first.clone();
        moved.account = "stuart@home.example".into();
        moved.start = at(7, 11);
        moved.end = at(7, 12);
        let rows = rows(&[first, second, moved], &[], &context(now));
        let keys: Vec<&str> = rows.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(keys, vec!["me@acme.com|a", "stuart@home.example|a"]);
    }

    #[test]
    fn met_before_and_internal_filter() {
        let now = at(6, 12);
        let ed = person(Some("Ed"), Some("ed@client.com"));
        let al = person(Some("Al"), Some("al@acme.com"));
        let external = event("x", "Pricing", at(7, 10), &[ed.clone()]);
        let internal = event("i", "Team", at(7, 11), &[al]);
        let past = [PastMeeting {
            meeting_id: "m1".into(),
            title: "Old".into(),
            started_at: at(1, 10),
            event: Some(event("p", "Old", at(1, 10), &[ed])),
            has_summary: false,
        }];
        let shown = rows(&[external.clone(), internal.clone()], &past, &context(now));
        assert_eq!(shown.len(), 2);
        assert!(shown[0].met_before);
        assert!(!shown[1].met_before);
        let hiding = Context {
            hide_internal: true,
            ..context(now)
        };
        let shown = rows(&[external, internal], &past, &hiding);
        let keys: Vec<&str> = shown.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(keys, vec!["me@acme.com|x"]);
    }

    type Fetching<'a> = std::pin::Pin<Box<dyn Future<Output = (Vec<Event>, bool)> + Send + 'a>>;

    fn counting_fetch<'a>(
        counter: &'a AtomicUsize,
        events: Vec<Event>,
        complete: bool,
    ) -> impl FnOnce(DateTime<Utc>, DateTime<Utc>) -> Fetching<'a> + 'a {
        move |_, _| {
            Box::pin(async move {
                counter.fetch_add(1, Ordering::SeqCst);
                tokio::task::yield_now().await;
                (events, complete)
            })
        }
    }

    #[tokio::test]
    async fn nothing_is_fetched_without_a_connected_calendar() {
        let pool = pool().await;
        let throttle = Throttle::default();
        let none = Context {
            accounts: vec![],
            ..context(at(6, 12))
        };
        let fetches = AtomicUsize::new(0);
        let listed = list(
            &pool,
            &throttle,
            &none,
            true,
            counting_fetch(&fetches, vec![], true),
        )
        .await
        .unwrap();
        assert_eq!(fetches.load(Ordering::SeqCst), 0);
        assert!(!listed.upcoming.connected);
        assert!(listed.upcoming.events.is_empty());
        assert!(!listed.refreshed);
    }

    #[tokio::test]
    async fn a_fetch_replaces_the_cache_and_reports_it() {
        let pool = pool().await;
        let throttle = Throttle::default();
        let fetches = AtomicUsize::new(0);
        let now = at(6, 12);
        let ctx = context(now);
        let asked = std::sync::Mutex::new(None);
        let listed = list(&pool, &throttle, &ctx, false, |from, to| {
            *asked.lock().unwrap() = Some((from, to));
            counting_fetch(&fetches, vec![event("a", "A", at(7, 10), &[])], true)(from, to)
        })
        .await
        .unwrap();
        assert_eq!(
            *asked.lock().unwrap(),
            Some((now, ctx.range_end)),
            "fetches now to the range end"
        );
        assert!(listed.refreshed);
        assert!(!listed.upcoming.stale);
        assert_eq!(
            listed.upcoming.fetched_at.as_deref(),
            Some("2026-12-06T12:00:00Z")
        );
        assert_eq!(listed.upcoming.events.len(), 1);
        assert_eq!(store::cache(&pool).await.unwrap().unwrap().events.len(), 1);

        // Fresh cache: no fetch.
        let ctx = context(now + Duration::minutes(4));
        let listed = list(
            &pool,
            &throttle,
            &ctx,
            false,
            counting_fetch(&fetches, vec![], true),
        )
        .await
        .unwrap();
        assert!(!listed.refreshed);
        assert_eq!(listed.upcoming.events.len(), 1);
        assert_eq!(fetches.load(Ordering::SeqCst), 1);

        // Five minutes old: fetched again, and the cache holds only the new fetch.
        let ctx = context(now + Duration::minutes(5));
        let listed = list(
            &pool,
            &throttle,
            &ctx,
            false,
            counting_fetch(&fetches, vec![], true),
        )
        .await
        .unwrap();
        assert!(listed.refreshed);
        assert!(listed.upcoming.events.is_empty());
        assert_eq!(fetches.load(Ordering::SeqCst), 2);
        assert!(store::cache(&pool)
            .await
            .unwrap()
            .unwrap()
            .events
            .is_empty());
    }

    #[tokio::test]
    async fn at_most_one_fetch_a_minute() {
        let pool = pool().await;
        let throttle = Throttle::default();
        let fetches = AtomicUsize::new(0);
        let now = at(6, 12);
        // Two callers at once: one fetch, both get its result.
        let ctx = context(now);
        let (a, b) = tokio::join!(
            list(
                &pool,
                &throttle,
                &ctx,
                true,
                counting_fetch(&fetches, vec![event("a", "A", at(7, 10), &[])], true)
            ),
            list(
                &pool,
                &throttle,
                &ctx,
                true,
                counting_fetch(&fetches, vec![], true)
            ),
        );
        assert_eq!(fetches.load(Ordering::SeqCst), 1);
        assert_eq!(a.unwrap().upcoming.events.len(), 1);
        assert_eq!(b.unwrap().upcoming.events.len(), 1);
        // Refresh again within the minute: nothing fetched.
        let later = context(now + Duration::seconds(59));
        list(
            &pool,
            &throttle,
            &later,
            true,
            counting_fetch(&fetches, vec![], true),
        )
        .await
        .unwrap();
        assert_eq!(fetches.load(Ordering::SeqCst), 1);
        let after = context(now + Duration::seconds(60));
        list(
            &pool,
            &throttle,
            &after,
            true,
            counting_fetch(&fetches, vec![], true),
        )
        .await
        .unwrap();
        assert_eq!(fetches.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn a_failed_fetch_keeps_the_last_events_and_marks_them_stale() {
        let pool = pool().await;
        let throttle = Throttle::default();
        let fetches = AtomicUsize::new(0);
        let now = at(6, 12);
        list(
            &pool,
            &throttle,
            &context(now),
            true,
            counting_fetch(&fetches, vec![event("a", "A", at(7, 10), &[])], true),
        )
        .await
        .unwrap();
        let later = context(now + Duration::minutes(2));
        let listed = list(
            &pool,
            &throttle,
            &later,
            true,
            counting_fetch(&fetches, vec![event("b", "B", at(7, 11), &[])], false),
        )
        .await
        .unwrap();
        assert!(!listed.refreshed);
        assert!(listed.upcoming.stale);
        let keys: Vec<&str> = listed
            .upcoming
            .events
            .iter()
            .map(|r| r.key.as_str())
            .collect();
        assert_eq!(
            keys,
            vec!["me@acme.com|a"],
            "partial results never replace the cache"
        );
        assert_eq!(
            listed.upcoming.fetched_at.as_deref(),
            Some("2026-12-06T12:00:00Z")
        );
        // Another caller inside the same minute is told it is stale too.
        let soon = context(now + Duration::minutes(2) + Duration::seconds(10));
        let listed = list(
            &pool,
            &throttle,
            &soon,
            true,
            counting_fetch(&fetches, vec![], true),
        )
        .await
        .unwrap();
        assert!(listed.upcoming.stale);
        assert_eq!(fetches.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn the_list_stays_stale_until_a_fetch_succeeds() {
        let pool = pool().await;
        let throttle = Throttle::default();
        let fetches = AtomicUsize::new(0);
        let now = at(6, 12);
        let one = vec![event("a", "A", at(7, 10), &[])];
        list(
            &pool,
            &throttle,
            &context(now),
            false,
            counting_fetch(&fetches, one.clone(), true),
        )
        .await
        .unwrap();
        // A manual Refresh fails two minutes later.
        let failed = list(
            &pool,
            &throttle,
            &context(now + Duration::minutes(2)),
            true,
            counting_fetch(&fetches, vec![], false),
        )
        .await
        .unwrap();
        assert!(failed.upcoming.stale);
        // More than a minute after the failure, the cache is not due yet:
        // nothing is fetched, and the list is still marked out of date.
        let later = list(
            &pool,
            &throttle,
            &context(now + Duration::minutes(3) + Duration::seconds(30)),
            false,
            counting_fetch(&fetches, vec![], true),
        )
        .await
        .unwrap();
        assert_eq!(fetches.load(Ordering::SeqCst), 2);
        assert!(later.upcoming.stale, "the last fetch failed");
        // The next fetch that works clears it.
        let fixed = list(
            &pool,
            &throttle,
            &context(now + Duration::minutes(6)),
            false,
            counting_fetch(&fetches, one, true),
        )
        .await
        .unwrap();
        assert_eq!(fetches.load(Ordering::SeqCst), 3);
        assert!(!fixed.upcoming.stale);
    }

    #[tokio::test]
    async fn no_cache_and_a_failed_fetch_is_empty_and_stale() {
        let pool = pool().await;
        let throttle = Throttle::default();
        let fetches = AtomicUsize::new(0);
        let listed = list(
            &pool,
            &throttle,
            &context(at(6, 12)),
            false,
            counting_fetch(&fetches, vec![], false),
        )
        .await
        .unwrap();
        assert!(listed.upcoming.connected);
        assert!(listed.upcoming.events.is_empty());
        assert!(listed.upcoming.stale);
        assert_eq!(listed.upcoming.fetched_at, None);
    }

    #[tokio::test]
    async fn an_old_cache_is_stale_even_without_a_failure() {
        let pool = pool().await;
        let now = at(6, 12);
        store::replace_cache(
            &pool,
            &[event("a", "A", at(7, 10), &[])],
            now - Duration::minutes(16),
        )
        .await
        .unwrap();
        // A fetch has just happened (so none is made now) and it worked.
        let throttle = Throttle {
            last: tokio::sync::Mutex::new(Some(LastFetch {
                at: now - Duration::seconds(10),
                complete: true,
            })),
            ..Default::default()
        };
        let fetches = AtomicUsize::new(0);
        let listed = list(
            &pool,
            &throttle,
            &context(now),
            false,
            counting_fetch(&fetches, vec![], true),
        )
        .await
        .unwrap();
        assert_eq!(fetches.load(Ordering::SeqCst), 0);
        assert!(listed.upcoming.stale, "older than 15 minutes");
        assert_eq!(listed.upcoming.events.len(), 1);

        store::replace_cache(&pool, &[], now - Duration::minutes(14))
            .await
            .unwrap();
        let listed = list(
            &pool,
            &throttle,
            &context(now),
            false,
            counting_fetch(&fetches, vec![], true),
        )
        .await
        .unwrap();
        assert_eq!(fetches.load(Ordering::SeqCst), 0, "throttled");
        assert!(!listed.upcoming.stale);
    }

    async fn record(pool: &SqlitePool, id: &str, event: Event, summary: Option<&str>) {
        insert_meeting(
            pool,
            id,
            &event.title.clone(),
            &event.start.to_rfc3339(),
            None,
        )
        .await;
        let row = Row {
            status: STATUS_MATCHED.into(),
            event: Some(event),
            ..Default::default()
        };
        calendar_store::save(pool, id, &row).await.unwrap();
        if let Some(markdown) = summary {
            let result = serde_json::json!({ "markdown": markdown }).to_string();
            insert_summary(pool, id, "completed", Some(&result)).await;
        }
    }

    async fn add_action(pool: &SqlitePool, meeting_id: &str, task: &str, mine: bool) {
        let mut action = sample_action(meeting_id, task, ORIGIN_MANUAL);
        action.owner_is_me = mine;
        actions_store::insert_action(pool, &action).await.unwrap();
    }

    fn weekly(id: &str, start: DateTime<Utc>, attendees: &[Person]) -> Event {
        let mut e = event(id, "Ed / Stuart", start, attendees);
        e.recurring_event_id = Some("weekly".into());
        e
    }

    #[tokio::test]
    async fn an_unknown_event_is_reported() {
        let pool = pool().await;
        assert_eq!(detail(&pool, &[], "me@acme.com|x").await.unwrap(), None);
        store::replace_cache(&pool, &[event("a", "A", at(7, 10), &[])], at(6, 12))
            .await
            .unwrap();
        assert_eq!(detail(&pool, &[], "me@acme.com|gone").await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_recurring_meeting_brings_its_history_and_actions() {
        let pool = pool().await;
        let me_person = person(Some("Stuart"), Some("me@acme.com"));
        let ed = person(Some("Ed"), Some("ed@client.com"));
        record(
            &pool,
            "w1",
            weekly("w_1", at(1, 10), &[me_person.clone(), ed.clone()]),
            Some("## Summary\n\nPricing first."),
        )
        .await;
        record(
            &pool,
            "w2",
            weekly("w_2", at(3, 10), &[me_person.clone(), ed.clone()]),
            Some("# Title\n\nAll about the roadmap.\n\n- item"),
        )
        .await;
        record(&pool, "t1", event("x", "Ed / Stuart", at(2, 10), &[]), None).await;
        add_action(&pool, "w1", "Send the deck", true).await;
        add_action(&pool, "w2", "Book the room", false).await;
        add_action(&pool, "t1", "Title-only action", false).await;
        let mut done = sample_action("w2", "Already done", ORIGIN_MANUAL);
        done.done = true;
        actions_store::insert_action(&pool, &done).await.unwrap();

        let mut upcoming = weekly("w_9", at(9, 10), &[me_person, ed]);
        upcoming.organiser = Some(person(Some("Ed"), Some("ed@client.com")));
        upcoming.description = Some("<p>Agenda</p><ul><li>Pricing</li></ul>".into());
        upcoming.links = vec!["https://zoom.us/j/1".into()];
        upcoming.end = at(9, 11);
        store::replace_cache(&pool, &[upcoming], at(6, 12))
            .await
            .unwrap();

        let found = detail(&pool, &["me@acme.com".to_string()], "me@acme.com|w_9")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.duration_minutes, 60);
        assert_eq!(found.description.as_deref(), Some("Agenda\n\n- Pricing"));
        assert_eq!(found.conference_url.as_deref(), Some("https://zoom.us/j/1"));
        let last = found.last_meeting.unwrap();
        assert_eq!(last.meeting_id, "w2");
        assert_eq!(last.reason, "same series");
        assert_eq!(
            last.summary_markdown.as_deref(),
            Some("All about the roadmap.\n\n- item")
        );
        let earlier: Vec<(&str, &str, Option<&str>)> = found
            .earlier
            .iter()
            .map(|e| {
                (
                    e.meeting_id.as_str(),
                    e.reason.as_str(),
                    e.first_line.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            earlier,
            vec![
                ("w1", "same series", Some("Pricing first.")),
                ("t1", "similar title", None)
            ]
        );
        let mine: Vec<&str> = found
            .actions_mine
            .iter()
            .map(|a| a.action.task.as_str())
            .collect();
        let theirs: Vec<&str> = found
            .actions_theirs
            .iter()
            .map(|a| a.action.task.as_str())
            .collect();
        assert_eq!(mine, vec!["Send the deck"]);
        assert_eq!(theirs.len(), 2);
        assert!(theirs.contains(&"Book the room") && theirs.contains(&"Title-only action"));
        let people: Vec<(&str, bool, u32)> = found
            .attendees
            .iter()
            .map(|p| (p.key.as_str(), p.is_me, p.met_count))
            .collect();
        assert_eq!(
            people,
            vec![("me@acme.com", true, 0), ("ed@client.com", false, 2)]
        );
        assert_eq!(
            found.attendees[1].last_met.as_deref(),
            Some("2026-12-03T10:00:00Z")
        );
        assert_eq!(found.organiser.unwrap().met_count, 2);
    }

    #[tokio::test]
    async fn a_new_contact_has_no_previous_meetings() {
        let pool = pool().await;
        record(
            &pool,
            "w1",
            weekly("w_1", at(1, 10), &[person(None, Some("ed@client.com"))]),
            None,
        )
        .await;
        let newcomer = event(
            "n",
            "Intro with Kim",
            at(9, 10),
            &[person(Some("Kim"), Some("kim@new.com"))],
        );
        store::replace_cache(&pool, &[newcomer], at(6, 12))
            .await
            .unwrap();
        let found = detail(&pool, &["me@acme.com".to_string()], "me@acme.com|n")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.last_meeting, None);
        assert!(found.earlier.is_empty());
        assert!(found.actions_mine.is_empty() && found.actions_theirs.is_empty());
        assert_eq!(found.attendees[0].met_count, 0);
        assert_eq!(found.attendees[0].last_met, None);
    }

    #[tokio::test]
    async fn a_person_page_lists_their_meetings_and_the_actions_given_to_them() {
        use crate::fork::people::{service as people_pages, store as people_store};
        let pool = pool().await;
        let accounts = vec!["me@acme.com".to_string()];
        let ed = person(Some("Ed"), Some("ed@client.com"));
        record(
            &pool,
            "m1",
            event("a", "Pricing", at(1, 10), &[ed.clone()]),
            None,
        )
        .await;
        record(&pool, "m2", event("b", "Roadmap", at(3, 10), &[ed]), None).await;
        record(
            &pool,
            "m3",
            event("c", "Other", at(4, 10), &[person(None, Some("fay@x.com"))]),
            None,
        )
        .await;
        add_action(&pool, "m1", "Mine", true).await;
        let mut theirs = sample_action("m2", "Theirs", ORIGIN_MANUAL);
        theirs.owner = Some("Ed".into());
        actions_store::insert_action(&pool, &theirs).await.unwrap();
        add_action(&pool, "m3", "Not Ed's meeting", false).await;
        // An upcoming event with Ed and someone not met yet.
        let kim = person(Some("Kim"), Some("kim@new.com"));
        let soon = event(
            "n",
            "Intro",
            at(9, 10),
            &[kim, person(None, Some("ed@client.com"))],
        );
        store::replace_cache(&pool, &[soon], at(6, 12))
            .await
            .unwrap();
        // People is filled from the recordings, and Ed's action linked to him.
        people_store::sync(&pool, &accounts, None).await.unwrap();

        let cards = people_pages::cards(&pool, &accounts, at(6, 12))
            .await
            .unwrap();
        let rows: Vec<(&str, u32, i64)> = cards
            .iter()
            .map(|c| (c.saved.key.as_str(), c.meetings, c.open_actions))
            .collect();
        assert_eq!(rows, vec![("ed@client.com", 2, 1), ("fay@x.com", 1, 0)]);
        let ed = &cards[0];
        assert_eq!(ed.domain.as_deref(), Some("client.com"));
        assert_eq!(ed.last_met.as_deref(), Some(rfc3339(at(3, 10)).as_str()));
        assert_eq!(
            ed.next_meeting.as_deref(),
            Some(rfc3339(at(9, 10)).as_str())
        );
        assert_eq!(cards[1].next_meeting, None);

        let found = people_pages::page(&pool, &accounts, at(6, 12), &ed.saved.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.card.saved.name.as_deref(), Some("Ed"));
        let meetings: Vec<&str> = found.recorded.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(meetings, vec!["m2", "m1"]);
        let tasks: Vec<&str> = found
            .actions
            .iter()
            .map(|a| a.action.task.as_str())
            .collect();
        assert_eq!(
            tasks,
            vec!["Theirs"],
            "only the actions given to Ed (RD-33)"
        );
        assert_eq!(
            people_pages::page(&pool, &accounts, at(6, 12), "person-nobody")
                .await
                .unwrap(),
            None
        );
    }

    /// `count` recorded meetings with matched events: 200 people in turn
    /// as the first attendee, 37 as the second, 50 titles. The cache holds 30
    /// upcoming events, each sharing a person and a title with the past.
    async fn fill(pool: &SqlitePool, count: i64) {
        let mut tx = pool.begin().await.unwrap();
        for n in 0..count {
            let id = format!("m{}", n);
            let start = at(1, 0) - Duration::hours(n);
            let attendees = [
                person(Some("Ed"), Some(&format!("person{}@client.com", n % 200))),
                person(Some("Fay"), Some(&format!("other{}@client.com", n % 37))),
            ];
            let e = event(
                &format!("e{}", n),
                &format!("Topic {}", n % 50),
                start,
                &attendees,
            );
            sqlx::query(
                "INSERT INTO meetings (id, title, created_at, updated_at) VALUES (?, ?, ?, ?)",
            )
            .bind(&id)
            .bind(&e.title)
            .bind(start.to_rfc3339())
            .bind(start.to_rfc3339())
            .execute(&mut *tx)
            .await
            .unwrap();
            sqlx::query("INSERT INTO fork_meeting_calendar (meeting_id, status, event_json, updated_at) VALUES (?, 'matched', ?, ?)")
                .bind(&id)
                .bind(serde_json::to_string(&e).unwrap())
                .bind(start.to_rfc3339())
                .execute(&mut *tx)
                .await
                .unwrap();
        }
        tx.commit().await.unwrap();
        let upcoming: Vec<Event> = (0..30)
            .map(|n| {
                event(
                    &format!("u{}", n),
                    &format!("Topic {}", n),
                    at(7, 0) + Duration::hours(n),
                    &[person(None, Some(&format!("person{}@client.com", n)))],
                )
            })
            .collect();
        store::replace_cache(pool, &upcoming, at(6, 12))
            .await
            .unwrap();
    }

    /// How many queries the list, the prep page, the People list and a
    /// person page each run.
    async fn queries_per_view(pool: &SqlitePool) -> [usize; 4] {
        let throttle = Throttle::default();
        let mut counts = [0; 4];
        store::reset_query_count();
        list(pool, &throttle, &context(at(6, 12)), false, |_, _| async {
            (vec![], false)
        })
        .await
        .unwrap();
        counts[0] = store::reset_query_count();
        detail(pool, &[], "me@acme.com|u0").await.unwrap().unwrap();
        counts[1] = store::reset_query_count();
        // People is filled from the recordings (as the People page does
        // first); that is not part of what the views are counted for.
        crate::fork::people::store::sync(pool, &[], None)
            .await
            .unwrap();
        store::reset_query_count();
        let cards = crate::fork::people::service::cards(pool, &[], at(6, 12))
            .await
            .unwrap();
        counts[2] = store::reset_query_count();
        if let Some(card) = cards.first() {
            crate::fork::people::service::page(pool, &[], at(6, 12), &card.saved.id)
                .await
                .unwrap()
                .unwrap();
        }
        counts[3] = store::reset_query_count();
        counts
    }

    /// The detail column of `EXPLAIN QUERY PLAN` for one of the store's
    /// queries, with its parameter bound.
    async fn query_plan(pool: &SqlitePool, sql: &str) -> Vec<String> {
        let explain = format!("EXPLAIN QUERY PLAN {}", sql);
        let mut query = sqlx::query_as::<_, (i64, i64, i64, String)>(&explain);
        match sql.matches('?').count() {
            0 => {}
            1 if sql.contains("json_each") => query = query.bind("[\"m7\"]"),
            1 => query = query.bind(STATUS_MATCHED),
            n => panic!("unexpected {} parameters in {}", n, sql),
        }
        let rows = query.fetch_all(pool).await.unwrap();
        rows.into_iter().map(|r| r.3).collect()
    }

    #[tokio::test]
    async fn the_views_use_the_indexes_and_a_fixed_number_of_queries() {
        // Speed is checked through the query plans and the number of queries
        // (spec: 3,000 meetings in 150 ms), not the clock, which fails on a
        // busy machine.
        let pool = pool().await;
        fill(&pool, 3000).await;
        let searched = |plan: &[String], table: &str| {
            plan.iter().any(|step| {
                step.starts_with(&format!("SEARCH {} ", table))
                    && (step.contains("PRIMARY KEY") || step.contains("sqlite_autoindex"))
            })
        };
        let cache_plan = query_plan(&pool, store::CACHE_SQL).await;
        assert!(
            searched(&cache_plan, "fork_upcoming_cache"),
            "{:?}",
            cache_plan
        );
        // Loading every meeting reads `meetings` once by design (one query
        // for all history); everything joined to it is looked up by key.
        let past_plan = query_plan(&pool, store::PAST_MEETINGS_SQL).await;
        for table in ["mm", "c", "sp"] {
            assert!(
                searched(&past_plan, table),
                "{} by key: {:?}",
                table,
                past_plan
            );
        }
        let scans: Vec<&String> = past_plan
            .iter()
            .filter(|step| step.starts_with("SCAN "))
            .collect();
        assert_eq!(scans.len(), 1, "only meetings is scanned: {:?}", past_plan);
        assert!(scans[0].starts_with("SCAN m"), "{:?}", past_plan);
        let summaries_plan = query_plan(&pool, store::SUMMARIES_SQL).await;
        assert!(
            searched(&summaries_plan, "summary_processes"),
            "{:?}",
            summaries_plan
        );
        assert!(
            !summaries_plan
                .iter()
                .any(|step| step.starts_with("SCAN ") && !step.starts_with("SCAN json_each")),
            "{:?}",
            summaries_plan
        );

        println!(
            "plans: cache {:?}; past meetings {:?}; summaries {:?}",
            cache_plan, past_plan, summaries_plan
        );
        // No query per meeting or per person: the same count for 30 and for
        // 3,000 meetings.
        let many = queries_per_view(&pool).await;
        let small = pool_with(30).await;
        let few = queries_per_view(&small).await;
        println!("queries per view (list, prep, people, person): {:?}", many);
        assert_eq!(few, many);
        // The prep page reads People once more (notes about each person),
        // and the People list reads the calendar cache (who I meet next).
        assert_eq!(many, [2, 5, 2, 2]);
    }

    async fn pool_with(count: i64) -> SqlitePool {
        let pool = pool().await;
        fill(&pool, count).await;
        pool
    }

    #[tokio::test]
    async fn three_thousand_past_meetings_are_handled_quickly() {
        let pool = pool_with(3000).await;
        let throttle = Throttle::default();
        let started = std::time::Instant::now();
        let listed = list(&pool, &throttle, &context(at(6, 12)), false, |_, _| async {
            (vec![], false)
        })
        .await
        .unwrap();
        let found = detail(&pool, &[], "me@acme.com|u0").await.unwrap().unwrap();
        let past = store::past_meetings(&pool).await.unwrap();
        let people = people::aggregate(&past, &Me::new::<&str>(&[]));
        let elapsed = started.elapsed();
        assert_eq!(listed.upcoming.events.len(), 30);
        assert!(listed.upcoming.events.iter().all(|r| r.met_before));
        assert_eq!(found.earlier.len(), 10);
        assert_eq!(people.len(), 237);
        println!("3,000 meetings: list + detail + people in {:?}", elapsed);
        // Secondary guard only, deliberately generous (debug build on a busy
        // machine): the real check is the query plans and query counts in
        // the_views_use_the_indexes_and_a_fixed_number_of_queries.
        assert!(elapsed < std::time::Duration::from_secs(5), "{:?}", elapsed);
    }
}
