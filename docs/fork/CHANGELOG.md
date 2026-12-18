# Changelog

What Notewright adds to or changes in Meetily. Based on Meetily 0.5.0 (upstream commit `2166bc6`).

## Unreleased

## 1.4.0

**After the redesign: Settings and auto-record (RD-45)**
- **Auto-record no longer skips a call when your calendar cannot be reached.** It records, and a notification says the `#norecord` check could not be made so you can stop it from the menu bar. `#norecord` and the per-meeting Auto-record switch work as before whenever the calendar answers.
- **The auto-record card at the bottom of the sidebar is a switch.** Click it to turn auto-record on or off.
- **Settings has a back arrow** in the top bar, which returns you to where you opened it from.
- **The icons are back** beside each section in the Settings list.
- **Templates and Quick actions are separate Settings sections.** **Manage quick actions…** opens the Quick actions one.

**Redesign, phase 6: the recording screen and the menu-bar menu (RD-37 to RD-44)**
- **New recording screen**, inside the normal window with the sidebar still there. A bar across the top shows the meeting's name, the timer, **Mark action**, **Pause** and **Stop**. Below it are three columns: the live transcript, **My notes**, and the open actions with the people on the call.
- **The third column** comes from the calendar meeting happening now: open actions from earlier meetings like it and with each person, and the first line of last time's summary. Tick an action there and it is done everywhere. With no calendar meeting, it lists your own open actions. A box at the bottom adds an action by typing, without speaking.
- **Mark action** (the button, ⌘⇧A, or **Mark an action** in the menu-bar menu) adds a line such as `- [ ] Action at 11:20` to My notes and a marker in the live transcript. The summary writes the action from what was said at that time.
- **Me and Them** show against live transcript lines when "Who said what" labels are on. The transcript follows the latest words; scroll up to pause it and click **jump to latest** to follow again.
- **The menu-bar menu** uses plain wording (**Record now**, **Pause recording**, **Stop recording**, **Open Notewright**), says when the recording started, shows your next calendar meeting, and gains **Mark an action**.
- A recording that cannot start now says why in a message on screen.
- The Copy and Language buttons above the live transcript are gone from the recording screen: copy the transcript from the meeting page afterwards, and set the language in Settings → Transcription.
- Not built: the Me and Them sound-level meters in the design (RD-39).
- Not yet tried with a real recording: see `DECISIONS.md` RD-37 to RD-44 and the note in `DEV-TESTING.md` section 4e. A real recording in Notewright Dev is needed before release.

**Redesign, phase 1: new sidebar, toolbar, dark mode and Settings layout (RD-12, RD-13, RD-15)**
- **Dark mode.** Settings → General → Appearance: Light, Dark or System (the default, which follows your Mac). Every screen takes its colours from one set of light and dark values. Screens not yet restyled are usable in dark and will be finished in later phases.
- **New sidebar** with labels in place of the icon rail: Today, All meetings, All actions (with the number of your own open actions) and People. At the bottom: whether auto-record is on and the next calendar meeting, a red Recording timer while a recording runs (click it to open the recording), and Settings.
- **A bar across the top of every page** with the page's name, Search (⌘K) and the one **Record** button. The Start recording, Open actions, People and Search buttons on the Meetings page are gone, and so are the Back buttons: pages inside another page have a back arrow in the top bar.
- **All meetings** is a new page listing every recording. **Today** is the page the app opens on, with today's calendar above the recordings. Upload audio moved to the top of All meetings.
- **Settings** opens on General, with the sections renamed and regrouped: General; Devices and Auto-record; Calendar, Templates and quick actions, Vocabulary; Transcription and Summary; Storage and export, AI tools and About. Beta is now under About. ⌘, opens Settings.
- "Show Notewright when a recording starts" is renamed **Open Notewright when a meeting starts** and moved from Auto-record to General. Your saved choice is kept.
- The window's close, minimise and zoom buttons now sit inside the sidebar, the window uses the system font, and it cannot be made smaller than 940 × 600.

