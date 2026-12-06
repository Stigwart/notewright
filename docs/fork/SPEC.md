# Meetily fork – product and build spec

Owner: Stuart Davis (GitHub: Stigwart)
Date: 3 December 2026
Status: v1, decisions D1–D9 made, ready to build. Follow-on iterations F9–F15 proposed 5 December 2026 (§9), not started.
Upstream: https://github.com/Zackriya-Solutions/meetily (Community Edition, MIT licence)

---

## 1. Goal

A personal, production-quality build of Meetily for macOS that:

1. Starts and stops recording by itself when I join or leave a Zoom call, a Google Meet call (in Chrome) or a Slack huddle.
2. Links each recording to the matching calendar event.
3. Saves transcripts, summaries and metadata as clean files in folders **I choose**, in a format other AI workflows can pick up automatically.
4. Adds custom summary templates, custom vocabulary, full-text search, "Me vs Them" speaker labels and automatic clean-up of old audio.
5. Installs like a normal Mac app, keeps its permissions between updates and updates itself from my own GitHub releases.

Everything stays local by default. Nothing leaves the Mac unless I turn on a cloud AI model or the Notion export.

## 2. Out of scope (v1)

- Full speaker identification (naming each person on a call)
- Chat or questions across meetings inside the app (handled by my AI tools reading the exported files)
- Sync between devices, mobile apps, Windows or Linux builds
- Browsers other than Google Chrome for Google Meet detection (unless trivial, see decision D7)
- Sending changes back to the upstream project

## 3. Glossary

- **Upstream**: the official Meetily repository.
- **Fork**: my copy at github.com/Stigwart/meetily.
- **Call app**: Zoom, Google Meet in Chrome, or Slack (huddles).
- **Export**: the files the app writes to my chosen folders after a meeting.
- **Meeting**: one recording session in the app, with its transcript, summary and metadata.

## 4. Open decisions – Claude Code must ask Stuart before building

Present each one with short pros and cons and wait for an answer. Do not pick on Stuart's behalf. Record the answers in `docs/fork/DECISIONS.md`.

| # | Decision | Options |
|---|---|---|
| D1 | App name and identity | (a) New name and bundle ID, e.g. "Meetily Plus" / `com.stigwart.meetily`: runs separately from the official app, avoids clashing with Meetily's branding, needs a one-time data import. (b) Keep `com.meetily.ai`: shares existing data, but the official app must be removed and the two would overwrite each other. |
| D2 | Import existing meetings from the official app | Yes (one-time import on first launch, from `~/Library/Application Support/com.meetily.ai`) / No. Only relevant if D1 = (a). |
| D3 | Code signing | (a) Apple Developer Program ($99/yr): Developer ID signing and notarisation, no Gatekeeper warnings, most robust. (b) A free self-signed certificate in my Keychain: permissions persist between updates; first launch needs right-click → Open. (c) Ad-hoc signing: simplest, but macOS may ask for permissions again after every update. |
| D4 | How releases are built | (a) Built on my Mac with a release script that publishes to GitHub Releases. (b) GitHub Actions on a macOS runner (free for public repos; signing secrets stored in GitHub). |
| D5 | Calendar source | (a) Apple's built-in calendar access (EventKit), reading whatever the Mac Calendar app shows (I add my Google account there): simple, local, one permission. (b) Google Calendar API directly: no dependence on Calendar.app sync, but needs a Google Cloud project and OAuth sign-in. |
| D6 | What a calendar match does | (A) Names the meeting. (B) A plus attendees and agenda in the notes and export. (C) B plus attendees and agenda given to the AI summary as context. |
| D7 | Google Meet browsers | Chrome only / Chrome plus other Chromium browsers (Arc, Brave, Edge) if the same detection works / plus Safari. |
| D8 | Notion export | Include in v1 / leave out and rely on folder export only. |
| D9 | Audio retention default | Keep forever / delete after 30 days / delete after 90 days. |

### Decisions made (3 December 2026)

Full detail in `DECISIONS.md`. Where the rest of this spec says "per Dn" or "if Dn", these answers apply.

| # | Answer |
|---|---|
| D1 | (a) New name and bundle ID: **Meetnote** / `com.stigwart.meetnote` |
| D2 | Yes, import existing data |
| D3 | (b) Free self-signed certificate |
| D4 | (a) Release script on my Mac |
| D5 | (b) Google Calendar API directly |
| D6 | (C) Title, attendees and agenda in notes and export, and given to the AI summary |
| D7 | Chrome only |
| D8 | Leave out; local folder export only |
| D9 | Delete after 30 days |

## 5. Feature specs

### F1. Save locations and export (highest priority)

**Purpose:** every finished meeting lands as files in folders I choose, so other AI workflows (Claude Code, Notion sync, my knowledge vault, scripts) can pick them up without me doing anything.

