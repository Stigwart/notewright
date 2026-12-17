# Notewright redesign – screens

Source: the Claude Design canvas "Notewright redesign" (page "Full design (A)"). Each screen's markup is in `screens/<file>`: plain HTML with inline styles, so exact sizes, colours and copy can be read from it. `{{…}}` holes and `<sc-for>` / `<sc-if>` / `<dc-import>` tags are the design tool's templating: `<dc-import name="Sidebar">` means the shared sidebar in `Sidebar.dc.html`; data for loops is in the `renderVals()` script at the bottom of each file. The people and companies in the mockups are made up.

## Design tokens

| Token | Light | Dark |
|---|---|---|
| Window background | #FFFFFF | #1C1C1E |
| Sidebar background | #F1F1F3 | #242426 |
| Panel (inspector) background | #FBFBFC | #232325 |
| Border | #E5E5EA (sidebar #DCDCE0) | #38383A |
| Text | #1D1D1F | #F2F2F7 |
| Secondary text | #6E6E73 | #98989D |
| Field / segmented background | #F1F1F3 / #EDEDF0 | #2C2C2E |
| Accent (links, primary buttons, selection text) | #2F5F82 | #A9C4D9 |
| Selection background | #DCE6EF | #2E3A45 |
| Decision background | #EEF3F8 | #2E3A45 |
| Danger / overdue text | #B4473A | #F0A398 |
| Record red | #E5392F | #E5392F |
| Warning banner | #FBF6E6 border #EBDDB0 | #3A3426 border #5C5030 |

Person, speaker and series colours (same hue in both modes): #7FA3BF / #C7DAE8 (me, blue), #CFB877 / #F5E7BE (yellow), #8FA67D / #CEDBC3 (sage), #C97F71 / #F0C0B7 (coral).

Type: the system font (`-apple-system, BlinkMacSystemFont, 'SF Pro Text'`). Base 13px; page titles 15px semibold in the toolbar; meeting title 26px bold; section labels 11px semibold caps in secondary text; summary body 14–15px. Radii: 7px buttons and fields, 10px cards and rows, 12–16px sheets. Toolbar height 52px. Sidebar 236px. Inspector panels 300–380px.

## Screens

### Today (home)  (`screens/S01-Today.dc.html`)

• Opens here. Next meeting card: last time, open actions with these people, Prepare / Join and record.
• Later today: calendar events; 'Won't record' = #norecord.
• Recent recordings show date, length, one-line summary, action count, status (Summarising…, Failed – retry).
• Right panel: my open actions + 'Waiting on others'. Tick inline.
• Toolbar: ⌘K search, mic button = add action by voice, Record (manual start).

### All meetings  (`screens/S02-Meetings.dc.html`)

• Every recording, grouped by day, newest first.
• Filters: person, series, has open actions, date range. Sort by date.
• Columns: time, title, people (avatars), length, actions open/total, status.
• Hover row: Rename, Delete, Open folder. Multi-select for bulk delete / export.
• Empty state: 'Recordings will appear here. Auto-record is on.'

### Meeting · summary  (`screens/S03-Meeting.dc.html`)

• Tabs: Summary · My notes · Outputs. Transcript on the right, collapsible.
• Actions here are only the ones taken from this meeting's summary. Actions you add by hand or by voice never appear here; they live in All actions.
• When the summary is regenerated or edited, actions are worked out again. A banner shows what changed and asks: 'Replace with new' or 'Keep current'. Ticks, owners and due dates carry over when an action still matches.
• '···' holds Rebuild actions, Regenerate, Template, Language, Model, Re-transcribe, Open folder, Rename, Delete.
• Owner chip picks from attendees/People; timestamp jumps transcript and audio.

### Recording in progress  (`screens/S04-Recording.dc.html`)

• A full-size screen inside the normal window: sidebar stays (shows the red Recording timer), the main area becomes three columns.
• Live transcript (auto-scrolls; scroll up to pause) · My notes (autosaves; '[ ]' = action) · Open actions with these people, from earlier meetings in the series and with each attendee, plus last time's summary.
• Auto-record does NOT bring the app forward by default. Settings › General › 'Open Notewright when a meeting starts' (off by default) shows this screen automatically.
• Top bar: timer, Me/Them levels, Mark action (⌘⇧A), Pause, Stop.
• After Stop: becomes the meeting page with 'Writing final transcript…'.

### Upcoming meeting · prep  (`screens/S12-Prep.dc.html`)

• Opened from Today or Upcoming. No AI: built from saved meetings.
• Details, attendees with history (Met 6 times), Join (only trusted https links).
• Last meeting summary, open actions with these people (both directions), earlier meetings with reason.
• 'Auto-record: on / skip this one' toggle per event.

### Search · ⌘K  (`screens/S13-Search.dc.html`)

