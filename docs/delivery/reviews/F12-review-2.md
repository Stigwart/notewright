# F12 review, round 2

Branch `feature/f12-upcoming` at `c6bbdc1`. Scope: `449c97c..c6bbdc1` (b4deb3f S2, be40848 S3, 56c71dd N3, ccd8e58 N1, cb19684 N4, 9fa3622 N2, c6bbdc1 F12-8 / P-11), plus one overall pass. Reviewer: independent, read-only on code.

**Verdict: PASS** (0 blockers, 0 should-fix, 6 new nits). All three round-1 should-fix findings are fixed and tested. Two of the new nits are one-line spec fixes the lead may want before merge (R2-N3, R2-N4).

## Gates (run by the reviewer, macOS arm64, 6 Dec 2026)

| Gate | Result |
|---|---|
| `cargo test --lib` (ffmpeg link first on PATH, run alone) | **698 passed, 0 failed, 5 ignored**. 55 `fork::upcoming` tests. The flaky `open_actions_stay_fast_with_two_thousand_rows` passed this run. |
| `the_views_use_the_indexes_and_a_fixed_number_of_queries` `--nocapture` | plans: cache `SEARCH fork_upcoming_cache USING INTEGER PRIMARY KEY`; past meetings `SCAN m`, `SEARCH mm/c/sp USING INDEX sqlite_autoindex_…_1 (meeting_id=?)`; summaries `SEARCH summary_processes USING INDEX …` + `SCAN json_each`. Queries per view (list, prep, people, person): **[2, 4, 1, 2]** for 30 and 3,000 meetings. |
| `three_thousand_past_meetings_are_handled_quickly` `--nocapture` | list + detail + people over 3,000 meetings: **206 ms** debug (three full loads). |
| `cargo clippy --lib` | exit 101 from `audio/capture/backend_config.rs:55` (known baseline), **151 warnings** (baseline). Only fork warning: `fork/export/service.rs:48` (known). **Nothing under `src/fork/upcoming`.** |
| `rustfmt --edition 2021 --check` on the 3 Rust files changed since `449c97c` | no output, exit 0 |
| `npx tsc --noEmit` | no output, exit 0 |
| bun, one file at a time, every file under `tests/` (16 files) | **16 files, 87 passed, 0 failed** (`fork-upcoming.test.ts`: 11) |
| `node tests/lib/onboarding-summary-model.test.mjs` | no output, exit 0 |
| `pnpm run build` | exit 0; `/people` 4.08 kB, `/upcoming` 1.43 kB |
| Migrations / backend / dependencies | `git diff 449c97c..HEAD` (and `6362db6..HEAD`) empty for `backend/`, `frontend/src-tauri/migrations/`, `package.json`, lock files, `Cargo.toml` |
| Tests weakened or deleted | none. `the_strongest_rule_wins` (`history.rs:813`) keeps its original assertion unchanged and adds the F12-8 `last()`/`earlier()` assertions; the one changed frontend line (`fork-upcoming.test.ts`, stale note) only passes a fixed `now`. `three_thousand_…` kept, with its data set-up moved into `fill()`. |

## Round-1 findings

| ID | Status | Evidence |
|---|---|---|
| S1 (last meeting) | **Fixed as decided (P-11 / F12-8)** | `history.rs:323-347`; tests `the_last_meeting_is_the_same_series_before_a_newer_shared_one` (Ed 1:1 vs a 41-person all-hands), `without_a_series_match_the_last_meeting_shares_attendees`, `without_an_attendee_match_the_last_meeting_shares_the_title`, `with_no_match_there_is_no_last_meeting`, `an_older_series_match_is_last_and_earlier_still_holds_ten` |
| S2 (Join link) | **Fixed** | `service.rs:148-181`; test `only_a_genuine_call_link_gets_a_join_button` (17 refused, 8 accepted, fake-then-real); frontend second guard `forkUpcoming.ts:129-144`, `ForkUpcomingMeeting.tsx:221` |
| S3 (3,000 meetings) | **Fixed** | shared SQL consts `store.rs:20-35` used by production `cache`, `past_meetings`, `summaries`; plan and count test `service.rs:1449`; recorded as D-14 |
| N1 (stale note day) | **Fixed** | `forkUpcoming.ts:292-309`; test "the stale note gives the day…" (today, yesterday, older) |
| N2 (placeholder flash) | **Fixed** (once per change, see below) | `ForkUpcoming.tsx:33-35, 81`; `forkUpcoming.ts:259-289`; test "the last \"not connected\" answer is remembered…" incl. throwing storage |
| N3 (stale after failed refresh) | **Fixed** | `service.rs:239, 297-321`; test `the_list_stays_stale_until_a_fetch_succeeds` |
| N4 (month/weekday names) | **Fixed, small residue (R2-N2)** | `history.rs:219-286`; test `month_and_day_words_stay_unless_part_of_a_date_or_time` |
| N5 (Gmail "internal") | Open, spec behaviour; tell Stuart | unchanged |
| N6 (duplicate read-only view / "me" rule after merge) | Open, follow-up | unchanged |
| N7 ("Met before" on title-only) | Open, spec behaviour; tell Stuart | unchanged |
| N8 (plus-addressing) | Open, mention only | unchanged |