**Redesign, phase 2: Today, All meetings, the meeting page, Turn into…, search and meeting prep (RD-18 to RD-23)**
- **Today** now starts with a **Next** card for your next calendar meeting (in the coming 7 days): when, who with, whether it will be auto-recorded, the first line of your last meeting with them and the open actions between you, with **Prepare** and **Join**. Below it are **Later today** and your six most **Recent recordings**. A panel on the right lists **Your open actions** and what you are **Waiting on others** for.
- **All meetings** is a table grouped by day: time, meeting and the first line of its summary, people, length, open actions and status. Filter by words, **Person**, **Has open actions** and date. Open folder, Rename and Delete appear when you point at a row.
- **The meeting page is rearranged.** Tabs in the top bar: **Summary**, **My notes** and **Outputs**. The Summary tab shows the meeting's name and details, then Decisions as cards and Actions as a list, then the whole summary (still editable; **Save** appears in the top bar when you change it). The transcript moved to a panel on the right that you can resize or hide; the choice is remembered.
- The rows of buttons above the summary and transcript are gone. Regenerate, Template, Model, Re-transcribe, Copy summary, Copy transcript, Calendar event, Open folder, Rename and Delete are in a **···** menu. The calendar event strip is now **Calendar event…** in that menu. The meeting page's top bar has no Search box or Record button; ⌘K still works there.
- **Quick actions is now "Turn into…"** and opens as a sheet in the middle of the window: formats on the left, the result on the right. Saved outputs moved from under the summary to the **Outputs** tab.
- **Search (⌘K)** shows results in groups: open Actions, Meetings, In transcripts and People. The date, source and summary filters are behind the filter button. Type `>record` or `>settings` to run a command.
- **Meeting prep** has the last meeting (first line, decisions, the full summary on request), open actions between you and earlier meetings on the left, and people and the agenda in a panel on the right.
- **Skip auto-record for one meeting**: a new **Auto-record** switch at the top of a meeting's prep page. It is kept in the auto-record settings file and forgotten a day after the meeting; `#norecord` in the calendar still works.
- Not built yet from the designs: the audio player and Find in transcript on the meeting page (RD-19), and the Series filter in All meetings (phase 5).

**Redesign, phase 3: actions are one database, with a list, a board and a drawer (RD-1 to RD-4, RD-8 to RD-11, RD-24 to RD-27)**
- **Add your own actions.** Type a line at the top of **All actions**, or in Today's panel, and press Return: "Ed to send the deck by Friday" becomes an action for Ed due on Friday. An action you add belongs to no meeting and no summary ever touches it. The owner is read only when it is you ("I will…") or someone in People; otherwise it is yours. Dates such as "tomorrow", "by Friday", "next Tuesday", "18 Dec" and "end of month" are understood. This works offline.
- **Every action has a status**: To do, In progress, Waiting on others or Done. Actions from summaries start as To do when they are yours and Waiting on others when they are someone else's; existing actions were given a status the same way.
- **All actions has two views.** **List** groups by Overdue, This week, Later and No date (or by owner), with an owner filter and Hide done. **Board** has a column for each status: drag a card to another column to change its status. The board can also show a column per person. Done actions stay in view for 7 days.
- **Click an action to open it** in a drawer on the right: set its status, owner (you or anyone in People), due date and notes, mark it done or delete it. Esc closes; ↑ and ↓ move to the next action. The same drawer opens from an action on the meeting page.
- **The summary still decides a meeting's actions and their wording; the rest is yours.** Status, owner, due date and notes you set on a meeting's action are kept when the summary changes, as long as the action is still there. An action counts as still there when at least half of its meaningful words are unchanged, so a small rewording no longer loses the tick.
- **"Summary updated" banner.** When a regenerated or edited summary lists different actions, the meeting page shows what is new, removed and reworded, with **Replace with new** and **Keep current**. Nothing changes until you choose. Keep current holds until the summary next lists something different. A first summary, and a change that leaves the actions the same, show no banner. Decisions always follow the summary.
- **Delete** on a meeting's action hides it everywhere; it stays hidden while the summary keeps that wording, and still shows in the summary text. Deleting an action you added removes it.
- **Rebuild actions** in the meeting page's **···** menu reads the summary's actions again.
- A summary whose Action Items cannot be read now leaves the meeting's actions as they were, where it used to clear them.
- **People are now saved** in the database, filled from the calendar attendees of your recorded meetings, so an action's owner can point at a person. A name in a summary is matched to a person only when it fits exactly one (an attendee of that meeting first); it is never guessed between two.
- **Files and AI tools:** a new `actions.json` at the top of the meetings folder lists every action, including the ones you added. Each meeting's files gain `status` and `notes` on its actions. The AI tools' `list_actions` now includes your own actions and each action's status, notes and source.
- **Database:** the actions table was rebuilt so an action can exist without a meeting. As with every database change, a backup is made first, and a version of Notewright from before this change cannot open the database afterwards.
- Not built yet from the designs: the Series field and series columns (phase 5), the activity history and "Draft a reminder" in the drawer, and changing owner or date directly in the list row (use the drawer).

