# Review: post-checklist fixes (Quick actions in the top row; extraction-save lock fix), round 1

Branch `fix/post-checklist`, head `553d1c3`. Scope `353338b..553d1c3` (`git merge-base HEAD release/f10-f13` = `353338b`): A = `e95abaf`; B = `010c2e4`, `6ebc8d5`, `f16c206`, `553d1c3`. The reviewer did not write this code. No code, test or setting was changed. The app was not run.

**Verdict: PASS** (0 blockers, 0 should-fix, 9 nits).

B does what it claims. With sqlx 0.8.6 and this pool, `BEGIN IMMEDIATE` waits for the busy timeout (5 s) and no longer fails at once. Nothing can deadlock: no transaction waits on an async lock or on a second connection. The retry is bounded, decides by error code, re-reads before each try and never asks the model again. The new tests passed 10 runs out of 10 and do not depend on timing. A keeps every earlier behaviour of the menu. The nits below are optional. N4 should go to Stuart or the lead as a possible later decision.

## Gate numbers (run by the reviewer, 6 Dec 2026, macOS arm64)

| Check | Result |
|---|---|
| `cargo test --lib` (ffmpeg symlink first on PATH) | **897 passed, 0 failed, 5 ignored** (matches the claim) |
| The 11 new Rust tests (`fork::db_lock` ×3, `actions::store` ×3, `quick_actions::store` ×1, `actions::service` ×4) run 10 times in a loop | **10/10 runs: 11 passed, 0 failed**, each run 4.21-4.23 s. `$TMPDIR` had 338 entries before and 338 after, so no temp folders were left behind |
| `cargo clippy --lib` | exit 101 from `audio/capture/backend_config.rs:55` (known). **151 warnings** (the baseline). The only `src/fork` warning is the known `fork/export/service.rs:49`. None added |
| `rustfmt --edition 2021 --check` on `fork/db_lock.rs`, `fork/actions/service.rs`, `fork/actions/store.rs`, `fork/quick_actions/store.rs`, `fork/mod.rs` | no output, exit 0 |
| `npx tsc --noEmit` (frontend) | no output, exit 0 |
| `bun test`, one file at a time (19 files) | **19 files, 122 pass, 0 fail** (matches the claim). The new `fork-meeting-heading.test.tsx`: 3 pass |
| `node tests/lib/onboarding-summary-model.test.mjs` | no output, exit 0 |

Scope confirmed: 12 files changed. Nothing in `backend/` or `notewright-mcp/`. No migration. `Cargo.toml`, `Cargo.lock` and `package.json` are untouched; `tempfile` was already a dev-dependency. `export/service.rs` and the hooks are untouched, so the end-of-recording order is the same. Journal mode and pool settings are untouched (`database/manager.rs:33` still uses `SqlitePool::connect(path)`). No test was deleted or weakened; the diff only adds tests. The one upstream file edited, `page-content.tsx`, is marked with a `FORK` comment (line 256).

## B: database lock fix

### 1. Does `begin_with("BEGIN IMMEDIATE")` do what is claimed?

Yes.
- **The pool's settings.** sqlx 0.8.6 (`Cargo.lock:6161-6329`). `SqlitePool::connect` uses the default options: `busy_timeout` 5 s (`sqlx-sqlite-0.8.6/src/options/mod.rs:201`), no `journal_mode` pragma, so the file stays in its rollback journal (`options/mod.rs:177-181`), and `max_connections` 10 with a 30 s acquire timeout (`sqlx-core-0.8.6/src/pool/options.rs:151,160`).
- **What `begin_with` does.** `Pool::begin_with` (`sqlx-core pool/mod.rs:391-400`) takes a pool connection and runs the statement on the connection's worker thread (`sqlx-sqlite connection/worker.rs:210-231`). Then it checks that the connection really is in a transaction (`transaction.rs:20-28`). SQLite calls its busy handler while waiting for the RESERVED lock when no transaction is open yet, so the wait is the 5 s busy timeout. The wait blocks the sqlx worker thread, not the async runtime.
- **Commit, rollback and drop are unchanged.** Commit and rollback go through the same `SqliteTransactionManager`. Dropping a transaction still sends a rollback (`start_rollback`). If the caller gives up on `begin_write` part-way, the worker rolls back the unacknowledged `BEGIN` (`worker.rs:234-250`).
- **The tests show it.** `db_lock.rs:63` gets code 5 straight away from a deferred read-then-write while another connection writes. `db_lock.rs:75` shows `begin_write` waiting until the holder commits.

