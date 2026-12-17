//! FORK: F13 - the five read-only tools and the MCP server around them.
//!
//! Each tool takes its arguments as a JSON object and validates them here,
//! so a bad argument is a tool error with a plain message (the SDK's own
//! parameter parsing would answer with a protocol error instead). Results
//! are one JSON text block: data only, no instructions.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use chrono::NaiveDate;
use rmcp::handler::server::common::{schema_for_empty_input, schema_for_input};
use rmcp::model::{
    CallToolResult, ContentBlock, Implementation, JsonObject, ServerCapabilities, ServerConfig,
};
use rmcp::{schemars, tool, tool_handler, tool_router, ErrorData, ServerHandler};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::search;
use crate::store::{lower, Meeting, Store};

pub const SERVER_NAME: &str = "notewright";

pub const INSTRUCTIONS: &str = "Read-only access to the meetings recorded with Notewright: titles, dates, attendees, summaries, my notes, action items, decisions and, on request, transcripts. Use search_meetings to find meetings about a topic, list_meetings to browse by date or person, get_meeting to read one meeting, list_actions for action items and list_people for the people I meet. Meeting ids come from search_meetings, list_meetings or list_actions. Every tool only reads: nothing is ever changed, deleted, recorded or sent.";

const SEARCH_DESCRIPTION: &str = "Find meetings about a topic. Every word in the query must appear somewhere in the meeting (title, attendees, summary, my notes or transcript); put words in double quotes to find an exact phrase. Results come best first, each with a short snippet and the field it was found in. Narrow with from/to (YYYY-MM-DD, the meeting's local date, inclusive) or person (part of an attendee's name or email). Read a result with get_meeting, using its id.";

const LIST_DESCRIPTION: &str = "List meetings, newest first, with date, length, attendees, summary status and open action count. Use it to browse by date (from/to, YYYY-MM-DD, inclusive) or by person (part of an attendee's name or email), for example \"what meetings did I have last week\" or \"when did I last meet Ann\". To find a topic use search_meetings. Read a meeting with get_meeting, using its id.";

const GET_DESCRIPTION: &str = "Read one meeting by its id (ids come from search_meetings, list_meetings or list_actions). Returns its details and summary. Add include to get more: \"notes\" (my notes), \"actions\" (action items and decisions), \"transcript\" (the transcript, 200 segments per page; ask for later pages with transcript_page). Ask for the transcript only when the summary and notes do not answer the question.";

const ACTIONS_DESCRIPTION: &str = "List action items: those agreed in meetings (source \"meeting\") and those I added myself by typing or by voice (source \"added\" or \"voice\", with no meeting). Open items by default (status \"done\" or \"all\" for others). Each item carries its own status (todo, doing, waiting or done) and my notes on it. owner: \"me\" for mine, \"others\" for everyone else's, or part of a name. person: only meetings with that attendee (part of a name or email); this leaves out the items with no meeting. Items with a due date come first, soonest first, then the rest, newest meeting first. An item from a meeting names its meeting's id for get_meeting.";

const PEOPLE_DESCRIPTION: &str = "List the people I have met in recorded meetings, from the calendar invitations: name, email, number of meetings and the date we last met, most recent first. The calendar's owner (me) is included too. Use a name or email from here as the person filter of the other tools.";

/// Segments per page of `get_meeting`'s transcript.
pub const TRANSCRIPT_PAGE: usize = 200;