**Redesign, phase 4: add actions by voice (RD-5 to RD-7, RD-28 to RD-32)**
- **Say an action instead of typing it.** Click the mic button beside the "new action" box in All actions or on Today, choose **Add action by voice** in the menu-bar menu, or hold **⌃⌥Space** anywhere on the Mac. Your words appear as you speak, written by your during-the-meeting model. When you stop, your after-the-meeting model rewrites them, and the actions are picked out into a list you can edit: wording, owner and due date. Nothing is added until you press Return or click **Add**; Esc cancels. One recording can hold several actions.
- **Hold to talk.** With the shortcut, speak while you hold the keys and let go to finish. From the mic button or the menu bar, click **Stop** (or press Return) when you have finished. Listening stops by itself after 3 minutes.
- **It works with the window closed.** When Notewright is not the app in front, a small panel floats near the top of the screen instead of the main window coming forward.
- **Who picks out the actions.** Your summary model reads the words (the words, never the audio) and returns each action's title, owner and date. If it cannot be reached, or does not answer within 45 seconds, the built-in rules used for typed actions are used instead and the panel says so.
- **Names it does not know.** When you name someone who is not in People, the preview says so. If someone with that name is invited to a calendar event in the next 30 days it offers **Link to** them; otherwise **Add … to People**. Typed actions get the same offer. Until you choose, the action is saved with the name as you said it.
- **Settings → Actions** (new): switch the shortcut off, or change it. If macOS will not give Notewright the keys (another app has them), the section says so.
- Voice actions are saved with the source **Voice** and belong to no meeting. The audio is never written to disk.
- Voice is off while a meeting is being recorded. If a call starts while you are speaking, the meeting takes the microphone and what you said so far goes to the preview. While a meeting's final transcript is being written, the rewrite of your words waits for up to 20 seconds and then the live words are used.

**Redesign, phase 5: People, series and pins (RD-17, RD-33 to RD-36)**
- **People is a table**: name, email, meetings, last met and open actions, with the email's domain under the name in place of a company. It lists everyone in People: those you have met in a recording, those an action was linked to, and those you add with **Add person**. Click the star to pin someone to the sidebar.
- **A person's page** has three tabs. **Actions**: the open actions given to that person (and the done ones below), with a box to assign them a new one by typing or by voice. **Meetings**: every recording they were in. **Notes about them**: your own notes, which also appear on the prep page of your next meeting with them. The panel on the right shows your next calendar meeting with them and the last three recordings. **···** has Rename and Change email; Delete is offered only for someone you added by hand, and their actions keep the name as text.
- **Every action from a meeting now has an owner.** When the summary names nobody: in a meeting with one other person, the summary model is asked whether the action is yours or theirs, using the transcript. If it cannot tell, or the meeting had several people, the action is given to you and marked **check** in All actions; open it to confirm ("It's mine") or pick someone else. Actions already in the database with no owner are given to you with the same mark, without asking the model.
- **Series.** A recurring calendar meeting is a series. Its page lists the recorded meetings as a timeline with the next one at the top, the open actions and a log of the decisions made in it. A series can be renamed (your calendar is not changed) and pinned.
- **Pinned series and Pinned people** in the sidebar, under the four pages. Drag a pin onto another to reorder. A pinned person shows their number of open actions.
- **Series elsewhere:** a **Series** filter in All meetings; **Group: Series** in the All actions list and **Columns: Series** on the board; and a **Series** row in an action's drawer, where an action of your own can be put in a series (a meeting's action follows its meeting).
- **Files:** each entry of `actions.json` gains `series` (the series name, or null) and `owner_to_check`.
- **Database:** a new table for series, and new columns on actions and people. As with every database change, a backup is made first, and an older version of Notewright cannot open the database afterwards.
- Not built from the designs (RD-14): a default template per series, merging duplicate people, linking a speaker to a person, and hand-made series. "Next with…" looks 7 days ahead, as Today does.

