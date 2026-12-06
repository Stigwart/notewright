# Review: speaker-label and calendar fixes (P-17, P-18, P-19), round 2

Branch `fix/speaker-labels`, head `60a349f`. Round-2 scope `031d01c..60a349f` (S1, N1, N3, N4, N5, N7); whole branch judged against base `994090f` (`git merge-base HEAD release/f10-f13`). Reviewer did not write this code. No code, test or setting was changed; the app was not run.

**Verdict: PASS** (0 blockers, 0 should-fix, 5 nits).

S1 is fixed: a late retry now decides "unchanged since save" by the title's shape, so a time-zone change no longer stops it renaming. The N1/N3 tests do test what they claim, N4 fits inside the existing prompt allowance, and N5 drops only exact label forms. The nits below are optional.

## Gate numbers (run by the reviewer, 6 Dec 2026, macOS arm64)

| Check | Result |
|---|---|
| `cargo test --lib` (ffmpeg symlink first on PATH) | **886 passed, 0 failed, 5 ignored** (matches the claim) |
| `cargo clippy --lib` | exit 101 from `audio/capture/backend_config.rs:55` (known); **151 warnings** (baseline); the only `src/fork` warning is the known `fork/export/service.rs:49`. The `summary/processor.rs:437` unused-variable warning is the pre-existing one at base line 432, moved by the 5 added lines. None added. |
| `rustfmt --edition 2021 --check` on the 8 changed fork `.rs` files | no output, exit 0 |
| `rustfmt --check` on `summary/processor.rs` (upstream) | the file was already unformatted at base; none of the reported diffs fall in the FORK hunks (217-226, 681-699) |
| `npx tsc --noEmit` (frontend) | no output, exit 0 |
| `bun test` | not run (no frontend file changed) |

Scope confirmed on the whole branch (15 files): nothing in `backend/` or `notewright-mcp/`; no migration; `Cargo.toml`, `Cargo.lock` and `package.json` untouched. Upstream edits are `audio/retranscription.rs` (3 places), `summary/service.rs` (1), `summary/processor.rs` (1 plus its test), all marked `// FORK`. The only removed assertions are the five `speaker_at` ones, deleted along with the function they tested. Each case is now covered through `split_for_transcription`: `None` -> `microphone_segments_come_first` (retranscribe.rs:446); mic/system order -> the same test; "no microphone pieces -> SYSTEM" -> `with_only_system_speech_every_line_is_theirs`. New log lines print sample counts and durations only.

## Blockers

None.

## Should-fix

None.

## Nits

### N1. P-19: an AI summary title of exactly "Recording" is treated as unchanged

`fork/calendar/apply.rs:297-300` (`ai_title`) gives the summary's title the same "ddmmyy hh:mm " prefix. If the model names a meeting "Recording", the stored title is "ddmmyy hh:mm Recording", which `unchanged_since_save` (`apply.rs:52-59`) cannot tell from the saved default, so a later retry that finds the event renames it. Impact: negligible, since that title says nothing anyway and the event name is better. No fix needed; it could be noted beside N6 of round 1.

### N2. P-19: "Meeting 2" typed by hand counts as a made-up title (pre-existing)

`is_default_title` (`apply.rs:23-37`, unchanged on this branch) accepts "Meeting " followed only by digits, `_`, `-`, `:` or spaces, so a typed "Meeting 2" or "Meeting 1:1" is treated as upstream's made-up title and a late retry can replace it. This was already true of `may_retitle` in F3, so it is not a regression, but it is an exception to the USER-GUIDE promise "one you typed is kept". Optional fix: require the upstream shapes ("Meeting dd_mm_yy_hh_mm_ss", "Meeting YYYY-MM-DD_hh-mm-ss"). Test: `!is_default_title("Meeting 2")`.

### N3. P-18 / N4: chunk prompt headroom is smaller than "~105 within 300" suggests

