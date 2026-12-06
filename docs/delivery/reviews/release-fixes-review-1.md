# Review: direct fixes on `release/f10-f13`, round 1

**Verdict: PASS** (0 blockers, 0 should-fix, 6 nits, 1 point for Stuart to decide)

Scope: `4910367`, `c9be871`, `2eac9a3`, `2c5f46d` and `47f4f38` on `release/f10-f13`, plus the conflict resolutions in the merge commits `6362db6` (F10) and `7e7f1c8` (F11), checked with `git show --remerge-diff`. Reviewed 6 December 2026 on macOS (arm64) in `/Users/studavis/repos/meeting-recorder-wt/release-f10-f13`. I did not write any of this code. I did not build or run the app, and I read no real app data.

## Gates

| Gate | Result |
|---|---|
| `cargo test --lib`, run 1 | 738 passed, 0 failed, 5 ignored |
| `cargo test --lib`, run 2 | 738 passed, 0 failed, 5 ignored |
| `cargo clippy --lib` | exit 101, the known baseline error at `audio/capture/backend_config.rs:55`; 151 lib warnings. The only warning under `src/fork` is the known one at `fork/export/service.rs:48` (large enum variant). Nothing new. |
| `rustfmt --edition 2021 --check` on every `.rs` under `src/fork` | no output, exit 0 |
| `npx tsc --noEmit` | no output, exit 0 |
| `bun test`, one file at a time | 16 files, 104 pass, 0 fail (2+5+8+2+3+8+16+2+3+1+11+3+28+3+5+4) |
| `node tests/lib/onboarding-summary-model.test.mjs` | no output, exit 0 |
| `pnpm run build` | exit 0 |

ffmpeg was put on the PATH through a temporary link to `frontend/src-tauri/binaries/ffmpeg-aarch64-apple-darwin`.

## 47f4f38: notes actions keep the order of the notes (P-12)

I checked the following, with evidence:

- **One transaction.** In `store.rs:744-824` (`replace_notes_actions`), the delete, insert, read-back and position updates all run on `tx`, and `tx.commit()` is called once at `:822`. An error at any step drops `tx`, so nothing is written (as before).
- **Positions run from 0 with no gaps or repeats.** `ordered` (`:804-808`) is `others[..at] + group + others[at..] + model`. Each row of the meeting appears exactly once. Group rows are left out of `others`/`model` at `:795`, and `group` holds no duplicates (`!group.contains`, `:787`). Every row is numbered with `enumerate()`. The tests at `store.rs:1588` and `service.rs:1036` and `:1147` check `[0..n]`. There is no unique index on `position` (`migrations/20261208000000_fork_actions.sql:27-28`), so updates in sequence cannot collide halfway through.
- **Only `position` changes.** The only write is `UPDATE fork_actions SET position = ?` (`:815`). It does not touch `edited`, `done`, `deleted`, `source_text` or any timestamp, so renumbering never marks an item as "edited". Unchanged positions are skipped (`:811-814`). No hook fires on a position change: the run's export comes from D-11 / `run_and_export` as before, so the renumbering causes no extra export. The exported order changes only when the order really changes.
- **Duplicate identical checkbox lines.** `merge_notes` keeps one item (`merge_items` `seen`, `extract.rs:648`). `notes_order` then finds the same merged id for the second line, and `placed.insert` drops it (`extract.rs:721-724`). Two kept notes rows with the same text each take one line (`!placed.contains`, `:714`).
- **Empty notes.** `order` and `actions` are both empty, so `group` is empty. `at = others.len()`, the order of the other rows does not change, and positions are renumbered from 0.
- **A notes line removed since the last run.** A kept notes row with no line is not in `order`, so it stays in `others` at its own place. A replaceable row for that line is deleted, as before.
- **A line I reworded in the app** (`edited`, `source_text` = the old words). The line still matches through `source_text` (`extract.rs:716-717`), so the row takes its line's place with my wording. Tested in `extract.rs:1427` and in `service.rs:1067`, where the reworded row keeps its id, `edited` and no due date.
- **Deleted rows (tombstones).** These are left out by `!s.deleted` (`extract.rs:700`) and `is_notes` (`store.rs:779`). They stay in `others` at their own place and come back neither as rows nor as a place in the order. The test at `service.rs:1067` checks "still deleted, once".
- **Manual and model rows.** These are never in the group (`is_notes` needs `origin == notes`), so an unknown or manual id in `order` is ignored (tested at `store.rs:1588`). Replaceable model rows go last, as before. Kept model rows (edited or done) stay in `others`.
- **Ids stay the same over repeated runs.** The id reuse in `merge_items` is unchanged. `service.rs:1036` runs 3 times and asserts the same ids, the same order and positions `[0,1,2]`.
- **Protections are unchanged.** `merge_notes`, `merge_model`, `blocking_keys` and the `REPLACEABLE_ACTION` delete are untouched. Kept rows keep their content (`store.rs:1588` compares every kept row before and after).
- **P-9 is unchanged.** It is pinned by `service.rs:1125`: the row is ticked again, keeps its id and keeps its place.
- **D-12 `source_text` dedup still works.** `blocking_keys` is untouched, and `notes_order` uses `source_text` only to find a place for a row, never to add one.
- **No action is lost or duplicated.** The function adds no insert or delete path. The output set of rows equals the input set.
- **Second `save_notes` in the same run** (model note updates). It merges again against the rows the first call inserted (now replaceable), keeps their ids, and renumbers the same way.

