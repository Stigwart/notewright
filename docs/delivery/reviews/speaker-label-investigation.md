# Investigation: "Them" on a solo recording

Meeting investigated: the Dev app's recording of Sunday 6 December 2026, 19:07 (`meeting-00000001-…`), first titled "Website Plan Review". Read-only: no code, settings or data were changed. Only the Dev data was read (`~/Library/Application Support/com.stigwart.notewright.dev`, `~/Documents/Meetings Dev`).

## In plain English

**Fault 1: your own words labelled "Them".** This is a counting mistake in the app, not something it heard. While you recorded, the quick transcript labelled every line as you. When the recording stopped, the app wrote the final transcript and re-labelled it. To do that it lists your speech first and remembers how many of your pieces there are (3). It then cuts long pieces again, which turned your 3 pieces into 5. It still treated only the first 3 as yours, so the last 2 were labelled "Them". The other side, the computer's sound, had no speech at all. This fault has been in the app since speaker labels were added (F8), so it is also in the released Notewright 1.0.3. F10–F13 did not cause it.

**Fault 2: "Them" used as a person's name.** The summary model gets the transcript with each line starting "Stu:" or "Them:". Nothing tells it that "Them" means "the other people on the call". Your notes named Alex, Sam and Priya. The last transcript line, wrongly labelled "Them:" (fault 1), says "...a phrase about the others". The model then wrote "Stu, Them, and Sam" where Priya belonged. "Priya" was never in the transcript, in any spelling. It came only from your typed notes, so this was not a mishearing. F10's action extraction reads that summary, so it copied the name. Sending "Them:" to the summary model also dates from F8 (released). The notes (F9) and the actions (F10) are new on this branch, and neither does anything to stop the mistake.

**Is your data safe?** Yes. The audio file still holds your microphone and the computer sound as separate left and right channels. The quick transcript (every line yours) is kept in `raw/transcript-quick.json`. The final transcript's words are right; only two labels are wrong. Once the fix is in, re-transcribing the meeting and then re-summarising it will repair it. The real Notewright app was not opened or read.

**Also found (not one of your two faults): the meeting's title was changed back.** At 19:15:51, after the summary had renamed the meeting, the calendar retry renamed it to "061226 19:07 Recording" and the folder became `061226 1907 Recording`. See the last section.

## Evidence: fault 1

### What is stored

`transcripts` rows for the meeting (column `speaker`; all 5 rows were rewritten by the final transcript at 19:09:24):

| Row | id (short) | start–end (s) | duration | speaker |
|---|---|---|---|---|
| 1 | 2c8bb503 | 0.18–24.38 | 24.20 | mic |
| 2 | ba10bc28 | 24.38–27.81 | 3.43 | mic |
| 3 | 0e79b34d | 27.81–51.69 | 23.88 | mic |
| 4 | 7faf2562 | 51.69–53.17 | 1.48 | **system** |
| 5 | bc6204ed | 53.17–68.59 | 15.42 | **system** |

`fork_final_transcript`: status `done`, quick model `parakeet-tdt-0.6b-v3-int8`, final model `large-v3-turbo`. `fork_meeting_meta.split_channels = 1`.

The quick (live) transcript kept beside the audio (`raw/transcript-quick.json`) has 8 lines, **all labelled "Stu"**. So the labels were right during the recording and went wrong in the final pass.

### Where the label comes from

- Live: `fork/speakers/live.rs:71-79`. Microphone speech is `mic` and system-audio speech is `system`, by the device the audio came from. No loudness comparison and no speaker recognition are involved.
- Final transcript: `fork/speakers/retranscribe.rs:95-124`. It runs speech detection on the left (microphone) channel, then on the right (system) channel, puts the microphone pieces first and returns `mic_count`. `speaker_at(mic_count, i)` says "microphone if `i < mic_count`, otherwise system".
- The index `i` comes from the upstream loop in `audio/retranscription.rs:369-423`. Before that loop, upstream splits every piece longer than 25 s again (`audio/retranscription.rs:339-360`). The label is stored by `retranscribe::label` (`audio/retranscription.rs:489-495`, `fork/speakers/store.rs`).
- Shown on screen: `src/lib/forkSpeakers.ts:41` (`mic` gives your name, anything else gives "Them"). In exports and model input: `fork/export/gather.rs:82` and `fork/speakers/live.rs:48-54`.

### What the log shows (`logs-dev/Notewright Dev.log`, 19:08:47–19:09:24)