`summary/processor.rs:407` cuts chunks at `token_threshold - 300`, and `summary/service.rs:677,702` already sets `token_threshold = context - 300`, so the model has about 600 rough tokens for everything except the chunk. By `rough_token_count`, the fixed chunk prompt was 140 tokens plus the 13-token system prompt (153). The added block (`"\n\nAbout the transcript's speaker labels:\n- " + LABEL_RULE`, 312 chars) is **110** rough tokens, giving 263, which is still under the 300 prompt allowance. The cost comes out of the other 300, which the model has for its answer: it drops from about 447 to about 337 tokens. For a 2048-token built-in model that is a quarter less room for each chunk summary. Real tokenizers count fewer tokens than 0.35 per character for English, so the true cost is smaller. It cannot break chunk sizing. The non-chunked path is untouched (`build_chunk_summary_user_prompt` has one caller, processor.rs:414), and a chunk without "Other speaker" lines gets exactly the upstream prompt (the test asserts equality). Optional: a shorter rule for the chunk prompt. The combine prompt (`processor.rs:228-232`) still has no rule; the final pass has it through `<user_context>`, so the risk is small.

### N4. P-18 / N5: non-ASCII dashes and full-width brackets are not stripped

`fork/speakers/prompt.rs:25-36` strips whitespace, ASCII punctuation and eight curly quote characters. "—Them—", "（Them）" and "「Them」" are kept as owners. They are still never "mine" (`names_me` is false, `extract.rs:475-494`), so the result is a stray owner, not a wrong "mine". The exact-match behaviour is right: "Themba", "Otherson", "Them all", "Them (other side)" and "The other speaker" are tested as kept (prompt.rs:84-104), and "Ed" is kept (prompt.rs:53). "Them and Ed" is not in the test list but cannot match, because only the ends of the string are trimmed and the rest is compared exactly. Optional: use `!c.is_alphanumeric()` as the trim test, and add "Them and Ed" to `names_and_phrases_near_a_label_are_kept`.

### N5. P-19: a retry that still finds nothing re-stamps "Recording" in the current time zone

If the title is unchanged and a retry finds no event, `wanted_title` is `default_title(...)` worked out in the current zone (`apply.rs:173`), so "061226 19:07 Recording" becomes "061226 12:07 Recording" (and its folder is renamed) after a time-zone change. This is the same as F3 before P-19 (`may_retitle` with `applied_title` equal to the saved title), and an event match also uses the current zone (`apply.rs:155-158`), so it is consistent. Mention only.

## What was checked and found correct

**S1 (`e78855d`).** `unchanged_since_save` (`apply.rs:52-59`) returns true for upstream made-up titles, or when the source is not `import`, `without_prefix` actually removed a prefix (`name != title`) and the rest, trimmed, is exactly `"Recording"` (case-sensitive).
- Titles generated at save: recordings get `matching::default_title` = `titled(start, "Recording")` = `format!("{} {}", "%d%m%y %H:%M", ...)` (`matching.rs:130-160`). The format is fixed and the digits are ASCII; there is no locale variant (`DEFAULT_NAME` is the only source). Imports get no "Recording" title (`default_title` returns `None`). Upstream titles ("Meeting dd_mm_yyyy_hh_mm_ss" from `useRecordingStart.ts:68`, "Meeting YYYY-MM-DD_hh-mm-ss" from `TranscriptContext.tsx:109`, "New Meeting", "New Call") are covered by `is_default_title`.
- `without_prefix` (`matching.rs:135-148`) needs exactly 6 ASCII digits, a space, `dd:dd` and a space in the first 13 bytes, with something after them. "061226 notes Recording" fails at byte 7, so `name == title` and the title is kept. The byte slice `title[13..]` is safe because the first 13 bytes are checked as ASCII.
- Import exclusion: matches the pre-P-19 behaviour for imports (no default title, so `applied_title` was `None` and only `is_default_title` could rename). It is tested (`apply.rs:798`).
- Folder rename: `finish` (`apply.rs:176-183`) receives `wanted_title.filter(|_| retitle)`. The folder follows `outcome.new_title` via `announce` -> `export::hooks::meeting_edited` (`service.rs:300-307, 348`), so the same condition controls both. With no new title, the event is still stored (`row.event`); tested in `a_late_retry_keeps_any_title_not_shaped_like_the_default`.
- Non-retry path unchanged: only `unchanged_since_save` changed. Save-time and other non-pending runs still use `may_retitle` (`apply.rs:140-144`), and `manual` still uses it (`apply.rs:200`). `match_meeting` with `force = false` skips `matched`/`none` rows, and `force = true` is used only for `pending_ids` (`service.rs:320-323, 375-377`), so no other status reaches the shape rule. The F3 test `an_unreachable_calendar_leaves_the_meeting_pending_and_a_later_match_renames_it` still passes.
- The new tests cover another-zone "Recording" (renamed, matched), seven kept shapes including other-zone summary titles, "recording" in lower case, a bare "Recording" and a suffix timestamp (kept, event attached), and the pure rule (`apply.rs:715-808`).

