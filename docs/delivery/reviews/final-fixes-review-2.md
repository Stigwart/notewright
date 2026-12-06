# Review: final-review fixes, round 2 (P-15)

**Verdict: FAIL** (0 blockers, 3 should-fix, 7 nits). Nothing found can trash or mark the wrong meeting. The failures are about the P-15 promise: in some cases the delete is never finished, or it is retried forever without anyone being told.

Scope: `git diff 38d4b32..HEAD` on `fix/final-review` (head `0aedf25`): `eaa266d` (code) and `0aedf25` (docs). Reviewed in `/Users/studavis/repos/meeting-recorder-wt/final-fixes` after `scripts/fork/setup-worktree.sh`. I did not run the app or the Dev build, and I read no real data.

## What holds up (checked with evidence)

- **Wrong-folder safety.**
  - `deletes::export_dir` (`deletes.rs:56-62`) accepts only `Component::Normal` parts. An absolute path, `..`, `.` or an empty path gives `None`, so the folder is left alone. A test covers this (`service.rs`, `a_pending_delete_only_ever_looks_inside_the_meetings_folder`).
  - Before trashing, `finish_one` (`deletes.rs:174-220`) requires all of these:
    - the status is `delete_pending_folder` (`pending.folder`, `deletes.rs:274`);
    - `root.is_dir()`;
    - the folder exists;
    - `raw/meeting.json` or `meeting.json` names the meeting (`writer.rs:170-173`);
    - no live meeting's last `paths.dir` and no live `folder_path` is that folder (`deletes.rs:150-154`, `store.rs:286-310`);
    - the index's last line for that folder, if there is one, is this meeting's (`deletes.rs:155-160`).
  - Re-import with the same id is skipped (`meeting_exists`, `deletes.rs:253-266`).
  - On a case-insensitive disk, a differently-cased name still resolves to the same folder, and the `meeting.json` check decides.
  - `deleted_line` carries no path into the decision.
- **The folder retried is exactly what a normal delete would have trashed.** `record_deleted` marks the folder pending only when `root.join(paths.dir) == folder_to_trash(folder_path)` (`service.rs:745-757`). Older-layout folders (`folder_to_trash` returns `None`, `service.rs:532-545`) get the line only, and a test covers this.
- **Same Trash mechanism.** The retry passes `move_to_trash` (`service.rs:781`), which uses `NsFileManager` `trashItemAtURL`, so items are recoverable and never permanently deleted. trash 5.4.0 canonicalizes only the parent, so a symlinked meeting folder sends the link to the Trash, not its target.
- **New `export_status` values.**
  - There is no CHECK constraint (`migrations/20261203000000_fork_meeting_meta.sql:18`, `TEXT NOT NULL DEFAULT 'none'`), and `Meta.export_status` is a plain `String`.
  - Every queue, count and backfill query filters `deleted_at IS NULL` and joins `meetings` (`store.rs:325`, `:363`), so a pending row is never exported again or counted. Backfill compares only with `exported`.
  - The frontend never reads `export_status`, and the MCP server does not reference it.
  - Release v1.0.3 cannot open this database anyway, because of the newer migrations on this line, so how it would read the new values is moot.
- **Launch pass writes no index.** `append_to_existing_index` (`writer.rs:571-589`) opens with `create(false)`, and `mark_in_index` returns `NothingToMark` when the index or the meeting's line is missing (N4 is fixed). With the meetings folder unavailable, the pass returns `RootUnavailable` and breaks without logging. Running it again is safe, because a line already marked deleted gives `AlreadyDeleted`. It uses `settings::load(app)`, so each app works only in its own configured folder.
- **Locks.**
  - `EXPORT_LOCK` is taken in only three places: `export_core` (`:91`), `meeting_deleted` (`:617`) and `finish_pending_deletes` (`:780`).
  - `export_now` calls `finish_pending_deletes` after `export_core` has returned and dropped its guard (`service.rs:294-296`), so the tokio mutex is never re-entered and nothing deadlocks.
  - The F10/F11 export-after-run paths go through `export_now`.
  - File work is done in `spawn_blocking`, and the 30-second loop sleeps between passes (`WATCH_INTERVAL`), so it cannot spin.
  - When nothing is pending, a pass costs a settings read and one SELECT, with no file access and no log line.
- **Notice.**
  - It is emitted only from `meeting_deleted` (`service.rs:629-631`), so once per delete and never from a retry.
  - It carries `path: None` and fixed text (`service.rs:589-601`, covered by a test).
  - `ForkStartupNotices` handles the new status. `ForkExportSettings` only refreshes its counts.
  - `forkListenMeetingExported` reloads actions only for a meeting page that is open. It already did that for `queued` and `failed`, so it is harmless here.
- **`move_to_trash` change** (`service.rs:552-558`).
  - Normal delete now checks `folder_state` first.
  - Retention trashes only audio that `find_audio` found.
  - Discard and F11 old outputs trash only things that exist; F11 uses a test stub under `cfg(test)`.
  - The new error therefore appears only in races (the item disappears between the check and the trash), and no caller that used to succeed now fails visibly.