// ---------------------------------------------------------------- arguments

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SearchArgs {
    /// What to find, 1 to 200 characters. Every word must appear; text in double quotes is one phrase.
    pub query: String,
    /// Earliest meeting date, YYYY-MM-DD (inclusive).
    pub from: Option<String>,
    /// Latest meeting date, YYYY-MM-DD (inclusive).
    pub to: Option<String>,
    /// Only meetings with an attendee whose name or email contains this text.
    pub person: Option<String>,
    /// Most results to return, 1 to 50 (default 10).
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListArgs {
    /// Earliest meeting date, YYYY-MM-DD (inclusive).
    pub from: Option<String>,
    /// Latest meeting date, YYYY-MM-DD (inclusive).
    pub to: Option<String>,
    /// Only meetings with an attendee whose name or email contains this text.
    pub person: Option<String>,
    /// Most meetings to return, 1 to 200 (default 50).
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Include {
    Notes,
    Actions,
    Transcript,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetArgs {
    /// The meeting's id, from search_meetings, list_meetings or list_actions.
    pub id: String,
    /// Extra parts to return: "notes", "actions" (with decisions), "transcript".
    pub include: Option<Vec<Include>>,
    /// Which page of the transcript (200 segments each), from 1 (default 1).
    pub transcript_page: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Open,
    Done,
    All,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ActionsArgs {
    /// "open" (default), "done" or "all".
    pub status: Option<Status>,
    /// "me", "others", or part of the owner's name.
    pub owner: Option<String>,
    /// Only meetings with an attendee whose name or email contains this text.
    pub person: Option<String>,
    /// Most items to return, 1 to 500 (default 100).
    pub limit: Option<i64>,
}

/// The input schema the SDK advertises for `T`.
fn input_schema<T: schemars::JsonSchema + 'static>() -> Arc<JsonObject> {
    schema_for_input::<T>().unwrap_or_else(|_| schema_for_empty_input())
}

fn parse<T: DeserializeOwned>(args: JsonObject) -> Result<T, String> {
    serde_json::from_value(Value::Object(args))
        .map_err(|e| format!("The arguments are not valid: {}.", e))
}

fn date_arg(name: &str, value: &Option<String>) -> Result<Option<NaiveDate>, String> {
    let Some(text) = value.as_deref().map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    match NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        Ok(date) if text.len() == 10 => Ok(Some(date)),
        _ => Err(format!(
            "{} must be a date written as YYYY-MM-DD, for example 2026-12-03.",
            name
        )),
    }
}

fn limit_arg(value: Option<i64>, default: usize, max: usize) -> Result<usize, String> {
    match value {
        None => Ok(default),
        Some(n) if n >= 1 && n as u64 <= max as u64 => Ok(n as usize),
        Some(_) => Err(format!("limit must be between 1 and {}.", max)),
    }
}

/// The `from`, `to` and `person` filters shared by several tools.
struct Filter {
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    person: Option<String>,
}

impl Filter {
    fn new(
        from: &Option<String>,
        to: &Option<String>,
        person: &Option<String>,
    ) -> Result<Self, String> {
        let from = date_arg("from", from)?;
        let to = date_arg("to", to)?;
        if let (Some(f), Some(t)) = (from, to) {
            if f > t {
                return Err("from must not be after to.".to_string());
            }
        }
        let person = person
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(lower);
        Ok(Self { from, to, person })
    }

    fn keeps(&self, meeting: &Meeting) -> bool {
        if self.from.is_some() || self.to.is_some() {
            let Some(date) = meeting.date() else {
                return false;
            };
            if self.from.is_some_and(|f| date < f) || self.to.is_some_and(|t| date > t) {
                return false;
            }
        }
        self.person.as_deref().is_none_or(|p| meeting.has_person(p))
    }
}

fn newest_first(meetings: &mut [Arc<Meeting>]) {
    meetings.sort_by(|a, b| b.started.cmp(&a.started).then_with(|| a.id.cmp(&b.id)));
}

/// The note lists and searches carry when some meetings could not be read
/// (review 2, N17): a count only, never anything from the meetings.
fn unreadable_note(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some("1 meeting could not be read.".to_string()),
        n => Some(format!("{} meetings could not be read.", n)),
    }
}

/// Adds that note to a result object, when there is one.
fn with_note(store: &Store, mut out: Value) -> Value {
    if let Some(note) = unreadable_note(store.unreadable()) {
        out["note"] = json!(note);
    }
    out
}

// ---------------------------------------------------------------- tools

pub fn search_meetings(store: &mut Store, args: JsonObject) -> Result<Value, String> {
    let args: SearchArgs = parse(args)?;
    let length = args.query.trim().chars().count();
    if !(1..=200).contains(&length) {
        return Err("query must be 1 to 200 characters long.".to_string());
    }
    let terms = search::parse_query(&args.query)?;
    let filter = Filter::new(&args.from, &args.to, &args.person)?;
    let limit = limit_arg(args.limit, 10, 50)?;
    let meetings: Vec<_> = store
        .all()?
        .into_iter()
        .filter(|m| filter.keeps(m))
        .collect();
    let hits = search::search(&meetings, &terms);
    let results: Vec<Value> = hits
        .iter()
        .take(limit)
        .map(|hit| {
            let m = &hit.meeting;
            json!({
                "id": m.id,
                "title": m.title,
                "date": m.date_text(),
                "attendees": m.attendee_labels(),
                "snippet": search::meeting_snippet(m, hit.score.found_in, &terms),
                "found_in": hit.score.found_in.name(),
            })
        })
        .collect();
    Ok(with_note(
        store,
        json!({ "results": results, "total": hits.len() }),
    ))
}

pub fn list_meetings(store: &mut Store, args: JsonObject) -> Result<Value, String> {
    let args: ListArgs = parse(args)?;
    let filter = Filter::new(&args.from, &args.to, &args.person)?;
    let limit = limit_arg(args.limit, 50, 200)?;
    let mut meetings: Vec<_> = store
        .all()?
        .into_iter()
        .filter(|m| filter.keeps(m))
        .collect();
    newest_first(&mut meetings);
    let listed: Vec<Value> = meetings
        .iter()
        .take(limit)
        .map(|m| {
            json!({
                "id": m.id,
                "title": m.title,
                "date": m.date_text(),
                "duration_minutes": m.duration_minutes,
                "attendees": m.attendee_labels(),
                "summary_status": m.summary_status,
                "open_actions": m.open_actions(),
            })
        })
        .collect();
    Ok(with_note(
        store,
        json!({ "meetings": listed, "total": meetings.len() }),
    ))
}

pub fn get_meeting(store: &mut Store, args: JsonObject) -> Result<Value, String> {
    let args: GetArgs = parse(args)?;
    let include = args.include.unwrap_or_default();
    let page = match args.transcript_page {
        None => 1,
        Some(n) if n >= 1 => n as u64,
        Some(_) => return Err("transcript_page must be 1 or more.".to_string()),
    };
    let id = args.id.trim();
    let meeting = match id {
        "" => None,
        id => store.get(id)?,
    };
    let Some(m) = meeting else {
        return Err("No meeting with that id.".to_string());
    };
    let mut out = json!({
        "id": m.id,
        "title": m.title,
        "start": m.start,
        "end": m.end,
        "duration_minutes": m.duration_minutes,
        "source": m.source,
        "attendees": m.attendees,
        "summary_status": m.summary_status,
        "summary": m.summary,
    });
    if include.contains(&Include::Notes) {
        out["notes"] = json!(m.notes);
    }
    if include.contains(&Include::Actions) {
        out["actions"] = json!(m.actions);
        out["decisions"] = json!(m.decisions);
    }
    if include.contains(&Include::Transcript) {
        let pages = m.segments.len().div_ceil(TRANSCRIPT_PAGE).max(1);
        if page > pages as u64 {
            return Err(format!(
                "transcript_page must be between 1 and {}: this transcript has {} page{}.",
                pages,
                pages,
                if pages == 1 { "" } else { "s" }
            ));
        }
        let start = (page as usize - 1) * TRANSCRIPT_PAGE;
        let segments: Vec<_> = m
            .segments
            .iter()
            .skip(start)
            .take(TRANSCRIPT_PAGE)
            .collect();
        out["transcript"] = json!({ "page": page, "pages": pages, "segments": segments });
    }
    Ok(out)
}

pub fn list_actions(store: &mut Store, args: JsonObject) -> Result<Value, String> {
    let args: ActionsArgs = parse(args)?;
    let status = args.status.unwrap_or(Status::Open);
    let owner = args
        .owner
        .as_deref()
        .map(str::trim)
        .filter(|o| !o.is_empty())
        .map(lower);
    let filter = Filter::new(&None, &None, &args.person)?;
    let limit = limit_arg(args.limit, 100, 500)?;
    let mut meetings: Vec<_> = store
        .all()?
        .into_iter()
        .filter(|m| filter.keeps(m))
        .collect();
    newest_first(&mut meetings);
    let wanted = |action: &crate::store::Action| {
        let wanted_status = match status {
            Status::Open => !action.done,
            Status::Done => action.done,
            Status::All => true,
        };
        let wanted_owner = match owner.as_deref() {
            None => true,
            Some("me") => action.owner_is_me,
            Some("others") => !action.owner_is_me,
            Some(name) => action
                .owner
                .as_deref()
                .is_some_and(|o| lower(o).contains(name)),
        };
        wanted_status && wanted_owner && !action.task.trim().is_empty()
    };
    let item = |a: &crate::store::Action, source: &str, meeting: Value| {
        json!({
            "id": a.id,
            "task": a.task,
            "owner": a.owner,
            "owner_is_me": a.owner_is_me,
            "due": a.due,
            "due_text": a.due_text,
            "done": a.done,
            "status": a.status_text(),
            "notes": a.notes,
            "source": source,
            "meeting": meeting,
        })
    };
    let due_of = |a: &crate::store::Action| {
        a.due
            .as_deref()
            .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
    };
    let mut found = Vec::new();
    for (meeting_rank, m) in meetings.iter().enumerate() {
        for (position, action) in m.actions.iter().enumerate() {
            if wanted(action) {
                let meeting = json!({ "id": m.id, "title": m.title, "date": m.date_text() });
                found.push((
                    due_of(action),
                    meeting_rank,
                    position,
                    item(action, "meeting", meeting),
                ));
            }
        }
    }
    // RD-9: the items that belong to no meeting. A person filter is about a
    // meeting's attendees, so it leaves them out.
    if !args.person.as_deref().is_some_and(|p| !p.trim().is_empty()) {
        for (position, alone) in store.standalone_actions().iter().enumerate() {
            if wanted(&alone.action) {
                let source = match alone.source.as_str() {
                    "voice" => "voice",
                    _ => "added",
                };
                found.push((
                    due_of(&alone.action),
                    usize::MAX,
                    position,
                    item(&alone.action, source, Value::Null),
                ));
            }
        }
    }
    // Dated first by due date, then newest meeting first, then my own.
    found.sort_by_key(|(due, rank, position, _)| (due.is_none(), *due, *rank, *position));
    let actions: Vec<Value> = found
        .iter()
        .take(limit)
        .map(|(_, _, _, value)| value.clone())
        .collect();
    Ok(with_note(
        store,
        json!({ "actions": actions, "total": found.len() }),
    ))
}

pub fn list_people(store: &mut Store, _args: JsonObject) -> Result<Value, String> {
    let mut meetings = store.all()?;
    newest_first(&mut meetings);
    struct Seen {
        name: Option<String>,
        email: Option<String>,
        meetings: usize,
        last_met: Option<String>,
        order: usize,
    }
    let mut people: HashMap<String, Seen> = HashMap::new();
    for m in &meetings {
        for person in &m.attendees {
            let Some(key) = person.key() else { continue };
            let order = people.len();
            let seen = people.entry(key).or_insert_with(|| Seen {
                name: None,
                email: None,
                meetings: 0,
                last_met: m.date_text(),
                order,
            });
            seen.meetings += 1;
            // Meetings come newest first, so the first value seen is the latest.
            if seen.name.is_none() {
                seen.name = person.name.clone().filter(|n| !n.trim().is_empty());
            }
            if seen.email.is_none() {
                seen.email = person.email.clone().filter(|e| !e.trim().is_empty());
            }
        }
    }
    let mut people: Vec<Seen> = people.into_values().collect();
    people.sort_by_key(|p| p.order);
    let listed: Vec<Value> = people
        .iter()
        .map(|p| {
            json!({
                "name": p.name,
                "email": p.email,
                "meetings": p.meetings,
                "last_met": p.last_met,
            })
        })
        .collect();
    Ok(with_note(store, json!({ "people": listed })))
}

// ---------------------------------------------------------------- server

type ToolFn = fn(&mut Store, JsonObject) -> Result<Value, String>;

/// The MCP server: tools only, all read-only.
#[derive(Clone)]
pub struct Notewright {
    store: Arc<Mutex<Store>>,
}

impl Notewright {
    pub fn new(store: Store) -> Self {
        Self {
            store: Arc::new(Mutex::new(store)),
        }
    }

    /// Runs a tool on the blocking pool (it reads files) and wraps the
    /// outcome: a value is one JSON text block, an error a tool error.
    async fn run(&self, tool: ToolFn, args: JsonObject) -> Result<CallToolResult, ErrorData> {
        let store = self.store.clone();
        let outcome = tokio::task::spawn_blocking(move || {
            let mut store = store.lock().unwrap_or_else(|e| e.into_inner());
            tool(&mut store, args)
        })
        .await
        .unwrap_or_else(|_| Err("The request could not be completed.".to_string()));
        Ok(match outcome {
            Ok(value) => CallToolResult::success(vec![ContentBlock::text(value.to_string())]),
            Err(message) => CallToolResult::error(vec![ContentBlock::text(message)]),
        })
    }
}

#[tool_router]
impl Notewright {
    #[tool(
        description = SEARCH_DESCRIPTION,
        input_schema = input_schema::<SearchArgs>(),
        annotations(title = "Search meetings", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn search_meetings(&self, args: JsonObject) -> Result<CallToolResult, ErrorData> {
        self.run(search_meetings, args).await
    }

    #[tool(
        description = LIST_DESCRIPTION,
        input_schema = input_schema::<ListArgs>(),
        annotations(title = "List meetings", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn list_meetings(&self, args: JsonObject) -> Result<CallToolResult, ErrorData> {
        self.run(list_meetings, args).await
    }

    #[tool(
        description = GET_DESCRIPTION,
        input_schema = input_schema::<GetArgs>(),
        annotations(title = "Read a meeting", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn get_meeting(&self, args: JsonObject) -> Result<CallToolResult, ErrorData> {
        self.run(get_meeting, args).await
    }

    #[tool(
        description = ACTIONS_DESCRIPTION,
        input_schema = input_schema::<ActionsArgs>(),
        annotations(title = "List action items", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn list_actions(&self, args: JsonObject) -> Result<CallToolResult, ErrorData> {
        self.run(list_actions, args).await
    }

    #[tool(
        description = PEOPLE_DESCRIPTION,
        input_schema = schema_for_empty_input(),
        annotations(title = "List people", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn list_people(&self, args: JsonObject) -> Result<CallToolResult, ErrorData> {
        self.run(list_people, args).await
    }
}

#[tool_handler]
impl ServerHandler for Notewright {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(SERVER_NAME, env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::test_dir::TestDir;
    use crate::paths::RootResolver;
    use crate::store::test_support::{write_index, Fixture};
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    fn args(value: Value) -> JsonObject {
        match value {
            Value::Object(map) => map,
            _ => JsonObject::new(),
        }
    }

    fn store(fixtures: &[Fixture]) -> (TestDir, Store) {
        let root = TestDir::new();
        let lines: Vec<_> = fixtures.iter().map(|f| f.write(&root)).collect();
        write_index(&root, &lines);
        let store = Store::new(RootResolver::new(
            PathBuf::from("/none"),
            Some(root.path().to_path_buf()),
        ));
        (root, store)
    }

    fn sample() -> Vec<Fixture> {
        let mut a = Fixture::new("m-a", "Pricing review", "2026-12-01T10:00:00+00:00");
        a.attendees = vec![
            (Some("Ann Lee".into()), Some("ann@example.com".into())),
            (Some("Ed Example".into()), Some("ed@example.com".into())),
        ];
        a.summary = Some("We kept the annual plan at the current price.".into());
        a.notes = Some("- Ed owns the pricing page".into());
        a.segments = (0..450)
            .map(|i| {
                (
                    i as f64 * 4.0,
                    if i % 2 == 0 {
                        "Me".into()
                    } else {
                        "Them".into()
                    },
                    format!("line {}", i),
                )
            })
            .collect();
        a.actions = Some(json!([
            {"id": "act-1", "task": "Send the pricing deck", "owner": "Ed Example", "owner_is_me": false, "due": "2026-12-11", "due_text": "next Friday", "at": 754, "done": false},
            {"id": "act-2", "task": "Book the review", "owner": null, "owner_is_me": true, "due": null, "due_text": null, "at": null, "done": false},
            {"id": "act-3", "task": "Old item", "owner": "Ann Lee", "owner_is_me": false, "due": "2026-12-02", "due_text": null, "at": null, "done": true},
        ]));
        a.decisions =
            Some(json!([{"id": "dec-1", "decision": "Keep the annual plan", "at": 1312}]));
        a.open_actions = Some(2);

        let mut b = Fixture::new("m-b", "Hiring sync", "2026-12-05T23:30:00-05:00");
        b.attendees = vec![(Some("Ann Lee".into()), Some("ann@example.com".into()))];
        b.organiser = Some("Stuart <stuart@example.com>".into());
        b.summary = Some("Discussed the pricing of contractors.".into());
        b.actions = Some(json!([
            {"id": "act-4", "task": "Post the job", "owner": "Me", "owner_is_me": true, "due": "2026-12-08", "due_text": "Monday", "at": null, "done": false},
        ]));

        let c = Fixture::new(
            "m-c",
            "Old meeting without F10",
            "2026-11-20T09:00:00+00:00",
        );
        vec![a, b, c]
    }

    fn ids(value: &Value, list: &str) -> Vec<String> {
        value[list]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["id"].as_str().unwrap().to_string())
            .collect()
    }

    // ---- meetings that could not be read (review 2, N17)

    #[test]
    fn lists_and_searches_say_how_many_meetings_could_not_be_read() {
        use crate::store::test_support::PANICS_ON_READ;
        let mut fixtures = sample();
        let mut bad = Fixture::new(
            PANICS_ON_READ,
            "Pricing broken",
            "2026-12-04T10:00:00+00:00",
        );
        bad.summary = Some("pricing".into());
        fixtures.push(bad);
        let (_root, mut broken) = store(&fixtures);
        let note = "1 meeting could not be read.";
        let listed = list_meetings(&mut broken, args(json!({}))).unwrap();
        assert_eq!(listed["note"], note);
        assert_eq!(listed["total"], 3);
        let found = search_meetings(&mut broken, args(json!({"query": "pricing"}))).unwrap();
        assert_eq!(found["note"], note);
        assert_eq!(ids(&found, "results"), vec!["m-a", "m-b"]);
        let actions = list_actions(&mut broken, args(json!({}))).unwrap();
        assert_eq!(actions["note"], note);
        let people = list_people(&mut broken, args(json!({}))).unwrap();
        assert_eq!(people["note"], note);
        assert_eq!(
            get_meeting(&mut broken, args(json!({"id": PANICS_ON_READ}))).unwrap_err(),
            "That meeting could not be read."
        );

        // Nothing unreadable: no note at all.
        let (_clean_root, mut clean) = store(&sample());
        let listed = list_meetings(&mut clean, args(json!({}))).unwrap();
        assert!(listed.get("note").is_none());
        let found = search_meetings(&mut clean, args(json!({"query": "pricing"}))).unwrap();
        assert!(found.get("note").is_none());
    }

    #[test]
    fn the_unreadable_note_counts_in_plain_words() {
        assert_eq!(unreadable_note(0), None);
        assert_eq!(
            unreadable_note(1).as_deref(),
            Some("1 meeting could not be read.")
        );
        assert_eq!(
            unreadable_note(3).as_deref(),
            Some("3 meetings could not be read.")
        );
    }

    // ---- search_meetings

    #[test]
    fn search_returns_ranked_results_with_snippets() {
        let (_root, mut store) = store(&sample());
        let out = search_meetings(&mut store, args(json!({"query": "pricing"}))).unwrap();
        assert_eq!(out["total"], 2);
        assert_eq!(ids(&out, "results"), vec!["m-a", "m-b"]);
        let first = &out["results"][0];
        assert_eq!(first["title"], "Pricing review");
        assert_eq!(first["date"], "2026-12-01");
        assert_eq!(first["attendees"], json!(["Ann Lee", "Ed Example"]));
        assert_eq!(first["found_in"], "title");
        assert_eq!(first["snippet"], "Pricing review");
        let second = &out["results"][1];
        assert_eq!(second["found_in"], "summary");
        assert_eq!(second["snippet"], "Discussed the pricing of contractors.");
    }

    #[test]
    fn search_respects_dates_person_and_limit() {
        let (_root, mut store) = store(&sample());
        let run = |store: &mut Store, a: Value| search_meetings(store, args(a)).unwrap();
        // m-b is on 5 December in its own time zone (6 December in UTC).
        assert_eq!(
            ids(
                &run(
                    &mut store,
                    json!({"query": "pricing", "from": "2026-12-05"})
                ),
                "results"
            ),
            vec!["m-b"]
        );
        assert_eq!(
            ids(
                &run(
                    &mut store,
                    json!({"query": "pricing", "to": "2026-12-05", "from": "2026-12-05"})
                ),
                "results"
            ),
            vec!["m-b"]
        );
        assert_eq!(
            ids(
                &run(&mut store, json!({"query": "pricing", "to": "2026-12-04"})),
                "results"
            ),
            vec!["m-a"]
        );
        assert_eq!(
            ids(
                &run(
                    &mut store,
                    json!({"query": "pricing", "person": "ED@example"})
                ),
                "results"
            ),
            vec!["m-a"]
        );
        assert_eq!(
            ids(
                &run(&mut store, json!({"query": "pricing", "person": "stuart"})),
                "results"
            ),
            vec!["m-b"]
        );
        let limited = run(&mut store, json!({"query": "pricing", "limit": 1}));
        assert_eq!(ids(&limited, "results"), vec!["m-a"]);
        assert_eq!(limited["total"], 2, "total counts every match");
    }

    #[test]
    fn search_rejects_bad_arguments_with_plain_messages() {
        let (_root, mut store) = store(&sample());
        let mut err = |a: Value| search_meetings(&mut store, args(a)).unwrap_err();
        assert_eq!(
            err(json!({})),
            "The arguments are not valid: missing field `query`."
        );
        assert_eq!(
            err(json!({"query": ""})),
            "query must be 1 to 200 characters long."
        );
        assert_eq!(
            err(json!({"query": "x".repeat(201)})),
            "query must be 1 to 200 characters long."
        );
        assert_eq!(
            err(json!({"query": "\"\""})),
            "The query has no words to search for."
        );
        assert_eq!(
            err(json!({"query": "a", "from": "03/12/2026"})),
            "from must be a date written as YYYY-MM-DD, for example 2026-12-03."
        );
        assert_eq!(
            err(json!({"query": "a", "to": "2026-02-30"})),
            "to must be a date written as YYYY-MM-DD, for example 2026-12-03."
        );
        assert_eq!(
            err(json!({"query": "a", "from": "2026-12-05", "to": "2026-12-01"})),
            "from must not be after to."
        );
        assert_eq!(
            err(json!({"query": "a", "limit": 0})),
            "limit must be between 1 and 50."
        );
        assert_eq!(
            err(json!({"query": "a", "limit": 51})),
            "limit must be between 1 and 50."
        );
        assert!(err(json!({"query": "a", "limit": "ten"}))
            .starts_with("The arguments are not valid: invalid type"));
        assert!(search_meetings(&mut store, args(json!({"query": "x".repeat(200)}))).is_ok());
    }

    // ---- list_meetings

    #[test]
    fn list_meetings_is_newest_first_with_counts() {
        let (_root, mut store) = store(&sample());
        let out = list_meetings(&mut store, args(json!({}))).unwrap();
        assert_eq!(ids(&out, "meetings"), vec!["m-b", "m-a", "m-c"]);
        assert_eq!(out["total"], 3);
        let a = &out["meetings"][1];
        assert_eq!(
            a,
            &json!({"id": "m-a", "title": "Pricing review", "date": "2026-12-01", "duration_minutes": 30,
                    "attendees": ["Ann Lee", "Ed Example"], "summary_status": "generated", "open_actions": 2})
        );
        assert_eq!(
            out["meetings"][0]["open_actions"], 1,
            "counted from the actions when the index has none"
        );
        assert_eq!(
            out["meetings"][0]["attendees"],
            json!(["Ann Lee", "Stuart"])
        );
        assert_eq!(
            out["meetings"][2]["open_actions"],
            Value::Null,
            "unknown for exports before F10"
        );
    }

    #[test]
    fn list_meetings_filters_and_limits() {
        let (_root, mut store) = store(&sample());
        let out = list_meetings(
            &mut store,
            args(json!({"from": "2026-11-20", "to": "2026-12-01", "limit": 1})),
        )
        .unwrap();
        assert_eq!(ids(&out, "meetings"), vec!["m-a"]);
        assert_eq!(out["total"], 2);
        let out = list_meetings(&mut store, args(json!({"person": "ann"}))).unwrap();
        assert_eq!(ids(&out, "meetings"), vec!["m-b", "m-a"]);
        assert_eq!(
            list_meetings(&mut store, args(json!({"limit": 201}))).unwrap_err(),
            "limit must be between 1 and 200."
        );
        assert!(list_meetings(&mut store, args(json!({"limit": 200}))).is_ok());
    }

    // ---- get_meeting

    #[test]
    fn get_meeting_returns_the_summary_and_nothing_else_by_default() {
        let (_root, mut store) = store(&sample());
        let out = get_meeting(&mut store, args(json!({"id": "m-a"}))).unwrap();
        assert_eq!(out["id"], "m-a");
        assert_eq!(out["title"], "Pricing review");
        assert_eq!(out["start"], "2026-12-01T10:00:00+00:00");
        assert_eq!(out["end"], Value::Null);
        assert_eq!(out["duration_minutes"], 30);
        assert_eq!(out["source"], "manual");
        assert_eq!(out["summary_status"], "generated");
        assert_eq!(
            out["attendees"][0],
            json!({"name": "Ann Lee", "email": "ann@example.com"})
        );
        assert_eq!(
            out["summary"],
            "We kept the annual plan at the current price."
        );
        for absent in ["notes", "actions", "decisions", "transcript"] {
            assert!(out.get(absent).is_none(), "{} only on request", absent);
        }
        let none = get_meeting(&mut store, args(json!({"id": "m-c"}))).unwrap();
        assert_eq!(none["summary"], Value::Null);
    }

    #[test]
    fn get_meeting_adds_notes_actions_and_decisions_when_asked() {
        let (_root, mut store) = store(&sample());
        let out = get_meeting(
            &mut store,
            args(json!({"id": "m-a", "include": ["notes", "actions"]})),
        )
        .unwrap();
        assert_eq!(out["notes"], "- Ed owns the pricing page");
        assert_eq!(out["actions"].as_array().unwrap().len(), 3);
        assert_eq!(
            out["actions"][0],
            json!({"id": "act-1", "task": "Send the pricing deck", "owner": "Ed Example", "owner_is_me": false,
                   "due": "2026-12-11", "due_text": "next Friday", "at": 754.0, "done": false})
        );
        assert_eq!(
            out["decisions"],
            json!([{"id": "dec-1", "decision": "Keep the annual plan", "at": 1312.0}])
        );
        assert!(out.get("transcript").is_none());
        let old = get_meeting(
            &mut store,
            args(json!({"id": "m-c", "include": ["notes", "actions"]})),
        )
        .unwrap();
        assert_eq!(old["notes"], Value::Null);
        assert_eq!(old["actions"], json!([]));
        assert_eq!(old["decisions"], json!([]));
    }

    #[test]
    fn the_transcript_comes_in_pages_of_200() {
        let (_root, mut store) = store(&sample());
        let page = |store: &mut Store, p: Value| {
            get_meeting(
                store,
                args(json!({"id": "m-a", "include": ["transcript"], "transcript_page": p})),
            )
        };
        let first = get_meeting(
            &mut store,
            args(json!({"id": "m-a", "include": ["transcript"]})),
        )
        .unwrap();
        assert_eq!(first["transcript"]["page"], 1);
        assert_eq!(first["transcript"]["pages"], 3);
        let segments = first["transcript"]["segments"].as_array().unwrap();
        assert_eq!(segments.len(), 200);
        assert_eq!(
            segments[0],
            json!({"at": "00:00:00", "speaker": "Me", "text": "line 0"})
        );
        assert_eq!(segments[1]["at"], "00:00:04");
        let last = page(&mut store, json!(3)).unwrap();
        let segments = last["transcript"]["segments"].as_array().unwrap();
        assert_eq!(segments.len(), 50);
        assert_eq!(segments[49]["text"], "line 449");
        assert_eq!(
            page(&mut store, json!(4)).unwrap_err(),
            "transcript_page must be between 1 and 3: this transcript has 3 pages."
        );
        assert_eq!(
            page(&mut store, json!(0)).unwrap_err(),
            "transcript_page must be 1 or more."
        );
        let empty = get_meeting(
            &mut store,
            args(json!({"id": "m-c", "include": ["transcript"]})),
        )
        .unwrap();
        assert_eq!(
            empty["transcript"],
            json!({"page": 1, "pages": 1, "segments": []})
        );
        assert_eq!(
            get_meeting(
                &mut store,
                args(json!({"id": "m-c", "include": ["transcript"], "transcript_page": 2}))
            )
            .unwrap_err(),
            "transcript_page must be between 1 and 1: this transcript has 1 page."
        );
    }

    #[test]
    fn get_meeting_errors() {
        let (_root, mut store) = store(&sample());
        assert_eq!(
            get_meeting(&mut store, args(json!({"id": "nope"}))).unwrap_err(),
            "No meeting with that id."
        );
        assert_eq!(
            get_meeting(&mut store, args(json!({"id": " "}))).unwrap_err(),
            "No meeting with that id."
        );
        assert_eq!(
            get_meeting(&mut store, args(json!({}))).unwrap_err(),
            "The arguments are not valid: missing field `id`."
        );
        assert!(
            get_meeting(&mut store, args(json!({"id": "m-a", "include": ["audio"]})))
                .unwrap_err()
                .contains("unknown variant `audio`")
        );
    }

    // ---- list_actions

    #[test]
    fn list_actions_shows_open_items_dated_first() {
        let (_root, mut store) = store(&sample());
        let out = list_actions(&mut store, args(json!({}))).unwrap();
        assert_eq!(ids(&out, "actions"), vec!["act-4", "act-1", "act-2"]);
        assert_eq!(out["total"], 3);
        assert_eq!(
            out["actions"][1],
            json!({"id": "act-1", "task": "Send the pricing deck", "owner": "Ed Example", "owner_is_me": false,
                   "due": "2026-12-11", "due_text": "next Friday", "done": false,
                   "status": "waiting", "notes": null, "source": "meeting",
                   "meeting": {"id": "m-a", "title": "Pricing review", "date": "2026-12-01"}})
        );
    }

    #[test]
    fn list_actions_adds_the_ones_with_no_meeting_from_actions_json() {
        let (root, mut store) = store(&sample());
        root.write(
            crate::store::ACTIONS_FILE,
            &json!({"export_version": 1, "actions": [
                // A meeting's action: read from the meeting's own files, not twice.
                {"id": "act-1", "task": "Send the pricing deck", "done": false,
                 "meeting": {"id": "m-a", "title": "Pricing review"}},
                {"id": "alone-1", "task": "Call the venue", "owner": "Me", "owner_is_me": true,
                 "due": "2026-12-09", "status": "doing", "done": false, "notes": "Ask about parking",
                 "source": "added", "created_at": "2026-12-05T09:00:00Z", "meeting": null},
                {"id": "alone-2", "task": "Chase Ed", "owner": "Ed Example", "owner_is_me": false,
                 "status": "done", "done": true, "source": "voice", "meeting": null},
                {"id": "alone-3", "task": " ", "done": false, "meeting": null},
                "not an action"
            ]})
            .to_string(),
        );
        let out = list_actions(&mut store, args(json!({}))).unwrap();
        assert_eq!(
            ids(&out, "actions"),
            vec!["act-4", "alone-1", "act-1", "act-2"]
        );
        assert_eq!(
            out["actions"][1],
            json!({"id": "alone-1", "task": "Call the venue", "owner": "Me", "owner_is_me": true,
                   "due": "2026-12-09", "due_text": null, "done": false, "status": "doing",
                   "notes": "Ask about parking", "source": "added", "meeting": null})
        );
        let run =
            |store: &mut Store, a: Value| ids(&list_actions(store, args(a)).unwrap(), "actions");
        assert_eq!(
            run(&mut store, json!({"status": "done"})),
            vec!["act-3", "alone-2"]
        );
        assert_eq!(run(&mut store, json!({"owner": "others"})), vec!["act-1"]);
        // A person filter is about a meeting's attendees.
        assert_eq!(run(&mut store, json!({"person": "stuart"})), vec!["act-4"]);
        // A broken file leaves the meetings' actions as they are.
        root.write(crate::store::ACTIONS_FILE, "{ not json");
        assert_eq!(run(&mut store, json!({})), vec!["act-4", "act-1", "act-2"]);
    }

    #[test]
    fn list_actions_filters_by_status_owner_and_person() {
        let (_root, mut store) = store(&sample());
        let run =
            |store: &mut Store, a: Value| ids(&list_actions(store, args(a)).unwrap(), "actions");
        assert_eq!(run(&mut store, json!({"status": "done"})), vec!["act-3"]);
        assert_eq!(
            run(&mut store, json!({"status": "all"})),
            vec!["act-3", "act-4", "act-1", "act-2"]
        );
        assert_eq!(
            run(&mut store, json!({"owner": "me"})),
            vec!["act-4", "act-2"]
        );
        assert_eq!(
            run(&mut store, json!({"owner": "ME"})),
            vec!["act-4", "act-2"]
        );
        assert_eq!(run(&mut store, json!({"owner": "others"})), vec!["act-1"]);
        assert_eq!(
            run(&mut store, json!({"owner": "example", "status": "all"})),
            vec!["act-1"]
        );
        assert_eq!(
            run(&mut store, json!({"owner": "ann", "status": "all"})),
            vec!["act-3"]
        );
        assert_eq!(run(&mut store, json!({"person": "stuart"})), vec!["act-4"]);
        assert_eq!(run(&mut store, json!({"limit": 1})), vec!["act-4"]);
        assert!(list_actions(&mut store, args(json!({"status": "closed"})))
            .unwrap_err()
            .contains("unknown variant `closed`"));
        assert_eq!(
            list_actions(&mut store, args(json!({"limit": 501}))).unwrap_err(),
            "limit must be between 1 and 500."
        );
    }

    // ---- list_people

    #[test]
    fn list_people_aggregates_attendees_newest_first() {
        let (_root, mut store) = store(&sample());
        let out = list_people(&mut store, args(json!({}))).unwrap();
        assert_eq!(
            out,
            json!({"people": [
                {"name": "Ann Lee", "email": "ann@example.com", "meetings": 2, "last_met": "2026-12-05"},
                {"name": "Stuart", "email": "stuart@example.com", "meetings": 1, "last_met": "2026-12-05"},
                {"name": "Ed Example", "email": "ed@example.com", "meetings": 1, "last_met": "2026-12-01"},
            ]})
        );
    }

    // ---- performance

    /// 1,000 meetings with a 20 KB transcript each (spec: first search
    /// under 3 s, repeat under 300 ms, in a release build). Debug builds get
    /// ten times longer; either bound still catches quadratic behaviour.
    #[test]
    fn search_is_fast_on_a_thousand_meetings() {
        const WORDS: [&str; 16] = [
            "pricing", "deck", "roadmap", "hiring", "budget", "launch", "customer", "review",
            "annual", "plan", "team", "design", "metrics", "quarter", "contract", "support",
        ];
        let root = TestDir::new();
        let mut seed: u64 = 42;
        let mut word = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            WORDS[(seed >> 33) as usize % WORDS.len()]
        };
        let mut lines = Vec::new();
        for i in 0..1000 {
            let segments: Vec<Value> = (0..200)
                .map(|s| {
                    let text: Vec<&str> = (0..14).map(|_| word()).collect();
                    json!({"start_s": s as f64 * 5.0, "end_s": s as f64 * 5.0 + 4.0, "speaker": "Me", "text": text.join(" ")})
                })
                .collect();
            let id = format!("m{:04}", i);
            let doc = json!({
                "title": format!("Meeting {} {}", i, word()),
                "start": format!("2026-{:02}-{:02}T10:00:00+00:00", 1 + i % 12, 1 + i % 28),
                "summary_markdown": format!("Summary about the {} and the {}.", word(), word()),
                "notes_markdown": format!("- {} {}", word(), word()),
                "calendar": {"organiser": null, "attendees": [{"name": format!("Person {}", i % 40), "email": null}]},
                "segments": segments,
            });
            root.write(&format!("{}/raw/meeting.json", id), &doc.to_string());
            lines
                .push(json!({"id": id, "paths": {"metadata": format!("{}/raw/meeting.json", id)}}));
        }
        write_index(&root, &lines);
        let transcript_bytes: usize =
            std::fs::read_to_string(root.path().join("m0000/raw/meeting.json"))
                .map(|t| t.len())
                .unwrap();
        assert!(
            transcript_bytes > 20_000,
            "each meeting carries about 20 KB of transcript"
        );

        let mut store = Store::new(RootResolver::new(
            PathBuf::from("/none"),
            Some(root.path().to_path_buf()),
        ));
        let query = || args(json!({"query": "pricing \"annual plan\" budget", "limit": 50}));
        let started = Instant::now();
        let first = search_meetings(&mut store, query()).unwrap();
        let first_time = started.elapsed();
        let started = Instant::now();
        let repeat = search_meetings(&mut store, query()).unwrap();
        let repeat_time = started.elapsed();
        assert_eq!(first, repeat);
        assert!(first["total"].as_u64().unwrap() > 0);

        let scale = if cfg!(debug_assertions) { 10 } else { 1 };
        eprintln!(
            "search on 1,000 meetings: first {:?}, repeat {:?}",
            first_time, repeat_time
        );
        assert!(
            first_time < Duration::from_secs(3 * scale),
            "first search took {:?}",
            first_time
        );
        assert!(
            repeat_time < Duration::from_millis(300 * scale),
            "repeat search took {:?}",
            repeat_time
        );
    }

    // ---- folder problems

    #[test]
    fn every_tool_reports_a_missing_folder_clearly() {
        let parent = TestDir::new();
        let root = parent.path().join("Unplugged drive");
        let mut store = Store::new(RootResolver::new(
            PathBuf::from("/none"),
            Some(root.clone()),
        ));
        let expected = format!("The meetings folder {} is not available.", root.display());
        let tools: [(ToolFn, Value); 5] = [
            (search_meetings, json!({"query": "x"})),
            (list_meetings, json!({})),
            (get_meeting, json!({"id": "m"})),
            (list_actions, json!({})),
            (list_people, json!({})),
        ];
        for (tool, a) in tools {
            assert_eq!(tool(&mut store, args(a)).unwrap_err(), expected);
        }
    }
}
