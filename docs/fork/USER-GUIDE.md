# Notewright user guide

Notewright records your meetings, writes down who said what, and produces a summary. Everything is transcribed on your Mac. Summaries use whichever AI model you choose in Settings.

## Installing

1. Open the `.dmg` file and drag **Notewright** to Applications.
2. The first time, macOS says it could not verify the file, because the app is signed with your own certificate rather than one Apple has checked. Click **Done**, open **System Settings → Privacy & Security**, scroll down to Security and click **Open Anyway**. Do the same once for the `.dmg` and once for the app.
3. Allow **Microphone** and **Screen & System Audio Recording** when asked. The second one is how Notewright hears the other people on a call.

Updates arrive inside the app. Your permissions are kept.

## Recording a meeting

**By hand.** Click the red **Record** button at the top right of the window. Click **Stop** when you finish. While a recording runs, the bottom of the sidebar shows a red **Recording** timer; click it to go back to the recording.

**Automatically.** Switch this on in Settings → Auto-record, or click the auto-record card at the bottom of the sidebar, which turns it on and off. When a call app starts using your microphone, the menu-bar icon shows a countdown and recording begins. When the call ends, a second countdown runs and the recording stops.

- To skip a call, open the menu-bar menu and choose **Cancel – don't record this call**.
- To carry on after the call ends, choose **Keep recording**.
- Dictation tools and voice mode in the Claude and ChatGPT apps are ignored. Voice mode on claude.ai or chatgpt.com in Chrome is not: cancel it from the menu-bar menu.
- Put `#norecord` in a calendar event's title or description and that meeting is not auto-recorded. If the calendar cannot be reached when the call starts, Notewright records it anyway and a notification says the check could not be made; stop it from the menu bar if it should not be recorded. To skip just one meeting without touching the calendar, open it from **Today** and switch off **Auto-record** at the top of its page; switch it back on the same way. Skipped or `#norecord` meetings show **Won't record** on Today.

**Muting.** Muting yourself in Zoom, Meet or Teams does not mute Notewright. It still hears your microphone. Use **Pause recording** in the menu-bar menu (or **Pause** at the top of the recording screen) if you want something left out.

**The recording screen.** While a recording runs, Today is replaced by the recording screen; the sidebar stays, with a red timer that brings you back from any other page. Across the top: the meeting's name, the timer, **Mark action**, **Pause** and **Stop**. Below, three columns:

- **Live transcript.** Words appear a few seconds after they are spoken, with **Me** and **Them** when "Who said what" labels are on. It follows the latest words; scroll up to pause, and click **jump to latest** to follow again.
- **My notes** (see below).
- **Open actions with these people.** Taken from the calendar meeting happening now: open actions from earlier meetings like this one and with each person on it, and the first line of last time's summary. Tick one when it comes up and it is done everywhere. If no calendar meeting matches, it lists your own open actions instead. The box at the bottom adds an action by typing; it goes to All actions as one of your own.

**Mark action.** When something is agreed and you do not want to stop to type, click **Mark action**, press **⌘⇧A**, or choose **Mark an action** in the menu-bar menu. It adds `- [ ] Action at 11:20` to My notes and a marker in the live transcript, and the summary writes the action from what was said at that time. You can type over the line to say more.

**The menu-bar menu.** While recording it says when the recording started and offers **Open notes**, **Pause recording**, **Stop recording** and **Mark an action**. When idle it offers **Record now** and **Add action by voice**. Either way it shows your next calendar meeting, **Open Notewright**, **Settings** and **Check for Updates**. **Record now** brings the window forward; an auto-recording does not, unless you switch on "Open Notewright when a meeting starts".

**Notes.** While recording, **My notes** sits beside the live transcript. Jot down what matters in plain Markdown: `# Heading`, `- point`, `- [ ] to do`. Shorthand is fine; the summary expands it from the transcript. Notes save themselves about once a second, so a crash loses nothing. For an auto-recorded call, choose **Open notes** in the menu-bar menu to jump straight to them.

**Menu-bar icon tip.** Hold ⌘ and drag the Notewright icon to move it along the menu bar, so it is not hidden behind the notch.