**Voice mode in Claude and ChatGPT no longer starts a recording (VM-1)**
- The Claude and ChatGPT desktop apps are now on auto-record's ignore list, so talking to them by voice is not taken for a call. ChatGPT is covered under both its current identifier and the one used before July 2026 (now "ChatGPT Classic").
- This applies to new installs and to **Reset to defaults** in Settings → Auto-record. If you have used Notewright before, your saved list is not changed: add `com.anthropic.claudefordesktop`, `com.openai.codex` and `com.openai.chat` there yourself, or click Reset to defaults (which also removes anything you added).
- Voice mode on claude.ai or chatgpt.com in Chrome is not covered (VM-2): Chrome is also where Meet calls happen.

## 1.3.0

**New transcription models, and one for each job (CT-1 to CT-12)**
- Notewright can now use **Cohere Transcribe 2.0**. On a made-up four-person test meeting it made 2 mistakes where Whisper Large v3 Turbo made 5 and Parakeet 13, and it was about twice as fast as Whisper.
- Settings → Transcription now has two choices: **During the meeting** (the live transcript) and **After the meeting** (the final transcript, imported audio and "Retranscribe"). The Whisper/Parakeet drop-down is gone.
- One list of five models, grouped **Small** (Cohere Transcribe 2.0 Nano, Parakeet v3) and **Large** (Cohere Transcribe 2.0, Cohere Transcribe 2.0 Compact, Whisper Large v3 Turbo). Each shows its download size and the memory it uses, and the ones **Recommended for this Mac**: Nano during the meeting; after it, Cohere 2.0 on a Mac with 16 GB of memory or more, Compact below that.
- The other Whisper sizes and Parakeet v2 are no longer offered. Any you have downloaded stay on your Mac under **Older models on this Mac**, still work if chosen, and can be deleted there.
- Your current choices are kept. Settings → Transcription offers once to download the recommended models and switch; **Keep my current models** leaves everything as it is.
- A new install downloads Cohere Nano during setup (about 500 MB, where it downloaded Parakeet), then the larger model in the background.
- If a chosen model is not downloaded when it is needed, Notewright uses the best model that is and tells you. A recording is never blocked while any model is installed.
- Choosing a large model for during the meeting shows a note about memory and battery.
- Cohere models know 14 languages and are not given your vocabulary list while transcribing (your "heard → correct" fixes are still applied afterwards, and the summary still uses the list). Whisper is kept for other languages and for spelling names from the list.
- The Cohere models run in a separate helper program inside the app (built on the open-source transcribe.cpp).

**Speaker 1, Speaker 2: who said what on the other side of a call (CT-4, CT-13 to CT-15)**
- After a meeting, the call's side of the transcript is split by voice: lines that said **Them** now say **Speaker 1**, **Speaker 2** and so on, numbered in the order people first speak. Your own lines stay **Me**. If only one other voice is found the label stays **Them**.
- Transcript lines on the call's side are cut where the speaker changes, so one line never mixes two people. (Lines were cut only at pauses before, and people often answer each other without one.)
- Click a speaker's label in the transcript to give them a name for that meeting. Every line of theirs changes, and so do the meeting's files. Clear the name to go back to the number. Names are per meeting: Notewright does not remember voices.
- It runs as part of the final transcript after a recording, on **Re-transcribe**, and on imported audio (where every line is split, as there is no "Me" side). A name you gave is kept when a meeting is transcribed again, as long as that person's lines can still be matched.
- Summaries, actions and quick actions are told that "Speaker 2" is an unnamed person, not a name. A name you give a speaker is used as that person's name the next time a summary is written.
- Settings → Transcription → **Separate the speakers on a call** switches it off. It is on by default.
- While speakers are being separated, the import and Re-transcribe windows show how far it has got ("Separating speakers... 42%"). It takes about 1¾ minutes for a 39-minute file on an M4. The step names under the progress bar are in plain words ("Finding speech", not "vad"). Importing a file no longer reads it twice for this step.
- It needs two small models (35 MB together), downloaded when you accept the offer of the new transcription models, during first-time setup, or with **Download** in that settings card. Until they are downloaded, lines stay **Them**.
- The voice model is one trained on English speech (CT-18). On a made-up four-voice test meeting it found the four speakers, in about 7 seconds for 2½ minutes of audio. On one real two-person call it correctly found a single voice on the other side. On a real 39-minute call with four people it found four speakers, plus stray fragments of 3 to 22 seconds that are now ignored: a "speaker" with under 2% of the speech is not counted as a person. (The first model tried was trained on Chinese speech: it made 12 speakers of those four people and took three and a half times as long.) That is all it has been tuned on: expect some merged or split speakers on real meetings. It runs on the processor, in the same helper program as the Cohere models, using the open-source sherpa-onnx.