**N4 (`a3e4982`).** The `// FORK` edit (`processor.rs:221-225`) only appends text, only when `summary_block(chunk)` finds an "Other speaker: " line, and leaves the upstream string byte-identical otherwise (asserted at `processor.rs:692-698`).

**N5 (`c9f498d`).** Exact match after trimming the ends, for "Them", "Other speaker" and "Other speakers" only. In `owner_of` (`extract.rs:475-484`) the label check runs before the `owner_is_me` flag is read, so a label gives `(None, false)` and never "mine".

**N1/N3 tests (`de8738e`, `58b21cf`).** `a_long_microphone_run_stays_mine_without_the_safety_net` forces `system_has_speech: true` on the real `label_sides` output (`speakers` of length 3, 5 pieces after the split). Index-by-count code would return `None`/`SYSTEM` for pieces 3-4 and fail. The second half uses a real one-second system run, so the net is off without forcing; the count bug would label pieces 3-4 SYSTEM and fail. `with_only_system_speech_every_line_is_theirs` asserts the label for the system-only shape, including a run cut twice.

**Whole branch, audio and segment times.** `split_for_transcription` (`retranscribe.rs:160-186`) is the removed upstream loop (base `retranscription.rs:345-360`) statement for statement: same `> max_samples` test, same `split_segment_at_silence(segment, max_samples)`, `clone()` for short pieces, same order, same debug lines (`log::debug!` is what upstream's `use log::debug` resolves to). It is called with the same `MAX_SEGMENT_SAMPLES` (`retranscription.rs:343-352`). VAD input and `segments` are unchanged on the round-2 commits. So the same audio is cut, transcribed and timed.

**Whole branch, "Them" never sent to a model.** Unchanged since round 1: every model input goes through `autosummary::transcript_text`, which maps `THEM` to "Other speaker" (`autosummary.rs:29-46`). The only new model text in round 2 is the rule itself, which mentions "Them" as the label to avoid. Screen, stored rows (`mic`/`system`), exports (`live::label` -> "Them") and MCP are unchanged.

**Docs.** USER-GUIDE now says "should no longer name anyone 'Them'", mentions "Other speaker" owners and how to repair a slip with **Regenerate Summary**; CHANGELOG and DECISIONS P-17/18/19 rows match the code. The P-19 USER-GUIDE wording ("only renames the meeting if its title is still the one it was saved with") is true except for nits N1 and N2.

## Not checked

- A real recording in Notewright Dev (DEV-TESTING 4e), still required before release because P-17 changes the end-of-recording pass.
- Whether a real model, especially a small local one, stops naming "Them"/"Other speaker": needs a model run.
- Behaviour after an actual Mac time-zone change: covered only by the synthetic other-zone title in the tests.
- Reverting each fix to watch its test fail: done by reading only.
- `bun test` (no frontend change).
