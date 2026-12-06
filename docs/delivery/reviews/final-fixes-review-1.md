# Review: final-review fixes, round 1

Branch `fix/final-review`, head `b1deee4`, cut from `release/f10-f13` at `786e3bf`. Reviewer: an independent reviewer who did not write this code. Everything below comes from reading the code and running the gates in `/Users/studavis/repos/meeting-recorder-wt/final-fixes` on macOS (Apple silicon), 6 December 2026. The app was not run.

**Verdict: FAIL.** No blockers. One should-fix (P-14 with the meetings folder unavailable; the user guide promises more than the code does). Five nits.

## Per commit

### 6868bd0 — F10 SF-1: a notes replace never moves another row

**OK. No findings.**

How it works (`frontend/src-tauri/src/fork/actions/store.rs:769-838`):
- The anchor is computed on the pre-delete rows. It is the first live notes row; with none, the first replaceable model row; with neither, `None` (`:787-795`).
- Rows above either anchor contain no live notes row. The DELETE (`:796-803`) removes only replaceable notes rows, and `group` holds only live notes ids (`is_notes`, `:810-813`). So `others[..anchor]` equals the old `rows[..anchor]`, and `with_group_at` (`:842-848`) puts the group at the same visual index.
- `others` (`:825-829`) is every non-group row in its stored order, tombstones included. The old `model` vector that moved rows is gone. No row except group members changes its relative order.
- `renumber` (`:852-871`) writes only `position`, numbering 0..n over all rows, tombstones included. Everything runs in one transaction (`:778`, `:836`).
- `replace_model_items` (`:938-1006`) is unchanged and runs in its own single transaction.

Counter-examples I tried, all of which hold:
- **Notes group empty now but non-empty last run.** The old notes rows are deleted, the group is empty, and `others` keeps its order. Positions close up; relative order is unchanged.
- **All notes rows deleted by the user (tombstones only).** Tombstones are excluded from the anchor, so it falls back to the first replaceable model row. New notes lines go just before the model group. Tombstones stay where they were, and D-12 still drops lines equal to a tombstone (`extract.rs` is unchanged).
- **Model anchor after the notes step re-indexes.** `first_replaceable` runs inside step 2's transaction on the post-step-1 positions, and over all rows including tombstones (`:884-892`). Rows above it are not replaceable model rows, so none is deleted. `place_group` re-reads and puts the new rows at the same visual index.
- **Tombstone at the anchor index.** Both anchors count tombstones as rows, and tombstones stay in `others`. The group goes before the tombstone. The visible order is unchanged.
- **Kept notes row not named in `order`.** It stays in `others`, and the group goes at its index (the earlier P-12 behaviour, unchanged).
- **Override path (`service.rs:291-297`, second `save_notes`).** Notes rows now exist, so the first anchor rule applies.
- **Failure paths** (unreadable twice, cancelled, timed out, model error, P-8 too long). Step 1 runs with an empty group when the notes have no checkboxes, so nothing moves. Step 2 never runs. Pinned by `a_failed_extraction_on_a_meeting_with_no_notes_actions_moves_nothing` (`service.rs`).
- **Decisions.** `replace_notes_actions` never touches `fork_decisions`.

The two changed expectations are what P-13 requires, and nothing was loosened:
- `the_notes_group_keeps_its_place_with_no_kept_notes_action` (`store.rs:1876`) starts as `[plain model, early mine]`. The old expectation `[early mine, note 1, note 2, plain model]` pinned the bug: "plain model" moved below a hand-added row. The new `[note 1, note 2, plain model, early mine]` keeps "early mine" after "plain model". The 0..5 position assertion is kept.
- `re_extraction_keeps_my_changes_and_adds_only_new_items` (`service.rs:1691`). "Brand new" now takes the place of "Replace me", above "Added by me", which stays last with its id (`after[3].id == manual.id`). The edited, done, tombstone-count and decision assertions are all still there.

No other assertion was removed (`git diff 786e3bf..HEAD | grep '^-.*assert'` shows only `after[2].id` → `after[3].id`). P-12 (`notes_order`), P-9 and D-12 code is unchanged.

### a051796 — summary-completion hook moved; hook tests

