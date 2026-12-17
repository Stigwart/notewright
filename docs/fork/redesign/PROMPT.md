# Prompt for Claude Code: implement the Notewright redesign

Copy everything below the line into Claude Code, started in the `meeting-recorder` repo.

---

You are implementing a redesign of Notewright, my macOS meeting recorder (a Tauri 2 app: Next.js, Tailwind with `darkMode: ['class']`, shadcn/Radix components and BlockNote in `frontend/`, Rust in `frontend/src-tauri/`). The design is finished and agreed. Your job is to plan it, raise the open decisions, then build it in phases.

## Read first, in this order

1. `docs/fork/DEV-TESTING.md`: how to work with me, the Dev app, testing and reporting. It overrides anything below where they differ. Never touch my real Notewright data.
2. `AGENTS.md`, `docs/fork/SPEC.md`, `docs/fork/DECISIONS.md`, `docs/fork/USER-GUIDE.md`.
3. `docs/fork/redesign/SCREENS.md`: every screen, what it does, and the colour and type tokens.
4. `docs/fork/redesign/screens/*.dc.html`: the markup for each screen. It is plain HTML with inline styles, so read exact sizes, spacing, colours and wording from it. It is a reference, not code to copy: build the real screens with our React components and Tailwind.

## What has already been decided (do not reopen these)

- **Layout: native Mac three-pane.** A 236px sidebar with labels (Today, All meetings, All actions, People), then "Pinned series" and "Pinned people", then an auto-record status card and Settings at the bottom. Main area with a 52px toolbar. Inspector panels on the right where the screens show them. System font throughout. The current icon rail, page-header navigation buttons and duplicate Record buttons go.
- **Appearance:** Light, Dark and System in Settings → General (default System). Every screen must work in both modes from the same colour tokens (CSS variables), not one-off colours.
- **Actions are one database.** Meetings write their actions into it. I can also add actions by typing or by voice, and those are standalone: they belong to no meeting. Every action has a source (meeting, voice or added), a status (To do, In progress, Waiting on others, Done), an owner (me or any person I have met), a due date, optional series and notes.
- **The meeting page shows only that meeting's actions**, the ones taken from its summary. Actions I add myself never appear in a meeting.
- **When a meeting's summary is regenerated or edited**, its actions are worked out again and a banner shows what changed, with "Replace with new" and "Keep current". Ticks, owners and due dates carry over to an action that still matches (the existing `source_text` matching). Standalone actions are never touched.
- **All actions** has a List view (grouped Overdue, This week, Later, No date) and a Board view (columns by status, drag to change status). Clicking an action opens a detail drawer from the right.
- **Voice actions use the same two-step transcription as meetings:** the during-the-meeting model shows words live, then the after-the-meeting model rewrites them when I stop, then the actions are pulled out into an editable preview. Start it from the mic button, the menu-bar menu, or a global shortcut (⌃⌥Space proposed) that works with the window closed.
- **People and series:** People list, a person page (what they owe me, what I owe them, their meetings, notes about them, "assign an action" quick add), and a series page (timeline, open actions, decisions log). Both can be pinned to the sidebar.
- **Recording screen:** inside the normal window, not full screen. The sidebar stays and shows a red recording timer. The main area has three columns: live transcript, my notes, and open actions with the people on the call (from earlier meetings in the series and with each attendee) plus last time's summary.
- **Auto-record does not bring the app forward.** New setting, off by default: "Open Notewright when a meeting starts".
- **Quick actions are renamed "Turn into…"** and open as a sheet. Rarely used meeting controls (Regenerate, Template, Language, Model, Re-transcribe, Open folder, Rename, Delete, Rebuild actions) move into a "···" menu.
- Everything that works today keeps working: calendar, auto-record, final transcript, speaker naming, export files, MCP server, templates, quick actions and search.

## Step 1: plan and decisions, then stop

Before writing any code, send me:

1. A short plan: the phases below, the files and tables each one touches, and how you will test each one.
2. Every open decision, each with an ID, short pros and cons and your recommendation (record my answers in `DECISIONS.md`). At least these:
   - How standalone actions are stored. `fork_actions.meeting_id` is `NOT NULL` today, and SQLite cannot drop that in place: rebuild the table in a migration, or add a new table. Say how the automatic backup and forward-only migrations affect each option.
   - How people are stored. Today they are derived from calendar attendees. Is a `people` table needed for pins, notes, people added by hand, and actions owned by someone I have not met yet?
   - How an action's owner name from a summary is matched to a person.
   - What "Waiting on others" means. It could be a status I set, or simply "owner is not me".
   - Which model turns a spoken sentence into title, owner and due date, and what happens offline.
   - The global shortcut: whether it is free, the macOS permission it needs, and whether I can change it.
   - The drag-and-drop library for the board, if one is needed.
   - How the export files and the MCP server see standalone actions.
   - Anything in the designs that conflicts with how the app works today.

Then stop and wait for my answers.

## Step 2: build in phases

One branch per phase, cut from `main` (check `git status` and the current branch first). Each phase must leave the app working. Finish each phase with the full checks in DEV-TESTING section 4, run in **Notewright Dev** with made-up data. Take screenshots of every changed screen in **both light and dark**, compare them with the matching `.dc.html`, and report in the section 5 format. Do not start the next phase until I say so.

1. **Foundations:** colour tokens as CSS variables for light and dark, system font, the Appearance setting, the new sidebar and app shell, and the Settings window layout (`S15`).
2. **Meetings:** Today (`S01`), All meetings (`S02`), meeting page restyle (`S03`, `S17`), Turn into… (`S14`), ⌘K search (`S13`), meeting prep (`S12`).
3. **Actions database:** the migration, All actions list (`S05`) and board (`S06`), the detail drawer (`S07`), the regenerate banner with Replace and Keep on the meeting page, and Today's action panel reading from the database.
4. **Voice actions** (`S08`), including the menu-bar entry and the global shortcut.
5. **People and series:** `S09`, `S10`, `S11`, pins in the sidebar, assigning actions to people.
6. **Recording screen** (`S04`), the "Open Notewright when a meeting starts" setting, and the menu-bar menu (`S18`).

## Working rules (in addition to DEV-TESTING.md)

- Mark every edit to an upstream file with `// FORK`, and put new code in `fork` files and folders as the repo already does.
- Update `CHANGELOG.md`, `USER-GUIDE.md`, `EXPORT-FORMAT.md` and `DECISIONS.md` as each phase changes them.
- Use cheaper models for helpers: Haiku or Sonnet for searching code, running checks and comparing screenshots. Keep design decisions and fault-finding in the main conversation.
- Do not push, open a pull request, merge or release without my explicit yes.
- If something in the design cannot be built as drawn, or would remove something I use, stop and tell me why with alternatives. Do not quietly change it.