• Global palette from anywhere. Searches titles, people, summaries, transcripts, notes, actions.
• Results grouped: Meetings, Actions, People, Transcript lines (with timestamp).
• Typed commands: 'new action', 'record', 'settings'.
• ↑↓ to move, ↵ open, ⌘↵ open in new window.

### Turn into… (quick actions)  (`screens/S14-TurnInto.dc.html`)

• Replaces 'Quick actions'. Sheet over the meeting.
• Built-ins: Follow-up email, Slack update, Shorter summary, Interview write-up; then the user's own.
• Result panel: Copy, Open in Mail, Regenerate, Save to meeting (lands in Outputs tab).
• Greyed while recording or when the meeting has nothing to read.

### All actions · list  (`screens/S05-Actions-List.dc.html`)

• Backed by one actions database. Meetings write into it; you can also add by typing or voice. Each record has a source: a meeting, Voice or Added.
• Meeting actions are linked to their meeting and update when that meeting's actions are replaced. Manual and voice actions are never touched by a summary.
• Views: List / Board. Groups: Overdue, This week, Later, No date. Filters: owner (Me, a person, Everyone), series, source.
• Inline tick, owner, date. Click a row → detail drawer.

### All actions · board  (`screens/S06-Actions-Board.dc.html`)

• Columns by status: To do · In progress · Waiting on others · Done (Done collapses after 7 days).
• Drag between columns; drag sets status, not owner.
• Alternative grouping menu: by person or by series (rows become columns).
• Cards: title, owner avatar, due, source meeting.

### Action detail · drawer  (`screens/S07-Action-Detail.dc.html`)

• Slides in from the right over the list/board; Esc closes; ↑↓ moves between actions.
• Fields: title, status, owner (anyone you've met; 'Me' default), due date, series, notes.
• Source: the meeting with the quote and ▸ play from that moment (meeting actions), or the voice clip (voice actions).
• Activity: created from a summary, voice or by hand; edits; ticked; replaced after a summary update.
• Footer: Mark done, Draft a reminder (quick action), Delete.

### Add action by voice  (`screens/S08-Voice-Add.dc.html`)

• From the mic button, ⌃⌥Space anywhere, or the menu bar – works with the window closed.
• Same two-step transcription as meetings: the quick model shows words live while you speak; when you stop, the accurate model rewrites them, then the actions are pulled out.
• Saved straight into the actions database (source: Voice), not into any meeting.
• Parsed preview is editable; several actions in one go are split. Unknown names → link to a calendar attendee or add a new person. ↵ saves, Esc cancels.

### People  (`screens/S09-People.dc.html`)

• Everyone met in a recorded meeting (from calendar attendees) plus people added for actions.
• Columns: name, company/domain, meetings, last met, open actions (theirs / mine to them).
• Star to pin into the sidebar. Merge duplicates (two emails, one person).

### Person  (`screens/S10-Person.dc.html`)

• Header: name, email, met N times, last met, pin.
• Tabs: Actions (theirs + mine for them), Meetings, Notes about them (free text, used in prep).
• 'Assign an action' quick add here defaults the owner to this person.
• Speaker names in transcripts can be linked to the person.

### Series (pinned)  (`screens/S11-Series.dc.html`)

• A recurring calendar series, or a saved group the user makes from meetings.
• Timeline of each occurrence with one-line summary and action counts.
• Open actions across the series, decisions log (all 'Decided' items, newest first).
• Pin/unpin, rename, choose default template for this series.

### Sidebar component  (`screens/Sidebar.dc.html`)

• Shared by every screen. Today, All meetings, All actions (badge = mine open), People.
• Pinned series and pinned people: drag to reorder, right-click to unpin.
• Footer: auto-record status (becomes a red Recording timer while recording) and Settings.

### Settings · General & appearance  (`screens/S15-Settings.dc.html`)

• Native settings window (⌘,) with sections: General, Devices, Auto-record, Calendar, Templates, Vocabulary, Actions, Transcription, Summary, Storage, AI tools, About.
• Appearance: Light / Dark / System (default System).
• 'Open Notewright when a meeting starts': off by default, so auto-record stays in the menu bar; on shows the Recording screen.
• Actions section: voice shortcut, default owner, how long Done stays visible.

### Today · dark  (`screens/S16-Today-Dark.dc.html`)

• Same screen with Appearance = Dark. All colours come from tokens, so every screen gets a dark version.
• Sidebar uses dark vibrancy; accents lighten (#A9C4D9) to keep contrast.

### Meeting · dark  (`screens/S17-Meeting-Dark.dc.html`)

• Dark version of the meeting page. Speaker and owner colours keep the same hue, lighter tint.

### Menu-bar menu  (`screens/S18-MenuBar.dc.html`)

• Always present. States: Ready / Countdown to auto-record / Recording.
• While recording: timer, Pause, Stop, Open notes, Add action by voice, Cancel – don't record this call.
• Idle: next meeting, Record now, Add action by voice, Open Notewright.