### 2. Deadlock and starvation

These locks are involved: the SQLite write lock, `RUN_LOCK` (one extraction at a time, `actions/service.rs:52`), the per-meeting `Claim` (`:66`), `EDIT_LOCK` (`:55`), `EXPORT_LOCK` (`export/service.rs:41`) and the pool (10 connections).

- **Lock order.** `EDIT_LOCK` is always taken before any database work: in the extraction tries (`service.rs:324,339`) and in all seven commands (`actions/commands.rs:241-335`). Nothing takes `EDIT_LOCK` or `EXPORT_LOCK` while a transaction is open. The export holds `EXPORT_LOCK` across its single autocommit writes (`export/service.rs:91,131-139`). Those writes wait at most 5 s for the extraction's transaction, and the extraction never needs `EXPORT_LOCK`. So there is no cycle. Any wait that involves SQLite ends within 5 s, with an error at worst, never a hang.
- **Pool.** None of the changed transactions takes a second connection while open. In `save_notes` and `save_model` the reads outside the transaction (`actions_including_deleted`) give their connection back before `begin_write`. Running out of connections would need 10 writers waiting at once, which the app never has.
- **No waiting on other work inside a transaction.** Every changed transaction (`actions/store.rs:360,432,584,785,958`, `quick_actions/store.rs:86,243,307`) awaits only its own SQL. No model call, file I/O or event emit happens inside one.
- **The retry's sleep.** It holds no database connection and no `EDIT_LOCK`, because each try takes and drops the edit lock itself. It does hold `RUN_LOCK` and the `Claim` (see N2), which is by design.
- **Where a user can now wait.** Each command that changes an action or decision (`fork_actions_save_action`, `set_done`, `delete_*`, `restore_*`, `save_decision`) can wait for `EDIT_LOCK` while an extraction try holds it: up to about 5 s for its `BEGIN IMMEDIATE` and 5 s for its commit. Then it may wait up to 5 s more for its own busy timeout. The quick-action save, replace and undo can each wait up to 5 s. These are async commands, so the window does not freeze, but a click can seem to do nothing for a few seconds. In the worst case an extraction holds `RUN_LOCK` for about 17 s (3 × 5 s plus 0.5 s plus 1.5 s). Before this change these cases failed at once. The new behaviour is acceptable.

### 3. The retry (`service.rs:354-391`)

- It retries only on codes 5 and 6, extended codes included (`code & 0xff`, `db_lock.rs:34-36`). It decides by the code sqlx reports, not by the error text. Any other error returns at once (test `other_save_errors_are_not_tried_again`).
- It is bounded: 3 tries, waiting 0.5 s and then 1.5 s between them.
- Each try re-reads the stored rows and merges again under `EDIT_LOCK`. A failed try rolled back, so a retry cannot write a stale merge over newer edits.
- The model is never asked twice: `found` is borrowed and cloned for each try (`service.rs:337-350`). The test `a_busy_save_after_the_model_answered_does_not_ask_the_model_again` checks this with `calls == 1`.
- `fork_action_runs` is written only after the save step, by `run()` (`service.rs:178-180`). A retry that then succeeds gives `done` with the model label. Giving up gives `failed` with `NOT_SAVED` and `model = None`, as before (`save_failed`, `:393-399`). There is one notify per status and one `export_after`, so nothing is exported or announced twice. The message shown on giving up has not changed.
- The log line (`:382-389`) contains the meeting id, the number of tries and the code. It contains no meeting content.

### 4. The audit

Every `begin(` and `begin_with(` under `src/fork` was read:

| Transaction | Claim | Checked |
|---|---|---|
| `actions/store.rs` `insert_action` :360, `insert_decision` :584 | reads first (`next_position`) | true; now IMMEDIATE |
| `delete_item` :432 | reads first (`SELECT meeting_id, origin`) | true; now IMMEDIATE |
| `replace_notes_actions` :785, `replace_model_items` :958 | reads first (`meeting_exists`) | true; now IMMEDIATE |
| `quick_actions/store.rs` `save_output` :86, `replace_summary` :243, `undo_replace` :307 | reads first | true; now IMMEDIATE |
| `restore_action` :478, `restore_decision` :630 | writes first (`UPDATE … deleted = 0`) | true; left alone, correctly |
| `notes/store.rs:132` | writes first (`INSERT` or `DELETE`) | true (see N8) |
| `vocabulary/service.rs:207` | writes first, or does nothing | true (see N8) |
| `search/index.rs:39,75` | writes first (`DELETE` / `INSERT`) | true |
| `search/index.rs:614`, `upcoming/service.rs:1361` | test code | true (`#[cfg(test)]` at `upcoming/service.rs:540`) |

No read-then-write transaction under `src/fork` was missed. `set_done` and `update_*` are single statements, not transactions.

**The upstream transactions `summary.rs:26` (`update_meeting_summary`) and `meeting.rs:26` (`delete_meeting`).** Both are deferred and read before they write. This change makes them very slightly more exposed (N4). Before, a fork transaction held the write lock from its first write until its commit. Now it holds the lock from `BEGIN`. That is longer by the fork transaction's read phase, about a millisecond. If an upstream transaction reads during that phase and then tries to write, it now fails at once with code 5. Under the old code, in the same overlap, the fork transaction usually failed instead. So the loser has switched from the fork side to the upstream side in that short window. No new kind of failure appears. The upstream paths could already fail this way against any fork transaction's write phase, or against any single write landing between their read and their write, such as the export's `set_exported`. A summary save happens before `summary_completed` starts its extraction, so the two do not overlap for the same meeting.

### 5. Tests

- **The database is opened as the app opens it.** `FileDb::new` (`db_lock.rs:130-145`) calls `create_database`, then `SqlitePool::connect`, then runs the migrations. The holder is a separate `SqliteConnection` running `BEGIN IMMEDIATE` and an `UPDATE`.
- **They would fail without the fix.** `db_lock.rs:63` shows the deferred form failing with code 5 on the same set-up. Each store test does a read and then a write while the holder has the lock, which is exactly that pattern. The reviewer did not re-run them against reverted code, because that would mean rebuilding the crate in a scratch copy.
- **Not timing-flaky.** "The save waited" is checked by an order of events, not by a clock: the `committing` flag is set before the holder sends `COMMIT`. The tests only need the 200 ms release to happen within the 5 s busy timeout. The retry tests either hand the lock over in order (`service.rs` `a_busy_save_is_tried_again…`) or hold it for the whole test (`…gives_up_after_three_tries`). The model-retry test releases after 200 ms against retries at 0.5 s and 2.0 s. None of them assert on elapsed time. They passed 10 runs out of 10.
- **Temp files are cleaned up.** Each database lives in a `tempfile::TempDir`. There were no leftovers after 10 runs (see N5 on drop order).

### 6. Out-of-scope checks

All clean. The order of the end-of-recording sequence, the journal mode, the pool settings, migrations and dependencies are all unchanged. Nothing in `backend/` or `notewright-mcp/` changed. The logs contain no meeting content.

## A: Quick actions in the top row

7. **The control is placed right.** `ForkQuickActionsMenu` is passed into `ForkMeetingHeading`'s `actions` slot (`page-content.tsx:256-273`). It is rendered first in the right-hand group, before Rename and Delete (`ForkMeetingHeading.tsx:50-51`).
   - **Same style.** It uses the same `FORK_HEADING_ACTION` look (`ForkQuickActionsMenu.tsx:51`), with no border, plus open and disabled states.
   - **The old row is gone.** The old wrapper with its `border-b px-6 py-2` is replaced by `flex items-center gap-1` (`:223`).
   - **Behaviour kept.** All menu items and their order are unchanged. So are the reason shown when disabled (via the tooltip), the running and undo states, and focus returning to the trigger (`triggerRef`). The panel and the confirm dialog render through Radix Sheet and Dialog portals, so being inside `<header>` does not affect the layout. Undo replace stays between Quick actions and Rename. The menu now opens with `align="end"`.
   - **Title and date.** The title keeps `min-w-0 truncate`. The date now shrinks and truncates, with a minimum width of 4 rem.
   - **Accessible names below 768 px.** `sr-only md:not-sr-only` (`ForkMeetingHeading.tsx:23`) hides the words visually but keeps them in the accessibility tree. The trigger also keeps `aria-label="Quick actions"`, and each button has a hover `title`.
   - **Tidy.** No unused code is left (`ACTION` was renamed and exported, and `buttonClass` reuses it). There is no import cycle: the heading does not import the menu.
   - **The test is meaningful.** It checks the order, that every control is in the one header, that there is only one `border-b`, `align="end"`, the disabled reason and where Undo replace sits.
   - **Docs match the code.** CHANGELOG (F11 line), USER-GUIDE (Quick actions, Rename/Delete) and `clickthrough/F11.md` steps 1, 2, 4 and 27 all agree with it.