**The reported placement change** (a ticked notes row and a later manual item now give the notes group first, then the manual item) matches the P-12 spec text (`docs/specs/F10.md:89`: "placed as one group … where the first of them was; every other row keeps its order"). It also keeps the list as I last saw it, which is good. But see **Decision for Stuart** below: the same meeting with *no* kept notes row puts the manual item *above* the notes group on Extract again.

Nits:

- **N1. Two ordering descriptions are now out of date.** `docs/specs/F10.md:88` ("New items are appended after kept ones") and the "Ordering rule" paragraph at `store.rs:665-671` ("the rows kept before, then the notes actions, then the model actions") are no longer true when a kept notes row anchors the group (`store.rs:1588` gives `edited, new note 1, done, new note 2, manual, …`). *Fix:* add "unless P-12 places the notes group earlier, see below" to both, or rewrite them as one rule. *Test:* none needed (docs).
- **N2. Small cost.** `group.contains` and `rows.iter().any` make `replace_notes_actions` O(n²) in the number of a meeting's actions (`store.rs:777-814`). With at most about 100 rows per meeting this is harmless. *Fix if wanted:* use a `HashSet`/`HashMap` by id.

## 2eac9a3: extraction fails when the summary is too long (P-8)

- **No model call when there is no room.** `transcript_budget` returns `None` when room is under `MIN_PIECE_TOKENS` (200) (`extract.rs:332-337`). `ask_all` returns `TOO_LONG` before any `complete()` (`service.rs:363-371`). Test `service.rs:1438` asserts that `fake.prompts()` is empty.
- **The message is plain English and contains no meeting content.** `extract.rs:25`. The log line contains only the meeting id (`service.rs:366-369`).
- **Run status and rows.** The run is `failed` with that error and the model label (`service.rs:1456-1462`). Actions and decisions are byte-for-byte unchanged, and the notes actions were already saved by step 1 (`service.rs:263`).
- **Try again works.** Asserted at `service.rs:1473-1476`. The boundary is tested both ways (`service.rs:1480`, `extract.rs:1198`).
- **D-11.** `Outcome::Failed` with `Summary{exports:true}` still exports `Now` (`service.rs:497-506`), so the notes actions reach the files, as the spec says for any failure.
- **Threshold.** 200 tokens out of 80 % of the limit is sensible: the smallest configured limit is 4,000 (`llm.rs:372`), so 3,200 are usable. The summary was written by the same model, so it rarely comes close.
- **Could a meeting with no summary and no transcript fail wrongly?** With no notes either, it never reaches the check (`service.rs:271` finishes `done` first). With notes but no transcript, it can fail, but only if the instructions plus notes leave under 200 tokens.

Nits:

- **N3. False failure when the transcript is empty or shorter than 200 tokens.** The 200-token minimum is demanded even when the whole transcript would fit in less. A notes-only meeting, or one with a tiny transcript, whose prompt fits the model with fewer than 200 tokens to spare is refused although it would fit. The window is narrow: within 200 tokens of the limit. *Fix:* fail only when `fixed + min(estimate_tokens(transcript), MIN_PIECE_TOKENS) > usable`. *Test:* a notes-only meeting with `threshold` set so that `fixed ≤ usable < fixed + 200` finishes `done` with one prompt.
- **N4. The message blames the summary when the notes are the cause.** `TOO_LONG` always says "summary". For a meeting with no summary and very long notes, that is misleading. *Fix:* choose the wording by cause, e.g. "This meeting's summary and notes are too long…". *Test:* the run error for a notes-only over-limit meeting.

## c9be871: speed test checks the query plan (D-14)

- **The test checks exactly the SQL production runs.** `open_query` uses `OPEN_ACTIONS_SQL` / `OPEN_ACTIONS_FOR_SQL`, `open_count` uses `OPEN_COUNT_SQL` (`store.rs:220-295`), and the test iterates the same consts (`store.rs:1317`). Behaviour is unchanged: same columns, filters and order, with the `format!` replaced by two consts.
- **A lost index is caught.** The test needs `USING INDEX idx_fork_actions_open` in each plan, and no `SCAN` other than `json_each`. Dropping or renaming the index fails both assertions.
- **Nothing else is weakened.** The 100 ms limit became 5 s, as D-14 allows. New assertions were added (`open_actions_for` returns 10, `open_count` is 10), and the 2,000-row count is kept.
- **N5. One check is stricter than it needs to be.** For `OPEN_COUNT_SQL` (`meeting_id = ? AND done = 0 AND deleted = 0`), `idx_fork_actions_meeting` would be an equally good plan. If SQLite's planner ever picks it (for example after `ANALYZE`), the test fails although the speed is fine. *Fix if it ever happens:* accept either index for the per-meeting query.

