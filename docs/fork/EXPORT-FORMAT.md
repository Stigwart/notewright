# Meeting folder format (version 1)

What Notewright writes into the meetings folder (Settings → Storage & Export). Other tools can rely on this. Fields are only ever added; an incompatible change would raise `export_version` in `meeting.json`.

## Layout

Every meeting lives in one folder. This is the only copy: the app plays audio and re-transcribes from `raw/`.

```
<meetings folder>/
  meetings.jsonl
  actions.json           every action, with the ones that belong to no meeting (below)
  031226 1435 Weekly sync/
    summary.md
    transcript.md
    notes.md             my notes, when I wrote any (F9)
    outputs/             quick-action results saved to the meeting, one <name>.md each (F11)
    raw/
      audio.mp4          the recording (moved to the Trash by the audio clean-up, if switched on); with Me vs Them on: left channel = microphone, right = system audio
      metadata.json      the recorder's own data
      transcripts.json   the recorder's own data
      transcript-quick.json    the transcript written during the meeting, kept when a final transcript replaces it
      transcript-changes.json  what the final transcript changed (below)
      meeting.json       everything about the meeting, for scripts (below)
```

With **Folder structure** set to "By year" or "By year and month", the meeting folder sits inside `2026/` or `2026/12/`.

## Names

- `ddmmyy hhmm <Title>`, using the meeting's local start time. This is the meeting's title in the app without the colon.
- Removed from the title: `/ : \ * ? " < > |` and control characters. Runs of spaces become one space. No leading dot, no trailing dot or space. At most 80 characters. An empty title becomes `Untitled meeting`.
- If another meeting already has the name, ` (2)`, ` (3)`… is added.
- **The folder is renamed when the meeting's title changes** (calendar match, AI title, or an edit). Use `meeting_id` as the stable key and take the current path from the last line for that id in `meetings.jsonl`.

## When files are written