**OK, with one nit.**

How it works (`export/service.rs:409-439`):
- `summary_completion` awaits `forget_undo_after_new_summary` and then `summary_completion_exports`, inside the task that `summary_completed` already spawns. Undo is cleared before `then` (the F10 extraction start) and before `export_now`.

Does behaviour change?
- **Errors.** `forget_undo_after_new_summary` (`quick_actions/service.rs:279-292`) returns `()` and only logs a failure. A failed clear cannot skip or block the export decision, the F10 callback or the export.
- **Delay.** The only new cost is one awaited `DELETE FROM fork_summary_undo` before the decision. Before, it ran in a parallel task.
- **Shared state.** `clear_undo` touches only `fork_summary_undo`, and `summary_completion_exports` reads only `fork_meeting_meta`. So the decision, and D-11's "decide before the export changes state", are unchanged. The decision still comes before `export_now`, and `then` gets the same `exports` value.
- **Previews and pool.** Preview meetings are still skipped. The pool comes from the same `AppState`, through `app_pool` instead of `try_state`.
- **Cancelled or stale summaries.** These still start no extraction. The hook is reached only from the `Ok(true)` arm of `update_process_completed`. `a_cancelled_or_stale_summary_is_never_saved_as_completed` (`hooks.rs:142`) checks the real repository behaviour on the app's tables.

- **Nit N1 (brittle source-text test).** `only_a_summary_saved_as_completed_calls_the_hook` (`fork/export/hooks.rs:108-131`) reads `src/summary/service.rs` with `include_str!` and does substring searches. One example is `cancelled > at` at `:130`, which only checks that some `update_process_cancelled(` text appears later in the file. It is a tripwire, not a behavioural test. A harmless upstream reformat or merge (for example, splitting the call across lines, or renaming the path to `hooks::summary_completed(`) would fail it. A real regression that keeps the same text but changes the control flow would pass it. It is acceptable as a guard on an upstream file the fork cannot unit-test without the app, because the DB-level test next to it carries the behaviour. *Suggested:* a comment saying what to do when it fails after an upstream merge. *Test:* n/a.

### be29955 — no paths in log lines

**OK, with two nits.**

- `export/service.rs:212-213` (export done) and `:228-231` (queued) no longer print the folder or message. Trash failures go through `trash_failure` (`:550-564`), which keeps only the error kind and the OS code. That covers the meeting-delete path (`:630-634`), `writer.rs:500-507`, retention (`retention/service.rs:145-149`) and the final-transcript discard (`discard.rs:112-113`, all through `move_to_trash`). `a_trash_failure_is_described_without_its_path` covers every variant.
- User-facing notifications are unchanged. "Meeting folder not removed" still shows the folder. The "Meetings folder unavailable" notice still shows the message.
- I grepped every `log::*!` / `println!` / `eprintln!` under `src/fork` and `notewright-mcp/src` that prints a `display()`, path, title or folder. What remains prints app-owned paths that are not named after a meeting: the working folder (`recordings.rs:44`), ffmpeg (`ffmpeg_repair.rs:145`), DB backups (`mod.rs:99`, `db_backup.rs:101`). The `println!` lines are in tests. `Outcome::Failed` messages logged at `service.rs:252` come from sqlx, JSON or join errors, none with a path. Every io write error is `Unavailable` (`writer.rs:115-117`), so it goes to the queued branch, which no longer logs the message.
- **Nit N2 (diagnosis lost).** The queued log line now always says "the meetings folder is unavailable" (`service.rs:229-231`). But every io error while writing becomes `Unavailable` (`writer.rs:116`), including permission denied or a full disk. The log no longer says which kind it was. It is still stored in `fork_meeting_meta.export_error` and shown in the notice. *Suggested:* carry the `io::ErrorKind` (no path) into the log line. *Test:* a unit test that the queued text for a permission error names the kind and no `/`.
- **Nit N3 (pre-existing, outside this branch).** `service.rs:343` and `:346` log the run-after command's stdout and stderr in full. A user script given the meeting folder and title will often echo them. *Suggested:* log only the byte counts and exit code, or a size-capped and path-free excerpt; this needs Stuart's decision.

