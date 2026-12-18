# Decisions

Decisions made by Stuart Davis for this fork. See `SPEC.md` section 4 for the options that were on the table.

## Decided 3 December 2026

| # | Decision | Answer | What it means |
|---|---|---|---|
| D1 | App name and identity | New name and bundle ID. Name: **Meetnote**, bundle ID `com.stigwart.meetnote` | Runs separately from the official Meetily app and does not use its name or logo. Name chosen by Stuart (see N4). Remaining references to Meetily are removed as each feature area is built. |
| D2 | Import existing meetings | **Yes** | One-time import on first launch from `~/Library/Application Support/com.meetily.ai` (database, settings, notification settings, custom templates and downloaded AI models). Recordings are not copied or moved (see N2). The original folders are left untouched. |
| D3 | Code signing | **(b) Free self-signed certificate** in the login Keychain | Permissions should persist between updates (to be validated in Phase 7). First launch needs right-click → Open. No notarisation. |
| D4 | How releases are built | **(a) Release script on Stuart's Mac** | `scripts/release.sh` builds, signs and publishes to GitHub Releases. Signing keys never leave the Mac. |
| D5 | Calendar source | **(b) Google Calendar API directly** | Needs a Google Cloud project, an OAuth client and a one-time Google sign-in in the app (read-only calendar scope). Tokens are stored in the macOS Keychain. Set-up steps will be documented in `USER-GUIDE.md`. |
| D6 | What a calendar match does | **(C)** Names the meeting, adds attendees and agenda to the notes and export, and gives them to the AI summary as context | If a cloud AI model is selected for summaries, attendee names, emails and the agenda are sent to that provider. With a local model nothing leaves the Mac. |
| D7 | Google Meet browsers | **Chrome only** | Meet calls in other browsers are not auto-detected. |
| D8 | Notion export | **Left out of v1** – local folder export only | The Notion parts of F1 are not built. |
| D9 | Audio retention default | **Delete after 30 days** | Applies to the app's internal audio only. Transcripts, summaries and exported files are never deleted automatically. |

## Phase 0 decisions (3 December 2026)

