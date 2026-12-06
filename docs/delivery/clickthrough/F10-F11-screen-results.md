# F10/F11 on-screen click-through in Notewright Dev (6 December 2026, retry)

Installed Dev build from `release/f10-f13`, not rebuilt. Made-up data only. The real Notewright was running (pid 99154) and was not touched; its folders were not opened. No recording, microphone, audio device, calendar or export-folder change. Screen control: `app_*` tools on `com.stigwart.notewright.dev` only (granted, tier full).

**Stopped early.** After F10 step 10, two clicks in a row (20 s apart) came back "Batch aborted (user interrupt)". Per the instructions I stopped clicking, quit the Dev app and released it. F11 was not reached.

## Set-up

- Safety check: Dev `export_settings.json` `root` = `/Users/studavis/Documents/Meetings Dev`, not a symlink; `enabled` true, `re_export_on_edit` true, `run_after_enabled` false.
- **Fixture fix needed (made-up data added).** The first look showed "No Summary Generated Yet" on meetings A and D even though they have a `completed` row in `summary_processes`. Cause: `get_summary_data_for_meeting` (`database/repositories/summary.rs:81`) joins `summary_processes` to `transcript_chunks`, and the click-through fixtures (F10.md §0, F11 set-up) insert no `transcript_chunks` row. With the app closed and the DB backed up to `meeting_minutes.sqlite.before-f10f11-screen`, I added one `transcript_chunks` row each for `meeting-f10-a`, `meeting-f10-b`, `meeting-f10-d`, `meeting-f11-qa` (empty text, model `builtin-ai` / `qwen3.5:4b`). After relaunch A and B showed their summaries. Shots f10-03/f10-04 (meeting D) were taken before this fix and still show "No Summary Generated Yet" above the section.

## F10 steps