### 81d6e84 — P-14: always mark a deleted meeting in the index

What is right:
- The line is written exactly when the meeting has an export meta row with `exported_at` and `export_index_line` (`service.rs:640-648`), whether exporting is on or off (no `settings.enabled` check) and whether the Trash move succeeded or not (the Trash result no longer returns early).
- A never-exported meeting gets nothing (test `a_meeting_never_exported_writes_no_index_line`, both settings).
- Nothing new is trashed or deleted: `folder_to_trash` and `move_to_trash` are unchanged, so S4 holds.
- The delete of the DB row is upstream and runs before the hook. Index failures are logged with the meeting id only (`:662-665`).
- The line format is the meeting's last line plus `"deleted": true` and a newer `updated` (`deleted_line`, `:506-515`). The MCP reader drops an id whose last line has `deleted == Some(true)` (`notewright-mcp/src/store.rs:148`). The new test `a_meeting_the_app_marked_deleted_is_not_listed` passes.
- No folder is created: `root.is_dir()` is checked first (`:652-660`), and `with_the_meetings_folder_unavailable_nothing_is_written` asserts it.

- **Should-fix SF-A: with the meetings folder unavailable, a deleted meeting stays visible to AI tools for good, silently, and the user guide says it never does.**
  - Evidence:
    - `record_deleted` (`service.rs:650-665`) logs one warning and gives up. Nothing records that the line is owed. There is no retry at the next launch, the next export or when the folder comes back (`deleted_at` is only read by the export queue to skip the meeting, `store.rs:238`, `:276`).
    - The folder is not trashed either. `folder_to_trash` returns `<meetings folder>/<meeting>`, and `move_to_trash` returns `Ok(())` when the path "does not exist" (`service.rs:539-541`). An unmounted drive looks exactly like that. So the app logs "Moved the folder of meeting … to the Trash" (`:628`) and shows no notification.
    - When the drive or cloud folder returns, the meeting's folder and its index line are both intact. The MCP server lists and serves the deleted meeting's summary and transcript, and the user was never told.
  - Docs:
    - `docs/fork/USER-GUIDE.md:155` says flatly: "A meeting you delete in Notewright is no longer seen by AI tools, even if exporting is switched off by then or its folder could not be moved to the Trash."
    - CHANGELOG and EXPORT-FORMAT do state the unavailable exception.
    - The P-14 wording ("can never stay visible to the MCP server") is not met in this case. P-14 rules out a launch-time clean-up of index lines for meetings missing from the database. A targeted retry for meetings the app itself marked deleted is narrower, but it is still Stuart's call.
  - Required fix, at minimum:
    - (a) Correct USER-GUIDE.md:155 to state the exception and what to do: delete the meeting's folder by hand when the folder is back.
    - (b) When the index line cannot be written, show a notification without content, for example "The meetings folder was unavailable, so AI tools may still list this meeting. Delete its folder when the folder is back."
  - Offer Stuart as a new decision:
    - (c) A retry with no migration: on each export pass and at launch, for `fork_meeting_meta` rows with `deleted_at` set and an `export_index_line`, append the deleted line if the index's last line for that id is not already deleted.
    - Separately, `move_to_trash` should not report success for a meeting folder whose meetings folder is missing.
  - Tests that would catch it:
    - `record_deleted` with the root renamed away, then renamed back, then the retry: expect a final `"deleted": true` line.
    - A test that `meeting_deleted`'s outcome reports "not written" when the root is missing, so a notice is shown.

- **Nit N4: the line can create an index in a folder the user never exported to.**
  - How: `append_index` opens with `create(true)` (`writer.rs:547-550`), and `record_deleted` writes to the *current* `settings.root_path()`. If the meetings folder was changed after the meeting was exported (now also while exporting is off), the deleted line, which carries the title and relative paths, creates `meetings.jsonl` in the new folder.
  - Effect: harmless to the MCP server, but it writes a deleted meeting's title somewhere it never was. This happened before when exporting was on; P-14 extends it to the off case.
  - Fix: append the deleted line only if `<root>/meetings.jsonl` already exists, by opening without `create`.
  - Test: an exported meeting, the root changed to an empty temp folder, then a delete. Expect no `meetings.jsonl` in the new folder.