## Before a meeting

With Google Calendar connected (Settings → Calendar), **Today** starts with a **Next** card: your next meeting in the coming 7 days, with when it is, who it is with, whether it will be auto-recorded, the first line of your last meeting with them, and the open actions between you (tick one there when it is done). **Prepare** opens its prep page; **Join** opens the call. Below it, **Later today** lists the rest of today's meetings and **Recent recordings** your last six. All-day, declined and cancelled events are left out. The panel on the right lists **Your open actions** and what you are **Waiting on others** for.

- Each **Later today** row shows the time, the title, how many other people are invited ("Just me" when nobody else is), **First meeting** when you have not recorded a meeting with them before, and **Won't record** when auto-record will skip it.
- The list updates itself every 5 minutes and when you come back to the window. Without a network it shows the events it last read, with "Showing your calendar as of <time> – it may be out of date." (with "yesterday" or the date when it was not read today) and a **Refresh** button.
- To hide meetings where everyone is on your own email domain, switch on **Leave out internal meetings** in Settings → Calendar.

Click a meeting to prepare for it:

- At the top: **Auto-record** for this one meeting, and **Join** when there is a Google Meet, Zoom or Slack huddle call link (only a secure `https` link on the provider's own site gets the button, so a look-alike link in an invite does not).
- **Last meeting**: the most recent meeting in the same recurring series, with the first line of its summary, what was decided, **Show the full summary** and **Open meeting**. If there is none, the most recent meeting with the same people; if there is none of those either, the most recent with the same title. So for a weekly 1:1, last week's 1:1 shows here even if you have since been at a bigger meeting with the same person; that one is listed under Earlier meetings.
- **Open actions between you** from every earlier meeting with them, yours and theirs. Tick one when it is done; click its words to open the meeting it came from.
- **Earlier meetings**: up to ten more, each with the first line of its summary and why it is there: same series, shared attendees, or similar title (title-only matches come last).
- **People** and the **agenda from the invite** are in the panel on the right, with how often you have met each person ("Met 3 times, last on 4 Dec 2026", or "First meeting"). Click a person you have met to open their page.
- A first meeting with someone says "No previous meetings".

Nothing here uses AI: the page is put together from your saved meetings, so it also works offline.

**People.** **People** in the sidebar lists everyone Notewright knows: people you have met in a recorded meeting that was matched to a calendar event, people an action was linked to, and people you add yourself with **Add person**. The table shows their email, how many meetings, when you last met and how many open actions they have. Type in the box at the top to filter by name or email. Click the star to pin someone to the sidebar.

Click a person to open their page:

- **Actions** lists the open actions given to them, with the done ones below. Type in **Assign an action to…** and press Return to give them a new one (or use the mic button). What you owe them is not listed separately: write it in the action itself, for example "Send Ed the Q1 numbers", and it stays in your own list.
- **Meetings** lists every recording they were in.
- **Notes about them** is for anything you want to remember. The notes are saved when you click away, and are shown under the person's name on the prep page of your next meeting with them.
- The panel on the right shows your next calendar meeting with them in the coming 7 days, with a link to prepare, and your last three recordings.
- **Pin** puts them in the sidebar. **···** has **Rename** and **Change email** (your calendar is not changed). **Delete** is there only for someone you added by hand; their actions stay, with the name kept as text.

**Series.** A recurring calendar meeting is a series. Open one from a pin in the sidebar, from the **Series** row of an action, or by choosing it in the **Series** filter of All meetings and clicking **Open series**. Its page shows the recorded meetings as a timeline, with the next one at the top when it is in the coming 7 days, the open actions in the series and a log of its decisions. **Rename** changes the name in Notewright only; **Pin** puts it in the sidebar. A recording joins a series through its calendar event, which you can set by hand with **Calendar event…** in the meeting's **···** menu.

**Pins.** Pinned series and pinned people sit in the sidebar under the four pages. Drag one onto another to change the order.

## After the meeting

Open a meeting from **Today** or **All meetings**.

The sidebar on the left has **Today**, **All meetings**, **All actions** (the number is your own open actions) and **People**. At the bottom it says whether auto-record is on and what is next in your calendar, and has **Settings** (or press ⌘,). The bar across the top has the page's name, **Search** (⌘K) and **Record**. Drag the top bar to move the window.

**All meetings** lists every recording by day, newest first, with its start time, the first line of its summary, who was there, how long it ran, how many actions are still open, and its status (Transcribing, Summarising, Summary failed, No summary). Filter by words in the title or summary, by **Person**, by **Has open actions** and by date. Point at a row for **Open folder**, **Rename** and **Delete**. **Upload audio** is at the top (when importing is switched on in Settings → About → Beta).

On a meeting's page the top bar has three tabs, **Turn into…**, a button that shows or hides the transcript, and a **···** menu. On this page the bar has no Search box or Record button: ⌘K still searches, and the back arrow returns to All meetings.

- **Summary** tab: the meeting's name, when it was, how long, who was there, and the template and model that wrote the summary. Then **Decisions**, then **Actions** (see below), then the whole summary, which you can edit. A **Save** button appears in the top bar when you have changed it.
- **My notes** tab: the notes from the recording. You can add to them or edit them; regenerating the summary uses the latest ones.
- **Outputs** tab: what you saved from **Turn into…**. The tab shows how many there are.
- **Transcript**, in the panel on the right, labelled **Me** (your microphone) and **Them** (everyone else). Drag its left edge to resize it. When more than one other person spoke, they become **Speaker 1**, **Speaker 2** and so on once the final transcript is written; click a label to give that speaker a name (see "Who said what" below).
- The **···** menu has **Regenerate summary** (or Generate, or Stop while one is being written), **Template**, **Model…**, **Re-transcribe…** (runs the transcription again, for example after changing the model), **Copy summary**, **Copy transcript**, **Calendar event…** (see or change the calendar event this recording belongs to), **Open folder**, **Rename…** and **Delete…**.
- **⌘K** searches everything and shows results in groups: your open **Actions**, **Meetings** (matched on title, people, summary or your notes), **In transcripts** (the line that matched, opened at that moment) and **People**. The filter button narrows meetings by date, source and whether they have a summary. Type `>` for commands: `>record` starts a recording, `>settings` opens Settings.

### Turn into…

**Turn into…**, in the top bar of a meeting's page, turns the meeting into the next thing you need. It opens a sheet with the formats down the left; click one to write it. It uses the summary model from Settings → Summary and never sends anything.

- **Follow-up email**: a short email in your voice to the people in the meeting, with the agreed actions. **Open in Mail** opens it as a draft in your mail app, addressed to the calendar attendees (not you); if the meeting has no calendar match, add the addresses yourself. A very long email is shortened in the draft and the full text is put on the clipboard; with too many attendees for a mail link, the draft has no recipients and the app says so. Only a draft with recipients, a subject and a body is ever opened.
- **Shorten the summary**: a shorter version. **Replace summary** puts it in place of the summary; **Undo replace**, which then appears beside Turn into…, brings the old one back, once, until a new summary is generated. Both count as an edit of the summary, like typing in it: they do not find the actions again (use **Extract again** for that), and they reach the meeting's files only when "Update files on edit" is on.
- **Slack update** and **Customer interview write-up**.
- Your own quick actions, under **Yours**. **Manage quick actions…** opens Settings → Quick actions, where you can write new ones or **Duplicate** a built-in to make an editable copy.

A copy reads only what its "Reads" setting says. The built-in Follow-up email also reads your notes and the meeting's actions, and has **Open in Mail**; the built-in Slack update also reads the actions. A duplicated Follow-up email or Slack update does neither, and has no **Open in Mail**.

The result appears on the right of the sheet. **Copy** puts the Markdown on the clipboard; **Show source** shows it as plain text; **Regenerate** writes it again. **Cancel** stops a run and leaves the sheet open saying "Cancelled.", with **Try again**; Escape, the X or a click outside asks "Stop writing this?" first and closes it. **Save to meeting** keeps it: saved outputs are on the meeting's **Outputs** tab, where **Open** shows one again, and are written to `outputs/` in the meeting folder. Saving again under the same name replaces the earlier one after asking.

The answer is cleaned the way summaries are: a model's reasoning (`<think>…</think>`) and a code fence around the whole answer are removed. An answer with nothing left is reported as "The model returned nothing." **Replace summary** refuses text the summary editor could not save afterwards.

The button is greyed out while a recording is running, and for a meeting with no summary, notes or transcript.

### Quick and final transcripts

While you record, the **During the meeting** model writes the transcript so you can read along. When the meeting ends, the **After the meeting** model writes a more accurate final transcript from the saved audio, and the summary is written from that. Both are chosen in Settings → Transcription (see "Transcription models" below).

- The quick transcript is there as soon as you stop. A note above it says the final transcript is being written, with a **Cancel** link.
- The Summary tab says it is waiting. **Summarise now from the quick transcript** skips the wait.
- If you start another recording, the final transcript waits until that recording has finished. If you quit the app, it carries on next time you open it.
- If the final transcript fails or you cancel it, the quick transcript stays and the summary is written from it. **Try again** is on the note.
- The switch is **Final transcript after the meeting** in Settings → Transcription. It applies to recordings of 20 seconds or more, not to imported audio. With it off, the transcript is written once, by the During the meeting model.
- A recording shorter than 2 seconds, or with no speech in it, is not saved. Its audio goes to the Trash. A recording you wrote notes in is always kept.

### Actions and decisions

A meeting's actions and decisions come from its summary. Notewright reads them straight out of the summary's **Action Items** and **Key Decisions** sections and shows them at the top of the Summary tab: decisions as cards, actions as a tick list. No second AI call is made. The summary decides which actions a meeting has and how they are worded; each action's status, owner, due date and notes are yours to set.

- Each action shows the task, who owns it (**Me** for you), the due date if the summary gives one, and a time you can click to jump to that moment in the transcript.
- Click an action's words to open it in a drawer on the right, where you set its **status** (To do, In progress, Waiting on others, Done), **owner** (you or anyone in People), **due date** and **notes**. An action that is someone else's starts as Waiting on others.
- To add or remove a meeting's action or decision, or change its wording, edit the summary (or **Regenerate** it). **Replace summary** and **Undo replace** count too. Actions you add yourself in All actions never appear on a meeting.
- **Summary updated.** If the changed summary lists different actions, a banner shows what is new, removed and reworded, with **Replace with new** and **Keep current**. Nothing changes until you choose. Keep current holds until the summary next lists something different. A change that leaves the actions the same shows no banner. Decisions always follow the summary.
- What you set on an action (tick, status, owner, due date, notes) stays with it while the summary still has it. A small rewording keeps it: an action counts as the same when at least half of its meaningful words are unchanged.
- **Delete** in the drawer hides a meeting's action everywhere. It stays hidden while the summary keeps that wording, and still shows in the summary text.
- **Rebuild actions** in the **···** menu reads the summary's actions again.
- Checkbox lines in your notes, like `- [ ] send deck Fri`, become actions because the summary is told to put each one in its Action Items table. One the summary leaves out is not an action: add a row for it by editing the summary.
- Due dates: the summary is asked to write a real date next to the words, as in `2026-12-18 (next Friday)`. If it writes only the words, the action shows the words and is not sorted by date or marked overdue.
- If the Action Items section is not a table, a list or "None noted", the list says **Couldn't read the actions from this summary** with **Regenerate summary**. The summary itself is untouched and the actions the meeting already had are kept. Small local models are more likely to stumble here.
- A template of your own gives actions and decisions only if it has sections titled **Action Items** and **Key Decisions**.
- A meeting summarised before this version keeps the list it had until its summary is next regenerated or edited; from then on the list is read from the summary, and anything you had added by hand is replaced.
- The meeting's files carry the meeting's actions and decisions. Changes to an action update the meeting's files only with "Update files on edit" on; `actions.json` at the top of the meetings folder is always kept up to date.

### All actions

**All actions** in the sidebar is every action in one place: the ones from your meetings and the ones you add yourself.

- **Add an action** by typing a line in the box at the top and pressing Return, for example `Ed to send the deck by Friday`. The owner is read from the start of the line when it is you ("I will…") or someone in People ("Ed to…", "Ana will…"); with nobody named it is yours. A date at the end is read too: "today", "tomorrow", "by Friday", "next Tuesday", "next week", "end of month", "18 Dec", "18/12". Anything it gets wrong you can change in the drawer. Today's panel has the same box. An action you add belongs to no meeting, and no summary changes it.
- **Or say it.** Click the mic button beside the box, choose **Add action by voice** in the menu-bar menu, or hold **⌃⌥Space** anywhere on your Mac (see "Adding actions by voice" below).
- **List** groups the actions by **Overdue**, **This week** (to Sunday), **Later** and **No date**, or by owner. Filter by owner; **Hide done** is on to start with. With it off, actions done in the last 7 days are listed, with a link to show older ones. Tick an action to mark it done; click the meeting name to open its meeting.
- **Board** has a column for each status: To do, In progress, Waiting on others and Done this week. Drag a card to another column to change its status (or focus a card, press Space, move with the arrow keys and press Space again). **Columns: Person** shows one column per owner instead; cards do not drag there.
- **Click an action** to open its drawer: status, owner, due date, notes, where it came from, **Mark done** and **Delete**. Esc closes it; ↑ and ↓ move to the action above or below. For a meeting's action the wording is the summary's; for one you added you can edit it.
- **Series:** choose **Group: Series** in the list or **Columns: Series** on the board to see the actions by recurring meeting. In the drawer of an action you added yourself, the **Series** row puts it in a series.
- **check** beside an owner means the meeting's summary named nobody for that action and Notewright could not tell whose it was, so it was given to you. Open it and click **It's mine**, or choose the right owner. In a meeting with one other person, Notewright first asks the summary model to pick between you and them from the transcript.
- The number beside All actions in the sidebar is how many of your own actions are open.

### Adding actions by voice

Say what needs doing, who by and when: "Ed to send the deck by Friday, and I'll book the room tomorrow."

1. **Start.** Hold **⌃⌥Space** (Control, Option, Space) and speak, then let go. Or click the mic button in All actions or on Today, or choose **Add action by voice** in the menu-bar menu, and click **Stop** when you have finished.
2. **Watch your words appear.** They are written by your during-the-meeting model as you speak. When you stop, your after-the-meeting model rewrites them more accurately.
3. **Check the list.** Each action has its wording, an owner and a due date. Click any of them to change it; the ✕ removes an action.
4. **Press Return** (or click **Add**) to save. Esc cancels and nothing is kept.

- With the Notewright window closed or behind another app, a small panel appears near the top of the screen. Notewright does not come forward.
- Your summary model picks out the title, owner and date. If that is a cloud model, your words (never the audio) are sent to it. With no connection, the built-in rules for typed actions are used and the panel says so.
- If you name someone who is not in People, the panel offers to link the action to a person with that name in your calendar, or to add them to People.
- The audio is never saved. Listening stops by itself after 3 minutes.
- Voice is off while a meeting is recording. If a call starts while you are speaking, the meeting takes over and what you had said goes to the list.
- Change or switch off the shortcut in **Settings → Actions**.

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
| | General | Appearance (Light, Dark or System), whether Notewright opens when a meeting starts, notifications |
| Recording | Devices | Microphone and system audio devices |
| Recording | Auto-record | Switch on, timings, and which apps count as calls |
| Meetings | Calendar | Connect Google Calendar (see `CALENDAR-SETUP.md`); leave internal meetings out of Today's calendar |
| Meetings | Templates | Your own summary layouts, and which one each kind of meeting uses |
| Meetings | Quick actions | Your own quick actions for **Turn into…** (import and export as JSON) |
| Meetings | Vocabulary | Names and terms, and "heard → correct" fixes |
| Meetings | Actions | The shortcut for adding an action by voice |
| AI models | Transcription | The speech-to-text models for during and after the meeting, and the final transcript switch |
| AI models | Summary | The AI model that writes summaries (see "Summaries on your Claude plan" below) |
| Storage and tools | Storage and export | Meetings folder, which files to write (summary, transcript, notes, metadata, quick-action outputs), run-after-export command, old audio clean-up |
| Storage and tools | AI tools | Connect Claude Desktop or Claude Code to your meetings (read-only) |
| Storage and tools | About | Version and updates, and the Beta switches |

**Appearance.** Settings → General → Appearance: **Light**, **Dark**, or **System**, which follows your Mac. System is the default.

**Open Notewright when a meeting starts.** Settings → General. Off (the default): auto-record starts quietly and only the menu bar changes. On: the window comes forward when an auto-recording starts. (This switch used to be under Auto-record as "Show Notewright when a recording starts".)

## Transcription models

Settings → Transcription has two choices and one list of models.

- **During the meeting** writes the live transcript. Pick a small model: it runs for the whole meeting, so it decides how much memory and battery recording uses.
- **After the meeting** writes the final transcript, and is also used for imported audio and "Retranscribe". Pick a large model.

| Model | Group | Download | Good for |
|---|---|---|---|
| Cohere Transcribe 2.0 Nano | Small | 0.5 GB | The live transcript. Fastest, and more accurate than Parakeet |
| Parakeet v3 | Small | 0.6 GB | The live transcript when you want the graphics chip left free |
| Cohere Transcribe 2.0 | Large | 2.2 GB | The most accurate final transcript. For Macs with 16 GB of memory or more |
| Cohere Transcribe 2.0 Compact | Large | 1.5 GB | The same model in a smaller file, for Macs with 8 GB |
| Whisper Large v3 Turbo | Large | 1.5 GB | Languages Cohere does not know, and spelling names from your vocabulary list |

- **Recommended for this Mac** marks the two models Notewright suggests for the memory your Mac has.
- **Download** fetches a model; **Cancel** stops it (it carries on from where it stopped next time). **Delete** removes a downloaded model's file.
- If a chosen model is not downloaded when it is needed, Notewright uses the best one that is, and says so. Download the chosen one and it is used from then on.
- Cohere models know 14 languages: English, French, German, Italian, Spanish, Portuguese, Greek, Dutch, Polish, Chinese, Japanese, Korean, Vietnamese and Arabic.
- Models from before this list (other Whisper sizes, Parakeet v2) appear under **Older models on this Mac** if you downloaded them. They still work, but cannot be downloaded again once deleted.

## Who said what

Your microphone is always **Me**. After a meeting, Notewright listens to the other side of the call and tells the voices apart:

- Lines become **Speaker 1**, **Speaker 2** and so on, in the order people first speak. With only one other voice, the label stays **Them**.
- **Click a speaker's label** in the transcript, type a name and press Enter. Every line of theirs in that meeting changes, and the meeting's files are written again. Clear the name to go back to the number. The summary already written does not change; **Regenerate** to have it use the name.
- A new line starts whenever the speaker changes, so a meeting with several people on the call has more, shorter lines than before.
- Names belong to one meeting. Notewright does not recognise a voice in the next meeting.
- It happens when the final transcript is written (so not for recordings under 20 seconds, or with the final transcript switched off), when you **Re-transcribe**, and when you import audio. In imported audio every line is split, because there is no separate "Me" side.
- It is not perfect: two similar voices can be merged, and one person can be split in two, especially with background noise or people talking over each other.
- It adds about 3 minutes per hour of audio, after the meeting. It is tuned for English. Someone who says very little (under 2% of the talking, about a minute in an hour-long meeting) may not get a speaker number of their own. When you import a file or use Re-transcribe, the window shows a percentage while it works. Starting a new recording pauses it, with the rest of the final transcript.
- Switch it off in Settings → Transcription → **Separate the speakers on a call**. The same card downloads the two small models it needs (35 MB).

## Summaries on your Claude plan

If you pay for a Claude plan (Pro or Max) and have Claude Code installed and signed in on this Mac, Notewright can write summaries with it, with no API key and no API credits.

1. Open Settings → Summary.
2. Choose the provider **Claude (your subscription, no API key)**.
3. Choose **sonnet** (lighter on your plan's limits) or **opus**.
4. The green line should say "Claude is signed in with your Max plan." (or your plan's name). If it is amber, do what it says, then click **Check again**.

Good to know: each summary counts towards your Claude plan's usage limits, shared with everything else you use Claude for. The transcript, your notes and the meeting details are sent to Anthropic. If Claude has reached its limit or is signed out, the summary fails with a message saying so; fix it and click **Try again**. Notewright never switches to another provider by itself.

## Asking AI tools about your meetings

Claude Desktop and Claude Code can search and read your meetings, for example "what did we decide about pricing in the last month?". They read only the meetings folder, never change anything, and work while Notewright is closed. They see a meeting's actions and decisions only when **Metadata (JSON)** is ticked in Settings → Storage & Export (the files to export); without it they read the summary, notes and transcript but find no actions. Any AI tool you connect can read your meeting summaries, notes, actions and transcripts; a tool that uses a cloud model sends what it reads to that provider.

Open Settings → Integrations → AI tools. Then:

**Claude Desktop**
1. Click **Copy** next to "Claude Desktop".
2. In Claude Desktop open Settings → Developer → **Edit Config**. This opens `claude_desktop_config.json`.
3. Paste. If the file already has an `"mcpServers"` section, put only the `"notewright"` entry inside it, with a comma between entries.
4. Save, then quit Claude Desktop and open it again. Ask it about your meetings.

**Claude Code**
1. Click **Copy** next to "Claude Code".
2. Paste it in Terminal and press Return. You only do this once: it adds Notewright for you, so it works in every folder.
3. Start `claude` in any folder and ask about your meetings. `claude mcp list` shows whether it is connected.

**Test** in the same place starts the server once and reports how many tools and meetings it sees. If you move the meetings folder in Storage & Export, connected tools follow it; nothing needs setting up again. Notewright Dev has its own entry, `notewright-dev`, which reads only Dev's meetings. A meeting you delete in Notewright is no longer seen by AI tools, even if exporting is switched off by then or its folder could not be moved to the Trash. If the meetings folder is unavailable when you delete it (for example, its drive is unplugged), Notewright tells you, and finishes removing it when the folder is back: at the next launch, or within a minute while Notewright is open. It only moves a folder to the Trash then if it can confirm the folder is still that meeting's; if not, or if the Trash refuses it, you get one "Meeting folder not removed" notice saying why, and can remove the folder yourself. If you change the meetings folder before the drive is back, Notewright tells you once that the files in the earlier folder were not removed. Any other problem (for example, the index file cannot be written) is told once as "Meeting index not updated" and is not retried. Meetings deleted with an earlier version of Notewright are also hidden from AI tools at the next launch (P-16).

## Good to know

- **Calendar.** With Google Calendar connected, the meeting takes its name from the event, and the attendees and agenda are given to the summary. If the calendar cannot be reached when a meeting is saved, Notewright tries again every 15 minutes. That later try only renames the meeting if its title is still the one it was saved with: a name the summary gave it, or one you typed, is kept, and the event's attendees and agenda are still added.
- **Speakers and headphones.** Echo cancellation keeps the Me and Them labels right on laptop speakers. Headphones give the cleanest result.
- **Speaker labels.** Lines from your microphone are yours; lines from the computer's sound are "Them". When nothing at all was heard from the computer's sound (you recorded on your own), every line of the final transcript is yours. The AI is given "Other speaker" instead of "Them" and is told it is not a person's name, so summaries and actions should no longer name anyone "Them"; an action it gives to "Them" or "Other speaker" has no owner. The AI can still slip, most often a small model on your Mac: if a summary still names someone "Them", edit that line in the summary, or click **Regenerate** to try again. To repair a meeting recorded before this fix where some of your lines say "Them", or a summary that names someone "Them": click **Re-transcribe**, then **Start Retranscription**, and when it has finished click **Regenerate**. The actions are found again with the new summary.
- **Talking over each other.** When two people speak at exactly the same time, some words can be missed.
- **Older and imported recordings** have no Me and Them labels.
- **Old audio.** Clean-up moves audio to the Trash and only after you have seen a preview. Transcripts and summaries are kept.
- **Light mode only** in this version.