| # | Decision | Answer | What it means |
|---|---|---|---|
| N1 | Usage analytics (upstream: opt-in PostHog, sent to the upstream owner's account) | **(a) Remove completely** | The PostHog library and project key are removed, no analytics client is ever created, and the consent switch is gone from Settings and About. |
| N2 | Recordings folder | **(a) Keep existing recordings where they are; new recordings go to `~/Movies/Meetnote`; make the folder configurable** | Old meetings keep pointing at `~/Movies/meetily-recordings`. Settings → Recording has "Change…" and "Use default" buttons. |
| N3 | API keys stored unencrypted in the database (upstream design) | **(a) Accept for now** | The import copies them as they are. Moving them to the macOS Keychain is a possible later improvement. |
| N4 | App name | **Meetnote** | Replaces the placeholder name "Earshot". |

## New decisions and findings

| Date | Item | Outcome |
|---|---|---|
| 3 Dec 2026 | Toolchain: the upstream build needs the full Xcode app (the `cidre` audio library runs `xcodebuild`), not only the Command Line Tools. Upstream's build guide does not mention this. | Stuart installed Xcode 27.2. To be added to `UPSTREAM-SYNC.md` and `RELEASING.md`. |
| 3 Dec 2026 | Toolchain: `pnpm tauri:dev` fails unless the `llama-helper` sidecar has been built and copied into `frontend/src-tauri/binaries/` first. Upstream only does this in CI. | `scripts/fork/dev.sh` builds it when missing and then starts the app. |
| 3 Dec 2026 | In-app updater pointed at upstream's releases and signing key. | Disabled in Phase 0 (plugin not loaded, no update checks). Re-enabled with the fork's own key and release feed in Phase 7. |
| 3 Dec 2026 | Upstream's `pnpm lint` is not set up (ESLint is not installed and `next lint` asks to be configured), and the frontend tests need `bun`, which is not installed. | Open: decide whether to add ESLint and bun as dev tools. Until then the frontend gate is the TypeScript typecheck and a production build. |
| 3 Dec 2026 | Upstream test `audio::incremental_saver::tests::test_checkpoint_creation` fails unless `ffmpeg` is on the PATH. | Not a fork regression. Passes when the bundled FFmpeg is put on the PATH. |
| 3 Dec 2026 | Phase 0 bug: the recordings-folder "Change…" setting was saved but the recorder still used the default folder (upstream never read the setting). | Fixed in Phase 1 (`fork/recordings.rs`). |
| 3 Dec 2026 | In dev mode, recordings were saved without an audio file because FFmpeg was not found next to the dev binary. | `scripts/fork/dev.sh` now links the bundled FFmpeg into place. Packaged builds already bundle it. |
| 3 Dec 2026 | N5: upstream fell back to downloading FFmpeg from a third-party website at run time if the bundled copy was missing, ran it, and added `~/.local/bin` to the shell profiles. | **Stuart: remove the silent download; instead tell the user the library is missing and offer a "Download again" button.** The automatic download and the `ffmpeg-sidecar` dependency are gone. A missing FFmpeg shows a notice at launch and when audio could not be saved. The button downloads from the same address the build bundles FFmpeg from (upstream's GitHub releases), accepts the file only if its SHA-256 equals the bundled copy's (recorded at build time), and stores it in the app data folder (`bin/ffmpeg`). No shell profiles are touched. Could be moved to the fork's own releases in Phase 7. |

## Phase 1 defaults awaiting confirmation

Stuart approved the Phase 1 plan without answering these two; the non-destructive option was built and can be changed.

| # | Question | Built as |
|---|---|---|
| P2 | Dark mode for the new settings screens | Light only, matching the rest of the app (the app has no dark mode). |
| P4 | Deleting a meeting in the app | Exported files are left alone; `meetings.jsonl` gets a line with `"deleted": true`. |

## Phase 2 decisions (3 December 2026)

| # | Decision | Answer | What it means |
|---|---|---|---|
| P2-1 | How "Cancel" (start countdown) and "Keep recording" (stop countdown) are offered. The app's notifications cannot show buttons on macOS. | **Menu bar only** | The countdown is shown in the menu bar and the Cancel / Keep recording actions are items in the menu-bar menu. Notifications are informational only. |
| - | `#norecord` calendar rule (part of F2 in the spec) | Built in Phase 3 | It needs the calendar feature. |
| P2-2 | What triggers auto-record. The spec lists Zoom, Google Meet and Slack as separate detectors; Stuart uses Zoom and Slack in Chrome, where they cannot be told apart from other microphone use without reading Chrome's tabs. | **(c) Both**: any app using the microphone starts a recording, except apps on an ignore list; Chrome's call tabs are read only to label the meeting | Works for any calling app. Dictation tools are ignored by default (list editable in Settings → Auto-record). The spec's per-app switches are replaced by the ignore list. Reading Chrome's tabs needs the macOS Automation permission; without it calls are still recorded, labelled "Google Chrome". Only Meet, Zoom and Slack tabs are read, and only while Chrome is using the microphone. |
| P2-3 | Should a recording started by hand stop automatically when a call during it ends? | **(c) A switch**, off by default | Settings → Auto-record → "Also stop recordings I started myself when the call ends". Off: manual recordings run until stopped by hand. On: they stop after the call's usual wait and countdown; Keep recording still works. A manual recording with no call is never stopped. |
| - | Timing sliders | Both run 0–20 seconds in 1-second steps (Stuart) | A wait under about 5 seconds can flash the stop countdown when moving from the Meet preview into the call. |
| P2-4 | During a call the Meetnote menu-bar icon could disappear: on a notched screen macOS hides the left-most icons when the bar is full, and its own green camera indicator takes room. | **No change** (Stuart) | Fix is to hold ⌘ and drag the Meetnote icon to the right end of the menu bar. To go in `USER-GUIDE.md`. |
| - | Muting in the call app does not mute Meetnote | Finding (Stuart, phase 2 test) | Meetnote records the microphone directly, so words spoken while muted in Meet/Zoom/Slack are still recorded and transcribed. Use Pause Recording in the menu-bar menu to keep something out. To go in `USER-GUIDE.md`. |
| - | Google Meet "ready to join" preview screen uses the microphone | **OK to start recording there** (Stuart) | No attempt is made to wait until the call is joined. |
| - | Muting in Meet and Zoom (in Chrome) | Finding: neither releases the microphone | Muting never stops a recording. |
| - | Command-line tools that use the microphone (no app identifier) | Not detected | Only real apps trigger auto-record. |

## Phase 3 decisions (3 December 2026)

| # | Decision | Answer | What it means |
|---|---|---|---|
| P3-1 | Where the Google client ID and secret are kept | **(a) Pasted into Settings → Calendar, stored in the Keychain** | Nothing sensitive in the code, the repository or release downloads. |
| P3-2 | Which calendars are matched | **(a) Main calendar only, but for several Google accounts** (e.g. personal + work) | Each connected account is signed in separately; the main calendar of every account is searched. |
| P3-3 | `#norecord` when the calendar cannot be reached | **(b) Do not auto-record; notify** (replaced by RD-45) | `#norecord` is always honoured. A network or sign-in problem means that call is not auto-recorded and Stuart is told so he can start by hand. Applies only when at least one calendar account is connected. |
| P3-4 | Google sign-in mode | **(b) "In production", unverified** | Stays signed in; a one-time "Google hasn't verified this app" screen. A Workspace administrator may block unverified apps for a work account. |
| P3-5 | Meeting titles | **`ddmmyy hh:mm Title`** for every recording (Stuart) | The date and time are the local start of the recording. The name is the calendar event's title, or "Recording" when there is no event (also without any calendar connected). Replaces the spec's "<App> call HH:mm". A title typed by hand is never replaced. The AI summary cannot replace a calendar title; for a "Recording" it may supply a better name, which keeps the date prefix. Imported files keep their own title. Export folder names (`YYYY-MM-DD HHmm - Title`) leave the prefix out so the date is not repeated. Existing meetings are not renamed. |
| - | Upstream renames a meeting to the AI summary's heading after every summary, including titles typed by hand | Finding | Stopped for calendar titles only (see P3-5). Hand-typed titles are still overwritten by upstream; open question for Stuart. |
| P3-6 | What the summariser sees and shows (Stuart, after testing) | **All meeting details go to the AI, and every summary carries a "Meeting details" section** | The AI is given the date, time, length, how it was recorded, calendar title, organiser, invited people, call link, names of attached files and the agenda, plus the transcript and the "context for AI summary" box. Meetnote itself then inserts a "Meeting details" section under the summary's title, so it appears with every template and every AI model. Attached files are listed by name and link only; their contents are not read (that would need Google Drive access). Agendas are converted from Google's HTML to plain text. Section labels are in English even when the summary is translated. |
| - | "Notes" | Finding | The app has no separate notes feature in use (upstream's notes table is empty and unused). The "Add context for AI summary" box on the meeting page is what reaches the summariser. |

## Phase 4 decisions (3 December 2026)

| # | Decision | Answer | What it means |
|---|---|---|---|
| P4-1 | Vocabulary correction pairs and past meetings | **(b) New recordings, plus an "Apply to past meetings" button** | The button changes stored transcripts; the database is backed up first. |
| P4-2 | Where custom templates are stored | **(b) In Meetnote's main data folder** | One small edit to upstream's template loader. |
| P4-3 | "Meeting details" section with custom templates | **(a) Always** | Same for every template. |
| - | Parakeet and vocabulary | Finding | Parakeet (the engine Stuart uses) cannot take a vocabulary. With Parakeet the vocabulary only drives correction pairs and summary spelling. Whisper gets the terms as its initial prompt. |
| - | Attendee names and Whisper | Finding | A meeting is matched to its calendar event after the recording ends, so during a live Whisper recording only the global terms are used. Attendee names and companies are used for re-transcription and for summaries. |

### One folder per meeting (Stuart's change to F1, 3 December 2026)

Stuart: after every meeting the transcript and the right summary are created in the background and saved to the output folder; all meeting content lives in that one place; nothing stays in `~/Movies`.

```
<output folder>/<ddmmyy hhmm Title>/
    raw/            audio.mp4, metadata.json, transcripts.json, meeting.json
    transcript.md
    summary.md
```

| # | Decision | Answer | What it means |
|---|---|---|---|
| S1 | How recordings reach the folder | **(a) Record locally, then move** | Recording goes to a working folder inside Meetnote's data and is moved when finished. If the output folder is unavailable the meeting waits and is moved later. Recording never depends on a cloud drive. |
| S2 | Folder name | **(a) `ddmmyy hhmm Title`** | No colon (unsafe in folder names). Does not sort by date in Finder; accepted. |
| S3 | When the title changes | **(a) The folder is renamed** | Links held by other tools break on rename; `meetings.jsonl` always has the current path. Replaces Phase 1's "folder name never changes". |
| S4 | Deleting a meeting in the app | **(a) Its folder goes to the Trash** | Replaces Phase 1 default P4. |
| S5 | Existing meetings and the Movies folders | **(a) Move into the new layout** | Stuart sees the result before anything in `~/Movies` is removed. |
| S6 | Auto-summary for very short recordings | **Skip under 20 seconds** | Originally 1 minute; lowered by Stuart on 3 Dec 2026 during Phase 6 testing. |
| - | Consequences | | The "separate folders per file type" and "export audio" options and the recordings-folder setting (N2) are removed; audio always lives in `raw/`. Audio retention (D9) must be re-decided in Phase 5 because there is now one copy of the audio. |

## Phase 5 decisions (search and audio clean-up)

| # | Decision | Answer | What it means |
|---|---|---|---|
| P5-1 | Audio clean-up default (replaces D9) | **(b) Delete after 30 days** | There is now one copy of the audio (in the meeting's `raw/` folder), so this removes the only copy. Nothing is removed until Stuart has seen the space preview in Settings and started the clean-up. "Never" is available. |
| P5-2 | Where removed audio goes | **(a) The Trash** | Recoverable until the Trash is emptied; space is freed then. |
| P5-3 | Search shortcut and placement | **(a) Cmd+K opens a search panel** | The sidebar search box opens the same panel. Cmd+F is left free. |

## Phase 6 decisions ("Me vs Them" speaker labels)

| # | Decision | Answer | What it means |
|---|---|---|---|
| P6-1 | Echo when using laptop speakers | **(a) Text matching only, for now** | A "Me" line that closely matches an overlapping "Them" line is dropped. macOS echo cancellation on the microphone is not added (it needs a different microphone capture); revisit if speaker tests are poor. |
| P6-4 | Speaking over laptop speakers (revisits P6-1) | **(a) Echo cancellation inside the app** | A real-recording test lost a "Me" line: the microphone heard the speakers and the user at once, the transcriber garbled it, and the text filter removed it. The system audio is now subtracted from the microphone signal before transcription, live and in re-transcription. macOS's own voice processing was not used (second microphone path, changes the saved voice, live only). The text filter stays as a backstop. |
| P6-2 | Default | **(a) On** | New recordings are labelled; a switch falls back to the mixed mode. |
| P6-3 | Audio file and re-transcription | **(b) Separate left/right channels** | Left = microphone ("Me"), right = system audio ("Them"). Labels survive re-transcription; files are about twice the size and sound one-sided in other players. Older and imported single-channel recordings stay unlabelled. |

## UX review decisions (before Phase 7)

Scope set by Stuart: no functional changes. Existing screens are rearranged, relabelled and restyled only.

| # | Decision | Answer | What it means |
|---|---|---|---|
| UX-1 | What you see on launch | **(a) A meetings list as the main screen** | The launch screen lists meetings with the record button on it. The recording view appears only while recording. |
| UX-2 | "Home" | **(a) Removed** | The app name or logo returns to the launch screen. |
| UX-3 | "Send Feedback" | **(a) Hidden** | It was built for the Meetily team and is not wired up for this fork. |
| UX-4 | Settings layout | **(a) Vertical grouped list** | Sections down the left of Settings instead of ten tabs across the top. |
| UX-5 | Sidebar | **Fixed icon rail; rename and delete in both places (option C)** (Stuart, 4 Dec 2026) | The expanded sidebar only repeated the Meetings page, so it and the show/hide control are removed. The rail holds, top to bottom: Start recording, Meetings, Search, Upload, Settings. Rename and Delete, which existed only on the expanded sidebar's rows, are now on each row of the Meetings page (on hover) and at the top of the meeting page. Removed with it: the sidebar's own title filter, the logo button and the upstream seasonal-logo download (`doodle.rs`, the asset protocol and its Cargo feature), the unused Send Feedback link and two unused components. The version number is shown in Settings → About only. |

## Phase 7 decisions (signing, updater, release)

Stuart asked for Claude's recommendations to be used for all four.

| # | Decision | Answer | What it means |
|---|---|---|---|
| P7-1 | Icon | **(a) Claude proposes three designs, Stuart picks** | A simple, distinct icon replaces Meetily's logo and the pencil mascot. |
| P7-2 | First release version | **(a) 1.0.0** | A clean break from Meetily's 0.5.0 numbering. The upstream version it is based on is recorded in `UPSTREAM-SYNC.md`. |
| P7-3 | Test releases on GitHub | **(b) Marked "pre-release"** | The two test builds used to prove the updater are pre-releases; 1.0.0 is the first normal release. |
| P7-4 | Dark mode | **(b) Light-only for v1** | The spec asks for light and dark; the app is light-only today. Recorded as a known gap rather than restyling every screen in this phase. |
| P7-5 | App name | **Notewright** (Stuart, 4 Dec 2026) | "Meetnote" turned out to be an existing product name. Renamed before the first release: app name, bundle ID `com.stigwart.notewright`, signing certificate "Notewright Signing", Keychain items and docs. Earlier entries in this file and in `SPEC.md` still say Meetnote. On first launch Notewright copies over any Meetnote data and calendar sign-in; the old folder is left in place. Quick web searches found no product called Notewright; this was not a trademark check. |
| P7-6 | Keychain prompts after an update | **A: one combined entry** (Stuart, 4 Dec 2026) | After the 0.9.0 → 0.9.1 update test macOS asked for the login password three times, once per calendar Keychain entry. For an app not signed with an Apple-issued certificate the Keychain appears to tie "Always Allow" to the exact build, so every update asks again. All calendar secrets now live in one entry (`calendar-secrets`), read once per launch: one prompt per update. Removing the prompt entirely needs an Apple Developer ID (US$99 a year), not taken for now. Storing secrets in a file was rejected. |

## Two-pass transcription decisions (5 December 2026)

Stuart chose the recommended option for each, and added TR-10.

| # | Decision | Chosen | Notes |
|---|---|---|---|
| TR-1 | Live model | **(a) Parakeet live, the model chosen in Settings for the final transcript** | If Parakeet is not downloaded the chosen model is used for both. The final model defaults to `large-v3-turbo`. |
| TR-2 | Summary button while the final transcript is being written | **(a) Disabled, with a "Summarise now from the quick transcript" link** | The holding message reads "The summary will be written when the final transcript is ready." |
| TR-3 | A recording starts during a final transcript | **(a) Recording wins** | The job is stopped and goes back in the queue; it starts again from the beginning after the call (re-transcription cannot resume part-way). |
| TR-4 | Final transcript fails or is cancelled | **(a) Keep the quick transcript, say so, summarise from it** | The note on the meeting offers "Try again". |
| TR-5 | Files in the meetings folder | **(a) Quick `transcript.md` straight away, replaced by the final one** | "Run after export" is held back for the quick export and runs once the final transcript is settled (and again after the summary, as before). |
| TR-6 | Comparison log | **(a) Files in the meeting's `raw` folder** | `transcript-quick.json` and `transcript-changes.json`. Words are compared per speaker, ignoring capitals and punctuation, because the two passes split lines differently. Not shown in the app. |
| TR-7 | App closed mid-job | **(a) Resumes at next launch** | |
| TR-8 | Which meetings | **(a) Recordings of 20 seconds or more, with a switch in Settings → Transcription** | Imported audio is transcribed once, as before. |
| TR-9 | Cancel | **(a) A Cancel link on the note** | Falls back as in TR-4. |
| TR-10 | Empty recordings | **A recording under 2 seconds, or with no speech, is not saved** (Stuart) | No meeting, no files, no index line. "No speech" means no words were transcribed and speech detection finds none in the audio, so a transcription fault cannot discard a real meeting. The folder goes to the Trash, not permanent deletion. |

## F9 decisions (live notes, 5 December 2026)

| # | Decision | Answer | What it means |
|---|---|---|---|
| F9-1 | Editor | **(a) Plain Markdown text area** | Saved and exported exactly as typed. Headings, bullets and checkboxes are typed as Markdown (`#`, `-`, `- [ ]`). |
| F9-2 | Notes-led summaries | **(a) Always weave notes into the chosen template** | The template's sections stay; every note is reflected and expanded inside them, and headings Stuart wrote are kept. A per-template switch or a "Notes-led" template can follow later. |
| F9-3 | Line timestamps | **Keep and use them, and write them into `notes.md`** (Stuart) | Each line remembers the recording time it was started at. The summary model sees them as `[mm:ss]`, matching its transcript. `notes.md` ends each timed line with ` [HH:MM:SS]`, the same clock as `transcript.md`, so a note can be tied back to the transcript later. Lines written outside a recording have no time. The editor does not show them. |

## F10 decisions (actions and decisions, 6 December 2026)

| # | Decision | Answer | What it means |
|---|---|---|---|
| F10-1 | Extraction | **(a) A separate call after the summary** | When a summary is written, a second, small call to the same summary model returns the actions and decisions as JSON. A bad answer is retried once with the error; if it still fails, the summary stands and the meeting shows "Couldn't extract actions – Try again". |
| F10-2 | Tracking done in the app | **(a) Ticks stored and exported** | Actions can be ticked done on the meeting page and in Open actions. Ticks are saved, survive "Extract again", and are written to `summary.md`, `meeting.json` and the `open_actions` count in `meetings.jsonl`. |

## F11 decisions (quick actions, confirmed by Stuart 6 December 2026)

| # | Decision | Answer | What it means |
|---|---|---|---|
| F11-1 | Outputs | **(a) Saved to the meeting and its folder** | A result is kept only when I press **Save to meeting**. Saved outputs are listed on the meeting page, written to `outputs/<name>.md` in the meeting folder and listed in `meeting.json`. Saving again under the same name replaces the earlier one after a confirm. |
| F11-2 | "Open in Mail" for the follow-up email | **Yes** | Opens a `mailto:` draft in the default mail app, addressed to the calendar attendees except me, with the subject and the body as plain text. Nothing is sent. Without a calendar match the draft has no recipients. |

## F12 decisions (upcoming meetings and prep, 6 December 2026)

Stuart approved these answers with the F10–F13 design (delivery decision P-5).

| # | Decision | Answer | What it means |
|---|---|---|---|
| F12-1 | AI-written brief | **(a) None: local assembly only** | The prep page is put together from saved meetings, summaries and actions. No model call. A brief could be added later as a quick action. |
| F12-2 | Notification before meetings | **Leave out** | No reminder. The app cannot open a page from a notification click, and macOS notifications here cannot carry buttons (P2-1). |
| F12-3 | People view | **In this iteration** | **People** page with meeting counts and last met; the same counts give "Met N times" on the prep page. |
| F12-4 | Feed previous open actions into the next summary | **No** | Summaries stay tied to their own transcript and notes. |
| F12-5 | Notes before the meeting | **No (later)** | It touches the end-of-recording sequence; it deserves its own iteration with a real recording test. |
| F12-6 | How far ahead Upcoming looks | **The next 7 days** | From now to the end of the 7th day from today, in local time. |
| F12-7 | Title-only matches | **Show them, labelled, ranked last** | A meeting that only shares a (non-generic) title is listed as "Similar title", after series and attendee matches. |
| F12-8 | Which meeting is "Last meeting" on the prep page | **Same series first, then attendees, then title** | The last meeting is the most recent one in the same recurring series; if there is none, the most recent with the same people; if there is none, the most recent with the same title. For a weekly 1:1 with Ed, last week's 1:1 is shown even if Ed was at a newer all-hands. Earlier meetings keep their order (series and attendee matches by date, then title matches). Decided after review (delivery decision P-11). |

## F13 decisions (MCP server over my meetings, 6 December 2026)

Stuart confirmed the assumed answer for each on 6 December 2026 ("Approve all").

| # | Decision | Answer | What it means |
|---|---|---|---|
| F13-1 | Where the MCP server reads from | **(a) The meetings folder (export)** | It reads only `meetings.jsonl` and the exported meeting files, so it works with Notewright quit and can only reach what was exported. It never opens the database (which holds the AI providers' API keys) and reads nothing else from the app's data folder except the meetings-folder setting in `export_settings.json`. |
| F13-2 | How it is built | **(a) A small Rust program using the official Rust MCP SDK (`rmcp`), bundled inside the app** | Nothing else to install (no Node). It talks to the AI tool over stdio only, never the network, and never writes a file. |
| F13-3 | Transcripts over MCP | **Included, only on request, in pages** | `get_meeting` returns the summary by default; the transcript comes only when asked for, 200 lines per page. |

## Speaker-label and calendar fixes (7 December 2026)

Found by Stuart's real recording in Notewright Dev; all three were already in 1.0.3. He chose to fix them in this release (delivery decisions P-17, P-18, P-19).

| # | Decision | Answer | What it means |
|---|---|---|---|
| P-17 | Own speech labelled "Them" in the final transcript | **Fix now: each piece keeps its label, plus a safety net** | The final transcript labels every piece by the side it came from, also after a long piece is cut again. When the computer's sound had no speech at all, every line is mine. Changes the end-of-recording pass, so one real recording in Notewright Dev is needed before release (DEV-TESTING 4e). |
| P-18 | "Them" used as a person's name by the AI | **Fix now: all three parts** | Models are sent "Other speaker" instead of "Them"; the summary, action and quick-action prompts say a speaker label is never a name; an action owned by "Them" or "Other speaker" is saved with no owner. The screen, exports and MCP still say "Them" (export format unchanged). |
| P-19 | Late calendar retry renamed the meeting back | **Fix now** | A retry for a meeting saved while the calendar could not be reached renames it only while its title is still the one it was saved with (the made-up or "Recording" title). A summary's title or a typed one is kept, so the folder is not renamed; a matching event is still attached. Refines P3-5's "for a Recording the AI may supply a better name": that name is now kept by a late retry too. |

## Summaries on the Claude subscription (10 December 2026)

Stuart asked whether summaries could use his Claude plan in place of API credits. Findings first, then his answers ("go ahead" with the recommendations).

| # | Decision | Answer | What it means |
|---|---|---|---|
| - | A scheduled task on the Mac, triggered by a key | Finding: not possible | Claude's local scheduled tasks run on a timer or "Run now" only. Nothing outside Claude can start one or hand it text. |
| - | A cloud routine with an API trigger | Finding: poor fit | It uses the subscription, but runs in Anthropic's cloud, takes at most 65,536 characters (a long meeting is two to three times that) and has no documented way to send the summary back. |
| - | Anthropic's terms | Finding | Using the unmodified Claude Code tool with your own subscription is allowed. An app may not offer Claude login to other people or collect or store the login. So Notewright only runs the tool; it never reads the login. Anyone else who installs Notewright would need their own Claude sign-in for this option. |
| CS-1 | A "Claude (subscription)" summary provider | **(a) Yes** | Notewright runs the `claude` tool with the prompt on standard input: no tools, no connectors, no skills, no saved session, none of the user's Claude settings, from an empty folder. Variables that would bill an API key or another cloud are removed first, and a tool not signed in with a Claude account is refused before anything is sent. |
| CS-2 | Which model | **(a) Sonnet or Opus, chosen in Settings; Sonnet by default** | Sonnet uses less of the plan's allowance. |
| CS-3 | When it fails | **(a) The summary fails with a plain message and "Try again"** | No automatic switch to another provider, which could spend API credits unnoticed. One call is stopped after 10 minutes. |

## Meetings page and summary panel tidy-up (10 December 2026)

Asked for by Stuart after testing the Claude subscription in Notewright Dev.

| # | Decision | Answer | What it means |
|---|---|---|---|
| UI-1 | Upcoming on the Meetings page | **Today's meetings only** (Stuart) | A meeting already in progress counts as today. The calendar is still read 7 days ahead, which the prep page and "Met before" use. Replaces F12's "next 7 days" list. |
| UI-2 | Template button in the summary panel | **Shows the template's name, keeps the drop-down; Regenerate to its right** (Stuart) | The name is the template the meeting was last summarised with, or the one just picked from the drop-down, which the next Regenerate uses. Order: AI Model, template, Regenerate. |
| UI-3 | Save, Copy and Language in the summary panel | **Save and Copy are icons only; Language is removed** (Stuart) | The language comes from Settings → Summary → Summary Language (a pinned language for new meetings, otherwise the transcript's own language). A language saved earlier for one meeting still applies to it; it can no longer be changed per meeting. |
| UI-4 | Recorded meetings on the Meetings page | **(a) Leave as it is** (Stuart) | Every recorded meeting stays listed, grouped by day. The three dated 6 Dec in Notewright Dev were recordings, not calendar events. |
| UI-5 | Telling the calendar apart from the recordings | **(a) A tinted "Today's calendar" card and a "Recordings" heading** (Stuart) | The card shows this Mac's date. The Recordings heading and count appear when a calendar is connected; without one the page is unchanged. An event from an earlier day is never listed unless it is still running. |

## Actions and decisions match the summary (10 December 2026)

Raised by Stuart after a test recording in Notewright Dev: the summary's Action Items said "None noted" while the extracted list had one action. Replaces F10-1 (a) and narrows F10-2.

| # | Decision | Answer | What it means |
|---|---|---|---|
| AM-1 | How the summary and the extracted items are kept the same | **The summary is the one source; the app only reads from it** (Stuart: "the actions and decisions do have to always live within that summary", "keep this app simple") | The app reads the "Action Items" and "Key Decisions" sections of the summary into data whenever the summary is generated, regenerated, edited by hand, replaced or put back. The second AI call (F10-1 (a)) is removed. Add, edit, delete and "Extract again" are removed from the list; to change an item, change the summary. Note checkboxes become actions through the summary's instructions. Sections are found by title. Ticks (F10-2) stay and follow an action while its wording is unchanged. Meetings already summarised are left as they are until their summary is next written. Stuart first chose AM-1c (read the summary, fall back to the second call) and then the simpler form here. |
| S-1 | When the app cannot read the Action Items section | **(a) Say so, with a Regenerate button; no second AI call** (Stuart) | The list shows "Couldn't read the actions from this summary". The summary is untouched, and the meeting has no stored actions until the summary can be read. A plain list is read as tasks without owners, so this is only for a section written as prose. |
| S-2 | The list under the summary | **(a) Keep it as a plain tick list** (Stuart) | It shows what the summary says, with ticks and the jump to the transcript. Open actions is unchanged. |


## Transcription quality (10 December 2026)

From an investigation of five real meetings and re-runs of the 10 December Waterwipes recording outside the app. Options T1 to T7 were put to Stuart; his answers:

| # | Decision | Answer | What it means |
|---|---|---|---|
| T1 | Transcription language | **Default to English** | The default is English instead of "Auto Detect". A language chosen in Settings is kept. |
| T2 | Vocabulary as Whisper's hint | **Stop sending it** | The glossary prompt made Whisper invent speaker names ("Name, Ph.D.:"). The vocabulary now only drives summary spelling and correction pairs. Supersedes the F5 findings above that Whisper gets the terms. |
| T3 | Whisper temperature | **Start at 0** | The beam search is really used; higher temperatures remain the fallback when a piece fails. |
| T4 | Correction pairs for names (WaterWipes, Copilot, Claude) | **Not built: Stuart adds them himself** | Settings → Vocabulary. |
| T5 | Filter for "Name, Ph.D.:" tags and longer loops | **No** | |
| T6 | Guard against invented lines on the microphone side over laptop speakers | **No** | Still happens when Stuart is silent and the call plays through the speakers; headphones avoid it. |
| T7 | Separate the remote speakers ("Them") | Answered later the same day: see CT-4 and CT-13 to CT-15 below | "Them" is split into Speaker 1, Speaker 2 and so on. |

## Cohere Transcribe models and speaker separation (10 December 2026)

Stuart asked whether Cohere Transcribe 2.0 or Parakeet v3 should replace Whisper large-v3-turbo. Benchmark first (a made-up 2.6-minute, four-voice meeting on his M4 MacBook, 16 GB), then his answers.

| Model | Time for 2.6 min | Mistakes (with background noise) | Memory |
|---|---|---|---|
| Cohere Transcribe 2.0 (8-bit) | 6 s | 2 | 2.8 GB |
| Cohere Transcribe 2.0 Nano | 2.3 s | 4 | 1.1 GB |
| Whisper large-v3-turbo | 12 s | 5 | 2.0 GB |
| Parakeet v3 | 5.5 s | 13 | 3.2 GB (whole file at once) |

Measured with Apple's MLX library, whisper.cpp and ONNX Runtime, not with the engine the app now uses. Computer voices only: no real speech, no overlapping talk.

| # | Decision | Answer | What it means |
|---|---|---|---|
| CT-1 | Model for the final transcript | **(a) Cohere Transcribe 2.0, 2.35 GB** | The default after-meeting model on a Mac with 16 GB or more. |
| CT-2 | Model for the live transcript | **Cohere Transcribe 2.0 Nano** (Stuart: the small model live, to keep battery and performance impact low during the meeting) | Replaces Parakeet as the default. Using Cohere 2.0 live was considered and not chosen as a default. |
| CT-3 | Engine | **(a) transcribe.cpp** | The MIT-licensed `transcribe-cpp` Rust package, pinned to an exact version and built from source with the app. Stuart approved building and including it. No separate trial run: it is tested in Notewright Dev. |
| CT-4 | Speaker separation | **The small open model (pyannote segmentation with a speaker-embedding model, about 45 MB) through sherpa-onnx** | No limit on the number of voices. NVIDIA Sortformer (4 voices, NVIDIA licence) not chosen. |
| CT-5 | Keep Whisper | **(a) Yes: large-v3-turbo only** | For other languages and as a fallback. |
| CT-6 | Custom vocabulary with Cohere | **(a) Summary only for now** | Cohere cannot take a word list. A correction step may come later. |
| CT-7 | After-meeting pass | **(a) Keep it** | It re-transcribes with the larger model and is where speakers are separated. |
| CT-8 | Models offered | **Five, in one list** | Small: Cohere 2.0 Nano, Parakeet v3. Large: Cohere 2.0, Cohere 2.0 compact (1.66 GB), Whisper large-v3-turbo. Removed from the list: Whisper tiny, base, small, medium, large-v3, every compressed Whisper, Parakeet v2. The Whisper/Parakeet drop-down goes. |
| CT-9 | Two pickers | **"During the meeting" and "After the meeting", each showing every model grouped Small and Large** | Choosing a Large model for the live transcript shows a note about battery and memory. |
| CT-10 | Memory (RAM) | **Defaults follow the Mac's memory** | Under 16 GB: Nano live, Cohere 2.0 compact final. 16 GB or more: Nano live, Cohere 2.0 final. Each model says how much memory it needs and the fitting ones are marked "Recommended for this Mac". Always overridable. |
| CT-11 | Existing installs | **Offer the switch once** | Current choices keep working. A one-time prompt offers to download the new defaults and switch. Files of removed models stay on disk until deleted in Settings. |
| CT-12 | Chosen model not downloaded when a recording starts | **Use the best installed model and say so** | A recording is never blocked while any model is installed. |
| CT-13 | Speaker labels | **"Speaker 1", "Speaker 2"… with rename, per meeting** | "Me" is unchanged. One voice found: the label stays "Them". Voices are not remembered between meetings. |
| CT-14 | Speaker separation default | **On, with a switch in Settings → Transcription** | Runs in the after-meeting pass. |
| CT-15 | Which audio | **The call side and imported audio** | The microphone stays "Me" even with several people in the room. |
| CT-16 | Staging | **Two stages on one branch (`feature/cohere-transcription`, on top of `feature/claude-subscription`)** | Stage 1: models, list and pickers. Stage 2: speaker separation and renaming. A Dev build after each. |
| CT-17 | Downloading the two speaker models (35 MB; 45 MB before CT-18) | **(a) Only on a click** (answered 10 December 2026) | They download when the offer of the new models is accepted, during first-time setup, when the switch is turned on, or with Download in Settings → Transcription. Until then lines stay "Them". |
| CT-18 | Making the speaker step faster (it takes about 9 minutes per hour of audio; more processor threads and the neural engine were both slower when measured) | **(b) A smaller voice model, English only** (answered 10 December 2026: "Switch to the best English model once the numbers are in"; "We only need english splits"). Switched to WeSpeaker CAM++ trained on English speech (29 MB, Apache 2.0), same-voice setting 0.85, and a "speaker" with under 2% of the speech is ignored. Stuart confirmed on 10 December 2026 that the four speakers found on that call match the four people. Measured: 39-minute four-person call in 100 seconds against 354, four main speakers against twelve; made-up four voices found; one-voice real call stays one voice. The first model was trained on Chinese speech. Also tried: 3D-Speaker CAM++ English (merged two made-up voices at the setting the real call needed), NVIDIA TitaNet small (more fragments), WeSpeaker ResNet34 (as clean, but under 1.3 times faster) | The other options were (a) leave it as it is with the percentage shown, and (c) separate speakers in the background after an import, with labels arriving later. |

Stage 2 notes (10 December 2026): speaker separation uses pyannote segmentation 3.0 (MIT) and, since CT-18, the WeSpeaker CAM++ voice model trained on English speech (Apache 2.0; at first the 3D-Speaker ERes2Net base model) through the `sherpa-onnx` Rust package 2.0.4 (Apache 2.0), inside the `notewright-transcribe` helper. How alike two voices must be to count as one person was tuned on three recordings: the made-up four-voice meeting (clean and with noise) and the call side of one real two-person call Stuart offered. At the library's default (0.5) the one real person was split into seven "speakers"; at 0.7 into two; at 0.8 two of the four made-up voices were merged. At 0.75 all three were right: four speakers with 1.2% (clean) and 1.5% (noise) of speech given to the wrong one, one speaker on the real call, about 22 seconds for 156 seconds of audio. A "speaker" heard for under 3 seconds in a whole recording is ignored. The margin is narrow and three recordings are few: this needs checking on real meetings with several people. The WeSpeaker English voice model was also tried; no setting was right on all three.

Found in the click-through in Notewright Dev: the first build numbered whole transcript lines, and a line could hold three people's speech, because lines are cut at pauses and the made-up voices answer each other without one. The pieces of speech are now cut where the speaker changes (at the quietest moment within 0.4 seconds) before they are transcribed. The made-up meeting went from 9 mixed lines to 27 lines with one speaker each. The audio is also brought to 16 kHz with a direct filter when the recording is 48 kHz; the app's general resampler took about 6 seconds per minute of audio for this.

## Voice mode in AI apps (17 December 2026)

Stuart: "I want to add voice mode for Claude and Open AI to the exclude list so it doesn't start recording."

| # | Decision | Answer | What it means |
|---|---|---|---|
| VM-1 | How the Claude and ChatGPT apps get on the ignore list | **Not answered; (a) built, the minimum the request needs**: added to the built-in list (`com.anthropic.claudefordesktop`, `com.openai.codex`, `com.openai.chat`) | New installs and Reset to defaults get them. A saved list is not changed: Stuart adds them in Settings → Auto-record. Option (b), adding them to saved lists once, was not built. The current ChatGPT app uses `com.openai.codex` (since July 2026); `com.openai.chat` is "ChatGPT Classic". |
| VM-2 | Voice mode on claude.ai or chatgpt.com in Chrome | **(a) Not covered** (Stuart: "Only the apps") | Chrome stays a call app, so Meet is still recorded. |

## Redesign decisions (17 December 2026)

The redesign in `docs/fork/redesign/` is built in six phases (foundations; meetings; actions database; voice actions; people and series; recording screen), one branch each. Stuart accepted every recommendation below ("Accept all").

Findings before building: the brief's "existing `source_text` matching" does not exist (since AM-1 only the tick carries over, and only when the wording is identical); "Open Notewright when a meeting starts" already exists as the auto-record setting `show_window_on_start`, off by default; the app had about 1,465 hard-coded colours outside the shared components and the window was locked to Light.

| # | Decision | Answer | What it means |
|---|---|---|---|
| RD-1 | How standalone actions are stored | **(a) Rebuild `fork_actions` in a migration so the meeting is optional** | One table behind every list. The migration copies every existing action and adds status, notes, source and person. The automatic backup is taken before it runs; afterwards an older build refuses the database, and going back means restoring that backup. Phase 3. |
| RD-2 | A people table | **(a) Yes** | People are saved, filled automatically from calendar attendees, and hold pins, notes, people added by hand and merges. Added in phase 3 so an action's owner can point at a person. |
| RD-3 | Matching an owner name from a summary to a person | **(a) Fixed rules, no AI** | My name means me; then a full-name match among that meeting's attendees; then a first-name match if only one attendee fits; then a single match across People; otherwise the name stays as text with a "link to person" chip. It never guesses between two people. |
| RD-4 | "Waiting on others" | **(c) A status I can set; actions owned by someone else start there** | The board column can be dragged into and out of. |
| RD-5 | Turning speech into title, owner and due date | **(a) The summary model from Settings, falling back to built-in rules** | With no model reachable the built-in rules (dates such as "Friday", names from People) are used and the preview says it was not fully parsed. A cloud summary model receives the spoken sentence. |
| RD-6 | Global shortcut for voice actions | **⌃⌥Space by default, changeable in Settings → Actions, hold to talk** | Uses the official Tauri global-shortcut plugin. No new macOS permission beyond the microphone. If another app holds the shortcut, Settings says so. |
| RD-7 | Voice actions during a meeting recording | **(a) Switched off while recording** | The microphone and the live model are busy; "Mark an action" is offered instead. |
| RD-8 | Drag-and-drop for the board | **(a) `dnd-kit`** | Also used to reorder pins. The browser's own drag clashes with dropping audio files on the window. |
| RD-9 | Standalone actions in the export and the MCP server | **(a) A new `actions.json` at the top of the meetings folder** | It holds every action with its source; MCP `list_actions` reads it. Meeting files gain status and notes. |
| RD-10 | Editing meeting actions (replaces AM-1 and S-2 from phase 3) | **(a) The summary decides which actions a meeting has and their wording; status, owner, due date and notes I set are kept by the app and win** | My values go into the exports. The summary text is not rewritten. |
| RD-11 | The "Summary updated" banner | **Match on the same wording, then on close wording; the current list stays until I choose; "Keep current" holds until the summary next changes** | The closeness threshold is shown to Stuart on examples in phase 3. |
| RD-12 | Settings | **(a) Inside the main window, laid out as S15, opened with ⌘,** | A separate native window may follow later. The traffic-light buttons sit inside the sidebar; the sidebar uses plain colours, not see-through vibrancy. |
| RD-13 | Dark mode roll-out and releases | **(a) Phase 1 swaps every hard-coded colour for tokens across the app** | Old screens are usable in dark straight away and are restyled properly in later phases. No public release before phase 3. Replaces P2 and P7-4 (light only). |
| RD-14 | Extras in the mockups | **Build:** Mark action (⌘⇧A), per-event "skip auto-record", Done hidden after 7 days, board grouping by person or series, drag to reorder pins, typed commands in search. **Later:** bulk select in All meetings, "open in new window", merging duplicate people, hand-made series groups, per-series default template, action activity history, keeping voice clips, "Draft a reminder", Open at login, menu-bar icon options, linking a speaker to a person | Attendee "Accepted" status and company names are not shown: the calendar connection does not fetch them. |
| RD-15 | Things the mockups drop | **Keep all four** | Upload audio moves to the All meetings toolbar; Check for Updates and Settings stay in the menu-bar menu; Beta moves under About. Language stays off the meeting page (UI-3). |
| RD-16 | Meeting titles | **(a) Show the plain title with the date and time beside it** | Stored names and folder names keep `ddmmyy hh:mm Title` (P3-5, S2). |
| RD-17 | What a series is | **(a) Recurring calendar series only, saved so it can be pinned and renamed** | Hand-made groups are left for later (RD-14). |
| RD-18 | What the meeting page body is | **(a) Title and details, then Decisions cards and the Actions list, then the full summary, still editable** | Decisions and actions also stay inside the summary text, as before. |
| RD-19 | Audio player and "Find in transcript" | **(a) Left out of phase 2; their own piece after phase 6** | The app has no audio playback today. |
| RD-20 | Transcript position | **(a) On the right, still resizable, with a show/hide button** | Remembers hidden or shown. |
| RD-21 | Where the meeting page's controls go | **Save appears in the top bar only when there are unsaved edits; the rest move into "···"** | "···" holds Regenerate, Template, Model, Re-transcribe, Copy summary, Copy transcript, Calendar event…, Open folder, Rename, Delete. People show under the title. |
| RD-22 | Search results | **(a) Four groups: Actions, Meetings, In transcripts, People; filters kept behind the filter icon; typed commands "record" and "settings"** | "new action" arrives in phase 3. |
| RD-23 | Skipping auto-record for one meeting | **(b) Stored in a settings file** | No database migration in phase 2. `#norecord` in the calendar event still works. |
| RD-24 | How close is "close wording" (RD-11) | **(a) An action carries over when the two wordings share at least half of their meaningful words** | Exact wording always matches. Otherwise the words of both versions are compared, ignoring words such as "the" and "to": shared words ÷ all words ≥ 50%. Examples shown to Stuart on 17 Dec 2026: "Share the agenda" → "Share the agenda and the pre-read" (50%) carries over; "Send Ed the Q1 numbers" → "Send Ed the Q2 forecast" (33%) is a new action. The banner lists what matched. |
| RD-25 | When the "Summary updated" banner appears | **(a) Only when the actions would change** | A first summary fills the list with no banner; a regenerate that gives the same actions changes nothing. Otherwise the banner lists Added, Removed and Reworded with "Replace with new" and "Keep current". Decisions always follow the summary. |
| RD-26 | Typing a new action | **(a) Built-in rules: instant and offline** | They pick out the owner ("Ed to…", "I will…") and the date ("by Friday", "tomorrow", "18 Dec"). The summary model is added for speech in phase 4 (RD-5). |
| RD-27 | Delete on a meeting's action | **(a) Delete hides it everywhere while the summary keeps that wording** | It still shows in the summary text. Standalone actions are deleted outright. |
| RD-28 | Where the voice panel appears when the window is closed | **(a) A small floating panel of its own; the dialog as drawn when Notewright is in front** | Notewright never jumps forward. This is the app's first second window. |
| RD-29 | Speaking an action while a meeting's final transcript is being made | **(a) Voice still works** | Live words as normal; the final pass waits its turn, and after 20 seconds the preview uses the live words and says so. If the during and after models are both Whisper, or both Parakeet, voice is switched off until the transcript finishes (the app can hold only one of them). |
| RD-30 | A call starts while speaking an action | **(a) The meeting wins** | The voice capture stops, what was said goes to the preview, and the recording starts. |
| RD-31 | Names it does not recognise | **(a) Link to a calendar attendee or add a new person, in the voice preview** | They appear in People straight away. Typed actions get the same prompt. |
| RD-32 | Testing with the microphone | **(a) Short microphone tests allowed in Notewright Dev** | A few seconds each, with the Mac's `say` voice speaking made-up sentences. No audio is kept (RD-14). Stuart agreed on 17 December 2026. |
| RD-33 | Who an action is for, and actions with no owner | **Every action has an assignee; there is no "for" field** | Stuart, 18 December 2026: "Add an assignee on every action - inferred from the meeting. Don't worry about the 'for' part, that can be written in the task itself." When a summary names no owner: in a meeting with one other person the summary model is asked to pick me or them; if it cannot tell, or there are several people, the action is mine and marked "check the owner". A person's page lists only the actions assigned to that person; the design's "You owe Ed" section is dropped. |
| RD-34 | Series on actions I add myself | **(a) A Series row in the action drawer** | An action of my own can be put in a series by hand and then shows on that series page. A meeting's actions belong to their meeting's series. |
| RD-35 | Changing and removing people | **(a) Rename, Change email and Pin for everyone; Delete only for people added by hand** | Calendar people are added automatically, so a deleted one would come back. A deleted person's actions keep the name as text. Merging stays for later (RD-14). |
| RD-36 | The company column | **(a) The email's domain** | Nothing for Gmail, Outlook and similar. The calendar gives no company name (RD-14). |

Phase 6 decisions. Stuart was away and said on 17 December 2026: "Where decisions are needed, go ahead with your recommendations". Each of these was taken on Claude's recommendation under that instruction and is his to change.

| ID | Decision | Answer | Why |
|---|---|---|---|
| RD-37 | Which calendar meeting a recording belongs to while it runs | **The calendar event happening now** (started up to 10 minutes from now, not yet ended); with several, the one that started most recently | The real match is only made after the recording is saved. With no event, the third column shows your own open actions instead. |
| RD-38 | Me and Them in the live transcript | **Shown when "Who said what" labels are on** | The recorder already sends the label; the screen was dropping it. With labels off, lines show the time only. |
| RD-39 | The Me and Them level meters in the top bar | **Not built** | The recorder publishes no levels while recording. The only meter opens the devices a second time, which could disturb the recording. To revisit with a proper level feed. |
| RD-40 | Mark action (⌘⇧A) | **Adds a line `- [ ] Action at 11:20` to My notes and a marker in the live transcript** | Notes already guide the summary, so the summary writes the action from what was said at that time. No new storage. Works from the button, ⌘⇧A in the window, and the menu-bar menu. |
| RD-41 | "Add an action quietly" | **A typed box at the bottom of the third column** that adds an action of your own (not tied to the meeting) | Same as typing in All actions (RD-10: a meeting's actions come only from its summary). Voice stays off while recording (RD-7). |
| RD-42 | The Copy and Language buttons above the live transcript | **Removed from the recording screen** | Not in the design. Language is still set in Settings → Transcription; the transcript can be copied from the meeting page afterwards. |
| RD-43 | The menu-bar menu | **Plain wording as drawn, plus the next meeting, Mark an action, and the kept Settings and Check for Updates (RD-15)** | A Mac menu cannot tick while open, so it shows when the recording started, not a running timer; the running timer is in the sidebar and on the recording screen. The key hints in the drawing (⌘N, ⌘P, ⌘.) are left out: they would only work with the window in front. |
| RD-44 | "Record now" from the menu-bar menu | **Still brings Notewright forward** | You asked for it by hand. "Open Notewright when a meeting starts" (off by default) only governs auto-record. |
| RD-45 | Auto-record when the calendar cannot be reached | **Record anyway; notify** (replaces P3-3) | Stuart, 18 December 2026: a call was missed because the calendar could not be asked. `#norecord` and the per-meeting Auto-record switch still stop a recording whenever the calendar answers. When it does not answer, the call is recorded and a notification says the check could not be made, so he can stop it by hand. Risk accepted: a `#norecord` meeting is recorded if the calendar is down at that moment. |
