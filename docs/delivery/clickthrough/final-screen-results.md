# Final on-screen click-through in Notewright Dev (6 December 2026)

Installed Dev build (not rebuilt), made-up data only. The real Notewright was running (pid 99154). It was not clicked, focused, captured or quit, and its data was not read. No recording, microphone, sign-in, browser link or email.

**Stopped right after starting.** The access card was approved for "Notewright Dev" only (tier full). One window capture and one accessibility search worked. The first input action, a scroll in the Meetings list to reach "F10 test – Pricing sync", came back "Scroll aborted (user interrupt)". After a 20-second wait the same scroll came back "Scroll aborted (user interrupt)" again. As instructed, I stopped, quit Notewright Dev and released screen access. No click reached the app.

This is the same blocker as the earlier attempt (F10-F11-screen-results.md, where two clicks in a row were aborted the same way). The background input tools are being interrupted on this Mac even when the owner is not using the mouse. The next attempt needs a different control mode (full-screen control with the owner's approval) or Stuart doing the steps himself.

## Summary

| Feature | Passed | Failed | Not done |
|---|---|---|---|
| F10 (steps 11–49) | 0 | 0 | 39 |
| F11 (steps 1–48) | 0 | 0 | 48 |
| F12 (steps 1–30, 25a–25f) | 0 | 0 | all |
| F13 (steps 7–18, Integrations card and Test) | 0 | 0 | all |
| Final-review check (a): hand-added action kept by "Extract again" | – | – | not done |
| Final-review check (b): delete "QA empty" | – | – | not done |

## Set-up and what was seen

| Step | Result | What I saw |
|---|---|---|
| Dev not running | done | `pgrep` showed only the real app (pid 99154). |
| Safety copy | done | `meeting_minutes.sqlite.before-final-clickthrough` created in the Dev data folder while Dev was quit (no WAL/SHM files present). Dev DB: 11 made-up meetings, 10 `fork_actions` rows, newest migration `20261211000000`. Dev export settings: root `/Users/studavis/Documents/Meetings Dev`, export on, "Update files on edit" on, "Run after export" off. Dev calendar settings: the made-up account `f12-test@example.com` only. |
| Launch | done | `open -a "/Applications/Notewright Dev.app"`, running as pid 44788. Access granted for `com.stigwart.notewright.dev`. |
| Meetings page (window capture) | seen only | Header buttons **Open actions (9)**, **People**, **Search ⌘K**, **Start recording** (not touched). **UPCOMING** with amber note "Showing your calendar as of 16:55 – it may be out of date." and **Refresh**. Group **Tomorrow**: "Ed / Me weekly" 10:00–10:30 with **Met before** and "1 person"; "Intro with Kim" 12:00–12:30 "1 person"; the six "Join check …" events at 20:15–20:45, each "Just me". Group **Wednesday 9 December**: "Team planning #norecord" 14:00–15:00 with **#norecord** and "1 person"; "(No title)" 16:00–16:30 "Just me". No "Today" group (the made-up "Started 10 minutes ago" event, seeded at about 17:15, had ended). Screenshot `shots/final-00-start.png`. |
| First input (scroll) | aborted | "Scroll aborted (user interrupt)". |
| Retry after 20 s | aborted | "Scroll aborted (user interrupt)". Stopped here. |
| Quit and check | done | Dev quit with AppleScript, process gone. The Dev database is byte-identical to `meeting_minutes.sqlite.before-final-clickthrough` (`cmp` reported no difference), so nothing in Dev data changed. |

These glimpses of the Meetings page match F12 steps 4 and 6 where they overlap, but they come from one capture with no interaction, so I have not counted them as passed steps.

## Findings

None from the app itself; nothing was exercised. The only problem is in the tooling: background scroll input to Notewright Dev was aborted as a "user interrupt" twice in a row.

## Not done

Everything in F10 11–49, F11 1–48, F12 1–30 (with 25a–25f), F13 7–18, and final-review checks (a) and (b). "QA empty" was not deleted; `~/Documents/Meetings Dev` and `meetings.jsonl` were not changed. Owner-only steps (recording, Open in Mail, Claude configuration) were not attempted.

## Data left in place

Dev app, Dev data, `~/Documents/Meetings Dev` and all made-up meetings unchanged. The safety copy `meeting_minutes.sqlite.before-final-clickthrough` is kept for the next attempt. Dev was left quit.

## Attempt with full-screen control (6 December 2026, about 18:50)

**Stopped before any input.** Installed Dev build (not rebuilt), made-up data only.

| Step | Result | What I saw |
|---|---|---|
| Launch | done | `open -a "/Applications/Notewright Dev.app"`; running as pid 45112. At that moment `pgrep` listed no process for the real Notewright (the earlier pid 99154 was gone); I did not open, quit or touch it. |
| App access | granted | `request_access` for `com.stigwart.notewright.dev` only: granted, tier full. |
| Full-screen control, first request | timed out | "No response to the full-screen approval within the time limit." |
| Full-screen control, one retry | timed out | Same message. As instructed, I stopped here (no more than one retry). |
| Quit and check | done | App access released, full-screen control released (it was never held), Dev quit with AppleScript, no Notewright process left. No WAL/SHM files; the Dev database is byte-identical to `meeting_minutes.sqlite.before-final-clickthrough` (`cmp`). |

No screenshot was taken and no click, key or scroll was sent, so there are no `shots/final2-*` files.

### Summary

| Feature | Passed | Failed | Not done |
|---|---|---|---|
| F10 (steps 11–49) | 0 | 0 | 39 |
| F11 (steps 1–48) | 0 | 0 | 48 |
| F12 (steps 1–30, 25a–25f) | 0 | 0 | all |
| F13 (steps 7–18, Integrations card and Test) | 0 | 0 | all |
| Final-review check (a): hand-added action kept by "Extract again" | – | – | not done |
| Final-review check (b): delete "QA empty" | – | – | not done |

### Findings

None from the app; nothing was exercised. Tooling: both full-screen approval cards timed out with no answer.

### Not done

Everything listed above. Planned for check (a): "QA quick actions" (notes "- ask Ed about the deck", no checkbox lines; one manual action, no extraction run yet, so the section shows **Extract again**). "QA empty" was not deleted; `~/Documents/Meetings Dev` and `meetings.jsonl` were not changed (28 lines, 0 containing `"deleted"`). Owner-only steps were not attempted.

### Data left in place

Dev app, Dev data, `~/Documents/Meetings Dev`, all made-up meetings and the safety copy `meeting_minutes.sqlite.before-final-clickthrough` unchanged. Dev was left quit.