- While recording, files are written to a working folder inside Notewright's own data (`recordings/`), never to the meetings folder.
- When the recording ends (after the calendar match), the meeting folder is created: the recording moves into `raw/` and `transcript.md` and `raw/meeting.json` are written. `summary_status` is `pending` or `missing`.
- With "Final transcript after the meeting" on, that first `transcript.md` is the quick transcript. When the final transcript is ready, `transcript.md` and `raw/meeting.json` are rewritten and `raw/transcript-quick.json` and `raw/transcript-changes.json` are added. "Run after export" is not run for the quick version; it runs once the final transcript is written (or has failed or been cancelled).
- When the background summary finishes, `summary.md` is added and the other files are updated. Whenever the summary updates the files (the first summary always; a regenerated one only if "Update files on edit" is on), they are updated once more when the actions and decisions have been read from that summary; "Run after export" therefore runs again then. A regenerated summary with "Update files on edit" off updates neither. They are also updated whenever the summary is edited or an action is ticked (if "Update files on edit" is on).
- `notes.md` is written with the first export if notes were typed during the recording, and updated when notes are edited afterwards (if "Update files on edit" is on). It is not written for a meeting without notes, or with "My notes" unticked in the files to export.
- `outputs/<name>.md` is written for each quick-action result saved to the meeting (F11), when **Quick-action outputs** is ticked in the files to export. It is rewritten when the output is saved again. When an output is deleted, or no longer saved under that name, its file is moved to the Trash at the next export. Only `.md` files directly inside `outputs/` that no saved output names are removed; the `outputs` folder is removed when it is left empty. With the box unticked, nothing is written or removed in `outputs/`.
- Again when the title or summary is edited, the summary is regenerated, or the meeting is re-transcribed (if "Update files on edit" is on).
- Files are written to a hidden temporary name (`.<name>.tmp`) and renamed into place, so a watcher never sees a half-written file.
- If the meetings folder is unavailable the meeting waits in the working folder and is moved when the folder returns, and at the next launch.
- Deleting a meeting in Notewright moves its folder to the Trash and adds a line with `"deleted": true` to `meetings.jsonl`. That line is written for every meeting that was ever exported, also when exporting is switched off or the folder could not be moved to the Trash (P-14). It is only added to a `meetings.jsonl` that lists the meeting; no index is created for it. A meeting never exported gets no line. If the meetings folder is unavailable at that moment (an unplugged drive), Notewright says so ("Meeting deleted", naming no meeting) and finishes the delete when the folder is back, at the next launch, the next export or within a minute while it is running: it writes the line and moves the meeting's folder to the Trash, exactly as the delete would have. This happens whether or not exporting is switched on (P-15).
  - Only an unavailable meetings folder makes a delete wait. Any other failure, at the delete or when it is finished later, is told once and not retried: the Trash refusing the folder (for example on a network or exFAT drive) gives "Meeting folder not removed" with the folder's path, as a normal delete does; a `meetings.jsonl` that cannot be written, or a stored index line that cannot be read, gives "Meeting index not updated" with the reason (no path or meeting content). The reason is recorded with the deleted meeting in the database.
  - Before a finished-later delete moves a folder to the Trash, all of these must hold: the folder, with symlinks resolved, is inside the meetings folder; no `meeting.json` in it names another meeting; no meeting in Notewright uses it; and either its `meeting.json` names the deleted meeting, or, when it has no `meeting.json` ("Export metadata" off), the last line in `meetings.jsonl` naming that folder is the deleted meeting's (its own `"deleted"` lines not counted). Otherwise the folder is left in place and "Meeting folder not removed" says why, once, with the folder's path. A meeting imported again in the meantime is neither marked nor moved.
  - Two cases are not retried. If the meetings folder setting is changed while a delete waits, Notewright looks only in the new folder; when that folder's `meetings.jsonl` does not list the meeting, it says once "Meeting folder not removed" (its files were not found in the current meetings folder; anything left in the earlier one was not removed) and the delete ends; nothing in the earlier folder is touched. A meeting whose folder lies under an earlier meetings folder that is now missing is told at the delete itself ("Meeting folder not removed", with that folder's path) and is not retried; its line is still written in the current meetings folder when that lists it.
  - At each launch Notewright also writes the `"deleted": true` line for any meeting deleted by an earlier version without one (P-16). It only adds lines to a `meetings.jsonl` that already lists the meeting as not deleted, never moves anything to the Trash and never marks a meeting that exists in Notewright. It reads `meetings.jsonl` once per launch, and not at all when no deleted meeting was ever exported.
- Meetings made by versions before this layout are brought into it at launch. Their old recording folders are copied, not removed.

## Front matter (`summary.md`, `transcript.md`, `notes.md` and `outputs/*.md`)

```yaml
---
type: meeting-summary            # or meeting-transcript, meeting-notes, meeting-output
meeting_id: "meeting-6f1c…"
title: "Weekly sync"
start: 2026-12-03T14:35:00+00:00  # local time with UTC offset
end: 2026-12-03T15:05:10+00:00    # or null
duration_minutes: 30              # or null
source: manual                    # manual | import (auto-recording sources are added in a later phase)
auto_recorded: false
calendar: null                    # or, when a calendar event is matched: event_id, title, organiser, attendees[name,email], conference_url (meeting.json also has description: the agenda, max 2,000 characters)
template: "standard_meeting"      # or null
summary_model: "ollama:llama3.1"  # provider:model, or null
summary_status: generated         # generated | pending | failed | missing
summary_file: "summary.md"        # path relative to this file, or null
transcript_file: "transcript.md"  # path relative to this file, or null
notes_file: "notes.md"            # path relative to this file, or null (added in F9)
language: "en"                    # or null
app_version: "0.5.0"
updated: 2026-12-03T15:06:02+00:00
actions:                          # summary.md only (F10); [] when none
  - id: "action-3b2f…"
    task: "Send the pricing deck to Ed"
    owner: "Stuart"                 # a name, or null
    owner_is_me: true
    due: "2026-12-11"               # ISO date, or null
    due_text: "next Friday"         # the words used, or null
    at: 754                         # whole seconds into the recording, or null
    done: false
    status: "todo"                  # "todo", "doing", "waiting" (on others) or "done"
    notes: null                     # my notes on the action, or null
decisions:                        # summary.md only (F10); [] when none
  - id: "decision-91ac…"
    decision: "Launch moves to January"
    at: 1210
---
```

