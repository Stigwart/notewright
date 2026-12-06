# Review: speaker-label and calendar fixes (P-17, P-18, P-19), round 1

Branch `fix/speaker-labels`, head `d4d9241`, base `994090f` (`git merge-base HEAD release/f10-f13`). Reviewer did not write this code. No code, test or setting was changed; the app was not run.

**Verdict: FAIL** (0 blockers, 1 should-fix, 7 nits).

The one should-fix is small: a late calendar retry can now fail to rename a meeting it should rename when the Mac's time zone changed between the save and the retry. Everything else (the transcript split, the labels, the model wording, the prompts, the owner filter) checks out against the code.

## Gate numbers (run by the reviewer, 7 Dec 2026, macOS arm64)

| Check | Result |
|---|---|
| `cargo test --lib` (ffmpeg symlink first on PATH) | **878 passed, 0 failed, 5 ignored** (matches the claim) |
| `cargo clippy --lib` | exit 101 from `audio/capture/backend_config.rs:55` (known), **151 warnings** (baseline), the only `src/fork` warning is the known `fork/export/service.rs:49`. None added. |
| `rustfmt --edition 2021 --check` on the 8 changed fork `.rs` files | no output, exit 0 |
| `npx tsc --noEmit` (frontend) | no output, exit 0 |
| `bun test` | not run (no frontend file changed) |

Diff scope confirmed: 13 files; nothing in `backend/` or `notewright-mcp/`; no migration; no new dependency (`Cargo.toml`/`Cargo.lock`/`package.json` untouched). Upstream edits are in `audio/retranscription.rs` (3 places) and `summary/service.rs` (1 place), all marked `// FORK`.

## Blockers

None.

## Should-fix

### S1. P-19: a time-zone change between save and retry stops the retry renaming (regression of F3)

`fork/calendar/apply.rs:49-53` (`unchanged_since_save`) decides "title unchanged" by recomputing `default_title(source, start.with_timezone(&Local))` **at retry time** and comparing it with the stored title. The first attempt computed the same thing with the time zone in force **at save time** (`apply.rs:166`). Daylight saving is fine (chrono converts a past instant with the offset valid at that instant), but if the Mac's time zone changed in between, the recomputed "ddmmyy hh:mm Recording" has a different hh:mm and no longer matches. The retry then keeps the generic title even when it finds the calendar event. Before P-19 this case renamed correctly, because the old rule (`may_retitle`, `apply.rs:40-42`) compared against the stored `applied_title`, not a recomputed time.

Why it matters: "pending" happens exactly when the calendar cannot be reached, which is typically offline, for example on a flight. Pending meetings are retried every 15 minutes, at app start and when an account is connected (`service.rs:172, 368-390`), with no cut-off, so a retry after landing in another time zone is a realistic path. The result is a meeting stuck as "061226 19:07 Recording" with the event attached but not named after it. Data is safe; it is a naming regression.

Suggested fix: decide by shape, not by recomputed time. For example, title unchanged if `is_default_title(title)` or (`source != "import"` and `matching::without_prefix(title) != title` and `matching::without_prefix(title).trim() == matching::DEFAULT_NAME`). Storing the save-time title instead would need a new column (a migration), so the shape check is the cheaper route.

Suggested test: a pending meeting whose title is `titled(<some other time>, "Recording")` (simulating the other time zone), retry with an event → renamed to the event title. Today this test would fail.

## Nits

### N1. P-17: the solo-recording test passes on the safety net alone

`fork/speakers/retranscribe.rs` test `a_long_microphone_run_stays_mine_after_the_second_split` has a silent system side, so `system_has_speech` is false and `Sides::speaker` (`retranscribe.rs:103-108`) returns MIC whatever the per-piece list says. The test would still pass if the 1A per-piece fix were broken. 1A is genuinely covered by `long_runs_on_both_sides_keep_their_side_and_order` (mic 40 s run with a quiet spot at 27.6 s is cut twice; with the old count the 10 s run at 90 s would have been labelled SYSTEM), so no fix is required. Consider saying so in the first test's comment.