- Decoded 79.30 s, 48 kHz, 2 channels.
- Microphone channel: one continuous speech run, 180 ms–68 590 ms (a 2 s pause allowance joins all your speech). The fork splits it at quiet points into **3** pieces: 0.18–27.81 s (**442 080 samples = 27.6 s**), 27.81–53.17 s (405 760 samples = 25.4 s) and 53.17–68.59 s. So `mic_count = 3`.
- System channel: "Found 0 speech segments".
- Upstream then logs "Splitting large segment (27630ms, 442080 samples)" and "(25360ms, 405760 samples)", each into 2, followed by "Processing 5 segments (after splitting)".
- With `mic_count = 3`, pieces 4 and 5 (indexes 3 and 4) were labelled `system`. Those are exactly rows 4 and 5.

### Root cause (proven)

`split_segment_at_silence` (`audio/common.rs:110-200`, upstream) aims for 25 s but looks for a quiet spot up to 3 s either side of that, so it can return pieces of up to about 28 s. The fork splits once and counts. Upstream splits the over-long pieces again. The count no longer matches the list. Every microphone piece after the extra cuts that falls at or beyond index `mic_count` is labelled "Them". System-audio pieces stay "Them", so the mistake only ever turns **your** speech into "Them".

Ruled out by the evidence:
- Microphone picked up by a loopback device: the system device was "MacBook Air Speakers" (Core Audio tap). Its channel had no speech in the live or the final pass.
- Echo, ties, a default for an unknown source, or a chunk flushed at stop: the live flush found nothing pending, and the live labels were all "Stu".

### When it got in

`speaker_at` and the `split_long`/`mic_count` logic came in with F8 commit `bb7cb4c` (2026-12-03). Tags v0.9.0 to v1.0.3 all contain it. `git diff 21dffc1..HEAD` shows no change to `audio/retranscription.rs`, `audio/common.rs`, `audio/vad.rs` or `fork/speakers/`. So it is **pre-existing**: it is in released 1.0.3 and in F9 (`67c48af`), and not caused by F10–F13. Upstream Meetily has no speaker labels, so upstream code does not have this fault. It is the F8 hand-off to upstream's second split that breaks.

It affects the real app too. Any recording that has a final transcript and a speech run that splits into a piece over 25 s can show some of your later lines as "Them". This happens most easily when one person talks with only short pauses.

## Evidence: fault 2

### What the models are given

- Summary: `fork/autosummary.rs:27-48` (`transcript_text`) writes each line as `[mm:ss] Stu: …` or `[mm:ss] Them: …`. `labelled_text` (`autosummary.rs:53-64`) is also used when a summary is asked for from the meeting page (`summary/commands.rs:488`). This came with F8 (`bb7cb4c`, released). No prompt explains the labels: "Them" does not appear in any summary prompt or template.
- Notes (F9, on this branch, not released): `fork/notes/text.rs:82-93` adds your notes in `<my_notes>` and tells the model to "reflect every note" but "never add detail the transcript does not support".
- Actions (F10, new on this branch): `fork/actions/service.rs:213-226,269` and `fork/actions/extract.rs:222-300`. The model gets the summary, your notes and the same `transcript_text`, plus "Me: <your name>". Attendees were "not known" here, because the calendar was not reached (`fork_meeting_calendar.status = pending`, no event). The rules say what "Me"/"I" mean but say nothing about "Them". No owner or task filter removes "Them".

### What is stored

- Final transcript: no "Priya", "Pri…" or "Pria" in any row. "them" appears only in row 5 ("one phrase about the others"). No "Sam" anywhere in the transcript.
- Quick transcript: no such name either.
- Your notes (`notes.md`): one line names Alex, Sam and Priya.
- Summary (`summary_processes.result`): "Them" 6 times, "Sam" 6 times, "Alex" 2 times, "Priya" 0 times.
- Actions (`fork_actions`, origin `model`): 2 rows. One is "Send the plan to Stu, Them, and Sam", owner Stu.

### Which explanation it is

**(i) The speaker label leaking, which made (iii) the model's substitution possible.** It is not (ii) a mis-transcribed name: the name was never spoken into the transcript in any spelling, and it came only from the notes. The model had to reconcile notes naming three people with a transcript where a speaker called "Them" talks about "them both", and it used the label as a name. The action copied that from the summary.

