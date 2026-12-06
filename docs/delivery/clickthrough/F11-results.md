# F11 (and F10 after the F11 merge) Dev build and check results (6 December 2026)

Worktree `release/f10-f13` at `904b7e7` (contains the F11 merge `7e7f1c8` and the N9 fix merge `4910367`). Made-up data only. The real app and its data were not opened, read or launched. Microphone not used. No model runs were made.

**Screen control: access to "Notewright Dev" was granted, but both clicks I tried were stopped with "Click aborted (user interrupt)".** I took that as a stop, released the app and clicked nothing more. Only one screenshot exists (the Meetings list, `shots/f11-00-meetings.png`). Everything else below was checked through the Dev database, the Dev log and the files in `~/Documents/Meetings Dev`.

| Step | Result | What I saw |
|---|---|---|
| 1. Dev app not running | done | `pgrep -fl "Notewright Dev"` found nothing. |
| 2. Safety check before build | done | Dev `export_settings.json` → `settings.root` = `/Users/studavis/Documents/Meetings Dev`; `enabled` true, `re_export_on_edit` true, `run_after_enabled` false; separate folders empty. `~/Documents/Meetings Dev` is not a symlink. |
| 3. `scripts/fork/dev-build.sh` | done | Exit 0. Last lines: "==> Installing in /Applications", "==> Done: open "Notewright Dev" from Applications. Data: …/com.stigwart.notewright.dev Files: …/Documents/Meetings Dev". 21 compiler warnings (unused variables such as `error`), no errors. Installed bundle id `com.stigwart.notewright.dev`. No "cannot open data" message. |
| 4a. Safety check after build | done | `root` still `/Users/studavis/Documents/Meetings Dev`, not a symlink. |
| 4b. Made-up F11 meetings (app closed) | done | Dev DB backed up to `meeting_minutes.sqlite.before-f11-clickthrough`, then inserted: "QA quick actions" (`meeting-f11-qa`: summary with `## Decisions` / `## Next steps`, notes "- ask Ed about the deck", 4 transcript lines, one F10 action "Send the pricing deck", owner Ed, due 2026-12-11, at 30 s); "QA empty" (`meeting-f11-empty`, nothing); "QA long transcript" (`meeting-f11-long`, 2,500 lines, 438,890 characters, no summary or notes). |
| 4c. Launch, 30 s, migrations | done | `open -a "Notewright Dev"`; after 30 s the process (`/Applications/Notewright Dev.app/Contents/MacOS/notewright`) was still running. `_sqlx_migrations`: 21 rows, all `success` = 1, including `20261207000000` notes, `20261208000000` actions, `20261209000000` quick actions, `20261210000000` upcoming, `20261211000000` actions source. Checksums of the worktree migration files match the applied rows. |
| 4d. Log since launch | done | Log `~/Library/Application Support/com.stigwart.notewright.dev/logs-dev/Notewright Dev.log`, 95 new lines by the first check. 1 ERROR (`tauri_plugin_updater` "fail": expected, the Dev build points the updater at `localhost.invalid`), 0 WARN, 0 panics. Same counts after quitting. |
| 5a. Screen control | **partly** | Access granted (tier full). Screenshot of the Meetings list: the three QA meetings and the four F10 test meetings are listed; header shows **Open actions (3)** (D's two plus the new action on "QA quick actions"). Clicking "QA quick actions" was aborted twice by a user interrupt; stopped there. |
| 5b. F11 click-through (F11.md 1–48) | **not done** | No clicks after the interrupt. Not tested: the menu, panel states (running, result, notice, errors, cancelled, Escape dialog), any quick-action run, Save to meeting and the outputs list, Replace summary and undo, the settings card (new/edit/duplicate/delete/import/export), export of `outputs/*.md`, Open in Mail. |
| 5c. F10 click-through (F10.md) | **not done** | Same reason. F10 data checks below. |
| 5d. Database | done | `fork_meeting_outputs`: 0 rows; `fork_summary_undo`: 0 rows (correct, nothing was run or saved). `fork_actions`: `meeting-f10-d` 2 rows, `meeting-f11-qa` 1 row. `fork_action_runs`: only `meeting-f10-d` `failed`. No quick-action settings file exists yet (no saved prompts). |
| 5e. Files | done | On launch the app exported the three QA meetings (`051226 0958 QA quick actions`, `051226 1100 QA empty`, `051226 0503 QA long transcript`). Their `raw/meeting.json` has `"outputs": []` next to `actions` and `decisions` (EXPORT-FORMAT: "An empty array when there are none"). "QA quick actions" `meeting.json` `actions` = `Send the pricing deck`, Ed, `2026-12-11`, at 30; its `summary.md` front matter still ends with the F10 `actions:` list (every string quoted, `at: 30`, `done: false`) and `decisions: []`, and has no `outputs` key. No `outputs/` folder anywhere (none saved). `meetings.jsonl`: `open_actions` 1 for QA quick actions, 0 for QA empty and QA long transcript. The four F10 folders were not rewritten (no edits since the F10 check), so their `meeting.json` has no `outputs` key yet; that is their export from the F10 build. `export_outputs` is not in the Dev settings file; the code default is on. |
| 5f. Log privacy | done (partial) | `grep` of the Dev log for "pricing deck", "launch the beta", "ask Ed": 0 matches. Only an "Exported meeting meeting-f11-qa to …" line mentions the meeting. No quick action ran, so F11.md step 48 is not fully checked. |
| 6. Quit | done | `osascript … quit`; process gone. Dev app, its data, `~/Documents/Meetings Dev`, the F10 and QA made-up meetings and the backup `meeting_minutes.sqlite.before-f11-clickthrough` left in place. |

## Faults found

None in what could be checked.

## Still to do (needs screen control or Stuart)

All of F11.md steps 1–48 and F10.md steps 3–49 that need clicking. The three QA meetings are ready in Dev for them. Steps 13 (Open in Mail) and 5 (during a recording) are owner-only.
