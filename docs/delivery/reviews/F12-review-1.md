# F12 review, round 1

Branch `feature/f12-upcoming` at `28943c2` (from `release/f10-f13` at `6362db6`). Reviewer: independent, read-only on code.

**Verdict: CHANGES REQUIRED** (0 blockers, 3 should-fix, 8 nits). One should-fix (S1) needs Stuart's decision before it can be fixed.

## Gates (run by the reviewer, macOS arm64, 6 Dec 2026)

| Gate | Result |
|---|---|
| `cargo test --lib` (ffmpeg link first on PATH, run alone) | **689 passed, 0 failed, 5 ignored**. The known flaky `open_actions_stay_fast_with_two_thousand_rows` passed this run. 46 `fork::upcoming` tests. |
| `three_thousand_past_meetings_are_handled_quickly` alone, `--nocapture` | list + detail + people over 3,000 meetings: **189 ms** in a debug build (three full loads, about 63 ms each). |
| `cargo clippy --lib` | exit 101 from `audio/capture/backend_config.rs:55` (known baseline), **151 warnings** (baseline). Only fork warning: `fork/export/service.rs:48` (known `large_enum_variant`). **Nothing under `src/fork/upcoming`.** |
| `rustfmt --edition 2021 --check` on the 8 changed fork files | no output, exit 0 |
| `npx tsc --noEmit` | no output, exit 0 |
| bun, one file at a time, all 16 test files under `tests/` | **16 files, 84 passed, 0 failed** (`fork-upcoming.test.ts`: 8) |
| `node tests/lib/onboarding-summary-model.test.mjs` | no output, exit 0 |
| `pnpm run build` | exit 0; `/people` 3.79 kB, `/upcoming` 1.43 kB |
| Migrations / backend | `git diff 6362db6..HEAD -- frontend/src-tauri/migrations backend` is empty |
| Dependencies | no change to `package.json`, `pnpm-lock.yaml` or `Cargo.toml` |
| Existing tests | none modified or deleted; only `tests/lib/fork-upcoming.test.ts` and new Rust test modules added |
| Forbidden files | `matching.rs`, `apply.rs`, `keychain.rs`, `fork/export/**`, `fork/actions/**`, `ForkActionRow.tsx`, `audio/**` untouched |

## Acceptance criteria