## 1.2.0

**Actions and decisions always match the summary (AM-1)**
- The actions and decisions under a summary are now read straight from the summary's **Action Items** and **Key Decisions** sections. They used to come from a second AI call, which could disagree with the summary. Now the list, the summary text and the meeting's files always say the same thing.
- No second AI call after each summary: a little faster, and nothing extra counted against a Claude plan.
- To add, change or remove an action or decision, edit the summary or regenerate it; the list follows. **Add action**, **Add decision**, edit, delete and **Extract again** are gone from the list. Ticking an action done stays, there and in Open actions.
- A tick stays with an action while its wording is unchanged in the summary.
- Checkbox lines in your notes become actions through the summary, which is told to give each one a row.
- The summary is asked to write due dates as a real date plus the words, for example `2026-12-18 (next Friday)`.
- If the Action Items section cannot be read, the list says so and offers **Regenerate summary**.
- Meetings you already have keep their lists until their summary is next regenerated or edited.

**Summaries on your Claude subscription (CS-1)**
- Settings → Summary has a new provider, **Claude (your subscription, no API key)**. Notewright runs Claude Code, already installed and signed in on your Mac, to write the summary, so it uses your Claude plan and no API credits. Choose **sonnet** (the default) or **opus**. Actions and quick actions use it too, because they use the summary model.
- The settings page shows whether Claude is installed and signed in, and with which plan, with **Check again**.
- Each summary counts towards your plan's usage limits, and the transcript is sent to Anthropic, as with the Claude API option.
- Notewright never reads or stores your Claude login. It will not use Claude when it is signed in with an API key instead of a Claude account, and it ignores any API key set on the Mac, so the plan is what gets used.
- If Claude is not installed, not signed in, or has reached its usage limit, the summary fails with a message saying so and **Try again** works once that is fixed. Notewright does not switch to another provider on its own.
- The existing "Claude" provider is now labelled **Claude (API key)**. Nothing else about it changed.

**Meetings page and summary panel**
- **Upcoming** on the Meetings page is now **Today's calendar**: a blue card showing today's date and only today's meetings that have not ended (it listed the next 7 days). When there is nothing left it says "No more meetings today." The prep page for a meeting and **People** are unchanged (UI-1).
- With a calendar connected, your recorded meetings now start under a **Recordings** heading with a count, so they are not mistaken for calendar events (UI-5).
- The summary panel's template button now shows the name of the template the summary was written with; click it to choose another. **Regenerate** (or **Generate** before the first summary) sits to its right (UI-2).
- **Save** and **Copy** in the summary panel are icons only; hover for the name. The **Language** button is gone from the summary panel: the summary language is set in Settings → Summary → Summary Language. A language already chosen for an existing meeting is kept (UI-3).

**Transcription quality**
- The transcription language now defaults to English instead of "Auto Detect", which could turn a short or quiet stretch into another language (for example "Спасибо."). If you have never chosen a language in Settings, you are moved to English; a language you chose yourself is kept. Change it with the **Language** button above the transcript on the recording screen.
- Whisper is no longer given your vocabulary as a hint. The hint made it invent caption-style speaker names inside the text ("Paul Jayneen, Ph.D.:"): 24 in one real 39-minute meeting, none without it. The vocabulary still sets the spelling in summaries, and "heard → correct" pairs still fix transcripts. The Vocabulary screen says so.
- Whisper now starts each piece at its most careful setting (temperature 0, real beam search) rather than a slightly random one.

## 1.1.0

