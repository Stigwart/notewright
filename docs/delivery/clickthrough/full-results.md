# Full Dev build and click-through results (6 December 2026)

Worktree `release/f10-f13` at `3322b7a` (contains `1d7b07a`, P-13). Made-up data only. The real Notewright was running (pid 99154) and was left alone; its data folder and `~/Documents/Meetings` were not opened, listed or read. No recording, microphone, audio device, calendar sign-in or export-folder change.

**Part C (on-screen click-through) was not done**: the request for screen control of "Notewright Dev" got no answer within the time limit and its approval card closed. Per the instructions I stopped Part C there. Nothing was clicked, no screenshots were taken, and no quick action was run, so **no mail draft was opened**.

## Part A: build

| Step | Result | What I saw |
|---|---|---|
| 1. Dev app not running | done | `pgrep -fl "Notewright Dev"` found nothing; only the real app (pid 99154). Nothing to quit. |
| 2. `scripts/fork/dev-build.sh` (no flags) | done, exit 0 | Export guard (first real run) printed exactly: `==> Checking where Notewright Dev saves meeting files` then `Dev files go to /Users/studavis/Documents/Meetings Dev`. No STOPPED. MCP server built (`Finished release … in 5.26s`). The new hash lines print nothing to the log; they wrote `frontend/src-tauri/binaries/notewright-mcp.sources-sha256` = `b74eabf8…4233d6` (git-ignored; `git status` clean afterwards). Build then installed: `==> Installing in /Applications`, `==> Done: open "Notewright Dev" …`. 25 compiler warning lines (unused imports `perf_debug`/`perf_trace`/`std::io::Read`, unused `error` variables), no errors. No "cannot open data" message. |
| 3a. Dev `export_settings.json` | done | Ordinary file (not a link). `root` = `/Users/studavis/Documents/Meetings Dev`; `enabled` true, `re_export_on_edit` true, `run_after_enabled` false; `export_outputs` absent (code default on). `~/Documents/Meetings Dev` is a real folder, not a symlink. |
| 3b. Launch | done | `open -a "/Applications/Notewright Dev.app"`; after 30 s running as pid 22249 (`/Applications/Notewright Dev.app/Contents/MacOS/notewright`). |
| 3c. Migrations | done | `_sqlx_migrations`: 21 rows, 21 success, newest `20261211000000`. |
| 3d. Log since launch | done | 90 new lines: 79 INFO, 10 DEBUG, 1 ERROR, 0 WARN, 0 panic. The ERROR is `tauri_plugin_updater` "failed to check for…" (expected: the Dev updater points at `localhost.invalid`). |
| 3e. Bundle and signature | done | Bundle id `com.stigwart.notewright.dev`; `codesign --verify --deep --strict` on the app: OK. `Contents/MacOS/notewright-mcp` present, executable, 4.6 MB; `codesign -dv`: `Identifier=notewright-mcp`, `Authority=Notewright Signing`; `--verify --strict`: "valid on disk", "satisfies its Designated Requirement". |
| 3f. MCP over stdio (Dev data dir only) | done | `initialize` → `server: notewright 2025-06-18`. `tools/list` → `get_meeting, list_actions, list_meetings, list_people, search_meetings`, all `readOnlyHint` true. `list_meetings` (limit 50) → `isError: False`, `total: 10`. stderr 0 bytes. SHA-1 of every file in `~/Documents/Meetings Dev` identical before and after. No `claude mcp add`, no Claude configuration touched. |

The 10 meetings the server lists are the Dev folder's index: the 7 made-up meetings in the Dev database (4 "F10 test – …", "QA quick actions", "QA empty", "QA long transcript") plus 3 older Dev exports no longer in the Dev database ("051226 22:50 Recording", "051226 22:45 Version 1.0.5 Testing Meeting", "Q1 Planning Meeting Summary"). See oddity 1.

## Part B: fixtures

| Step | Result | What I saw |
|---|---|---|
| App closed, backup | done | Dev quit with osascript; process gone. Backup `meeting_minutes.sqlite.before-full-clickthrough` in the Dev data folder. |
| F12 seed (F12.md §0 step 2, verbatim) | done | Printed "made-up data written". Backups `meeting_minutes.sqlite.before-f12-clickthrough` and `calendar_settings.json.before-f12` (the Dev file existed and was `{}`). Added meetings `meeting-f12-w1` "F12 test – Ed 1:1 (old)", `-w2` "F12 test – Ed 1:1", `-t1` "261126 17:15 Ed / Me weekly", `-f1` "F12 test – Fay intro", their calendar rows, summaries and 3 actions. Dev `calendar_settings.json` now `{"accounts": [{"email": "f12-test@example.com", "needs_sign_in": false}]}`. No calendar sign-in. |
| F12 join-safety events (F12.md 25a) | done | Six "Join check …" events added to the cache: `fork_upcoming_cache` holds 15 events, `fetched_at` 2026-12-06T16:55:00Z (20 min before seeding). |

F10/F11 fixtures from earlier runs are unchanged.

## Part C: click-through

| Feature | Steps done | Note |
|---|---|---|
| F11 quick actions | 0 | Screen control not granted (timed out). |
| F12 upcoming / people | 0 | Same. |
| F13 Settings → Integrations | 0 | Same. Server side checked over stdio (Part A 3f). |
| F10 steps 11 onward | 0 | Same. |

## Faults and oddities

1. **should-fix (to decide): the MCP server lists meetings that are no longer in the app.** `list_meetings` returns 10 from the Dev folder's `meetings.jsonl`, 3 of them from earlier Dev builds whose database rows are gone (the Dev data was reset since). The app shows 7. This is by design if the server only reads the folder, but a user who deletes a meeting in the app and keeps its files would still see it through Claude. Worth checking how a deleted meeting is marked in `meetings.jsonl` and whether the server skips it. Evidence: Part A 3f titles list.
2. **nit: the new source-hash step is silent.** `dev-build.sh` prints no line for the MCP sources hash; it only writes `notewright-mcp.sources-sha256`. If a visible line was intended, it is not there.
3. **nit (carried over): 25 compiler warnings** (unused imports/variables), same kind as earlier builds.

No blocker found in what could be checked.

## Not done and why

- All of Part C (F11 menu, runs, cancel/try again, save/open outputs, replace/undo, empty and long meetings, settings card, Open in Mail; F12 Upcoming, prep page, ticking there, People, internal-meetings switch, stale note, Join; F13 Integrations card, Test, command texts, copy buttons; F10 steps 11–49): screen-control access request timed out with no answer.
- Owner-only steps were not attempted.

## Data left in place

Dev app, its data, `~/Documents/Meetings Dev` and all made-up meetings kept. The F12 made-up meetings, cache and made-up calendar account are left in Dev for the next attempt; to undo them, with Dev quit: `mv "…/com.stigwart.notewright.dev/meeting_minutes.sqlite.before-full-clickthrough" "…/meeting_minutes.sqlite"` and `mv "…/calendar_settings.json.before-f12" "…/calendar_settings.json"`. Dev was left quit.