| # | Criterion | Status | Evidence |
|---|---|---|---|
| 1 | Next 7 days, no all-day/declined/cancelled; no section without a calendar | Met (see N2) | `service.rs:301-324`; tests `rows_leave_out_what_matching_would_not_use`, `the_range_ends_at_local_midnight_after_the_seventh_day`, `the_range_follows_a_clock_change`, `nothing_is_fetched_without_a_connected_calendar`; `ForkUpcoming.tsx:78` |
| 2 | Time, title, count, Met before, `#norecord` | Met | `rows_show_counts_badges_and_safe_links`, `met_before_and_internal_filter`; `ForkUpcoming.tsx:113-128` |
| 3 | 5-minute and on-focus refresh, at most once a minute; failed fetch keeps last events with note | Met on the data side (see N3); timers need Dev | `at_most_one_fetch_a_minute`, `a_failed_fetch_keeps_the_last_events_and_marks_them_stale`, `an_old_cache_is_stale_even_without_a_failure`; `ForkUpcoming.tsx:43-58` |
| 4 | Recurring meeting: last session's full summary, earlier with reasons, actions Mine/Theirs, tick works | Met for the tested case; **at risk, see S1** | `a_recurring_meeting_brings_its_history_and_actions`; `ForkUpcomingMeeting.tsx:128-148, 272-316` |
| 5 | New contact: "No previous meetings" | Met | `a_new_contact_has_no_previous_meetings`; `ForkUpcomingMeeting.tsx:268-269` |
| 6 | Three rules, order, exclusions, ten-item cap; title-only labelled and last | Met as the spec words it (S1 is about the spec's own ordering) | `history.rs` tests: `same_series_alone_matches`, `series_requires_the_same_account`, `shared_attendees_alone_match_and_count`, `names_match_only_when_an_email_is_missing`, `my_own_address_never_counts_as_shared`, `similar_title_alone_matches`, `the_strongest_rule_wins`, `later_meetings_and_the_same_event_are_left_out`, `the_last_meeting_prefers_rules_one_and_two_then_title`, `earlier_is_ordered_and_capped_at_ten` |
| 7 | Internal option hides internal events | Met (see N5) | `met_before_and_internal_filter`, `internal_events_are_recognised`; settings round trip `stored_settings_are_read_leniently` |
| 8 | People list with counts and last met; person page with meetings and open actions | Met | `people_are_counted_with_their_last_meeting`, `the_most_recent_non_empty_name_is_used`, `i_am_never_listed_and_keys_follow_the_rules`, `a_person_page_lists_their_meetings_and_open_actions` |
| 9 | Old `event_json` without `recurring_event_id` works | Met | `old_events_without_a_series_id_match_by_attendees_or_title`, `events_stored_before_the_series_id_still_load` |
| 10 | Calendar content never logged; cache cleared by `dev-build.sh`; only last fetch | Met | Only counts are logged (`service.rs:262, 269`, `commands.rs:35, 101`); `scripts/fork/dev-build.sh:50` lists `fork_upcoming_cache`; `the_cache_holds_only_the_last_fetch` |
| 11 | Works offline from the cache except Refresh, which fails quietly | Met | prep page reads only the cache and DB (`service.rs:358-438`); `ForkUpcoming.tsx:62-67, 92` |

Spec items outside the numbered list: Join only for `https:` (met as worded, but see S2); 3,000 meetings under 150 ms (measured 189 ms debug for three loads; the test only asserts under 5 s, see S3); attendee cap 30 with "and N more" (met, `ForkUpcomingMeeting.tsx:190, 249-254`); two accounts de-duplicated (met, `the_same_event_on_two_accounts_is_listed_once`); "(No title)" (met).

## Findings

### S1 (should-fix, needs Stuart's decision): "Last meeting" for a recurring meeting can be a different, more recent meeting

`history.rs:351-357` ranks rules 1 and 2 together by date, and `History::last` (`history.rs:261-263`) takes the first. This is what the spec text says ("the most recent match from rules 1-2"), but AC 4 says a recurring meeting shows "the **last session's** full summary". Example: weekly 1:1 with Ed every Monday; on Thursday Ed was one of 40 people at a recorded all-hands. On Monday the prep page shows the all-hands summary as "Last meeting" (reason "shared attendees"), and last Monday's 1:1 drops into "Earlier meetings". The test `the_strongest_rule_wins` asserts exactly this order. The rule-2 score (number shared) is computed but not used.

Options for Stuart (decision F12-8, suggested): (a) keep as the spec says; (b) **recommended**: the last meeting is the most recent same-series match when there is one, else the most recent shared-attendees match, else the most recent title match; "Earlier" keeps the spec order. (c) also rank rule 2 by number shared before date.

Fix for (b): in `Index::find` or `History::last`, prefer `Reason::SameSeries`; leave the rest of `earlier()` as ranked (minus the chosen one). Test: upcoming series event; past series occurrence on day 2; newer non-series meeting sharing one attendee on day 5; `last()` is the series one, `earlier()[0]` the day-5 meeting.

### S2 (should-fix): the Join button accepts any https host that contains a call-link substring

`service.rs:140-145` keeps `event.conference_url()` when it starts with `https://`. `conference_url()` (`calendar/model.rs:62-67`) takes the first link for which `is_call_link` is true, and `is_call_link` is a substring test (`contains("zoom.us/j/")` etc.). Links come from the description and location too (`calendar/google.rs:405-413`), and anyone can send an invite. These all get a prominent blue **Join** button and are opened by `open_external_url` (which only checks the scheme):

- `https://phish.example/zoom.us/j/123`
- `https://user:pw@evil.example/meet.google.com/abc`
- `https://evil.example/?u=meet.google.com/abc`

Checked and safe: `javascript:`, `HTTPS://` (Google's `uri` and `links_in` only accept lower-case `http`, and `open_external_url` re-checks the scheme), leading whitespace (`links_in` stops at whitespace). F12 cannot change `model.rs`, but `join_url` is F12's code.

Fix: in `join_url`, parse each of `event.links` with `url::Url` (already a dependency, used by `api.rs:1174`); accept the first that has scheme `https`, no username or password, and a host equal to or ending in `.` + one of `meet.google.com`, `zoom.us`, `slack.com`, and is a call link. Test: the three links above give `conference_url == None`; a real `https://us02web.zoom.us/j/1` and `https://meet.google.com/abc-defg-hij` still give a button; an event whose first call-like link is fake and second is real gets the real one.

### S3 (should-fix): the 3,000-meeting test cannot catch the regressions it is there for

`service.rs:1186-1252` replaces the spec's 150 ms with a 5 s wall-clock bound, and the deviation is not recorded. A per-meeting query (N+1) over 3,000 in-memory rows would still pass. Measured today: 189 ms for list + detail + people in a debug build, so the code itself is fine.

Fix (same pattern as `release/f10-f13` commit `c9be871` for the actions test): move the `past_meetings` and `summaries` SQL into consts and add an `EXPLAIN QUERY PLAN` test asserting that only `meetings` is scanned and that `fork_meeting_meta`, `fork_meeting_calendar` and `summary_processes` are searched by primary key; keep the loose time bound as a guard. Optionally count calls to `store::past_meetings` per command (one each). Ask the orchestrator to record the deviation (150 ms -> plan check plus loose bound) in `docs/delivery/DECISIONS.md`.

### Nits

- **N1** `forkUpcoming.ts:244-247`: the out-of-date note shows only the clock time. After a day offline it reads "as of 14:05" for yesterday's 14:05. Add the day when it is not today ("as of yesterday 14:05" or "as of Sat 5 Dec, 14:05"). Test in `fork-upcoming.test.ts` with a fetch from the day before.
- **N2** `ForkUpcoming.tsx:69-77`: without a calendar, the grey skeleton shows on every first load of the Meetings page and then disappears (a small layout jump; spec: "the section is not rendered at all"). Accepted in the click-through (step 27). Could render nothing until the first answer when the last answer was "not connected", or accept.
- **N3** `service.rs:251, 276-279`: after a failed manual Refresh on a cache younger than 5 minutes, the next ordinary call more than 60 s later returns `stale = false`, although the last attempt failed. Keep `stale` true while the throttle's last fetch is incomplete (until a complete fetch). Test: fetch ok at T; refresh fails at T+2 min; list(false) at T+3.5 min is still stale.
- **N4** `history.rs:156-200, 207-227` (F12-e): month and weekday words that are also first names, and standalone "am"/"pm", are removed: "Coffee with June" and "Coffee with Jan" both become "coffee with" and match as "Similar title"; "AM team sync" matches "Team sync"; "Interview – April Smith" matches "Interview – June Smith". Month and weekday removal is in the spec, labelled and ranked last, so low impact. Suggest removing these words (and am/pm) only when next to a number. "3rd party review" becomes "party review", which only matches itself: harmless.
- **N5** `history.rs:121-130`: the internal rule compares domains, so for a personal Gmail account every meeting with another Gmail user is "internal" and hidden when the option is on. Spec definition; worth telling Stuart (default is off).
- **N6** Duplication after the merge: F11's `ForkMarkdownView` (`ForkQuickActionPanel.tsx:93-107` on `release/f10-f13`) and F12's `ForkReadOnlySummary` (`ForkUpcomingMeeting.tsx:46-65`) are the same read-only BlockNote view; F11-m's "which addresses are mine" (`quick_actions/mail.rs`) and `history::Me` implement the same rule. Share them in a follow-up.
- **N7** (F12-g) `service.rs:319`: "Met before" is true for a title-only match, so a "Budget review" with entirely different people shows "Met before". This is the spec's wording ("any previous meeting"); the badge text suggests people. Tell Stuart, or restrict the badge to rules 1-2.
- **N8** Person keys: plus-addressing and aliases are not merged (`ed+x@client.com` and `ed@client.com` are two people; no shared-attendee match). As the spec defines keys; mention only. A name-only attendee entry for me (no email) would count as another person; Google always gives emails, so theoretical.

## Builder's minor choices

| ID | Choice | Judgement |
|---|---|---|
| F12-a | `usable` runs `matching::find` on one event | **Acceptable.** For a single event with `start..end` as the "recording", rule 3 of `find` (`matching.rs:118-124`) is true exactly when matching's private `usable` is, so it is the same test without editing `matching.rs` (forbidden). Fragile if `find` changes, but `rows_leave_out_what_matching_would_not_use` pins it. Zero-length events are left out, as matching does. |
| F12-b | End = local midnight starting today + 8 days | **Acceptable, not an off-by-one against the spec.** The spec says "to the end of the 7th day from today (today + 7 days)": with today as day 0 the 7th day is today + 7 and it ends at the midnight starting today + 8. So the list shows the rest of today plus 7 full days (8 calendar dates). DECISIONS F12-6 records the same reading. If Stuart reads "next 7 days" as 7 dates including today it would be one date fewer; mention under "behaves differently". DST and skipped midnights are handled and tested. |
| F12-c | `first_line` skips "## Meeting details" | **Acceptable.** That section is the same calendar facts in every summary (`calendar/details.rs:12`); showing it would make every first line identical. Tested. |
| F12-d | Stale note with no cache: "Your calendar could not be read just now." | **Acceptable.** The spec gives no text for that case. |
| F12-e | "am"/"pm" and ordinals removed from titles | **Acceptable with N4.** Ordinals are part of dates; "am"/"pm" go beyond the spec and give small false matches. |
| F12-f | Read-only summary via BlockNote, loaded with `next/dynamic`; 30-attendee cap | **Acceptable.** Same renderer family the app uses (`BlockNoteSummaryView`); `ssr: false` is needed for BlockNote in the static export; build passes. 30 is the spec's cap. See N6 for the duplicate after merge. |
| F12-g | "Met before" counts title-only matches | **Acceptable per spec**, see N7. |
| Deviation | 3,000-meeting test bound 5 s instead of 150 ms | **Should be replaced as S3**: add a query-plan assertion and keep a loose bound; record it. |

## Conventions, security, privacy, performance, accessibility

- Commands `fork_upcoming_*` / `fork_people_*` as in architecture §5; `Result<T, String>` with plain sentences (`commands.rs:16-19`); event `fork-upcoming` `{}`; `// FORK` markers on `lib.rs`, `fork/mod.rs`, `settings/page.tsx`, `ForkMeetingsHome.tsx`. Pattern follows `fork/actions` (pure modules, store, service with injected fetch and clock, thin commands).
- Tokens: F12 never touches the Keychain or tokens; `calendar::accounts` reads only the settings file. Errors returned to the UI are fixed sentences; logs carry only counts and `sqlx` causes.
- Query strings: `/upcoming?key=` and `/people?key=` are compared in memory with cached keys (`service.rs:366`, `service.rs:460`); never used in SQL or paths. Empty, very long, unicode or junk keys give the plain "no longer in your calendar" / "not in any of your recorded meetings" message. Empty `/people?key=` shows the list.
- Description is rendered as text (`whitespace-pre-wrap`, no `dangerouslySetInnerHTML`), from `trimmed_description()`.
- Emails: shown on the prep and People pages as the spec allows; nothing new is written to export files; "me" excluded from People and from shared-attendee matching (tests above).
- Performance: one fetch at a time (tokio mutex held across the fetch), at most one a minute; focus, visibility and the 5-minute timer only read the cache unless it is 5 minutes old, so no fetch storm. One query loads past meetings; summaries and actions are one query each (`json_each`). Calendar HTTP has a timeout (`calendar/google.rs:51`), so the mutex cannot hang for ever.
- Accessibility: rows are `next/link` links; badges are text; stale note inside `role="status"`; headings h1 > h2 > h3; focus moves to the h1 on the prep and People pages; filter has a label and a polite live count.

## Trial merge onto `release/f10-f13` (`84b4394`, includes F11)

Done in a temporary worktree, then aborted and removed. Conflicts:

| File | Resolution |
|---|---|
| `frontend/src-tauri/src/lib.rs` | Keep both: F11's `fork_quick_actions_*` lines, then F12's six `fork_upcoming_*`/`fork_people_*` lines. |
| `docs/fork/DECISIONS.md` | Keep both sections: "F11 decisions" then "F12 decisions". |
| `docs/fork/USER-GUIDE.md` (settings table) | Merge the two rows: `Calendar`: "Connect Google Calendar (see `CALENDAR-SETUP.md`); leave internal meetings out of Upcoming"; `Templates`: F11's "Your own summary layouts, and your own quick actions (import and export as JSON)". |

`fork/mod.rs`, `settings/page.tsx`, `CHANGELOG.md`, `SPEC.md` merged cleanly. With the conflicts resolved as above, the merged tree passed `npx tsc --noEmit` and `cargo check --lib` (only upstream warnings). Tests were not run on the merged tree.

## Only the Dev app can verify

The screens and focus, the 5-minute and on-focus refresh (log timing), Join opening the browser, ticking on the prep and People pages, the settings switch, the skeleton flash (N2), the stale note after a long offline gap (N1), and a real Google calendar (Stuart's checklist: compare the list with his calendar; open a recurring 1:1). Steps 25a-25e added to `docs/delivery/clickthrough/F12.md` (section 4a) for the cases the original steps missed.
