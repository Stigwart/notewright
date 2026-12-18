// FORK: redesign phase 6 (S18, RD-43) - the lines the menu-bar menu gains:
// when the recording started, "Mark an action", and the next calendar meeting.

use std::sync::Mutex;

use chrono::{DateTime, Local, TimeZone, Utc};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::fork::calendar::model::Event;
use crate::state::AppState;
use crate::tray::RecordingState;

/// Menu id of "Mark an action".
pub const MENU_MARK: &str = "fork_mark_action";
/// Sent to the window, which adds the line to My notes (RD-40).
pub const EVENT_MARK: &str = "fork-mark-action";

const TITLE_MAX: usize = 40;

static NEXT: Mutex<Option<String>> = Mutex::new(None);
static SINCE: Mutex<Option<DateTime<Local>>> = Mutex::new(None);

/// "Next: Brightpath check-in · 17:00", or with the day when it is not today.
/// All-day, declined, cancelled and finished events are left out.
pub fn next_line<Tz: TimeZone>(events: &[Event], now: &DateTime<Tz>) -> Option<String>
where
    Tz::Offset: std::fmt::Display,
{
    let now_utc = now.with_timezone(&Utc);
    let event = events
        .iter()
        .filter(|e| !e.all_day && !e.declined && !e.cancelled && e.end > now_utc)
        .min_by_key(|e| e.start)?;
    let start = event.start.with_timezone(&now.timezone());
    let days = (start.date_naive() - now.date_naive()).num_days();
    let when = match days {
        d if d <= 0 => start.format("%H:%M").to_string(),
        1 => format!("tomorrow {}", start.format("%H:%M")),
        _ => start.format("%a %H:%M").to_string(),
    };
    let title: String = event.title.trim().chars().take(TITLE_MAX).collect();
    let title = if event.title.trim().chars().count() > TITLE_MAX {
        format!("{}…", title.trim_end())
    } else if title.is_empty() {
        "(no title)".to_string()
    } else {
        title
    };
    let prefix = if event.start <= now_utc {
        "Now"
    } else {
        "Next"
    };
    Some(format!("{}: {} · {}", prefix, title, when))
}

/// The line at the top of the menu while a recording runs. A Mac menu cannot
/// tick while it is open, so it says when the recording started.
pub fn head_line(state: &RecordingState) -> Option<String> {
    let mut since = SINCE.lock().unwrap_or_else(|e| e.into_inner());
    match state {
        RecordingState::Stopped | RecordingState::Starting => {
            *since = None;
            None
        }
        RecordingState::Stopping => None,
        other => {
            let started = *since.get_or_insert_with(Local::now);
            let word = match other {
                RecordingState::Paused | RecordingState::Pausing => "Recording paused",
                _ => "Recording",
            };
            Some(format!("{} · started {}", word, started.format("%H:%M")))
        }
    }
}

/// What the menu offers in each recording state, top to bottom: the id a
/// click sends (`None` for a greyed-out status line) and the wording.
pub fn state_items(state: &RecordingState) -> Vec<(Option<&'static str>, &'static str)> {
    let open_notes = (Some(crate::fork::notes::MENU_OPEN), "Open notes");
    let stop = (Some("stop_recording"), "Stop recording");
    match state {
        RecordingState::Stopped => vec![(Some("toggle_recording"), "Record now")],
        RecordingState::Starting => vec![(None, "Starting the recording…")],
        RecordingState::Recording => vec![
            open_notes,
            (Some("pause_recording"), "Pause recording"),
            stop,
            (Some(MENU_MARK), "Mark an action"),
        ],
        RecordingState::Pausing => vec![(None, "Pausing…"), stop],
        RecordingState::Paused => vec![
            open_notes,
            (Some("resume_recording"), "Resume recording"),
            stop,
        ],
        RecordingState::Resuming => vec![(None, "Resuming…"), stop],
        RecordingState::Stopping => vec![(None, "Stopping…")],
    }
}