- **Tests.**
  - There are 15 new tests: 13 in `service.rs` and 2 in `writer.rs`.
  - All use `tempfile` folders and a fake Trash (`trash_into_list` removes only paths inside the test's temporary folder). The real `move_to_trash` is called only on paths that do not exist.
  - No test reaches `~/Documents/Meetings*`.
  - No test was deleted. Two assertions were reshaped to the new `Deleted` struct, and they are equivalent or stronger.
  - Other checks: no migration, no dependency change, `backend/` untouched, and every changed file is fork-owned.

## Should-fix

**SF-1. With "Export metadata" switched off, a pending delete never moves the folder to the Trash, clears itself, and tells nobody.**
- Where: `deletes.rs:150` (`safe_to_trash` → `writer::folder_belongs_to`), `deletes.rs:205-211`.
- `meeting.json` is written only when `settings.export_metadata` is on (`writer.rs:390`, `:439`). With it off, `folder_belongs_to` is false. The retry then logs "its old folder now belongs to another meeting", which is wrong, returns `Done`, and sets the status to `none`.
- The meeting's audio and summary stay in the meetings folder for good. The user was told "Notewright will finish removing them". A normal delete would have trashed the folder.
- I confirmed this with a temporary probe test, since removed; the worktree is clean. Export with `export_metadata = false`, unplug, delete, plug back, then run `finish_pending`. The result was `finished=1 dir_exists=true trashed=false status=none`.
- *Required fix:* when the folder holds no `meeting.json` at all, accept the other evidence instead: the index's last line naming that folder is this meeting's, and no live meeting uses the folder. Whenever a pending folder is left alone, tell the user once, with no path; do not clear it silently.
- *Test:* the probe above, asserting that the folder was trashed. Add a variant in which the index's last line for the folder belongs to another meeting, asserting the folder is left alone and the user is told.

**SF-2. Failures that are not about availability become "pending" and are retried every 30 seconds forever, with a warning each time, and the notice gives the wrong reason.**
- Where: `service.rs:722-733`, `deletes.rs:213-218`, `deletes.rs:291-299`.
- `record_deleted` sets `line_pending` on any `mark_in_index` error, including permission denied on `meetings.jsonl` or an unreadable stored line. The user is then told "the meetings folder is not available" when it is available.
- In the retry, a failing Trash returns `Finished::Retry`, which keeps the row pending. Examples: a network or exFAT volume where `trashItemAtURL` is refused, or Trash permission denied. The 30-second loop then calls the Trash again and logs a `warn` about 2,880 times a day for each meeting.
- A normal delete whose Trash fails notifies the user once ("Meeting folder not removed") and stops. The retry should do exactly what a normal delete would have done, as P-15 says.
- *Required fix:*
  - Mark a delete pending only when the meetings folder is unavailable: `!root.is_dir()`, or an `Unavailable` kind of "not found".
  - Show the "not available" notice only in that case.
  - In the retry, treat a Trash failure as a normal delete does: clear the pending status and notify once, with no path or with the same wording as today.
  - Retry a line write that keeps failing at most once per launch, or log it only once.
- *Tests:*
  - `finish_pending` with `trash_fails` clears the status after one pass, and a second pass calls nothing.
  - `record_deleted` with the meetings folder present but `meetings.jsonl` read-only (0o444) is not pending and does not produce the "not available" event.

**SF-3 (owner decision). The launch pass also writes `"deleted": true` lines "owed from earlier versions". That is outside P-15, and P-14 ruled out launch-time index clean-up.**
- Where: `service.rs:833-837` (`finish_pending_deletes(&app, true)`), `store.rs:261-279` (`all`).
- P-14 says: "No launch-time clean-up of index lines for meetings missing from the database". P-15 covers only deletes made while the folder was unavailable.
- What the pass does:
  - It is limited to rows the app itself recorded as deleted (`deleted_at`, `exported_at` and `export_index_line` all set) and skips meetings that exist again. It never trashes anything for them, and it writes only into an index that lists the meeting. So it removes no data, it serves P-14's intent, and running it again is safe.
  - For a long-time user, the first launch appends one line for each meeting deleted earlier while exporting was off, or deleted by v1.0.3 or older without a line, if that meeting is still listed live in the current index.
  - It runs on every launch, forever, for every deleted exported meeting. For each row it reads and parses the whole `meetings.jsonl` (`deletes.rs:102`, `:155`) while holding `EXPORT_LOCK`: about deleted rows × index lines parses per launch. That is fine at today's sizes but grows without limit.
- *Required:* Stuart decides whether to keep the pass, and the answer is recorded in DECISIONS. If kept, read the index once per pass, or stop selecting rows already handled. If not kept, drop `all` and the test `an_older_unwritten_deleted_line_is_written_at_launch`.
- *Test (if kept):* a pass over 50 deleted rows reads the index once.

## Nits

- **N-A. The meetings folder changed while a delete is pending: cleared silently, and the docs over-promise.**
  - The retry looks in the new folder, which has no index line and no folder for the meeting. It returns `Gone`/`NothingToMark`, so `Done` and status `none` (`deletes.rs:183-205`). The old folder and its index line are never touched, and nobody is told.
  - The MCP server follows the new folder, so AI tools do not see the meeting.
  - EXPORT-FORMAT (~line 46) and CHANGELOG (~line 50) say the delete is finished "when the folder is back". Neither document mentions the two cases that are not retried: a folder under an earlier meetings folder, and a meetings folder changed while a delete is pending.
  - *Suggested:* add one sentence to EXPORT-FORMAT.
- **N-B. A path-bearing notification in the unavailable-but-not-retried cases.**
  - `record_deleted` returns `not_trashed = unavailable` for a never-exported meeting whose folder is on the unplugged drive (`service.rs:705-711`), and for a folder under an earlier meetings folder (`:752-753`).
  - `meeting_deleted` then posts the OS notification "…could not be moved to the Trash: <path>". The path contains the meeting title, and macOS keeps it in Notification Center.
  - Before this branch, `move_to_trash` returned `Ok` for these cases, so there was no notice and they were wrongly logged as moved.
  - It is consistent with the existing trash-failure notice, which shows a path; the logs stay path-free. But P-15 asks for a notice with no meeting content when the folder is unavailable. *Owner may decide;* the simplest fix is to drop the path in the unavailable case.
- **N-C. Symlinks are not resolved before the containment check.**
  - `export_dir` is lexical, so `root/2026` as a symlink to a folder elsewhere would let the retry trash a folder outside the meetings folder.
  - This is only possible when that folder's `meeting.json` names the deleted meeting, so it is that meeting's own export. The normal delete behaves the same way.
  - *Suggested:* canonicalize both paths and require `starts_with(canonical root)`.
- **N-D.** `finish_pending` counts a meeting that was imported again as "finished" (`deletes.rs:262-264`), so the launch log over-reports. This is cosmetic.
- **N-E.** The 30-second query `(? OR export_status IN (?, ?))` (`store.rs:270`) cannot use `idx_fork_meeting_meta_export_status`, so SQLite reads the whole table. That is negligible at thousands of rows. Splitting it into two queries would keep the index.
- **N-F (pre-existing, for information).** If the export settings store cannot be opened, `settings::load` falls back to `default_root()` = `~/Documents/Meetings` (`settings.rs:62-67`, `:106-112`) even in Notewright Dev. The retry would then act on the real folder.
  - This is harmless here: a Dev meeting id never appears in a real `meeting.json` or index.
  - It is worth noting under the two-apps rule. A Dev default of `Meetings Dev` would close it.
- **N3 (pre-existing, not required).** The run-after command's stdout and stderr are logged in full. Severity: nit or low. The logs are local, but a user script may echo the meeting title or folder. It needs Stuart's decision, as round 1 said.

## Decisions for Stuart

1. **SF-3:** keep the launch pass that writes "deleted" marks for meetings deleted by earlier versions? It is outside P-15, and P-14 excluded launch-time index clean-up. My recommendation is to keep it, because it removes nothing and only hides already-deleted meetings from AI tools. It needs a recorded decision either way.
2. **N-B:** should the "Meeting folder not removed" notice show the folder path (which includes the meeting title) when the drive is unplugged?

## Gates (run by me, macOS arm64, ffmpeg symlinked first on PATH)

| Check | Result |
|---|---|
| `cargo test -p notewright-mcp-server` | 81 passed + 5 passed, 0 failed |
| `cargo clippy -p notewright-mcp-server --all-targets` | exit 0; 0 code warnings (only the two Cargo "patch/profiles ignored for non-root package" notices) |
| `cargo test --lib` (frontend/src-tauri), run 1 | 848 passed, 0 failed, 5 ignored |
| `cargo test --lib`, run 2 | 848 passed, 0 failed, 5 ignored |
| `cargo clippy --lib` | exit 101 from `audio/capture/backend_config.rs:55` (known baseline); 151 warnings; the only `src/fork` warning is the known `fork/export/service.rs:49` |
| `rustfmt --edition 2021 --check` on the 5 changed `.rs` files | no output, exit 0 |
| `npx tsc --noEmit` | no output, exit 0 |
| `bun test`, one file at a time | 18 files, 119 pass, 0 fail (the `.mjs` Node script has 0 bun tests) |
| `node tests/lib/onboarding-summary-model.test.mjs` | no output, exit 0 |
| `pnpm run build` | exit 0 |

**Trial merge:** `git merge-tree --write-tree release/f10-f13 HEAD` (`8d42b21`) exits 0 with tree `d0bd9b9`: no conflicts. The two branches are 8 commits apart each way.

**Not checked:** I ran nothing in the app or in Notewright Dev; that was not allowed. So the following are untested in a real build:
- the real Trash on an external, network or exFAT volume (this bears on SF-2);
- the toast actually appearing;
- behaviour during a real recording.