### b1deee4 — docs

**Mostly true. One nit; one inaccuracy is part of SF-A.**

Checked against the code:
- **USER-GUIDE P-9 note (`:100`).** True: `merge_notes` is unchanged.
- **Replace summary note (`:70`).** True: `quick_actions/commands.rs` calls only `meeting_edited`.
- **"Metadata (JSON)" note (`:140`).** True: the MCP Markdown fallback returns no actions (`notewright-mcp/src/store.rs:651-653`).
- **EXPORT-FORMAT order sentence (`:87`).** True: the order is `position`.
- **EXPORT-FORMAT deleted-line text (`:46`, `:144`).** Matches `deleted_line` and `record_deleted`.
- **F10.md:89.** Matches the new anchor rule. The store comment (`store.rs:666-689`) is updated, and its "either order gives the same order" now holds without the model move (N-F9 resolved).
- **SPEC status lines.** Now say "merged into `release/f10-f13`", and F12 says F12-1 to F12-8; `DECISIONS.md:203` has F12-8.
- **DEV-TESTING.md:78.** "18 files pass (119 tests)" matches what I ran. DEV-TESTING states no Rust count, so there is nothing to check there.

- **Nit N5.** N-F2 also asked for P-9 to be recorded as a known issue in CHANGELOG. `docs/fork/CHANGELOG.md` has no such line. *Fix:* one line under the F10 section. *Test:* none.
- USER-GUIDE.md:155: see SF-A.

## General

- `// FORK` markers:
  - Every changed code file is under `src/fork/` or `notewright-mcp/`. No upstream file changed; `summary/service.rs` is only read by a test.
  - `backend/` is untouched.
  - No migration was added or edited.
  - There is no new dependency: no `Cargo.toml` or `package.json` change. `trash::Error` comes from a crate that was already a dependency.
- No test was deleted or weakened. The only two changed expectations are explained above.
- Errors and logs carry no meeting content. The user-facing "folder not removed" notice still shows the path, which is intended.

## Gates

| Gate | Result |
|---|---|
| `scripts/fork/setup-worktree.sh /Users/studavis/repos/meeting-recorder` | done; binaries copied, MCP server staged |
| `cargo test -p notewright-mcp-server` | 81 passed + 5 passed, 0 failed |
| `cargo clippy -p notewright-mcp-server --all-targets` | exit 0, 0 lint warnings (only the 2 cargo workspace notes about patch/profiles) |
| `cargo test --lib` (frontend/src-tauri), run 1 | 833 passed, 0 failed, 5 ignored |
| `cargo test --lib`, run 2 | 833 passed, 0 failed, 5 ignored |
| `cargo clippy --lib` | exit 101 from `audio/capture/backend_config.rs:55` (known baseline); 151 warnings; the only `src/fork` warning is the known `fork/export/service.rs:48` (large enum variant). Nothing new under `src/fork` |
| `rustfmt --edition 2021 --check` on the 7 Rust files changed since 786e3bf | no output, exit 0 |
| `npx tsc --noEmit` | no output, exit 0 |
| bun, one file at a time | 18 files, all exit 0; 119 pass, 0 fail |
| `node tests/lib/onboarding-summary-model.test.mjs` | no output, exit 0 |
| `pnpm run build` | exit 0 |

ffmpeg was put on the PATH through a scratch folder with an `ffmpeg` link to `frontend/src-tauri/binaries/ffmpeg-aarch64-apple-darwin`.

## Trial merge

`release/f10-f13` gained 6 commits since `786e3bf`, touching only `docs/delivery/DECISIONS.md`, `docs/delivery/PROGRESS.md` and `docs/delivery/clickthrough/full-results.md`. `git merge-tree --write-tree release/f10-f13 HEAD` exits 0 with tree `0e94420`, so there are no conflicts.

## Not checked

- The app was not run, by the rules for this review. These remain unchecked in the Dev app:
  - list order before and after Extract again on a meeting without checkboxes;
  - "Undo replace" disappearing after a regenerated summary;
  - deleting an exported meeting with exporting off and the MCP Test count dropping.
- The unavailable-drive case (SF-A) was reasoned from code, not reproduced.