`actions` and `decisions` are written in `summary.md` only, not in `transcript.md` or `notes.md`. They are read from the summary's own "Action Items" and "Key Decisions" sections, so the two lists state the summary's items, in the same order; `done`, `status`, `notes`, and an `owner` or `due` I changed are kept by the app. Two exceptions: an action I deleted is left out while the summary keeps its wording, and while a changed summary waits for "Replace with new" or "Keep current" (or after "Keep current") the list is the one from before the change. `status` and `notes` were added with the actions database; a file written before it has neither. A meeting without a summary has none. Meetings summarised by version 1.1.0 or earlier keep the lists they had (which could include items added by hand) until their summary is next written. Strings are always double-quoted; characters YAML cannot hold as they are (control characters, U+2028, U+2029, the byte order mark) are written as escapes. `at` ties the item to the transcript line that starts at or just before that time.

`summary.md` then has `# <Title>` and the summary as Markdown. `transcript.md` has `# <Title>` and one paragraph per segment:

```
[00:00:12] **Speaker:** Text of the segment.
```

`notes.md` has `# <Title>` and my notes exactly as typed (Markdown), except that every line started during the recording ends with the time it was started, on the same clock as `transcript.md`:

```
## Pricing [00:12:30]
- Ed owns the page update [00:12:41]
- [ ] send deck Fri [00:14:02]
a line added after the meeting
```

Lines written outside the recording, blank lines and lines inside code blocks have no time. To tie a note to the transcript, find the transcript lines just before that time.

`outputs/<name>.md` (F11) has the same front matter with `type: meeting-output` (paths in it are relative to the `outputs` folder, so `../summary.md`), plus two fields at the end:

```yaml
action: "Follow-up email"         # the quick action's name; also the file name
output_model: "ollama:llama3.1"   # provider:model that wrote it, or null
```

then `# <action name>` and the result as Markdown. `<name>` follows the rules under Names, without the date and time; quick-action names are checked when saved so they pass through unchanged.

The time is the offset from the start of the recording (`--:--:--` if unknown). The speaker is your display name (default `Me`) for microphone lines and `Them` for the call's audio. When the speakers on the call were separated it is `Speaker 1`, `Speaker 2`... (numbered in the order they first speak) or the name you gave that speaker in the meeting; an imported file's lines are labelled the same way. It is `Speaker` for meetings recorded before speaker labels, with them switched off, or imported audio where fewer than two voices were found. The same values appear in `segments[].speaker` in `meeting.json`.

## `meeting.json`

Everything in the front matter, plus:

| Field | Meaning |
|---|---|
| `export_version` | `1` |
| `type` | `"meeting"` |
| `duration_seconds` | number or null |
| `audio_file` | path relative to this file (`audio.mp4`), or null |
| `summary_file`, `transcript_file`, `notes_file` | relative to this file, so `../summary.md`, `../transcript.md` and `../notes.md` |
| `summary_markdown` | the summary text, or null |
| `notes_markdown` | my notes exactly as typed (no times), or null (F9) |
| `notes_line_times` | one entry per line of `notes_markdown`: seconds into the recording when that line was started, or null; the whole field is null without notes (F9) |
| `actions` | array of `{ "id", "task", "owner", "owner_is_me", "due", "due_text", "at", "done", "status", "notes" }`, as in the front matter (F10) |
| `decisions` | array of `{ "id", "decision", "at" }` (F10) |
| `outputs` | saved quick-action results, sorted by name (F11): array of `{ "name", "file", "model", "updated" }`. `file` is relative to this file (`../outputs/<name>.md`). With "Quick-action outputs" unticked no file is written, and `file` is null unless a file from an earlier export is still there; it then points at that file, whose text may be older than the saved output (the same rule as the other files); `model` is provider:model or null; `updated` is when it was last saved. An empty array when there are none |
| `segments` | array of `{ "start_s", "end_s", "speaker", "text" }` |

## `meetings.jsonl`