**Settings → Storage & Export**
- **Export folder (root)**: chosen with the native macOS folder picker. Default: `~/Documents/Meetings`.
- **Separate folders per file type** (optional): different folders for summaries, transcripts and audio. When it's off, everything for a meeting goes into one folder per meeting.
- **Folder structure** (when using one root): flat / by year (`2026/`) / by year and month (`2026/12/`).
- **Files to export** (checkboxes): summary (Markdown), transcript (Markdown), metadata (JSON), audio (copy of the recording, off by default).
- **Export trigger**: when the summary has been generated (default). If summary generation fails or is turned off, export the transcript and metadata anyway after it's finalised, and mark the summary as missing in the metadata.
- **Re-export on edit**: when I edit the title or summary, or regenerate the summary, the exported files update (on by default).
- **Run after export** (optional, advanced): a shell command run after each export, with environment variables `MEETING_DIR`, `MEETING_JSON`, `MEETING_ID`, `MEETING_TITLE`. Output and errors go to the app log. Off by default.
- **Export all past meetings** button: a one-off backfill, with progress shown.
- **Open export folder** button.
- Must work with folders inside Google Drive for desktop (`~/Library/CloudStorage/GoogleDrive-*/…`), iCloud Drive and Dropbox. Test the Google Drive case explicitly.
- If the folder is missing or can't be written to (e.g. a drive is unplugged), show a clear notification, queue the export and retry on the next launch and when the folder comes back. Never lose data.

**Folder and file naming**
- Meeting folder: `YYYY-MM-DD HHmm - <Title>` (local time; illegal characters such as `/ : \ * ? " < > |` removed; maximum 80 characters for the title part).
- With separate folders per type, files are named `YYYY-MM-DD HHmm - <Title> - summary.md`, `… - transcript.md`, `… - meeting.json`, `… - audio.<ext>`.
- Names stay the same after the first export (a later title change updates the content and front matter, not the folder name), so links and other workflows don't break. The `meeting_id` is the stable key.

**Writing safely**
- Write each meeting to a temporary folder (`.<name>.tmp`) in the same location, then rename it into place, so tools watching the folder never see half-written files.
- Every meeting is also appended as one line to `<root>/meetings.jsonl` (id, title, start, end, source, paths, updated). Re-exports add a new line with a later `updated` value; readers take the latest line per id.

**summary.md format**
```markdown
---
type: meeting-summary
meeting_id: "<uuid>"
title: "Hustle Badger weekly sync"
start: 2026-12-03T14:05:00+00:00
end: 2026-12-03T14:52:10+00:00
duration_minutes: 47
source: zoom            # zoom | google-meet | slack-huddle | manual | import
auto_recorded: true
calendar:
  event_id: "<id or null>"
  title: "<calendar title>"
  organiser: "Name <email>"
  attendees:
    - name: "Ed Biden"
      email: "ed@example.com"
  conference_url: "https://meet.google.com/abc-defg-hij"
template: "standard_meeting"
summary_model: "ollama:llama3.1"   # whatever was used
transcript_file: "transcript.md"   # relative path
language: "en"
app_version: "x.y.z"
updated: 2026-12-03T15:01:00+00:00
---

# Hustle Badger weekly sync

<summary content from the template>
```

**transcript.md format**
- The same front matter with `type: meeting-transcript`.
- One line per segment: `[00:03:12] **Me:** text…` / `[00:03:20] **Them:** text…`. Before F8 ships, and for imported audio, use `**Speaker:**`.

**meeting.json format** (for machines)
- Everything in the front matter, plus `segments: [{start_s, end_s, speaker, text}]`, `summary_markdown`, `audio_file` (if exported), `export_version: 1`.
- Document the schema in `docs/fork/EXPORT-FORMAT.md` and keep it backwards compatible (add fields, never rename them).

**Notion export** (only if D8 = include)
- Settings: Notion internal integration token (stored in the macOS Keychain, never in plain files or logs), target database ID, a "Test connection" button.
- Creates one page per meeting. Properties: Title, Date, Duration, Source, Attendees (text), Meeting ID, Export path. Page body: the summary, with the transcript in a toggle block.
- Respects Notion's API limits (100 blocks per request, 2,000 characters per text block). Chunk the content and retry on rate limiting.
- Update the same page on re-export (store the Notion page ID against the meeting).

### F2. Auto-record on calls

**Detection (macOS)**
- Use CoreAudio's per-process objects (`kAudioHardwarePropertyProcessObjectList`, with per-process "is running input" and bundle ID properties; check the minimum macOS version) to see **which app** is using microphone input. This matters because Meetily keeps the mic busy while recording, so "mic in use" alone can't tell when a call ends.
- **Zoom:** a Zoom process (`us.zoom.xos` or its helpers) is using input.
- **Slack huddle:** a Slack process (`com.tinyspeck.slackmacgap` or its helpers) is using input.
- **Google Meet:** a Chrome process is using input **and** a Chrome tab is open on `meet.google.com/<xxx-xxxx-xxx>`. Read the tabs with AppleScript (this needs the Automation permission for Chrome), or a better method if one exists. Ignore any other Chrome mic use. Also capture the Meet code for calendar matching (F3).
- Ignore all other apps (dictation tools, Voice Memos, etc.).
- Check that muting in each call app does **not** release the mic. If it does, the stop rules must handle it (see grace period).
- Detection polling: at most once per second, with negligible CPU (<1% average). Use CoreAudio property listeners instead of polling if that's reliable.