/// The next-meeting line as last worked out by [`refresh`].
pub fn next() -> Option<String> {
    NEXT.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Reads the saved calendar (no network) and works out the next-meeting line.
pub async fn refresh<R: Runtime>(app: &AppHandle<R>) {
    let Some(pool) = app
        .try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
    else {
        return;
    };
    let line = match crate::fork::upcoming::store::cache(&pool).await {
        Ok(Some(cached)) => next_line(&cached.events, &Local::now()),
        _ => None,
    };
    *NEXT.lock().unwrap_or_else(|e| e.into_inner()) = line;
}

/// "Mark an action" was chosen in the menu.
pub fn mark<R: Runtime>(app: &AppHandle<R>) {
    let _ = app.emit(EVENT_MARK, ());
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, FixedOffset};

    fn event(title: &str, start: &str, minutes: i64) -> Event {
        let start = DateTime::parse_from_rfc3339(start)
            .unwrap()
            .with_timezone(&Utc);
        Event {
            id: title.to_string(),
            account: "me@example.com".to_string(),
            title: title.to_string(),
            start,
            end: start + Duration::minutes(minutes),
            all_day: false,
            declined: false,
            cancelled: false,
            description: None,
            organiser: None,
            attendees: Vec::new(),
            links: Vec::new(),
            attachments: Vec::new(),
            recurring_event_id: None,
        }
    }

    fn now(text: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(text).unwrap()
    }

    #[test]
    fn the_next_meeting_today_shows_its_time() {
        let events = [
            event("Later", "2026-12-18T17:00:00Z", 30),
            event("Sooner", "2026-12-18T15:00:00Z", 30),
        ];
        assert_eq!(
            next_line(&events, &now("2026-12-18T14:00:00+00:00")).as_deref(),
            Some("Next: Sooner · 15:00")
        );
    }

    #[test]
    fn a_meeting_under_way_reads_now_and_a_finished_one_is_skipped() {
        let events = [
            event("Done", "2026-12-18T12:00:00Z", 30),
            event("Running", "2026-12-18T13:45:00Z", 30),
        ];
        assert_eq!(
            next_line(&events, &now("2026-12-18T14:00:00+00:00")).as_deref(),
            Some("Now: Running · 13:45")
        );
    }

    #[test]
    fn another_day_shows_the_day_in_local_time() {
        let tomorrow = [event("Intro with Kim", "2026-12-19T10:00:00Z", 30)];
        assert_eq!(
            next_line(&tomorrow, &now("2026-12-18T20:00:00+01:00")).as_deref(),
            Some("Next: Intro with Kim · tomorrow 11:00")
        );
        let later = [event("Board", "2026-12-21T09:30:00Z", 60)];
        assert_eq!(
            next_line(&later, &now("2026-12-18T20:00:00+00:00")).as_deref(),
            Some("Next: Board · Mon 09:30")
        );
    }

    #[test]
    fn all_day_declined_and_cancelled_events_are_left_out() {
        let mut all_day = event("Holiday", "2026-12-18T15:00:00Z", 30);
        all_day.all_day = true;
        let mut declined = event("Declined", "2026-12-18T15:00:00Z", 30);
        declined.declined = true;
        let mut cancelled = event("Cancelled", "2026-12-18T15:00:00Z", 30);
        cancelled.cancelled = true;
        assert_eq!(
            next_line(
                &[all_day, declined, cancelled],
                &now("2026-12-18T14:00:00+00:00")
            ),
            None
        );
    }

    #[test]
    fn a_long_title_is_cut_short() {
        let events = [event(&"x".repeat(60), "2026-12-18T15:00:00Z", 30)];
        let line = next_line(&events, &now("2026-12-18T14:00:00+00:00")).unwrap();
        assert_eq!(line, format!("Next: {}… · 15:00", "x".repeat(40)));
    }

    #[test]
    fn the_head_line_keeps_the_start_time_until_the_recording_ends() {
        assert_eq!(head_line(&RecordingState::Stopped), None);
        let first = head_line(&RecordingState::Recording).unwrap();
        assert!(first.starts_with("Recording · started "));
        let paused = head_line(&RecordingState::Paused).unwrap();
        assert_eq!(paused.replace("Recording paused", "Recording"), first);
        assert_eq!(head_line(&RecordingState::Stopped), None);
    }

    #[test]
    fn each_recording_state_offers_the_right_lines() {
        let words = |state: RecordingState| -> Vec<&'static str> {
            state_items(&state).into_iter().map(|(_, t)| t).collect()
        };
        assert_eq!(words(RecordingState::Stopped), vec!["Record now"]);
        assert_eq!(
            words(RecordingState::Recording),
            vec![
                "Open notes",
                "Pause recording",
                "Stop recording",
                "Mark an action"
            ]
        );
        assert_eq!(
            words(RecordingState::Paused),
            vec!["Open notes", "Resume recording", "Stop recording"]
        );
        // While it is changing state nothing but Stop can be clicked.
        for state in [RecordingState::Pausing, RecordingState::Resuming] {
            let clickable: Vec<_> = state_items(&state)
                .into_iter()
                .filter_map(|(id, _)| id)
                .collect();
            assert_eq!(clickable, vec!["stop_recording"]);
        }
        for state in [RecordingState::Starting, RecordingState::Stopping] {
            assert!(state_items(&state).iter().all(|(id, _)| id.is_none()));
        }
        // Mark an action is only offered while words are being recorded.
        let marks = |state: RecordingState| {
            state_items(&state)
                .iter()
                .any(|(id, _)| *id == Some(MENU_MARK))
        };
        assert!(marks(RecordingState::Recording));
        assert!(!marks(RecordingState::Paused) && !marks(RecordingState::Stopped));
    }
}