### N2. P-17: the safety net cannot change any outcome as wired

`label_sides` (`retranscribe.rs:113-129`) already gives every piece MIC when the system list is empty, and `split_for_transcription` indexes `speech_segments`, which is exactly `label_sides`' output (nothing filters or reorders it between `retranscription.rs:284` and `:348`). So the 1B net only matters if a future change desynchronises the list; `with_a_silent_system_side_every_line_is_mine` builds an impossible `Sides` to exercise it. Harmless defence in depth; the CHANGELOG/USER-GUIDE wording is still true. Checked the risky cases: it is decided over the whole recording, so a briefly silent other side does not trigger it; a failed system capture was already all-MIC before; imported or mono files never reach this code (`take_channels` needs `is_split` and 2 channels, `retranscribe.rs:34-39`).

### N3. P-17: the removed `speaker_at(Some(0), 0) == SYSTEM` case is only half covered

The old test checked "no microphone pieces, system piece is SYSTEM". The new tests assert `system_has_speech` for that shape (`with_a_silent_system_side_every_line_is_mine`) but never the resulting label. Add `assert_eq!(labels, vec![Some(SYSTEM)])` for `label_sides(Vec::new(), vec![run(..)])` through `split_for_transcription`.

### N4. P-18: chunked long-transcript summaries do not carry the rule

`summary/processor.rs:217-220` (chunk prompt, "capture ... mentioned individuals") and `:222-226` (combine prompt) do not include `custom_prompt`, so for a transcript over the model's token threshold the per-chunk model sees "Other speaker:" lines without the rule. Only the final pass (`processor.rs:495-500`, `<user_context>`) gets it. "Other speaker" is far less name-like than "Them", so the risk is small, and notes/calendar context have the same gap upstream. Optional fix: add `LABEL_RULE` to the chunk prompt when `summary_block(chunk)` is `Some`. Also: the summary rule (~95 tokens by `rough_token_count`) is not counted against `token_threshold`, same as notes and calendar context; F10 extraction and F11 quick actions do count it, because their budgets are computed from `system_prompt()` itself (`actions/service.rs:395`, `quick_actions/input.rs:146`), and their budget tests pass.

### N5. P-18: owner filter misses near variants

`prompt.rs:25-31` trims trailing punctuation only. A leading quote (`"\"Them\""`), a plural or a gloss ("Other speakers", "The other speaker", "Them (other side)") is kept as an owner. Real names are correctly kept (`Themba` tested; `Otherson` cannot match an exact, case-insensitive comparison). Optional: also trim leading punctuation and accept "other speakers". Checkbox lines are unaffected as required: an override owner of `None` leaves the line's owner alone (`extract.rs:198-206`), and the test checks it.

### N6. P-19: side effects worth knowing

- After a pending retry finds the event but keeps the summary's title, `applied_title` stays equal to that title (`apply.rs:244-250`) and the status is `matched`, so `ai_may_rename` (`apply.rs:261-279`) returns false: a later **Regenerate Summary** will no longer retitle that meeting. Probably desirable; not documented.
- A user who types a title back into the exact "ddmmyy hh:mm Recording" shape is treated as unchanged and can be renamed by a retry. Acceptable.
- Manual **Choose event** is unchanged (`apply.rs:182-212`, still `may_retitle`): it does replace a summary title on a pending meeting. That is the user's own action, so fine.
- Two retries: the first complete retry leaves `pending` (to `matched` or `none`), so there is no second automatic rename. Imports: `default_title` is `None` for `import`, and the result equals the old rule's.
- The folder follows the title (`announce` -> `export::hooks::meeting_edited`, `service.rs:300-307`), so no rename means no folder rename; a found event is still stored (`finish`, test `a_late_retry_never_replaces_...` checks `row.event`).
- The existing test `an_unreachable_calendar_leaves_the_meeting_pending_and_a_later_match_renames_it` (`apply.rs:493`) still covers the main F3 path (pending, "Recording" title, event found, renamed).

### N7. Docs overpromise slightly