**Behaviour**
- Starts only if no recording is already running. A manual recording is never interrupted or duplicated.
- **Start**: a notification "Recording <app> call in 5s – Cancel" (countdown shown in the menu-bar item too). Cancel means don't record this call.
- **Stop**: when the call app has stopped using input for a grace period (default 20s, adjustable 10–120s), or the call app quits. Show a notification "Stopping recording in 10s – Keep recording". Choosing keep recording carries on until the next end signal, or until I stop manually.
- Start and stop use the same internal code as the menu-bar Start/Stop actions (see `frontend/src-tauri/src/tray.rs`), so saving, transcription, summary and export run exactly as for a manual recording.
- If the main window opening when recording starts is unavoidable, make it optional (setting: "Show window when auto-recording starts", default off).
- The menu-bar icon shows a clear state: idle / watching / recording (auto) / recording (manual).
- If a calendar event for the call contains `#norecord` (in the title or description), skip auto-recording that call (requires F3).

**Settings → Auto-record**
- Master switch (default off), per-app switches (Zoom, Google Meet, Slack huddles), start countdown (0–10s), stop grace period, show-window option.
- A first-run permissions checklist that shows the status of Microphone, Screen & System Audio Recording, Automation (Chrome) and Notifications, each with a button that opens the right System Settings pane.

**Optional compliance reminder:** when auto-recording starts, an optional notification reminding me to tell participants (off by default). Reuse the existing ComplianceNotification component if suitable.

### F3. Calendar context

- Source per D5. Read-only access.
- **Matching**, tried in order:
  1. Google Meet: an event whose conference link contains the Meet code from the Chrome tab.
  2. An event with a Zoom/Meet/Slack link that overlaps the recording start (±10 minutes), choosing the largest overlap.
  3. Any non-all-day event overlapping the start, choosing the largest overlap.
  4. No match: title defaults to `<App> call HH:mm` (e.g. "Slack huddle 14:05").