## Checks

### 1. S2 Join link: attempts to defeat `join_url`

I copied `is_genuine_call_link` and `is_call_link` verbatim into a scratch crate on the same `url` 2.5.8 and ran these. `open_external_url` (`api/api.rs:1173-1191`) re-parses with the same crate and opens `url.as_str()`, the WHATWG-normalised form, so what is checked is what is opened: no parser gap between the check and the opener.

| Input | Result | Why |
|---|---|---|
| `https://zoom.us./j/1` (trailing dot) | refused | host `zoom.us.` is not equal to / under `zoom.us` (safe, a real link never has it) |
| `https://ZOOM.US/j/1`, `https://US02WEB.Zoom.US/j/1` | accepted | lowercased; genuinely Zoom |
| `https://xn--zom-ted.us/j/1`, `https://zооm.us/j/1` (Cyrillic о) | refused | punycode host differs |
| `https://ｚｏｏｍ.us/j/1`, `https://zoom。us/j/1`, `https://zoom%2eus/j/1`, `https://zoom.us​/j/1` | accepted | IDNA maps all to `zoom.us`, and the opener gets `https://zoom.us/j/1`: genuinely Zoom |
| `https://evil%2eexample%2fzoom.us/j/1` | refused | parse error |
| `https://[::1]/zoom.us/j/1`, `https://127.0.0.1/…`, `https://0x7f.1/…` | refused | not `Host::Domain` |
| `https://zoom.us@evil.example/` | refused | user name present, host evil |
| `https://evil.example#@zoom.us/j/1`, `https://evil.example\@zoom.us/j/1`, `https://evil.example\zoom.us/j/1` | refused | host `evil.example` |
| `https://zoom.us\@evil.example/j/1` | refused | host zoom.us but path `/@evil.example/j/1` is not a call path; would open zoom.us anyway |
| `https:\\zoom.us\j\1`, `https:zoom.us/j/1` | accepted | normalised to `https://zoom.us/j/1` before opening |
| tab or newline anywhere, leading/trailing space | refused | whitespace/control check (`service.rs:149`) |
| `https://zoom.us/j/../../redirect?u=…`, `https://slack.com/huddle/../../redirect?url=…` | refused | path normalised before the call-pattern test |
| `https://meet.google.com/linkredirect?authuser=0&dest=https://evil.example` | **accepted** | see R2-N1 |
| `https://zoom.us/j/1#@evil`, `https://evil.zoom.us/j/1` | accepted | still Zoom (any `*.zoom.us` tenant subdomain is Zoom-hosted) |
| 200,000-character Zoom link | accepted in 20 ms (debug) | no pathological cost |
| fake first, real second | real one | `service.rs:174-181`, and the unit test |

Teams is absent from `CALL_HOSTS`, as `is_call_link` does not recognise it. Frontend: `forkIsHttpsUrl` refuses non-`https:`, user/password and untrimmed strings; `forkOpenExternal` refuses before invoking; the opener is `open::that` (an argument vector, no shell). No blocker or should-fix.

### 2. S3 plan and count

