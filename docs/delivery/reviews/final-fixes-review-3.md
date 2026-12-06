# Review: final-review fixes, round 3

**Verdict: PASS** (0 blockers, 0 should-fix, 4 nits).

Scope: `git diff f508216..HEAD` on `fix/final-review` (head `6f7e7b5`): `c8fd62c` (SF-1), `84acf7e` (SF-2), `f9e46f4` (SF-3 / P-16), `6686c2d` (N-A), `d2863b1` (N-C), `7fdf3c9` (N-D) and `6f7e7b5` (docs). I read these with all of `fork/export/deletes.rs`, plus the delete, lock and loop code in `service.rs`, `writer.rs`, `store.rs` and the `delete_pending` branch of `ForkStartupNotices.tsx`. I did not run the app or the Dev build, and I read no real data.

## Round-2 findings: fixed, with tests that would fail without the fix

| Finding | Fix (file:line) | Test that fails on the old code |
|---|---|---|
| SF-1: "Export metadata" off | `writer::folder_owner` (`writer.rs:175-202`) returns `NoMetadata`, `This` or `Other`. `may_trash` (`deletes.rs:192-224`) accepts `NoMetadata` only when the index's last line for the folder is this meeting's. | `a_pending_delete_with_no_meeting_json_trashes_the_folder_the_index_names`. The old `folder_belongs_to` gate left the folder and returned `Done`. Its two variants (another meeting's line; no line for the folder) assert the folder is left and one notice is given. |
| SF-2: only an unavailable folder stays pending | `MarkError::{Unavailable, Failed}` (`deletes.rs:95-115`). `record_deleted` makes a delete pending only on `Unavailable` (`service.rs:760-774`); `Failed` calls `end_delete` and sets `index_failed`. `finish_folder` treats a Trash refusal as `TrashFailed`, which ends the delete (`deletes.rs:268-280`). `Finished::Retry` is gone. | `a_trash_refusal_on_retry_is_told_once_and_ends_the_delete`, `a_read_only_index_on_retry_…`, `an_unreadable_stored_index_line_on_retry_…`, `a_read_only_index_at_delete_is_told_and_not_pending` and `a_launch_pass_line_that_fails_is_not_made_pending`. The old code kept each of these pending. |
| SF-3 / P-16: cheap launch pass | `finish_all` reads the index once (`deletes.rs:302`) and writes every owed line in one append (`deletes.rs:356-372`). | `the_launch_pass_reads_the_index_once_for_any_number_of_deleted_meetings` (50 rows give 1 read, and the 30-second pass gives 0). The old code read the index at least once per row. |
| N-A: the meetings folder changed | A pending row whose current index does not list it gets `Notice::FolderChanged`, `elsewhere` set and no folder work (`deletes.rs:329-341`). | `a_meetings_folder_change_while_a_delete_is_pending_is_told_once_and_ends_it`. The old code ended the delete silently. |
| N-C: symlinks | `resolves_inside` canonicalizes both paths and rejects the root itself (`deletes.rs:228-233`). It is checked first in `may_trash`. | `a_pending_folder_that_resolves_outside_the_meetings_folder_is_never_trashed`. The old code called the Trash, which the `trash_must_not_run` stub fails on. |
| N-D: re-imported meeting counted | `Ok(()) if pending.exists_again => {}` (`deletes.rs:568`) | The re-import test now asserts `finished == 0` and one `LEFT_BACK` notice. |

## Safety: attempts to break it

The code matches the stated rule. `export_dir` → `resolves_inside` → `folder_owner != Other` → not live → (`This`, with the index's last line for the folder, if any, this meeting's) or (`NoMetadata` with that line present and this meeting's). This meeting's own `deleted` lines are ignored, which only makes the check stricter. I tried each sequence below, and none trashes or marks the wrong thing.

- **Root, `..`, absolute or empty path.** `export_dir` accepts only `Component::Normal` parts with at least one component. `rel` comes from the app's own `export_index_line` in the database, not from the editable index. `resolves_inside` rejects a resolved path equal to the root, and a link at `root/X` pointing to the root or outside it.
- **Symlinked meeting folder (`root/A` → `root/B`).** `folder_owner` reads B's `meeting.json`, so B is `Other` when metadata is on. In any case `trash` moves the link itself, not B (the trash crate canonicalizes only the parent, as round 2 confirmed). See nit 1 for a parent-component link.
- **Folder reused after the delete.** An export that runs between the drive coming back and the retry cannot choose the pending folder. `choose_base_name` (`writer.rs:138-153`) uses an existing folder only when it is the meeting's previous folder or its `meeting.json` names the meeting; otherwise it adds ` (2)`. Both paths hold `EXPORT_LOCK`, and `finish_pending` re-reads the rows and the live folders under the lock (`deletes.rs:499-514`).
- **Two pending meetings sharing a folder.** The index's last line for the folder decides, and only the later writer passes. Lines appended in the same pass are not in `lines`, so one meeting's new deleted line cannot vouch for another.
- **Re-imported meeting.** `meeting_exists` is checked under the lock. A pending row gets `LEFT_BACK` with no line and no Trash. A launch-pass row is skipped (`deletes.rs:520-536`). An import's own export needs `EXPORT_LOCK`, so its live line always lands after any deleted line.
- **Marking a live meeting.** Deleted lines are built only for rows whose meeting is not in `meetings`. They are added only to an index whose last line for that id is not already deleted (`deletes.rs:329-355`), and never to an index that does not exist (`create(false)`).
- **Corrupting `meetings.jsonl`.** Every writer holds `EXPORT_LOCK`: `export_core` (`service.rs:91`, append at `:114`), `meeting_deleted` (`:640`) and `finish_pending` (`deletes.rs:499`, the guard lives across `spawn_blocking`). The append is `O_APPEND` with one `write_all`. The lock is never re-entered. `finish_pending_deletes` is called only from `export_now` after `export_core` has returned, and from the `start` loop, and no caller of `export_now` holds `EXPORT_LOCK`. A partial write on a full disk is a pre-existing risk and is not new here.
- **No silent end, no endless retry, no repeated notice.** The only path to `RootUnavailable` is `!root.is_dir()` (`deletes.rs:299, 304, 360`, `folder_state`, and `:271`). Every other path ends with `end_delete` and any notices, which are told once. Launch-pass rows never notify. Silent ends happen only when the work is really done (the folder is already gone, or the line was written) or the meeting is back. A notice can repeat only when `end_delete` itself fails (nit 2).

## P-16, privacy and hygiene

- **P-16.** The pass runs one `deleted_exported` query before touching any file (`deletes.rs:481-488`). It then checks the root once in `spawn_blocking` and takes the lock only after that. It reads the index once per pass. `all = true` is passed only on the first loop iteration (`service.rs:905`); the 30-second loop and `export_now` pass `false`. All file work runs in `spawn_blocking` on the async runtime.
- **Privacy.** Every log line names only the meeting id with a fixed reason or an `io::ErrorKind`. The value stored in `export_error` is a `Notice::kind()` string: a fixed `LEFT_*` constant, `trash_failure` text or an error kind. None contains a path or a title. On-screen notices carry the path (N-B, already known).
- **Hygiene.**
  - No test was deleted. The changed assertions moved from `usize` to `Report.finished` and became stronger (the notices are now asserted too).
  - Only `safe_to_trash` and `finish_one` were removed, and both were replaced.
  - No migration, no dependency change and nothing in `backend/`. All changed files are fork-owned.

## Blockers

None.

## Should-fix

None.

## Nits

1. **The live-meeting check compares lexical paths, but the Trash follows a link in a parent folder.**
   - Where: `deletes.rs:208-210` compares `root.join(d) == dir`; `deletes.rs:268` trashes the lexical `dir`.
   - Why it matters: suppose a user puts a symlink inside the meetings folder, for example `root/2026` → `root/2025`. A pending folder `2026/X` then resolves to `2025/X`. If that is a live meeting's folder with "Export metadata" off (no `meeting.json` to object), the live check misses it, and the index's last line for `2026/X` says it is the deleted meeting's. This needs a hand-made link, so it is very unlikely.
   - Suggested fix: canonicalize `dir`, `root.join(d)` and each `folder_path` before comparing, and pass the canonical `dir` to `trash`.
2. **A notice repeats if recording the end of the delete fails.**
   - Where: `deletes.rs:564-576`. `report.notices.extend(notices)` runs even when `end_delete` returns `Err`. The row stays pending, so the next 30-second pass tells the user again.
   - Why it matters: this happens only while database writes are failing.
   - Suggested fix: extend the notices only on `Ok`.
3. **"Not retried" in the docs is not quite true for an index that cannot be written.**
   - Where: `EXPORT-FORMAT.md:47`, `CHANGELOG.md:50` ("does not keep retrying") and `USER-GUIDE.md:155`.
   - Why it matters:
     - After `end_delete`, the row is still a deleted, exported row, so the P-16 launch pass tries the line again at every launch. It does so silently, with one log line per pass (`deletes.rs:343-379`). That behaviour is good, but the docs say otherwise.
     - Likewise, if the user switches back to the earlier meetings folder after a `FolderChanged` ending, the launch pass writes the deleted line there. EXPORT-FORMAT:49 says "nothing in the earlier folder is touched". No folder is trashed, so this is true for folders but not for the index.
   - Suggested fix: one clause, such as "it is tried once more, silently, at each launch (P-16)".
4. **The "folder changed" notice can give the wrong reason.**
   - Where: `deletes.rs:329-341`, `service.rs` `retry_notice` `FolderChanged`.
   - Why it matters: the same ending also happens when the meetings folder did not change but its `meetings.jsonl` was removed or the folder was re-created empty. One way that happens: the user deleted the meetings folder, and the next export re-created it through `ensure_destination`. The notice then says the folder "was changed after the delete". Nothing is trashed, so this is harmless.
   - Suggested fix: reword it to "its files were not found in the meetings folder (it may have been changed or emptied)".

## Gates (run by me, macOS arm64, ffmpeg symlinked first on PATH)

| Check | Result |
|---|---|
| `cargo test --lib` (frontend/src-tauri) | 864 passed, 0 failed, 5 ignored |
| `cargo clippy --lib` | exits with code 101 at `audio/capture/backend_config.rs:55` (the known baseline); 151 warnings; the only `src/fork` warning is the known `fork/export/service.rs:49`. No warnings were added. |
| `rustfmt --edition 2021 --check` on `deletes.rs`, `service.rs`, `store.rs`, `writer.rs` | no output, exit 0 |
| `npx tsc --noEmit` (frontend) | no output, exit 0 |

## What I could not check

- I ran nothing in the app or in Notewright Dev, which this review was not allowed to do. So these are untested in a real build:
  - the real Trash on a network or exFAT volume;
  - the OS notifications actually appearing;
  - behaviour across a real unplug and replug.
- I did not run `bun test` or `pnpm run build`. The diff has no frontend change.
- I did not use a probe test this round. The safety conclusions come from reading the code and from the branch's own tests.