One JSON object per line, appended every time a meeting folder is written or updated. Readers should take the **last** line for each `id`.

```json
{"id":"meeting-6f1c…","title":"031226 14:35 Weekly sync","start":"2026-12-03T14:35:00+00:00","end":"2026-12-03T15:05:10+00:00","source":"manual","summary_status":"generated","open_actions":2,"paths":{"dir":"031226 1435 Weekly sync","raw":"031226 1435 Weekly sync/raw","summary":"031226 1435 Weekly sync/summary.md","transcript":"031226 1435 Weekly sync/transcript.md","metadata":"031226 1435 Weekly sync/raw/meeting.json","notes":null,"audio":"031226 1435 Weekly sync/raw/audio.mp4"},"updated":"2026-12-03T15:06:02+00:00"}
```

Paths are relative to the meetings folder. `open_actions` is the number of the meeting's actions not yet ticked done (F10). A deleted meeting gets a final line with `"deleted": true`: its last line copied, paths included, with `deleted` added and `updated` set to the time of deletion. It is written whenever the meeting was ever exported, whether or not exporting is switched on (P-14); if the meetings folder was unavailable at the time, it is written when the folder is back (P-15), so `updated` is then that later time; for a meeting deleted by an earlier version without one, it is written at the next launch (P-16). Readers drop an id whose last line is marked deleted.

## `actions.json`

Every action in one file at the top of the meetings folder: the meetings' actions and the ones I added myself, which no meeting file holds. It is written again whenever any action changes (whatever "Update files on edit" says), and when the app starts.

```json
{
  "export_version": 1,
  "generated_at": "2026-12-17T16:20:05Z",
  "actions": [
    {
      "id": "action-3b2f…",
      "task": "Send the pricing deck to Ed",
      "owner": "Stuart",
      "owner_is_me": true,
      "owner_to_check": false,
      "due": "2026-12-18",
      "due_text": "Friday",
      "status": "todo",
      "done": false,
      "done_at": null,
      "notes": null,
      "source": "added",
      "series": null,
      "created_at": "2026-12-17 16:20:05",
      "meeting": null
    }
  ]
}
```

| Key | Value |
|---|---|
| `status` | `"todo"`, `"doing"`, `"waiting"` (waiting on others) or `"done"` |
| `source` | `"meeting"` (from a summary), `"added"` (typed) or `"voice"` |
| `meeting` | `{ "id", "title", "started_at" }` for a meeting's action; `null` for one of my own |
| `series` | the name of the recurring series it is in (its meeting's, or the one I put my own action in), or `null` |
| `owner_to_check` | `true` when the summary named no owner and the action was given to me by default (RD-33) |
| others | as in a meeting's `actions` |

Done actions stay in the file. An action I deleted is not in it. The MCP server's `list_actions` reads the meetings' actions from each meeting's own files and takes only the `"meeting": null` entries from this file.

## Run after a meeting is saved

If switched on, the command runs through `/bin/sh -c` each time a meeting folder is written or updated, with these environment variables:

| Variable | Value |
|---|---|
| `MEETING_DIR` | the meeting's folder |
| `MEETING_JSON` | full path of `raw/meeting.json` (empty if metadata is not written) |
| `MEETING_ID` | the meeting id |
| `MEETING_TITLE` | the current title |

Output, errors and the exit code go to the app log. The command is stopped after 120 seconds.

## `raw/transcript-changes.json`

Written when a final transcript replaces the quick one. It shows how accurate the quick transcript was.

| Field | Meaning |
|---|---|
| `quick_model`, `final_model` | The two models used |
| `words_quick`, `words_final` | Word counts of each transcript |
| `words_changed` | Words added, removed or replaced |
| `changed_percent` | `words_changed` as a percentage of `words_final` |
| `changes` | List of changed passages: `at_seconds`, `speaker`, `quick`, `final` |
| `changes_truncated` | `true` if there were more than 2,000 changed passages and the list was cut |

Words are compared per speaker, ignoring capitals and punctuation. `at_seconds` is the start of the line the passage sits in, so it is approximate: final-transcript lines can be 20 seconds or longer.