`docs/fork/USER-GUIDE.md` (Speaker labels bullet) says "so summaries and actions never name anyone 'Them'". The code tells the model not to and filters owners, but a model can still slip in task or summary wording (the investigation says so for small local models). Suggest "should no longer name anyone 'Them'". The repair steps name buttons that exist: **Re-transcribe** (`TranscriptButtonGroup.tsx:85`, shown when the "Import Audio & Retranscribe" beta feature is on, which is the default, `types/betaFeatures.ts:28`; the label hides on a narrow panel, leaving only the icon), **Start Retranscription** (`RetranscribeDialog.tsx:402`) and **Regenerate Summary** (`SummaryGeneratorButtonGroup.tsx:129`). "The actions are found again" is true: summary completion triggers extraction (`summary/service.rs:558` -> `export/hooks.rs:51`), which replaces model-made actions. CHANGELOG's "since 0.9.0" is right (`git tag --contains bb7cb4c` starts at v0.9.0). DECISIONS.md rows match the code.

## What was checked and found correct

**P-17 1A, split equivalence.** `split_for_transcription` (`retranscribe.rs:162-186`) is the removed upstream loop (`audio/retranscription.rs` old lines 345-360) line for line: same `> max_samples` test, same `split_segment_at_silence(segment, max_samples)` call (unchanged, `audio/common.rs:110`), same `MAX_SEGMENT_SAMPLES` (`retranscription.rs:343`), `clone()` for short pieces, same order, same debug lines (`log::debug!` is the same macro upstream imports). So the samples, start/end times and order given to the transcriber are identical, including the short-tail case (handled inside `split_segment_at_silence`). For the plain upstream path (no left/right channels) `segments` returns upstream's list untouched and `sides` is `None`, so every label is `None` as before. Each sub-piece takes its parent's label (`speakers.extend(vec![speaker; n])`), and labels stay aligned with `all_transcripts` because both are pushed in the same branch (`retranscription.rs:414-415`); `create_transcript_segments` keeps order 1:1 (`common.rs:51-69`). Microphone pieces first, then system, no sort: unchanged from before.

**P-17 1B.** Fires only when VAD found no system speech anywhere in the recording; never changes a label when the system side spoke (test `with_system_speech_labels_are_left_alone`).

**P-18 model input.** Every model input built from the transcript goes through `autosummary::transcript_text` (`autosummary.rs:29-53`): auto summary (`autosummary.rs:149`), manual summary and regenerate (`summary/commands.rs:488` via `labelled_text`), template preview (`templates/preview.rs:70`, then `start_summary`, so it also gets the rule), F10 extraction (`actions/service.rs:269`), F11 quick actions (`quick_actions/service.rs:221`). Upstream rows read directly (`database/repositories/meeting.rs:78,154`) feed the screen and the frontend's unlabelled fallback text, which carries no speaker names. No path sends "Them". Screen (`src/lib/forkSpeakers.ts:41`), stored rows (raw `mic`/`system`), exports (`gather.rs:82` -> `live::label`, still "Them") and MCP (reads the export) are unchanged. The rule is in all three prompts: summary via `<user_context>`, which is appended whatever the template, built-in or custom (`processor.rs:495-500`); extraction system prompt (`extract.rs:223-243`); quick-action shared rules (`quick_actions/input.rs:16-18`, before the user's own action prompt). Adding the summary rule only when an "Other speaker" line exists is right and harmless: a false positive only adds one sentence. 2C owner handling is correct for the specified variants and returns "not mine".

**Logs.** New log lines print segment durations and sample counts only; no meeting content.

## Not checked

- A real recording in Notewright Dev (DEV-TESTING 4e). P-17 changes the end-of-recording pass, so this is still required before release; the synthetic tests cannot show natural continuous speech, which is how the fault was found.
- Whether a real model stops using "Other speaker"/"Them" as a name: needs a model run (manual checklist).
- Reverting a fix to watch its test fail: done by reading only (a scratch copy would need a full rebuild). Reading shows the P-17 both-sides test, the P-18 `transcript_text`, prompt and owner tests, and the P-19 summary-title and typed-title tests each fail on the base code.
- `bun test` (no frontend change).