| Step | Result | What I saw |
|---|---|---|
| 3. Meetings list | done | The 4 "F10 test – …" and 3 "QA …" meetings listed. `f10-01` |
| 4. Open actions count | done | Header **Open actions (3)** (D's two plus the QA action). After A's extraction it read **Open actions (6)** (3 open in A). `f10-01` |
| 5. C, no summary | done | Summary tab shows "No Summary Generated Yet"; no "Actions & decisions" section. `f10-02` |
| 6. D, failed run | done | **Actions & decisions**; amber "Couldn't extract actions – **Try again**", line "The model's answer could not be read."; ACTIONS: "Chase the invoice" chip **Me**, "Due Sat 28 Nov – overdue" in red; "Say "hi": #1 – then 🎉" chip **O'Brien**, "Due end of the quarter"; **Add action**, **Add decision**; no "Extract again". `f10-03`, `f10-04` |
| 7. A, never extracted | done | Only **Extract actions and decisions**. `f10-05` |
| 8. Extract on A | done | "Finding actions and decisions…" with spinner; **Extract again** greyed; Add action/Add decision shown while running. `f10-06`. Finished in 8 s (13:09:22 → 13:09:30). On screen and in DB, ACTIONS: "Share the agenda" (ticked, struck through, Me, 00:05); "Send Ed the numbers" (Me, 00:30, **Due Fri 11 Dec**); "Réserver la salle à Zürich pour Chloé" (Me); "Order the cake 🎂 for Friday" (Me). DECISIONS: "Keep the annual plan at the current price" (00:02). "inside code, not an action" not listed. `f10-07`, `f10-08`. DB `fork_action_runs`: `done`, model `builtin-ai:qwen3.5:4b`, `finished_at` set. All 4 actions `origin = notes`, `owner_is_me = 1`, owner "Stu", `source_text` = the task. **Accented and emoji lines became actions; ticked state kept.** The model's own items (Ed's pricing deck, book the room at 01:15, Ana's contract) were **not** added; see fault 1. |
| 9. B, empty | done | Clicked **Extract actions and decisions** → "No actions or decisions found." with **Add action**, **Add decision**, **Extract again**. A "Meeting exported" toast followed. `f10-09` |
| 10. Tick / untick | done | Ticked "Réserver la salle…": struck through, Edit/Delete icons visible on the rows. DB `done = 1`, `done_at` set. `f10-10`. Unticked again: row back to normal. "Meeting exported" toast appeared after each change. |
| 11. Tab order / focus ring | not done | `app_focus` could not move keyboard focus into the page, and Tab from there went to the sidebar (a "Search (⌘K)" tooltip appeared). The next click, meant to put the focus point in the section, was aborted twice by the user interrupt. |
| 12–49 | not done | Stopped (interrupt). |

### Files after steps 8–10 (`~/Documents/Meetings Dev`)

- `041226 0957 F10 test – Pricing sync/summary.md` front matter: `actions:` with the 4 actions (strings quoted, `at: 5` / `30` / `null`, `due: "2026-12-11"`, `due_text: "next Friday"`, `done: true/false`) and `decisions:` with one item (`at: 2`). `ruby -Eutf-8 -ryaml` `YAML.safe_load` parses it and prints the 4 tasks, accents and 🎂 intact.
- `meetings.jsonl`: last line for `meeting-f10-a` `"open_actions":3`; for `meeting-f10-b` `"open_actions":0`.
- `grep -r source_text` over the folder: no match in any file.

## F11 steps

Not done: none of F11.md 1–48 was reached. No quick action was run, so there was no Open in Mail click and **no mail draft was opened**.

## Faults and oddities

1. **should-fix: extraction merged someone else's action into one of my notes items, and dropped the model's actions.** Transcript line "Ed will send the pricing deck to the board by next Friday" (owner Ed) did not become an action. Instead its due date ended up on my notes item "Send Ed the numbers" (`due 2026-12-11`, `due_text "next Friday"`, owner still Stu). "I will book the room for the January offsite" (01:15) and "Ana will check the contract with legal" were not listed either. F10.md step 8 expects all three as separate actions. Model `builtin-ai:qwen3.5:4b`, one run only, so this may be the small model and not the merge logic; worth one run on a larger model and a look at how model items get matched to notes items. Evidence: `f10-07`, DB rows above.
2. **should-fix (test fixtures): made-up summaries are invisible without a `transcript_chunks` row.** See Set-up. F10.md §0 and the F11 set-up need a `transcript_chunks` insert, or every summary-dependent step (including all F11 quick-action steps on "QA quick actions") fails for a fixture reason, not a code one. Evidence: `f10-03` (D shows "No Summary Generated Yet").
3. **nit: actions order differs from the notes order.** Notes have "Send Ed the numbers" first and "Share the agenda" second; the list shows "Share the agenda" first (`position` 1, 2, 3, 4; nothing at 0). `f10-07`.
4. **nit: little room for the section.** In the default window (about 1100×700) the summary editor keeps the top of the panel and the Actions & decisions section scrolls in roughly the bottom fifth: about 2–3 rows visible at a time. `f10-07`, `f10-08`.
5. **nit: "Meeting exported" toast after every tick or extraction** sits over the **Add action / Add decision / Extract again** buttons for a few seconds. Comes from re-export on edit, not F10 itself. Seen after steps 9 and 10.
6. **nit: green "Summary completed" banner** shows every time A or B is opened, even though the summary was finished days ago. `f10-05`, `f10-09`.

## Not done and why

- F10.md steps 11–49 and all of F11.md 1–48: two clicks were aborted in a row by "user interrupt" (after a 20 s wait between them), so I stopped as instructed.
- Keyboard and focus-ring check: not possible with the background tools before the stop (see step 11).
- Owner-only steps (recording, Open in Mail) were not attempted.

## Data left in place

Dev app, its data, `~/Documents/Meetings Dev` and all made-up meetings were kept. Changes made in Dev: the 4 `transcript_chunks` rows; A extracted (4 actions, 1 decision); B extracted (empty run); one action on A ticked then unticked. Backup of the Dev DB from before these changes: `meeting_minutes.sqlite.before-f10f11-screen` in the Dev data folder. The Dev app was quit normally.