The assertions are real: the test reads `EXPLAIN QUERY PLAN` of the same `pub(super) const` SQL that `store::cache`, `past_meetings` and `summaries` run, requires `SEARCH … PRIMARY KEY | sqlite_autoindex` for `mm`, `c`, `sp`, `summary_processes` and the cache, exactly one `SCAN` (of `m`) in the past-meetings plan, and no `SCAN` other than `json_each` in the summaries plan. Dropping a join key or index would turn a `SEARCH` into `SCAN`/`AUTOMATIC INDEX` and fail. Calling `store::summaries` or `past_meetings` per meeting would raise the count and fail `few == many` and `[2, 4, 1, 2]`. The count is opt-in (see R2-N5).

`SCAN meetings` at 3,000: I agree it is acceptable. It is one sequential read of 3,000 rows with key lookups for the three joins; the measured cost of three complete loads (including JSON parsing of every matched event and all matching) is 206 ms in a debug build, so about 70 ms each, well inside 150 ms per view even before release optimisation. An index cannot help a query that must return every row.

### 3. P-11 / F12-8

`last_index` picks the first match of `SameSeries`, else `SharedAttendees`, else `SimilarTitle`. This is correct because `find` sorts by strength group, then date descending (`history.rs:430-436`), so the first of each reason is its newest. Checked:

- Series older than a newer attendee match: series is last; the attendee match is first in Earlier (test).
- No series: newest shared-attendees, ahead of a newer title-only match (test). No attendees: newest title (test). No match: no last meeting, empty Earlier (test).
- The chosen one is left out of Earlier exactly once (filter by index, not by id, so a duplicate id cannot be dropped twice); Earlier still holds ten when the last meeting is the oldest (test).
- A meeting matching several rules is labelled by its strongest and appears once (`find` returns one `Found` per entry).
- Deleted meetings are not in `meetings`; previews are filtered (`store.rs`); future-dated recordings and the same event id are excluded (`history.rs:409-410`, existing test). An in-progress recording that started after the upcoming event's start is excluded; one that started before counts, as the spec says. Times are compared as UTC `DateTime`s, so no time-zone edge in matching.
- Actions still come from every match (`service.rs:437-442`), unaffected.
- `the_strongest_rule_wins` was not weakened: the original `ids()` assertion is unchanged; only `last()`/`earlier()` assertions were added.
- Spec (`F12.md:99-100`), AC4 (`F12.md:120`), USER-GUIDE, CHANGELOG and `docs/fork/DECISIONS.md` F12-8 all say the same thing as the code.

### 4. N1, N2, N3, N4

- N1: `forkStaleNote(fetched_at)` is computed at render; the list re-renders on every poll, focus and event, so the wording follows the clock. A fetch time in the future (clock change) shows the time only (`days <= 0`). No new timers or listeners; the existing ones are cleaned up (`ForkUpcoming.tsx:61-66`).
- N2: `localStorage` holds only `fork-upcoming-connected` = `yes`/`no` (`forkUpcoming.ts:259-289`); no calendar data. Storage errors fall back to the old placeholder. Residue: the first opening after disconnecting still flashes once (the stored answer is still "yes"); every later opening does not. Click-through step 27 updated.
- N3: an `AtomicBool` set on every real fetch, cleared only by a complete one. A `replace_cache` error after a complete fetch clears the flag but returns an error to the caller, so nothing stale is shown as fresh.
- N4 (scratch run of the real `normalise_title`):

| Title | Normalised |
|---|---|
| Weekly sync 3 June | `weekly sync` |
| Sync – June 3rd, 2pm | `sync` (trivial) |
| 1:1 Jan <> Stu | `stu` (trivial) |
| 1:1 Jan <> Stuart Davis / 1:1 June <> Stuart Davis | both `stuart davis` (R2-N2) |
| May review | `may review` |
| Sat nav project | `sat nav project` |
| Standup 09:30 AM | `standup` (trivial) |
| Réunion 3 juin / Réunion juillet | `réunion juin` / `réunion juillet` (English names only, as before) |
| Monday team standup / Team standup | no longer equal (R2-N3) |

### 5. Regression sweep

- Privacy: the only new output lines are `println!` in tests (plans and counts). The new frontend error text is fixed ("Only https links can be opened."). No titles, names, emails, notes or summaries are logged; no token code touched.
- `// FORK` markers: no upstream file changed in this round; markers from round 1 are intact in `lib.rs`, `fork/mod.rs`, `settings/page.tsx`, `ForkMeetingsHome.tsx`.
- `backend/` untouched; no migration added or edited; no new dependency (`url` was already used by `api.rs`).
- Accessibility: Join is still a real `<button>`; hiding it for a refused link removes nothing a keyboard user could reach; the stale note stays inside `role="status"`; the quiet first load renders nothing (no empty landmark).