**Fixes**
- Your own words were labelled "Them" in the final transcript after a long stretch of talking with only short pauses: the final transcript cuts long speech into pieces, cut some pieces a second time, and then labelled the extra pieces as the other side. Each piece now keeps the label of the side it came from, and when nothing at all was heard from the computer's sound, every line is yours (P-17). This fault was in every version since speaker labels were added (0.9.0). To repair a meeting it affected, see "Speaker labels" in the user guide.
- Summaries, actions and quick actions could use "Them" as if it were a person's name (for example "Stu, Them, and Sam"). The AI is now sent "Other speaker" for the other side's lines and is told that a speaker label is never a name; an action the AI assigns to "Them" or "Other speaker" is saved with no owner. The transcript on screen, the exported files and AI tools (MCP) still say "Them" (P-18).
- A meeting saved while the calendar could not be reached was renamed back to "ddmmyy hh:mm Recording", and its folder with it, when the calendar was tried again 15 minutes later, even though the summary had given it a better name. The later try now only renames a meeting whose title has not changed since it was saved; a title from the summary or one you typed is kept, and a calendar event it finds is still attached (P-19).
- "Couldn't extract actions – The actions could not be saved." could appear right after a new recording's first summary, because the actions were saved at the same moment as the meeting's files were updated. Saving the actions now waits for the other save to finish, and tries again (three tries in about two seconds) if the database is still busy; adding and deleting actions and decisions, and saving quick-action results, wait the same way. Nothing was lost when it happened: **Try again** worked.

**Upcoming meetings and prep (F12)**
- With Google Calendar connected, an **Upcoming** section at the top of the Meetings page lists the next 7 days, grouped Today, Tomorrow and by day: time, title, how many people ("Just me" when nobody else), **Met before** when you have recorded a meeting with them, and `#norecord`. All-day, declined and cancelled events are left out. With no calendar connected the section does not appear.
- The list refreshes every 5 minutes while the window is showing and when you come back to the window, never more than once a minute. Offline it shows the last events it read, with "Showing your calendar as of <time> – it may be out of date." (with "yesterday" or the date when it was not read today) and **Refresh**.
- Click a meeting to prepare: when and how long, organiser and attendees ("Met 3 times, last on 4 Dec 2026" or "First meeting"), the agenda as plain text, **Join** for the call link (only a genuine `https` Google Meet, Zoom or Slack huddle link), the **last meeting** with its full summary (the last one in the same recurring series; if none, the last with the same people; if none, the last with the same title), **open actions** from every earlier meeting with them (Mine and Theirs, tick them off there), and up to ten **earlier meetings** with the first line of each summary and why it matched (same series, shared attendees, similar title; title-only matches come last). A first meeting with someone says "No previous meetings". No AI is used: it is put together from what is already saved.
- **People** (a button on the Meetings page): everyone you have met in a recorded meeting that was matched to a calendar event, with how many meetings and when you last met; click a person for their meetings and the open actions from them.
- Settings → Calendar → **Leave out internal meetings** hides events where everyone is on your own email domain.
- Meetings recorded before this version link up by attendees and title; from now on recurring events also link by series.