## 2c5f46d: tests that model actions are stored as their own rows

Test-only: 138 lines added and nothing removed (`service.rs:879-1020`). The assertions are meaningful: distinct model actions are stored beside similar notes items, a notes item never takes an owner or due date from a merely similar model item, and one N1 update reproduces the stored rows. No issues.

## 4910367: F11 reuses F10 actions (N9)

`doc.actions` comes from `gather::load` → `store::actions` (`gather.rs:255-258`), the same function the removed code called. It gives the same `deleted = 0` filter, the same `ORDER BY position, rowid`, and an empty `Vec` for a meeting without actions. The meeting is read once, so the summary and the actions come from the same read. The only difference is the error text when actions cannot be read: it is now `gather::load`'s message, and it still contains no meeting content. Equivalent. No issues.

## Merge resolutions (6362db6, 7e7f1c8)

- `6362db6`: only `docs/delivery/PROGRESS.md` conflicted (release version kept, as planned).
- `export/hooks.rs:46-53` `summary_completed`. F11's `quick_actions::service::summary_completed` spawns its own task, which only forgets the undo row (`quick_actions/service.rs:281-292`). F10's callback is then passed once to `export::service::summary_completed` (`export/service.rs:408-424`), which decides `exports` once, calls `then` once, and calls `export_now` at most once. This gives no double export and loses no callback. The two spawned tasks share no state, and the undo row is not part of the export, so their order does not matter.
- `export/document.rs`: `MeetingDoc` has `actions`, `decisions` and `outputs`. `meeting_json` writes all three. `sample_doc` sets all three. The F10 and F11 tests are both kept, with their braces correctly closed.
- `export/gather.rs`: all three fields are loaded, and both test functions are kept.
- `lib.rs`: both command lists are registered, with `// FORK` markers.
- `page-content.tsx`: F11's flex wrapper now holds `SummaryPanel`, `ForkActionsSection` and `ForkMeetingOutputs`. The imports are merged into one line with `// FORK: F10, F11`. tsc and the build pass.
- Docs: `docs/delivery/DECISIONS.md` kept the amended D-11 (not the old "unconditionally" text), D-12 and D-13, and added the F11 rows. CHANGELOG, `docs/fork/DECISIONS.md` and EXPORT-FORMAT carry both sections.
- **N6. Blank line in CHANGELOG.** The CHANGELOG resolution leaves a blank line between the F10 and F11 blocks. This is cosmetic.

## General

- **Privacy:** no new log or error carries meeting text. New logs carry the meeting id only.
- **`// FORK` markers:** every changed Rust file in these commits is under `src/fork`. The upstream files touched by the merges (`lib.rs`, `page-content.tsx`) are marked.
- **`backend/`:** untouched (`git diff --stat main..HEAD -- backend` is empty).
- **Migrations:** none were edited by these commits. Fork migrations: `20261203000000_fork_meeting_meta`, `20261203010000_fork_meeting_calendar`, `20261203020000_fork_meeting_layout`, `20261204000000_fork_search`, `20261205000000_fork_speakers`, `20261206000000_fork_final_transcript`, `20261207000000_fork_notes`, `20261208000000_fork_actions`, `20261209000000_fork_quick_actions`, `20261210000000_fork_upcoming`, `20261211000000_fork_actions_source`. Against `feature/f10-13-foundations` (`d3c6f19`), the only new one is `20261211000000_fork_actions_source.sql`.
- **No test was weakened or deleted.** The removed lines are the old `replace_notes_actions` call sites (now with `&[]`), the 100 ms limit (D-14), and `transcript_budget(1000, 900) == MIN_PIECE_TOKENS`, which became `None` by design (P-8) with more boundary cases added.
- **Docs:** the CHANGELOG, USER-GUIDE and F10 spec lines for P-8 and P-12 match the code, apart from N1 and N4. EXPORT-FORMAT needs no change: the order is "by position", which still holds.

## Decision for Stuart

**Where my own (manual) actions sit after Extract again.** P-12 places the notes group "where the first of them was":

- If one of the notes lines is ticked or reworded (a kept row), my manual item added below the notes stays below them. Example: `Agenda ✓, Numbers, Added by me`.
- If no notes line is kept, every notes row is replaced and goes to the end, so on Extract again my manual item moves **above** all the notes actions. Example: `Numbers, Agenda, Added by me` becomes `Added by me, Numbers, Agenda`. Tested by `store.rs:1508` with `order = []`.

That behaviour predates P-12 and matches the F10 spec's older rule, so it is not a defect of this commit. But now a manual item's place depends on whether any notes line happens to be ticked.

Options:

- (a) Leave it as it is.
- (b) Recommended: anchor the group at the first notes row's position *before* the replaceable rows are deleted. Then manual items stay where I put them in both cases.

For (b), a test would add a manual item after two untouched notes actions, extract again, and expect the manual item last.