## New findings

No blockers, no should-fix.

- **R2-N1 (nit)** `service.rs:169`: any path on `meet.google.com` counts as a call, because `is_call_link` matches `meet.google.com/`. So `https://meet.google.com/` and Google's own `https://meet.google.com/linkredirect?dest=…` get a Join button. The host is Google's and Google shows its own redirect notice, so the risk is low. Fix if wanted: for `meet.google.com` require a path of the meeting-code form (`/abc-defg-hij`, `/lookup/…`). Test: those two links give `None`; `https://meet.google.com/abc-defg-hij` still gives a button.
- **R2-N2 (nit)** `history.rs:219-286`: the digits of "1:1" count as a number, so a month-name first name right after it is removed: "1:1 Jan <> Stuart Davis" and "1:1 June <> Stuart Davis" both normalise to `stuart davis` and match as "Similar title" (labelled, ranked last). Fix if wanted: only treat a date word as part of a date when the adjacent number is a plausible day (1-2 digits not joined by `:`), a year (4 digits) or an ordinal. Test: those two titles have different `title_key`s, and "Weekly sync 3 June" still gives `weekly sync`.
- **R2-N3 (nit, docs)** `docs/specs/F12.md:95` still says normalising removes "month and weekday names" outright. The code now removes them only as part of a date or time, so "Monday team standup" no longer matches "Team standup". Update the spec sentence (and note it as a builder choice) so AC 6 "exactly" holds against the text.
- **R2-N4 (nit, docs)** `docs/specs/F12.md:141` says "Decision to be recorded by the lead"; it is now D-14. Point to it.
- **R2-N5 (nit)** `store.rs:36-52`, `service.rs:483-493`: the query count is opt-in (`count_query()` in each store function and in the actions wrapper). A new direct `sqlx` call, or a loop over `actions_store::open_actions_for` that bypasses the wrapper, would not be counted. Acceptable as is; a comment saying "every query in the views must call `count_query`" would help the next person.
- **R2-N6 (nit)** `ForkUpcoming.tsx:35`: after disconnecting the calendar the placeholder still flashes on the first opening (the stored answer is still "yes"). Expected from the design; noted in click-through step 27.

## Trial merge onto `release/f10-f13` (`30d8e8d`)

Done in a temporary detached worktree under the session scratchpad (set up with `scripts/fork/setup-worktree.sh`), then aborted and removed; the release worktree was not touched. The same three conflicts as round 1:

| File | Resolution |
|---|---|
| `frontend/src-tauri/src/lib.rs` | Keep both: F11's `fork_quick_actions_*` lines, then F12's six `fork_upcoming_*` / `fork_people_*` lines. |
| `docs/fork/DECISIONS.md` | Keep both sections: "F11 decisions", then "F12 decisions" (now with F12-8). |
| `docs/fork/USER-GUIDE.md` (settings table) | Merge the rows: Calendar "Connect Google Calendar (see `CALENDAR-SETUP.md`); leave internal meetings out of Upcoming"; Templates "Your own summary layouts, and your own quick actions (import and export as JSON)". |

`CHANGELOG.md`, `SPEC.md`, `fork/mod.rs`, `settings/page.tsx` merged cleanly. On the merged tree: `npx tsc --noEmit` exit 0, no output; `cargo test --lib` **787 passed, 0 failed, 5 ignored**. The release branch has since moved to `cb04bfd` (state commits); not re-tried.

## Click-through

`docs/delivery/clickthrough/F12.md` updated: 25a now has a look-alike host, a genuine Zoom link (Join shown) and fake-then-real (the real one opens); 25b gives the exact "yesterday" and dated wording; new 25f checks F12-8 with a newer workshop that shares Ed; 27 explains the one-time flash after disconnecting.

## Consolidated open nits

N5, N7 (tell Stuart: spec behaviour), N6 (share code after merge), N8 (mention only), R2-N1 to R2-N6 above. None blocks merging.

## Only the Dev app can verify

The screens, Join opening the browser for a genuine link, the stale wording on screen, the no-flash behaviour, the F12-8 order on the prep page (step 25f), and a real Google calendar (Stuart's checklist).
