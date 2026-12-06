# Notewright user guide

Notewright records your meetings, writes down who said what, and produces a summary. Everything is transcribed on your Mac. Summaries use whichever AI model you choose in Settings.

## Installing

1. Open the `.dmg` file and drag **Notewright** to Applications.
2. The first time, macOS says it could not verify the file, because the app is signed with your own certificate rather than one Apple has checked. Click **Done**, open **System Settings → Privacy & Security**, scroll down to Security and click **Open Anyway**. Do the same once for the `.dmg` and once for the app.
3. Allow **Microphone** and **Screen & System Audio Recording** when asked. The second one is how Notewright hears the other people on a call.

Updates arrive inside the app. Your permissions are kept.

## Recording a meeting

**By hand.** Click the red **Start recording** button on the Meetings page or at the top of the sidebar. Click **Stop** when you finish.

**Automatically.** Switch this on in Settings → Auto-record. When a call app starts using your microphone, the menu-bar icon shows a countdown and recording begins. When the call ends, a second countdown runs and the recording stops.

- To skip a call, open the menu-bar menu and choose **Cancel – don't record this call**.
- To carry on after the call ends, choose **Keep recording**.
- Dictation tools are ignored.
- Put `#norecord` in a calendar event's title or description and that meeting is never auto-recorded.

**Muting.** Muting yourself in Zoom, Meet or Teams does not mute Notewright. It still hears your microphone. Use **Pause Recording** in the menu-bar menu (or the pause button in the app) if you want something left out.

**Notes.** While recording, **My notes** sits beside the live transcript. Jot down what matters in plain Markdown: `# Heading`, `- point`, `- [ ] to do`. Shorthand is fine; the summary expands it from the transcript. Notes save themselves about once a second, so a crash loses nothing. For an auto-recorded call, choose **Open notes** in the menu-bar menu to jump straight to them.

**Menu-bar icon tip.** Hold ⌘ and drag the Notewright icon to move it along the menu bar, so it is not hidden behind the notch.

## After the meeting

Open a meeting from the Meetings page. Meetings are grouped by day.

The sidebar has five buttons: Start recording, Meetings, Search, Upload (when importing is switched on in Settings → Beta) and Settings.

- **Transcript** on the left, labelled **Me** (your microphone) and **Them** (everyone else).
- **Summary** on the right. Choose a template and language, then generate. The summary is built around your notes: every note is covered, expanded from the transcript, and headings you wrote are kept.
- **My notes**, the tab beside Summary, holds the notes from the recording. You can add to them or edit them; **Regenerate** uses the latest ones. (They replace the old "Add context for AI summary" box.)
- **Re-transcribe** runs the transcription again, for example after adding names to your vocabulary.
- **Open folder** shows the meeting's files in Finder.
- **⌘K** searches titles, attendees, summaries, transcripts and your notes.
- **Rename** and **Delete** are at the top of a meeting's page, and on each row of the Meetings page when you point at it.

### Quick actions

**Quick actions**, under the meeting's name, turns the meeting into the next thing you need. It uses the summary model from Settings → Summary and never sends anything.

- **Follow-up email**: a short email in your voice to the people in the meeting, with the agreed actions. **Open in Mail** opens it as a draft in your mail app, addressed to the calendar attendees (not you); if the meeting has no calendar match, add the addresses yourself. A very long email is shortened in the draft and the full text is put on the clipboard; with too many attendees for a mail link, the draft has no recipients and the app says so. Only a draft with recipients, a subject and a body is ever opened.
- **Shorten the summary**: a shorter version. **Replace summary** puts it in place of the summary; **Undo replace** brings the old one back, once, until a new summary is generated.
- **Slack update** and **Customer interview write-up**.
- Your own quick actions, below a line in the menu. **Manage quick actions…** opens Settings → Templates, where you can write new ones or **Duplicate** a built-in to make an editable copy.

A copy reads only what its "Reads" setting says. The built-in Follow-up email also reads your notes and the meeting's actions, and has **Open in Mail**; the built-in Slack update also reads the actions. A duplicated Follow-up email or Slack update does neither, and has no **Open in Mail**.

The result opens in a panel on the right. **Copy** puts the Markdown on the clipboard; **Show source** shows it as plain text; **Regenerate** writes it again. **Cancel** stops a run and leaves the panel open saying "Cancelled.", with **Try again**; Escape, the X or a click outside the panel asks "Stop this quick action?" first and closes it. **Save to meeting** keeps it: saved outputs are listed under the summary, where **Open** shows one again, and are written to `outputs/` in the meeting folder. Saving again under the same name replaces the earlier one after asking.

The answer is cleaned the way summaries are: a model's reasoning (`<think>…</think>`) and a code fence around the whole answer are removed. An answer with nothing left is reported as "The model returned nothing." **Replace summary** refuses text the summary editor could not save afterwards.

The menu is greyed out while a recording is running, and for a meeting with no summary, notes or transcript.

### Quick and final transcripts

While you record, a fast model writes the transcript so you can read along. When the meeting ends, the model chosen in Settings → Transcription writes a more accurate final transcript from the saved audio, and the summary is written from that.

- The quick transcript is there as soon as you stop. A note above it says the final transcript is being written, with a **Cancel** link.
- The summary panel says it is waiting. **Summarise now from the quick transcript** skips the wait.
- If you start another recording, the final transcript waits until that recording has finished. If you quit the app, it carries on next time you open it.
- If the final transcript fails or you cancel it, the quick transcript stays and the summary is written from it. **Try again** is on the note.
- The switch is **Final transcript after the meeting** in Settings → Transcription. It applies to recordings of 20 seconds or more, not to imported audio. The fast model (Parakeet) must be downloaded; if it is not, the chosen model is used during the meeting as before.
- A recording shorter than 2 seconds, or with no speech in it, is not saved. Its audio goes to the Trash. A recording you wrote notes in is always kept.

## Where your meetings are kept

Each meeting has its own folder inside the folder chosen in Settings → Storage & Export (by default `Documents/Meetings`):

```
041226 1430 Weekly catch-up/
  summary.md
  transcript.md
  raw/        audio and data files
```

The audio file has you on the left channel and everyone else on the right. See `EXPORT-FORMAT.md` for the details.

## Settings

| Group | Section | What it is for |
|---|---|---|
| Recording | Recordings | Microphone and system audio devices |
| Recording | Auto-record | Switch on, timings, and which apps count as calls |
| Meetings | Calendar | Connect Google Calendar (see `CALENDAR-SETUP.md`) |
| Meetings | Templates | Your own summary layouts, and your own quick actions (import and export as JSON) |
| Meetings | Vocabulary | Names and terms, and "heard → correct" fixes |
| AI models | Transcription | The speech-to-text model, and the final transcript switch |
| AI models | Summary | The AI model that writes summaries |
| Storage | Storage & Export | Meetings folder, which files to write (summary, transcript, notes, metadata, quick-action outputs), run-after-export command, old audio clean-up |
| App | General, Beta, About | Other options, version and updates |

## Good to know

- **Calendar.** With Google Calendar connected, the meeting takes its name from the event, and the attendees and agenda are given to the summary.
- **Speakers and headphones.** Echo cancellation keeps the Me and Them labels right on laptop speakers. Headphones give the cleanest result.
- **Talking over each other.** When two people speak at exactly the same time, some words can be missed.
- **Older and imported recordings** have no Me and Them labels.
- **Old audio.** Clean-up moves audio to the Trash and only after you have seen a preview. Transcripts and summaries are kept.
- **Light mode only** in this version.