- Ignore events I've declined, and all-day events.
- On a match, apply D6: set the title (unless I've already renamed it), store the event ID, attendees, organiser and conference URL, and (for B/C) the agenda/description trimmed to 2,000 characters.
- Let me change the matched event from the meeting page (a picker of today's events) or clear it.
- Matching also applies to manual recordings.

### F4. Custom summary templates

- The Rust side already loads built-in templates and custom templates from the user data folder (`frontend/src-tauri/src/summary/template_commands.rs`, `templates/README.md`). Build the UI on top of that.
- **Settings → Templates**: list built-in templates (read-only, can duplicate) and custom ones (create, edit, duplicate, delete, import/export a JSON file).
- The editor has a name, a description and sections (title, instruction, format: paragraph/list/string), with validation using the existing validate command, and a preview that runs the template on a chosen past meeting.
- Default template setting, plus per-call-app defaults (e.g. Slack huddles → a short template).
- Choose or change the template per meeting and regenerate the summary, which re-exports (F1).
- Ship these starter custom templates: "Client discovery call", "1:1", "Interview", "Workshop / training session".

### F5. Custom vocabulary

- **Settings → Vocabulary**: a list of terms (names, companies, jargon), plus optional "heard as → correct spelling" pairs (e.g. "neuraly → Neurally").
- When F3 matches a meeting, add attendees' names and company names from email domains to that meeting's vocabulary automatically.
- Apply it to transcription where the engine supports it (Whisper: initial prompt; check what Parakeet supports and report back). Always also apply the correction pairs after transcription, using whole-word, case-aware replacement.
- Give the vocabulary to the summary model as a spelling reference.
- Seed it with: Neurally, Hustle Badger, Claude, Anthropic, Linear, Notion.

### F6. Full-text search

- Use SQLite FTS5 over titles, transcripts, summaries and attendees, kept in sync on insert, update and delete, with a migration that indexes existing meetings.
- Search box in the sidebar (Cmd+K or Cmd+F): results show the meeting title, date and a highlighted snippet. Clicking a result opens the meeting at the matching transcript line.
- Filters: date range, source (Zoom/Meet/Slack/manual/import), has summary.
- Fast: under 200ms on 1,000 meetings.

### F7. Audio retention

- **Settings → Storage**: delete recordings after N days (per D9), with a "Never" option. Transcripts, summaries and exported text files are **never** deleted automatically.
- Applies to the app's internal audio only. Exported audio copies are mine and are left alone. Say so in the UI.
- Runs at launch and once a day. Shows how much space will be freed before the first run, and logs what was deleted.
- A meeting with deleted audio still opens normally; the player shows "Audio deleted after N days".

### F8. "Me vs Them" speaker labels

- Find out how the recorder currently mixes microphone and system audio before transcription (see `frontend/src-tauri/src/audio/`). Change it to keep the two streams separate for transcription (they can still be mixed for the saved audio file).
- Transcribe each stream with timestamps. Mic → "Me", system audio → "Them". Merge them in time order.
- **Echo handling:** without headphones, call audio leaks into the mic and would create duplicate "Me" lines. Mitigate by (1) using macOS voice processing / echo cancellation on mic capture if available, and (2) dropping "Me" segments that closely match an overlapping "Them" segment (text similarity above a threshold). Test with both headphones and laptop speakers.
- Live transcript and final transcript both show labels. Exports use them (F1).
- Settings: my display name (default "Me", e.g. "Stuart"), on/off switch (fall back to the mixed mode if off).
- Check that CPU and memory use stay acceptable with two transcription streams on Apple Silicon, and report the numbers.

## 6. Production-ready requirements

**Install and update**
- A signed `.dmg` per D3, with an app name and icon per D1 (a simple, distinct icon, not Meetily's logo).
- Auto-updater pointed at `github.com/Stigwart/meetily` releases, with **my own** updater signing key. The private key is stored outside the repo (Keychain or a password manager) and is never committed. Document where it is kept.
- Permissions persist across updates (validate per D3).
- A release script (`scripts/release.sh` or a GitHub Actions workflow per D4) that bumps the version, builds, signs, notarises (if D3 = a), creates the GitHub Release and updates the updater manifest.

**Quality**
- No regressions: existing recording, transcription, summary, import and settings flows still work.
- Database changes only add things (new tables or columns with defaults), with migrations that are safe on an existing database. Back up the database before the first migration.
- Every new feature handles errors visibly (toast or notification) and logs details. No silent failures, and no panics or crashes on missing permissions, unplugged drives, a calendar that can't be reached or Notion being down.
- Rust: `cargo fmt`, `cargo clippy` clean on new code, unit tests for the detection rules (with mocked process lists), calendar matching, file naming, export writing, vocabulary corrections, retention selection, and segment merge and echo de-duplication.
- Frontend: typecheck and lint clean, all settings persisted and restored.
- Light and dark mode, keyboard-accessible settings, consistent with the existing UI style.
- Logs written to the existing log folder. Secrets never logged.

**Maintainability**
- Put new code in new modules where possible (e.g. `src-tauri/src/fork/` or per-feature folders) and keep edits to upstream files small and commented with `// FORK:` so future upstream merges are easy.
- Keep the upstream MIT licence and copyright notice; add `NOTICE.md` saying this is a modified fork.
- Docs in `docs/fork/`: `SPEC.md` (this file), `DECISIONS.md`, `EXPORT-FORMAT.md`, `USER-GUIDE.md` (plain English, with screenshots where useful), `UPSTREAM-SYNC.md` (how to pull in official updates and rebuild, step by step for a non-coder), `RELEASING.md`, `CHANGELOG.md`.

## 7. Delivery plan

Each phase is its own branch and pull request into `main` on my fork. Claude Code merges only after I confirm the test checklist for that phase.

| Phase | Content | Done when |
|---|---|---|
| 0 | Toolchain check, fork, clone, `upstream` remote, decisions D1–D9, unchanged upstream builds and runs in dev mode, rename and identity (D1), import (D2) | The renamed app runs in dev mode with my data |
| 1 | F1 export and save locations (+ Notion if D8) | A manual recording exports correctly to a Google Drive folder |
| 2 | F2 auto-record | Zoom test call, Meet call and Slack huddle each auto-start and auto-stop; dictation doesn't trigger it |
| 3 | F3 calendar context | Meetings get correct titles and attendees; `#norecord` works |
| 4 | F4 templates + F5 vocabulary | Custom template used end to end; names spelt correctly |
| 5 | F6 search + F7 retention | Search finds a phrase in an old meeting; retention dry-run correct |
| 6 | F8 Me vs Them | Labels correct with headphones and with speakers |
| 7 | Signing, updater, release script, icon, docs, full regression pass | I install the `.dmg` and update to a second test release in place, with permissions kept |

## 8. Test checklist (final acceptance)

1. Fresh install from the `.dmg`; the onboarding permissions checklist gets every permission granted.
2. Join zoom.us/test → recording starts after the countdown → leave → stops after the grace period → summary generated → files appear in the export folder (Google Drive) with correct front matter.
3. Same for Google Meet in Chrome (calendar event matched by Meet code) and a Slack huddle.
4. Mute and unmute for 60s during a call → recording doesn't stop.
5. Use a dictation app with no call running → nothing records.
6. Start a manual recording, then join a call → no second recording.
7. Cancel during the start countdown → no recording; "Keep recording" during the stop countdown works.
8. An event containing `#norecord` → not auto-recorded.
9. Edit a title and regenerate a summary with a custom template → export updates in place, folder name unchanged, `meetings.jsonl` has a new line.
10. Point the export folder at an unplugged drive → clear warning, export queued, delivered when the drive returns.
11. Vocabulary corrections appear in transcript and summary.
12. Search finds a phrase from an older meeting and jumps to it.
13. Retention dry run lists the right files; the real run deletes only internal audio.
14. Me vs Them labels are right with headphones and acceptable with laptop speakers.
15. Install update v+1 from GitHub Releases through the in-app updater → data and permissions kept.
16. Run the "Run after export" command test (e.g. append `$MEETING_DIR` to a log file).

## 9. Follow-on iterations (v2)

Proposed 5 December 2026 after comparing Notewright with Granola. None started. Each iteration is its own branch and pull request, as in §7. Each has open decisions that Claude Code must put to me, with short pros and cons, before building; record the answers in `DECISIONS.md`. Everything stays local by default: only F14 sends audio off the Mac, and only when I switch it on.

**Sizing** (rough, against the current codebase): **S** = one focused PR, about a day. **M** = two to four days including tests. **L** = a week or more, or real unknowns.

| # | Iteration | Size | Depends on |
|---|---|---|---|
| F9 | Live notes that feed the summary | M | – |
| F10 | Action items and decisions as data | M | – (better with F9) |
| F11 | Quick actions and saved prompts | S | – (better with F10) |
| F12 | Upcoming meetings and prep | M | F3; open actions need F10 |
| F13 | MCP server over my meetings | M | F1; action tools need F10 |
| F14 | Cloud transcription provider (optional) | M (final transcript, one provider) / L (live too) | Two-pass transcription (1.0.2) |
| F15 | Live nudges during the meeting | M (actions and clarify) / +M (challenges) | F9 for "Add to notes"; F10 for actions |

Suggested order: F9, F10, F11, F12, F14, F13. F15's prototype harness needs nothing else and can be built any time, since it only replays saved transcripts.

### F9. Live notes that feed the summary

Status: built 5 December 2026 on branch `f9-live-notes`; decisions F9-1 to F9-3 in `DECISIONS.md`.

**Purpose:** let me jot down the points I care about during a meeting and have the summary built around them. My notes decide what matters; the transcript fills in the detail.

**Behaviour**
- A notes pane beside the live transcript while recording, and a **Notes** tab beside **Summary** on the meeting page afterwards. Notes can be added or edited after the meeting too.
- Markdown text: headings, bullets, checkboxes. Autosaves about once a second to the database, so a crash or forced quit mid-meeting loses nothing; notes are recovered with the meeting like the transcript is.
- Each line remembers the recording time at which it was started (not shown), so the summary model can line notes up with the transcript.
- Auto-recorded meetings: an **Open notes** item in the menu-bar menu opens the main window on the live recording with the notes pane focused.
- **Summary:** notes are given to the summary model alongside the calendar context and vocabulary (the `FORK: F3` / `FORK: F5` blocks in `summary/service.rs`), with instructions to: treat them as my priorities; reflect every note; expand shorthand using the transcript; never add detail the transcript does not support; keep headings I wrote. When a long transcript is summarised in chunks, the notes go to the final combining step.
- Regenerating the summary always uses the latest notes, and so does the automatic summary after a meeting.
- **Replaces the "Add context" box.** The upstream text box under the transcript ("Add context for AI summary…", `TranscriptPanel.tsx`) is removed; anything I would have typed there goes in my notes. That box is not saved (it is empty again when I reopen the meeting), only appears after recording, and is ignored by the automatic summary (`fork/autosummary.rs` passes an empty prompt), so the notes do its job better. The `custom_prompt` argument to the summary commands stays, so upstream code paths keep working; the notes are passed through it, labelled as my notes, ahead of the calendar context and vocabulary.
- **Export:** `notes.md` in the meeting folder (same front matter, `type: meeting-notes`); `notes_file` in `summary.md` front matter; `notes_markdown` in `meeting.json`. Document in `EXPORT-FORMAT.md` (fields added, none renamed).
- **Search** (F6) indexes notes.
- Notes are private meeting content: never written to logs.

**Open decisions**
- F9-1 Editor: (a) plain Markdown text area – simple, robust, matches the exported file exactly; (b) the BlockNote rich editor already used for summaries – nicer formatting, heavier, Markdown round trip can lose detail.
- F9-2 Notes-led summaries: (a) always weave notes into the chosen template; (b) a per-template switch to follow the structure of my notes instead; (c) a separate built-in "Notes-led" template.
- F9-3 Line timestamps: keep and use them / leave out.

**Done when:** I type three shorthand notes during a test call and the summary covers each one, expanded, with nothing made up; notes survive a forced quit mid-recording; `notes.md` is exported; ⌘K finds a phrase from the notes; the "Add context" box is gone and the automatic summary uses the notes.

**Size: M.** A pane in two places, a new table and migration, prompt wiring, export and search additions.

### F10. Action items and decisions as data

**Purpose:** commitments and decisions captured as fields rather than prose, so I and my AI tools can answer "what did I promise Ed?" or "what's still open?" across meetings.

**Behaviour**
- After the summary is written, a second, small model call extracts:
  - **Actions:** `{id, task, owner, owner_is_me, due, due_text, at}`. `owner` comes from the attendees, Me or Them where possible. `due` is an ISO date when it can be worked out from the meeting date ("next Friday"), otherwise null with the original wording kept in `due_text`. `at` is the transcript timestamp the action came from.
  - **Decisions:** `{id, decision, at}`.
- The output is JSON checked against a schema, with one retry that includes the error. If it still fails, the summary stands and the meeting shows "Couldn't extract actions – Try again". Test with my local Ollama model as well as a cloud one: small local models can be poor at JSON.
- With F9: a checkbox line in my notes is always an action, owned by me unless the line says otherwise.
- **Meeting page:** an "Actions & decisions" section under the summary. I can edit, add, delete and tick actions done. Re-extraction keeps anything I edited or ticked and only adds new items.
- **Open actions view:** all open actions across meetings, grouped Mine / Others', sorted by due date, each linking to its meeting and transcript line.
- **Export:** `actions:` and `decisions:` arrays in `summary.md` front matter and `meeting.json`; `open_actions` (a count) on the `meetings.jsonl` line. Ticking an action re-exports. Document in `EXPORT-FORMAT.md`.
- Pushing actions into other tools (Linear, Reminders, Things) is not part of F10; the run-after-export command can do it using the new fields.

**Open decisions**
- F10-1 Extraction: (a) a separate call after the summary – reliable JSON, a little more time and cost; (b) one call returning summary and JSON together – cheaper, but local models mix the two badly.
- F10-2 Tracking done in the app: (a) yes, ticks stored and exported; (b) read-only lists, tracking left to my task tools.

**Done when:** on five past meetings the extracted actions match what I would write by hand (owners right, dates resolved); it works with a local and a cloud model; the front matter is valid YAML; the Open actions view lists actions from several meetings.

**Size: M.** One new model call with validation, a table, a meeting-page section, a cross-meeting view, export fields.

Status: built 6 December 2026 on branch `feature/f10-actions`, merged into `release/f10-f13`; decisions F10-1 and F10-2 in `DECISIONS.md`.

### F11. Quick actions and saved prompts

Status: built 6 December 2026 on branch `feature/f11-quick-actions`, merged into `release/f10-f13`; decisions F11-1 and F11-2 in `DECISIONS.md`.

**Purpose:** one click from a finished meeting to the thing I need next – a follow-up email, a shorter version, a write-up in a set shape – without retyping prompts.

**Behaviour**
- A **Quick actions** menu on the meeting page. Built-ins, kept short:
  - Draft follow-up email – to the calendar attendees, in my voice, listing agreed actions (from F10 when present).
  - Shorten the summary.
  - Slack update – five bullets.
  - Customer interview write-up.
- **Saved prompts:** a "Quick actions" list in Settings → Templates: name, prompt, input (summary / transcript / notes / all) and output (new document / replace summary). Import and export as JSON, like templates.
- Output opens in a panel with **Copy**, **Save to meeting** and **Regenerate**. Saved outputs are written to `outputs/<action name>.md` in the meeting folder and listed on the meeting page. "Replace summary" keeps the previous version so it can be undone once.
- Uses the summary model from Settings and shows which model wrote it.
- Never sends anything. The follow-up email is copied, or opened as a draft in Mail (F11-2).

**Open decisions**
- F11-1 Outputs: (a) saved to the meeting and its folder; (b) copy only, nothing stored.
- F11-2 "Open in Mail" (`mailto:` with attendees, subject and body) for the follow-up email: yes / no.

**Done when:** the follow-up email for a real meeting needs only light edits; a prompt I save runs on any meeting; saved outputs appear in the export folder.

**Size: S.** Reuses the summary provider plumbing and template storage.

### F12. Upcoming meetings and prep

**Purpose:** a prep tool. See what's coming up, open a meeting before it starts, and walk in knowing what we discussed last time and what is still outstanding.

**Upcoming list**
- An **Upcoming** section at the top of the Meetings page, above past meetings, covering the rest of today and the next few days (F12-6). Leaves out all-day, declined and cancelled events, as matching already does.
- Each row: time, title, attendee count, a "Met before" marker when there is history with those people, and `#norecord` when it is set.
- Refreshes every few minutes and when the window comes to the front. With no network it shows the last events fetched, marked as possibly out of date. With no calendar connected the section is hidden.

**Upcoming meeting page** (opened by clicking a row)
- **Details:** date, time and length, title, organiser, attendees (each with "met N times, last on <date>"), agenda or description, and a **Join** button for the conference link.
- **Last meeting:** the full summary of the most recent matching meeting, with a link to open it.
- **Actions:** open actions from previous matching meetings, split Mine / Theirs, each linking to where it was agreed (needs F10; tickable if F10-2 is yes).
- **Earlier meetings:** up to ten more, most recent first, each with date, title, the first line of its summary and why it matched ("same series", "shared attendees", "similar title"). Clicking one opens it.
- **Notes** for this meeting, if F12-5 is yes.
- A first meeting with these people shows "No previous meetings".

**Finding previous meetings**, strongest first:
1. **Same calendar series.** Store Google's recurring event ID when a recording is matched to an event (not stored today), so every occurrence of a recurring meeting links up. Meetings recorded before this change fall through to the next rules.
2. **Shared attendees.** At least one attendee other than me in common, matched on email (name as a fallback), ranked by how many are shared.
3. **Similar title.** Titles compared after removing case, dates and numbers. Title-only matches are labelled and ranked below the others (F12-7).

**Other behaviour**
- Option to leave out internal meetings (every attendee on my own email domain).
- Optional notification a few minutes before an event (default 5 minutes, off by default) that opens its page (F12-2).
- **People view:** everyone I've met (from calendar attendees) with meeting count and date last met; clicking a person shows their meeting history and open actions (F12-3).
- Builds on what exists: events fetched per day (`calendar::service::events_for_day`) and attendees stored per meeting (`calendar::model::Person`, name and email).

**Open decisions**
- F12-1 AI-written brief: (a) local assembly only, no model call; (b) plus a "Write a brief" button that turns previous meetings and actions into five lines; (c) an AI brief written automatically before every external meeting (one model call each).
- F12-2 Notification before meetings: include (off by default) / leave out.
- F12-3 People view: in this iteration / later.
- F12-4 Give the previous meeting's open actions to the next meeting's summary as context: yes / no.
- F12-5 Notes before the meeting: let me start F9 notes on an upcoming meeting (agenda, questions to ask), carried over to the recording when it is matched to that event: yes / no.
- F12-6 How far ahead the Upcoming list looks: today and tomorrow / the next 7 days.
- F12-7 Title-only matches (no shared attendees, not the same series): show them, labelled / leave them out.

**Done when:** the Upcoming list matches my calendar for the coming days; opening a recurring 1:1 shows the last session's full summary, earlier sessions and my open actions; a meeting with a new contact shows "No previous meetings"; with no calendar connected the section does not appear.

**Size: M** for the list, the meeting page and matching. Add **S** for the People view and **S** for the AI brief.

Status: built 6 December 2026 on branch `feature/f12-upcoming`, merged into `release/f10-f13`; decisions F12-1 to F12-8 in `DECISIONS.md`.

### F13. MCP server over my meetings

Status: built 6 December 2026 on branch `feature/f13-mcp`, merged into `release/f10-f13`; decisions F13-1 to F13-3 in `DECISIONS.md`.

**Purpose:** §2 leaves questions across meetings to my own AI tools reading the exported files. An MCP server makes that fast and reliable: Claude Code, Claude Desktop and other MCP clients search and read meetings directly instead of searching folders.

**Behaviour**
- A small, read-only MCP server (stdio) shipped inside the app bundle. Settings → Integrations shows the command, a copyable config snippet for Claude Desktop and Claude Code, and a **Test** button.
- Tools:
  - `search_meetings(query, from?, to?, person?, limit?)` → id, title, date, attendees, snippet.
  - `list_meetings(from?, to?, person?)`.
  - `get_meeting(id, include?)` → metadata plus summary by default; notes, actions and transcript on request. Transcripts are paged, as they can be long.
  - `list_actions(status?, owner?, person?)` (needs F10).
  - `list_people()` (needs the F12 People view, F12-3).
- Read-only: no tool can edit, delete, record or send anything.
- Not exposed on the network. Settings says plainly that any AI tool connected to it can read meeting content, and that a tool using a cloud model passes that content to its provider.
- Works when Notewright is not running.

**Open decisions**
- F13-1 Data source: (a) the export folder (`meetings.jsonl` plus the Markdown files) – works with the app closed and only exposes what I chose to export, but search is basic; (b) the app database, read-only – proper full-text ranking, but tied to the internal schema; (c) the export folder plus a small search index the app writes next to `meetings.jsonl`.
- F13-2 Implementation: (a) a Rust binary using the official Rust MCP SDK, bundled as a sidecar; (b) a Node script – quicker to write, needs Node installed.
- F13-3 Include transcripts at all, or summaries, notes and actions only.

**Done when:** from Claude Code I ask "what did we decide about pricing in the last month?" and get an answer that cites meeting dates and titles; it works with Notewright quit; the config snippet works first time.

**Size: M.**

### F14. Cloud transcription provider (optional)

**Purpose:** let me choose a cloud speech-to-text service for better accuracy on hard audio (accents, crosstalk, jargon), while local transcription stays the default.

**Behaviour**
- Settings → Transcription: the final transcript model list includes cloud providers alongside the local Whisper and Parakeet models. The API key is entered there and stored in the macOS Keychain, not the database (unlike the summary keys, see N3).
- **v1 covers the final transcript only** – the after-meeting pass in `fork/final_transcript`. The saved audio is uploaded once the meeting ends; the live quick transcript stays local. Recording offline and live latency are unchanged, and a failed upload falls back the way a failed final transcript does today.
- **Me / Them:** send each channel separately (left = Me, right = Them) or use the provider's multichannel mode, so labels stay right. Echo de-duplication (F8) still applies.
- **Vocabulary (F5):** sent as the provider's keyword or prompt hints where supported; "heard → correct" pairs are still applied afterwards.
- Language follows the transcription language setting.
- **Large files:** compress to a format the provider accepts and split to stay under its size limit, then join the segments with correct timestamps.
- **Consent and cost:** the first time it is switched on, a notice says audio will leave the Mac and go to the named provider, with an estimated cost per hour. The final-transcript note on a meeting has **Use local for this meeting**.
- **Failures** (no network, bad key, quota): fall back to the local final model if one is chosen, otherwise keep the quick transcript; show the reason with **Try again**.
- The provider sits behind a small file-based adapter (audio file in, timed segments out), separate from the live `TranscriptionProvider` trait (16 kHz chunks), so live cloud transcription can be added later without reworking it.
- Record the provider and model as `transcript_model` in the front matter and in the `raw` changes file.
- Update `README.md`, `USER-GUIDE.md` and `PRIVACY_POLICY.md`: audio stays on the Mac unless a cloud transcription provider is switched on.
- Candidates (check current models, prices, file limits and data-retention terms when building): OpenAI's transcription models, Groq's hosted Whisper, Deepgram, AssemblyAI, ElevenLabs Scribe.

**Open decisions**
- F14-1 Providers in v1: (a) one, chosen on accuracy and data-retention terms; (b) two; (c) a generic "OpenAI-compatible transcription endpoint" that covers several.
- F14-2 Scope: (a) final transcript only; (b) live transcription too – streaming, needs the network during calls, makes this L.
- F14-3 Use the provider's speaker separation to split "Them" into Speaker 1, 2, … – moves towards full speaker identification, which §2 put out of scope.
- F14-4 A calendar tag (e.g. `#local`) that keeps a meeting off the cloud: yes / no.
- F14-5 Only offer providers that guarantee no retention and no training on my audio: yes / no.

**Done when:** on a short hand-checked clip with jargon and accents the cloud transcript has fewer errors than the local one; Me / Them labels are right; cutting the network mid-upload falls back cleanly; the key is in the Keychain; with the setting off nothing is uploaded (checked with a network monitor).

**Size: M** for the final transcript with one provider; **L** with live transcription or several providers.

### F15. Live nudges during the meeting

**Purpose:** while a meeting unfolds, quietly point out actions as they are agreed and moments worth clarifying or challenging, so I can ask about them in the meeting rather than notice afterwards.

**Feasibility with local models**
- Checking each transcript line on its own does not work well: live lines are fragments a few seconds long, without the context to judge an action or a claim. F15 reads a rolling window of the last couple of minutes instead, and uses a cheap rule pass on each line to decide when that window is worth a model call.
- The app already has a local model runner (the `llama-helper` sidecar, with Qwen3.5 2B and 4B and Gemma 3 4B in `summary_engine/models.rs`) that stays loaded between requests until an idle timeout. A 2–4B model at 4-bit should handle a window of about 1,000 tokens and a short JSON reply in a few seconds on Apple Silicon, so one cycle every 30–60 seconds is realistic. Measure this; don't assume it.
- Expected quality: **actions** and **clarify** prompts (no owner, no date, vague scope) are within reach of a 2–4B model, especially with the rule pass doing half the work. **Challenges** (unsupported claims, hidden assumptions, decisions without alternatives) are the hard part: small models tend to give generic advice. Prototype them before committing to them.
- It runs alongside live transcription on the same machine. Machines with 8 GB of memory will be tight with a 4B model.
- The live quick transcript is less accurate than the final one, so nudges can rest on misheard words. Each nudge shows the line it came from so I can judge.

**Behaviour**
- **Stage 1 – rules, every finished line, no model.** Flag lines with commitment phrases ("I'll", "we'll", "can you"), deadlines and dates, vague ownership ("someone should", "we need to"), and strong claims (absolutes, numbers, "everyone", "guaranteed").
- **Stage 2 – model, when flagged lines are waiting, at most every 30–60 seconds, preferably at a pause in speech.** The input is the last ~2 minutes of transcript with Me / Them labels, plus the meeting's agenda and my F9 notes. It returns JSON: `[{kind: action | clarify | challenge, text, at}]` or nothing. Text is at most about 15 words, e.g. "No owner yet: pricing page update", "Ask: by when?", "'Churn halved' – based on what data?".
- **Little noise:** a cap on how often nudges appear (setting: Quiet / Normal / Chatty; Quiet by default, about one every three minutes), and no repeats of an earlier nudge or of something already in my notes. Returning nothing is the normal answer.
- **Display:** a slim strip above the live transcript in the recording view. Each nudge has **Dismiss**, **Useful** and **Add to notes** (F9). No system notifications by default: they are distracting and can show up on a shared screen.
- **Actions** spotted live are kept as hints for F10; the extraction after the meeting stays the record.
- Nudges are saved to the meeting's `raw` folder with my Dismiss / Useful feedback, so I can see whether they help. They are not added to the summary unless I add them to my notes.
- Pauses with the recording; never runs on imported audio; never slows live transcription (skip a cycle if transcription is falling behind).
- Off by default; switched on in Settings → Recording.

**Build a prototype first:** a harness that replays past meetings' transcripts through stages 1 and 2 at real-time pace, without recording, and reports the nudges with timings. Use it to choose the model, prompts and rules, and to judge challenge quality, before any UI is built.

**Open decisions**
- F15-1 Kinds in v1: (a) actions and clarify only; (b) plus challenges, if the prototype shows they are good enough.
- F15-2 Model: (a) built-in local model only; (b) also allow the summary model from Settings, including cloud models – much better challenges, but sends the live transcript off the Mac during the meeting.
- F15-3 Where nudges appear: (a) in-app strip only; (b) plus a count on the menu-bar icon; (c) plus notifications (risky when sharing my screen).
- F15-4 Which built-in model by default: 2B (lighter, weaker) / 4B (better, heavier).

**Done when:** replayed on five past meetings, most nudges are ones I'd mark Useful and there are few enough not to distract; in a live test call nudges arrive within a minute of the moment, and live transcription doesn't fall behind; CPU, memory and battery use during a one-hour call are measured and acceptable.

**Size: M** for the prototype harness, actions and clarify, and the strip. Add **M** for challenges worth showing, mostly time spent tuning prompts and rules.
