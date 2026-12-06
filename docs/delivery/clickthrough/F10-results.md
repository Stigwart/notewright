# F10 click-through results in Notewright Dev (6 December 2026)

Worktree `release/f10-f13` at `0ab90b4` (contains the F10 merge `6362db6`; `0ab90b4` only adds a state note). Made-up data only. The real app and its data were not opened, read or launched. Microphone not used.

**Screen control was not available**: the request for access to "Notewright Dev" got no answer before it timed out. Nothing was clicked and no screenshots were taken. Everything below was checked through the Dev database and the files in `~/Documents/Meetings Dev`.

| Step | Result | What I saw |
|---|---|---|
| 1. Dev app not running | done | `pgrep -fl "Notewright Dev"` found nothing. |
| 2. Safety check before build | done | `export_settings.json` → `root` = `/Users/studavis/Documents/Meetings Dev`; `enabled` true, `re_export_on_edit` true, `run_after_enabled` false. |
| 3. `scripts/fork/dev-build.sh` | done | Exit 0. Last lines: "Installing in /Applications", "Done: open "Notewright Dev" from Applications. Data: …/com.stigwart.notewright.dev Files: …/Documents/Meetings Dev". Only Rust "unused variable" warnings. Installed bundle id `com.stigwart.notewright.dev`. |
| 4. Safety check after build | done | `root` still `/Users/studavis/Documents/Meetings Dev`. |
| 5. Launch, migrations | done | App started (pid seen). `_sqlx_migrations` top: `20261211000000` success 1, then `20261210000000`, `20261209000000`. `fork_actions` has column `source_text`. |
| 6. Quit, insert made-up meetings | done | Quit with osascript; process gone. DB backed up to `meeting_minutes.sqlite.before-f10-clickthrough`, then the fixtures of F10.md §0 inserted (meetings A–D, ids `meeting-f10-a` … `meeting-f10-d`). Meeting A's notes were extended with `- [ ] Réserver la salle à Zürich pour Chloé` and `- [ ] Order the cake 🎂 for Friday` (8 lines, 8 line times). Read back correctly. |
| 7. Click-through | **not done** | No screen control (see above). Summary provider in Dev settings is local (`builtin-ai`, `qwen3.5:4b`), so one extraction would have been allowed, but extraction can only be started from the app's screen. Not tested: every 📷 step of F10.md (1–49), extraction on A (accented/emoji checkbox lines → actions), editing, ticking, Open actions page, re-extraction, failure/quit states, VoiceOver. |
| 8a. Database after relaunch | done | No extraction runs on launch (correct: only after a summary or a click). `fork_actions`: D's two rows unchanged (`Chase the invoice`, Me, owner_is_me 1, due 2026-11-28, origin notes, edited 1, position 0; `Say "hi": #1 – then 🎉`, O'Brien, due_text "end of the quarter", origin manual, position 1), `source_text` empty. `fork_decisions`: none. `fork_action_runs`: only D, `failed`, "The model's answer could not be read." |
| 8b. Files | done | On launch the app exported all four made-up meetings into `~/Documents/Meetings Dev` (folders `041226 0957 F10 test – Pricing sync`, `031226 0900 F10 test – Empty catch-up`, `021226 0859 F10 test – No summary`, `011226 1400 F10 test – Failed run`). D's `summary.md` front matter ends with `actions:` (both actions, every string quoted, `due: "2026-11-28"`, `at: null`, `done: false`, `Say \"hi\": #1 – then 🎉` escaped) and `decisions: []`. Ruby `YAML.safe_load` parses it and prints `["Chase the invoice", "Say \"hi\": #1 – then 🎉"]` (needs `ruby -Eutf-8`; with the default US-ASCII locale Ruby fails to read the file, not a fault in the file). A and B `summary.md`: `actions: []`, `decisions: []` (A has never been extracted). C has no `summary.md`. `raw/meeting.json`: `actions`/`decisions` arrays present in all four; D's two actions have keys `at, done, due, due_text, id, owner, owner_is_me, task`. `meetings.jsonl`: `open_actions` = 2 for D, 0 for A, B, C. `grep -r source_text` over the folder: no match. No `actions:`/`decisions:` in any `transcript.md` or `notes.md`. |
| 9. Quit, leave in place | done | App quit; not running. Dev app, data folder, `~/Documents/Meetings Dev` and the made-up meetings left in place. |

## Faults found

None in what could be checked. Observation, not F10: the exported folder names and `start` for A (`09:57:49`) and C (`08:59`) are earlier than the inserted `created_at`; the export appears to treat `created_at` as the end of the recording and subtract the transcript length. Not investigated.

## Still to do (needs screen control or Stuart)

All of F10.md steps 3–49 that need clicking, in particular: one extraction on meeting A (checks that the accented and emoji checkbox lines become actions with `origin = notes`, `owner_is_me = 1`, and that `source_text` is stored in the database but appears neither on screen nor in the files).