Pre-existing or new: labels in model input and no explanation of them come from F8 (released 1.0.3). F9's notes put the names next to the label. F10 has the same gap, and it turns the summary's wording into stored actions.

## Options

### Fault 1

| # | Change | What you would notice | Risk | Touches recording/transcription? |
|---|---|---|---|---|
| 1A | Make the label follow each piece instead of its position. Either the fork's split leaves nothing over 25 s, or each upstream sub-piece takes its parent's label. | Your lines stay yours in the final transcript. Real "Them" lines are unchanged. | Low. A few lines in `retranscribe.rs` and the marked `// FORK` lines in `retranscription.rs`. | Yes: the final-transcript pass that runs when a recording stops. DEV-TESTING §4e then requires a real Dev recording. |
| 1B | Safety net: if the system channel has no speech at all, label every line as you. | Solo recordings can never show "Them". | Low. On its own it would hide fault 1 only for solo recordings; calls would still be wrong. | Same as 1A. |
| 1C | A setting or per-meeting switch, "I was alone". | A new control to remember. | Low, but it adds a decision and more UI. | No. |
| 1D | Label everything "me" when no call app is detected. | Phone calls on speaker, or calls the app does not recognise, would lose "Them". | Medium: wrong in the other direction. | Yes. |

### Fault 2

| # | Change | What you would notice | Risk | Touches recording/transcription? |
|---|---|---|---|---|
| 2A | One rule in the summary and action prompts: "'Them' is a speaker label for the other side of a call, not a name; never write it as a person; use names from the notes, attendees or transcript, or 'the other participants'." | Fewer "Them" names. | Low. A small local model may still slip. | No. |
| 2B | Send the models a label that cannot read as a name, such as "Other speaker", instead of "Them". The screen still shows "Them". | Same as 2A, more reliably. Covers summary, actions, quick actions and template preview, because they all use `transcript_text`. | Low. Changes the wording of model input only. | No. |
| 2C | Actions: an owner of "Them", "They" or "Other speaker" is stored as no owner. | No action assigned to "Them". | Very low. Does not fix wording inside the task text. | No. |
| 2D | Fixing fault 1 alone removes the trigger in this meeting. | Solo recordings are fine. | The leak stays for real calls. | (via 1A) |

### Recommendation

1A and 1B together, plus 2B and 2A, with 2C as a cheap extra. 1A is the actual bug fix. 1B protects solo recordings. 2B and 2A stop the label being read as a name in every model feature. Then re-transcribe this meeting and re-summarise it to repair it. 1A and 1B change the end-of-recording pass, so per DEV-TESTING §4e a real recording in Notewright Dev is required before release. It should be one solo recording with over 30 s of continuous talk and, ideally, one call.

## Tests that would have caught them

- **Fault 1:** a Rust test that runs the fork's `segments()` and then upstream's 25 s re-split on a microphone channel holding one long speech run, with a silent system channel, and checks that every label is `mic`. The current test (`retranscribe.rs:224 microphone_segments_come_first`) only checks the arithmetic in `speaker_at` and never runs the second split. The F8 synthetic test uses a 1 s tone per side. The made-up-data click-throughs insert transcript rows with labels already set, or use short `say` clips with pauses, so no piece ever went over 25 s and the final pass never cut again. This is the DEV-TESTING §4e situation: only a real recording with natural, continuous speech showed it.
- **Fault 2:** a prompt test checking that model input never gives "Them" as a bare speaker name, or that it explains the label. Also an extraction test that an owner "Them" is not stored. The current test (`autosummary.rs`) checks only that labels are included, which is intended. Whether a model actually misuses the label needs a model run, so it belongs on the manual checklist: notes naming people, plus a transcript with "Them:" lines.

## Side finding: the title was reverted after the summary

At 19:15:51 the log shows "Calendar: meeting … -> pending". The meeting title became "061226 19:07 Recording" and the folder `061226 1907 Recording` (`fork_meeting_calendar.applied_title` was updated at the same moment). The cause:
1. The calendar could not be read when the meeting was saved, so the meeting was marked `pending`.
2. The AI summary's title was recorded as "ours to replace" (`fork/calendar/apply.rs:279`).
3. The 15-minute retry (`service.rs:368-390`) found no event and applied the default "Recording" title over the AI title (`apply.rs:121,150,159`).

The calendar logic dates from F3, and this branch changes only one line in each of those files, so it is pre-existing. The summary and transcript are unaffected. This is a separate fault for you to decide on.