## Blockers

None.

## Should-fix

None.

## Nits

- **N1. The CHANGELOG suggests a shorter wait than can happen.** `docs/fork/CHANGELOG.md:11` says "three tries in about two seconds". Two seconds is only the pauses between tries. Each try can also wait up to 5 s for the lock, so giving up can take about 17 s. *Fix:* say "tries again twice if the database is still busy", or drop the time.
- **N2. A code comment overclaims.** `actions/service.rs:358-363` says "no lock is held while it waits". The edit lock is not, but `RUN_LOCK` and the meeting's `Claim` are held through the sleep, by design. *Fix:* say "the edit lock is not held while it waits".
- **N3. The tests do not check the stored run status.** The service tests check `Outcome::Done` and `Step::Failed(NOT_SAVED)`, but none reads the `fork_action_runs` row after a retry that succeeds or after giving up. The code is right (see 3 above). *Test:* in `a_busy_save_after_the_model_answered…`, assert that `store::run(&db.pool, "svc-locked")` gives `done` with model `ollama:test`.
- **N4. Report the upstream exposure; no change needed in this branch.** `database/repositories/summary.rs:26` and `meeting.rs:26` now lose to a fork transaction during its read phase as well as its write phase (see 4 above). The extra window is about a millisecond. The proper fix, a `// FORK` `BEGIN IMMEDIATE` in `update_meeting_summary`, changes upstream code, so it should be raised with Stuart or the lead as a decision rather than made here.
- **N5. Test clean-up depends on the operating system.** In `db_lock.rs:121-125` the field `_dir` is declared before `pool`, so the temp folder is deleted before the pool's connections close. macOS allows that, and nothing was left behind. Windows would not allow it. *Fix:* declare `pool` first, or call `pool.close().await` in a helper.
- **N6. The busy check does not test extended codes.** `is_busy` handles codes such as 517 and 262 through `& 0xff`, but only code 5 (from a real database) and errors that are not database errors are tested. A small unit test that parses "517" and "262" would pin it down.
- **N7. Some refusals now take the write lock.** `quick_actions/store.rs` `replace_summary` and `undo_replace` take the write lock even when they only read and then refuse (for example `NothingToUndo` or `Generating`). That is harmless, but such a refusal can now wait up to 5 s for another writer.
- **N8. Two older read-outside-transaction patterns (not caused by this change).** `notes/store.rs:131` and `vocabulary/service.rs:199-205` read before their transaction begins, so a concurrent writer's change can be lost (a lost update). `BEGIN IMMEDIATE` would only help if the read were moved inside the transaction. This is reported only, not for this branch.
- **N9. A small UI loose end, and gaps in the new UI test.**
  - **Loose end.** `ForkMeetingHeading.tsx:29` (`if (!title) return null`) now hides Quick actions too, along with its panel and the listener for saved outputs. `meetingTitle` defaults to "+ New Call" (`useMeetingData.ts:19`), so in practice this does not happen.
  - **Test gaps.** The new test does not check the icon-only classes (`sr-only md:not-sr-only`) or the `title` attributes. It would still pass if the narrow-window rule were removed.

## Not checked

- **The app was not run.** No click-through of the new top row was done: not the narrow-window truncation order, how the menu sits on screen, the hover titles, or how keyboard focus moves between the four controls.
- **A real recording in Notewright Dev is still to be done.** The fix runs inside the end-of-recording sequence (DEV-TESTING §4e). The race does not happen every time, so the automated tests are the proof of the mechanism. A real recording is needed only to confirm that nothing else changed.
- **Not re-run against the old code.** The new store and service tests were not run against reverted code, for the reason given under 5.
- **Real data not read.** No real or Dev data was opened, as instructed.