**Actions and decisions (F10)**
- After a summary is written, the same model lists the meeting's actions (task, owner, due date, where in the transcript) and decisions. They appear in **Actions & decisions** under the summary.
- Every checkbox line in your notes (`- [ ] …`) is an action, yours unless the meeting says otherwise. A ticked box (`- [x]`) starts ticked.
- Actions from your notes are listed in the same order as the lines in your notes, also after **Extract again**. They keep their place in the list, and so do the actions the model found, so an action you added yourself stays exactly where it was. (After a run that finds no actions of the model's own, the next ones are added at the end.)
- Tick, edit, add and delete actions and decisions; Undo is offered after a delete. **Extract again** keeps everything you edited, ticked, added or deleted (an item you reworded does not come back in its old words); the rest is replaced by what the model finds this time.
- Known issue (P-9): an action ticked in your notes (`- [x]`) and unticked in the app is ticked again by the next extraction. Untick it in your notes too. A fix is planned for a later release.
- If the model's answer cannot be read, the summary stays and the section says "Couldn't extract actions" with **Try again**.
- If a meeting's summary and notes are too long for the chosen model, extraction stops with "This meeting's summary and notes are too long for the selected model. Choose a model with a larger context in Settings, then try again." The summary is never cut to fit, nothing is sent to the model, and the existing actions stay as they are.
- **Open actions** (a button on the Meetings page when anything is open) lists every open action across meetings, grouped Mine and Others', soonest due first, each linking to its meeting and transcript line.
- `actions` and `decisions` in the `summary.md` front matter and `meeting.json`; `open_actions` on each `meetings.jsonl` line. When a summary updates the meeting's files (the first summary always, a regenerated one only with "Update files on edit" on), they are updated again once the actions are found, so "Run after export" runs a second time. Ticking, editing and **Extract again** update the files with "Update files on edit" on. If that second update fails the same way as the first, "Meeting export failed" is not shown again (the same failure for the same meeting is shown once a minute).

**Quick actions (F11)**
- A **Quick actions** menu at the top of each meeting: Follow-up email, Shorten the summary, Slack update and Customer interview write-up, plus your own saved prompts. The result opens in a side panel saying which model wrote it, with **Copy**, **Regenerate** and **Cancel**.
- **Save to meeting** keeps a result with the meeting. Saved outputs are listed under the summary (Open, Delete) and written to `outputs/<name>.md` in the meeting folder; `meeting.json` lists them under `outputs`. "Quick-action outputs" can be unticked in Settings → Storage & Export.
- **Replace summary** (Shorten the summary, or your own prompts set to replace) swaps in the new text after a confirm. **Undo replace** puts the old summary back, once, until a new summary is generated.
- **Open in Mail** for the follow-up email opens a draft addressed to the calendar attendees (not you) in your mail app. Nothing is ever sent.
- Your own quick actions in Settings → Templates: name, prompt, what it reads (summary, transcript, my notes or everything) and what it makes. Duplicate, edit, delete, and import or export them as JSON.
- Quick actions use the summary model from Settings. When "Everything" is too long for the model, the transcript is left out and the panel says so.
- Answers are cleaned like summaries: a model's reasoning (`<think>…</think>`) and a code fence around the whole answer are removed. **Cancel** keeps the panel open on "Cancelled." with **Try again**; closing the panel while a quick action runs asks first.
- **Quick actions** (and **Undo replace** when it shows) sit in the meeting's top row, just before **Rename** and **Delete** and in the same style, instead of on a row of their own, so the transcript and summary start higher. On a narrow window these controls show only their icons.

**Notes (F9)**
- **My notes** beside the live transcript while recording, and a **My notes** tab beside Summary on the meeting page. Plain Markdown, saved about once a second and kept through a crash.
- Summaries are built around your notes: every note is reflected and expanded from the transcript, nothing is added that the transcript does not support, and your headings are kept. The automatic summary and Regenerate always use the latest notes.
- The "Add context for AI summary" box under the transcript is gone; your notes do its job.
- **Open notes** in the menu-bar menu while recording.
- `notes.md` in the meeting folder, with the time each line was written; `notes_file` in the front matter; `notes_markdown` and `notes_line_times` in `meeting.json`. "My notes" can be unticked in Settings → Storage & Export.
- ⌘K search finds words in your notes.
- A recording you wrote notes in is never discarded as empty.
- An interrupted recording with notes but no transcript yet can be recovered; the notes come back with the meeting.

**AI tools (F13)**
- Claude Desktop, Claude Code and other MCP tools can search and read your meetings: Notewright now includes a small read-only MCP server. It has five tools: search meetings, list meetings, read a meeting (summary by default; notes, actions and decisions, and the transcript in pages, when asked), list action items and list people.
- Settings → Integrations → AI tools shows the Claude Desktop snippet and the Claude Code command with Copy buttons (the command adds Notewright for you, so Claude Code finds it in every folder), the meetings folder being served, and a **Test** button. Notewright Dev's snippets use the name `notewright-dev` and Dev's own data, so both can be connected side by side.
- It reads only the meetings folder, works when Notewright is not running, follows a change of meetings folder without being set up again, and can never change, delete, record or send anything. Any AI tool you connect can read your meetings; one that uses a cloud model sends what it reads to that provider.
- Notewright now writes the meetings folder it uses into its export settings when they did not name one yet, so the server reads the same folder. Where meetings are saved does not change.
- Deleting a meeting that was ever exported now always marks it deleted in `meetings.jsonl`, also when exporting is switched off or its folder could not be moved to the Trash, so AI tools never see it again (P-14). If the meetings folder is unavailable at that moment (an unplugged drive), Notewright shows "Meeting deleted" saying its files will be removed when the folder is back, and then writes the mark and moves the meeting's folder to the Trash, exactly as the delete would have, at the next launch, the next export or within a minute while it is open, exporting on or off (P-15). Only an unavailable meetings folder makes a delete wait: if the Trash refuses the folder, or `meetings.jsonl` cannot be written, Notewright says so once ("Meeting folder not removed" or "Meeting index not updated", with the true reason) and does not keep retrying. When it finishes a delete later, it moves a folder to the Trash only if the folder (symlinks resolved) is inside the meetings folder, holds no other meeting's `meeting.json`, is used by no meeting, and either its `meeting.json` names the deleted meeting or, with "Export metadata" off, the index's last line for that folder is the deleted meeting's; otherwise it leaves the folder and tells you once why. Not retried: a delete whose meetings folder setting was changed while it waited (you are told once; the earlier folder is untouched), and a folder under an earlier meetings folder that is now missing (told at the delete). A meeting deleted by an earlier version without its mark gets it at the next launch (P-16); this reads the index once per launch, adds lines only to an index that lists the meeting, never moves anything to the Trash and never marks a meeting that exists. The mark is never written into a meetings folder whose index does not list the meeting.

**Notewright Dev (test app)**
- A freshly set-up Notewright Dev no longer carries the real meetings' search text: the Dev build now empties the search index too.
- Notewright Dev has its own calendar sign-in, kept apart from Notewright's in the Keychain. Connecting a calendar in Dev means signing in there once; Notewright's own calendar connection is unchanged.

## 1.0.3

**Fixes**
- The final transcript failed straight after a recording with "Failed to open audio file". It started while the recording was still being moved into the meetings folder; it now waits for the move.

## 1.0.2

**Transcription**
- Two passes. A fast model (Parakeet) writes the transcript while you record; when the meeting ends the model chosen in Settings writes the final transcript from the saved audio, and the summary is written from that. Switch in Settings → Transcription.
- The meeting page says which transcript you are looking at, with Cancel and Try again. The summary waits, with a link to summarise from the quick transcript straight away.
- The quick transcript and a list of what the final one changed are kept in the meeting's `raw` folder.
- A recording under 2 seconds, or with no speech, is not saved.

## 1.0.1

**Interface**
- The sidebar is a fixed strip of five buttons: Start recording, Meetings, Search, Upload and Settings. The expanded sidebar and its show/hide button are gone; the meeting list is the Meetings page.
- Rename and Delete moved to the Meetings page (point at a row) and to the top of each meeting's page.
- The seasonal logo download inherited from Meetily is removed.

## 1.0.0

**Identity**
- New name, icon and bundle ID (`com.stigwart.notewright`), so it runs alongside the official Meetily app.
- Called Meetnote during development. On first launch Notewright copies over any Meetnote data; the old folder is left in place.
- One-time import of meetings, settings and models from Meetily.
- Usage analytics removed. The silent FFmpeg download was replaced by a notice with a checked "Download again" button.

**Meetings as files (F1)**
- Every meeting lives in its own folder (`ddmmyy hhmm Title`) inside a folder you choose, with `summary.md`, `transcript.md` and a `raw` folder holding the audio and data files.
- `meetings.jsonl` index, optional "run after export" command, and queuing when the folder is unavailable.

**Auto-record (F2)**
- Recording starts when an app begins using the microphone and stops after the call ends, with countdowns and Cancel / Keep recording in the menu bar. Dictation tools are ignored.

**Calendar (F3)**
- Google Calendar matching names the meeting and gives the title, attendees and agenda to the notes and the AI summary. `#norecord` in an event stops auto-recording.
- The calendar sign-in is one Keychain entry, so macOS asks for your password once after an update, not once per secret.

**Templates and vocabulary (F4, F5)**
- Custom summary templates.
- A vocabulary of names and terms, with "heard → correct" pairs that can also be applied to past meetings.

**Search and audio clean-up (F6, F7)**
- ⌘K search across titles, attendees, summaries and transcripts, jumping to the matching line.
- Optional removal of old audio (to the Trash) after a number of days, started only after a preview.

**Me vs Them (F8)**
- The microphone and the system audio are transcribed separately and labelled. The audio file keeps you on the left channel and everyone else on the right.
- Echo cancellation so the labels hold up on laptop speakers.

**Interface**
- A meetings launch screen, a compact sidebar grouped by day, clearer button labels and Settings grouped down the left.

**Releases**
- Signed with a self-signed certificate so permissions survive updates; in-app updates from this repository's releases with the fork's own key.

**Known gaps**
- Light mode only.
- Truly simultaneous speech is not transcribed perfectly.
- "Copy transcript" has no speaker names; imported or older single-channel recordings are not labelled.
- A title typed by hand can still be replaced by the AI summary's heading (upstream behaviour), except when it came from the calendar.
