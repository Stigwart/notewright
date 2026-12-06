# F13 review, round 4

VERDICT: PASS (0 blockers, 0 should-fix; 5 new nits, listed at the end)

Reviewer: fresh reviewer, did not write the code. Date: 6 December 2026. Platform: macOS (Darwin 25.6.0), Apple silicon, Python 3.9.6.
Scope: `git diff db6af68..HEAD` on `feature/f13-mcp` (head `e70f0e0`, 4 commits, 16 files, +374/−53): 47bf3c4 (S5), 9360e29 (S6), 006ac0a (P-7), e70f0e0 (N9, N20, N21, N22).
Read first: `CLAUDE.md`, `AGENTS.md`, `docs/fork/DEV-TESTING.md`, `docs/specs/F13.md`, `release-f10-f13:docs/delivery/DECISIONS.md` (D-13, P-7, P-10), `F13-review-3.md`.

Every guard case ran in temporary folders under the session scratch folder with `HOME` pointed at a made-up home; they were deleted afterwards. No real or Dev data folder or meetings folder was opened or listed (only `~/Library`, `~/Library/Application Support` and `~/Documents` were `stat`ed, to see whether they are links: all three are ordinary folders on this Mac). The app, `dev.sh`, `dev-build.sh` and `release.sh` were not run.

## 1. Round-3 findings

| Finding | Status | Evidence |
|---|---|---|
| S5 guard writes through a linked settings file | **Fixed** | `scripts/fork/dev-export-guard.py`. The settings file is checked with `os.stat(..., dir_fd=folder, follow_symlinks=False)` (`:190`); any link (working, broken, self-loop) stops before anything is read or written (`:196-198`). A non-regular file (folder, FIFO) stops (`:204-205`); the read opens `O_RDONLY|O_NOFOLLOW|O_NONBLOCK` relative to the open folder and re-checks the type on the handle (`:206-209`). A new file is made with `O_CREAT|O_EXCL|O_NOFOLLOW` (`:172`); a change goes to a temporary file made the same way, then `os.rename(tmp, name, src_dir_fd=folder, dst_dir_fd=folder)` (`:179`), so a link swapped in for the settings file is replaced as a name, never written through. The temporary file is removed on failure (`:180-185`). The Dev data folder and every folder between home and it are `lstat`ed and must be real folders (`:98-118`); the folder is opened `O_DIRECTORY|O_NOFOLLOW` and compared with `samestat` (`:119-127`). Remaining gaps are nits N24-N26 (section 3). |
| S6 hash trusted for a different staged binary | **Fixed** | `frontend/src-tauri/src/fork/mcp/mod.rs:649-663`: the saved hash counts only when the hash file's time is at or after the staged server's (`hash_written >= staged`); otherwise the time rule decides. `:767-769` reads the hash file's time; an unreadable time means "not trusted". New test `a_hash_saved_before_a_later_restage_is_not_trusted` (`:703-749`) is exactly review 3's sequence (H1 saved at t0, re-stage at `later`, sources back to H1 at `latest` → not current) plus the other four corners. |
| N9 `lib.rs:826` mark | Fixed | `lib.rs:826` now ends `// FORK: F13`. |
| N20 spec note wording | Fixed | `docs/specs/F13.md:76` gives both forms. |
| N21 `O_NONBLOCK` platforms | Fixed | `notewright-mcp/src/paths.rs:168-181`: `compile_error!` on any other Unix, with a plain message. |
| N22 `Meetings Dev` a file or loop | Fixed | `dev-export-guard.py:151-156` stops when `Meetings Dev` exists and is not a folder (file, loop, broken link); four new test cases. |
| N23 traceback on write error | Fixed | `write()` (`:167-187`) catches `OSError` and stops with a plain sentence; the dangling-link case of review 3 now stops earlier at the link check. |

### The 3 lines in each staging script (S6)

`git diff db6af68..HEAD -- scripts/` shows only: in `dev-build.sh` (`:86-87`, `:91`), `dev.sh` (`:33-34`, `:37`) and `release.sh` (`:74-75`, `:79`) a `# FORK` comment, `MCP_HASH="$(… mcp-source-hash.sh …)"` before `cargo build`, and `printf '%s\n' "$MCP_HASH" > …/notewright-mcp.sources-sha256` after the `cp` that stages the server; plus a comment-only change in `mcp-source-hash.sh`. Order is right: the hash is taken before the build and written after the binary is staged, so the hash file is newer than the binary (`cp` without `-p` gives the binary the current time). All three scripts run under `set -euo pipefail`: a failing hash or build stops the script before the hash file is written, so an old hash file stays older than any new binary and is not trusted. `mcp-source-hash.sh` needs only `find`, `sort`, `xargs`, `shasum`, `cut` (all macOS base). The hash file lives in the git-ignored `frontend/src-tauri/binaries/` (`.gitignore:79`), and `release.sh` stages only named files (`:141`), so the release commit and its clean-tree check (`:50`, earlier) are unaffected. `release.sh` was read, not run; nothing else in it changed. `bash -n` passes on all five scripts.

### P-7 command

`mod.rs:126-142`: `claude mcp add --scope user <name> -- '<binary>' --data-dir '<data dir>'`. `--scope user` is an option of `claude mcp add` and sits before the name and the `--`, which is correct. Quoting is `shell_quote` (`:119`): single quotes, with an embedded `'` written as `'\''`. The test `the_claude_code_command_survives_the_shell` runs the line through `/bin/sh` with a home of `/Users/o'brien/Library/Application Support/…` and a binary path holding spaces, `"`, `$HOME` and backticks, and gets back exactly `--scope`, `user`, `notewright-dev`, `--`, the binary, `--data-dir`, the folder. The name is `notewright-dev` for an identifier ending `.dev` and `notewright` otherwise (`:70-76`, test `:367-371`). The card sentence (`ForkMcpSettings.tsx:117`) "Run this once in Terminal; it adds Notewright for you, so it works in every folder." is accurate for user scope. The Claude Desktop snippet is unchanged. The spec (`F13.md:94`), USER-GUIDE (`:96-98`), CHANGELOG and click-through step 8/19 agree. The bun test checks the new sentence and the absence of the old one. I updated click-through step 21 to remove with `--scope user` to match.

## 2. The guard under attack (S5)

The built-in test (`python3 scripts/fork/tests/test_dev_export_guard.py`) ran 60 cases, 60 passed, exit 0. Its snapshot now covers the whole temporary folder, home included, not just home (`:74-76`, `:84-95`), and it checks that a settings link is left as it was. The only loosened assertion is that the stop message may now say "ordinary folder" as the fix (`:96-98`), which matches the new parent-link message; nothing was removed.

Extra cases I ran (temp homes, each compared before/after where it matters):

| Case | Result |
|---|---|
| Settings file a FIFO | stops at once, nothing changed |
| Settings file unreadable (mode 000) | stops, "could not be read" |
| Temporary name pre-planted as a link to a file in the made-up real data folder | stops; the real file is unchanged; the planted link is removed (N25) |
| Temporary name pre-planted as an ordinary file | stops; the planted file is deleted (N25) |
| Home given as `/tmp/…` with the Dev folder in the same form (system link `/tmp → /private/tmp` above home) | passes, file created. System links above home do not trip it: the walk starts at home. |
| Home given as `/tmp/…` and the Dev folder as `/private/tmp/…` | stops ("not inside the home folder"). Not reachable from `dev-build.sh`, which builds both from the same `$HOME` (`:20`). |
| Home itself a link | passes, file created in the right place |
| Trailing slashes, `..` in the Dev folder argument | passes |
| Dev folder argument = the made-up real data folder | **passes and writes there** (N27). Not reachable: `dev-build.sh:20` builds `DEV` from a constant and `:80` compares it with `PROD`. |
| Race: settings file swapped between ordinary file and link to a real-data file, 300 runs | 97 passed, 203 stopped, real file changed 0 times |
| Race: Dev data folder swapped for a link to the real data folder, 200 runs | 46 passed, real folder written 0 times |
| Race: `Application Support` swapped for a link, 200 runs with a free-running swapper | 32 passed, decoy written 0 times |
| Same race made deterministic (swap a parent between the `lstat` walk and the `os.open`, by wrapping `os.open` in-process) | **passes and writes the settings file into the decoy folder** (N24) |

Normal cases: missing file created with the Dev root; missing root filled with other keys kept; correct root passes; wrong root stops (all in the 60). Messages are plain English and name the right remedy (delete the link or `--reset-data` for a linked settings file; `--reset-data` for a wrong root; replace `Meetings Dev` with an ordinary folder), except the parent-link message (N26).

`dev-build.sh`: `set -euo pipefail` (`:14`); the guard runs at `:81` as a plain command, after `--reset-data` has removed and rebuilt the Dev data (`:32-71`) and before the server build (`:88`), the app build (`:95`) and the install (`:103-106`). Exit 1 ends the script. `rm -rf "$DEV"` on a Dev data folder that is a link removes only the link, so `--reset-data` is a working fix for that case.

Normal Mac set-ups: the walk covers only `Library`, `Application Support` and the Dev data folder below home. On this Mac all are ordinary folders. iCloud "Desktop & Documents" keeps `~/Documents` an ordinary folder and the guard never walks `~/Documents` for links anyway (it resolves `Meetings Dev` with `realpath`). The strictness can only bite someone who has deliberately made `~/Library` or `~/Library/Application Support` a link, which is unusual; see N26 for the message in that case.

## 3. New findings

No blockers, no should-fix.

### Nits

- **N24** `dev-export-guard.py:98-127`: race safety covers the settings file and the last folder, not the folders above it. `O_NOFOLLOW` applies only to the last part of a path, and `lstat(dev)` at `:126` follows the same swapped parent as the `open`, so `samestat` agrees. Shown by swapping `Application Support` for a link between the walk and the open: the file was created in the decoy. It needs a process actively renaming `~/Library/Application Support` within milliseconds, and the decoy must hold a real folder named `com.stigwart.notewright.dev`, so it cannot reach the real settings file; the guard's job is accidents. The comment at `:26-29` ("opened once, without following links") and `:125` ("nothing swapped in between") claim more than it does. Fix: open each part with `os.open(part, O_RDONLY|O_DIRECTORY|O_NOFOLLOW, dir_fd=previous)` from home down, or narrow the comment. Test: wrap `os.open` in-process to swap a parent at the open (as above) and expect a stop with nothing created in the decoy.
- **N25** `dev-export-guard.py:169`, `:180-185`: the temporary name is predictable (`export_settings.json.guard-<pid>.tmp`), which is safe because of `O_EXCL|O_NOFOLLOW`, but when the create fails with "exists" the clean-up deletes the entry it did not make. Only inside the Dev data folder, and `unlink` removes a link, not its target. Fix: only unlink after a successful create (set a flag after `os.open`). Test: plant a file at that name for the child's pid, expect a stop and the file still there.
- **N26** `dev-export-guard.py:109-118`: when `~/Library` or `~/Library/Application Support` is a link, the message tells the owner to "remove the link … put an ordinary folder of that name in its place". Done literally, that would cut every app off from its data. Fix: give that advice only when the link is the Dev data folder itself; for a folder above it, say it is a link, that the build will not continue, and to ask for help. Test: a `Library` link case asserting the message does not tell you to remove `…/Library`.
- **N27** `dev-export-guard.py`: given the real data folder as its Dev folder argument, the guard writes there. Only `dev-build.sh:80` (a text comparison) prevents it. Fix: stop when the Dev folder is, or `samefile`s, `<home>/Library/Application Support/com.stigwart.notewright`. Test: run the guard with that folder; expect a stop and nothing created.
- **N28** `dev-export-guard.py:175`: one `os.write`, not a loop. Short writes do not happen for a regular file this small, so this is theory only; a failed new-file write would leave an empty file, which the next run stops on as unreadable.

## 4. Regression sweep

- **Read-only server.** No source change in `notewright-mcp` apart from the `compile_error!` block (`paths.rs:168-181`). Every `fs::write`, `create_dir*`, `remove_*` and `Command::new` in `notewright-mcp/src` is in `#[cfg(test)]` code; the one `OpenOptions` (`paths.rs:190`) opens read-only. No sockets or child processes.
- **Path escape.** `resolve_inside` unchanged; its tests pass.
- **stdout.** No `print!`/`println!` in the server; `eprintln!` carries counts, paths and causes only.
- **Meeting content in logs or errors.** None added.
- **Tests.** None deleted or weakened. Rust: two existing asserts updated to the new command text and the new `hash_written` argument; one test added. Bun: two expectations added. Python: snapshot widened, 18 cases added, one accepted fix phrase added for the new message.
- **`// FORK` markers.** All new lines in upstream files are marked (`dev.sh:32-33`, `release.sh:74`, `dev-build.sh:86`, `lib.rs:825-826`).
- **`backend/`** untouched. No change to any `Cargo.toml`, `Cargo.lock` or `package.json`: no new dependencies.

## 5. Gates

`scripts/fork/setup-worktree.sh /Users/studavis/repos/meeting-recorder` ran first (exit 0; saved hash `b74eabf8…` equals the current hash). The `ffmpeg` link was first on PATH. The app suite ran on its own.

| Gate | Result |
|---|---|
| `cargo test -p notewright-mcp-server` | 80 unit + 5 integration passed, 0 failed |
| `cargo clippy -p notewright-mcp-server --all-targets` (after `touch main.rs`) | 0 lint warnings (only the two existing manifest notices about `patch`/`profiles` in a non-root package) |
| `cargo build --release -p notewright-mcp-server` | built |
| `cargo test --lib` (frontend/src-tauri), 3 runs | 597 passed / 0 failed / 5 ignored; 596 / 1 / 5; 597 / 0 / 5. The one failure is `fork::actions::store::tests::open_actions_stay_fast_with_two_thousand_rows`, the known timing flake fixed on the release branch, not F13. The real-server test passed in all three, with `main.rs` touched after staging, so the S6 rule took the hash path correctly. |
| `cargo clippy --lib` | exit 101 from the known `audio/capture/backend_config.rs:55`; "generated 151 warnings"; the only `src/fork` diagnostic is the known `fork/export/service.rs:43`. Nothing new. |
| `rustfmt --edition 2021 --check` on the 3 Rust files changed | `fork/mcp/mod.rs`, `notewright-mcp/src/paths.rs`: clean. `lib.rs`: 16 hunks, all pre-existing upstream formatting (imports, long lines, comment alignment at lines 765-766); none touches the changed line 826. |
| `npx tsc --noEmit` | no output, exit 0 |
| bun, one file at a time (14 test files under `tests/`) | 64 pass, 0 fail (per file 2, 4, 8, 2, 3, 8, 16, 2, 3, 1, 3, 3, 5, 4) |
| `node tests/lib/onboarding-summary-model.test.mjs` | no output, exit 0 |
| `pnpm run build` | exit 0 |
| `bash -n` on `dev-build.sh`, `dev.sh`, `release.sh`, `mcp-source-hash.sh`, `setup-worktree.sh` | exit 0 |
| `python3 -m py_compile scripts/fork/dev-export-guard.py` | ok |
| `python3 scripts/fork/tests/test_dev_export_guard.py` | 60 cases, 60 passed, 0 failed, exit 0 |
| `git status --porcelain` after all gates | clean apart from this round's two doc files |

## 6. Trial merge into `release/f10-f13`

Run twice, each in a temporary worktree under the session scratch folder (detached, merged with `git merge --no-commit --no-ff feature/f13-mcp`, then aborted and the worktree removed; the release worktree was not touched). The release branch moved during the review: first run on `ac7b22d`, second on the current tip `3a6c7ce`, which now includes the F12 merge (`383515b`) and the release fixes. Merge base `0efad9a`. Both runs gave the same three conflicts, all "both sides added at the same place", resolved by keeping both sides:

| File | Conflict | Resolution |
|---|---|---|
| `frontend/src-tauri/src/lib.rs` (about line 826) | F10, F11 and F12 command registrations vs the two F13 ones | Keep all F10, F11 and F12 lines, then the two F13 lines (both marked `// FORK: F13`). |
| `docs/fork/DECISIONS.md` (about line 176) | F10, F11 and F12 decision sections vs the F13 section | Keep both: F10, F11, F12, then F13. |
| `docs/fork/USER-GUIDE.md` (about line 132) | the release branch's longer Storage & Export row vs F13's old row plus the Integrations row | Take the release branch's Storage row, then add F13's `Integrations / AI tools` row. |

Everything else merged automatically, including `settings/page.tsx`, where F12's card (under Meetings) and F13's Integrations group sit side by side without a duplicate group. With the conflicts resolved and `setup-worktree.sh` run in the trial worktree:

| Release tip | `cargo test --lib` | `npx tsc --noEmit` |
|---|---|---|
| `ac7b22d` | 755 passed, 0 failed, 5 ignored | no output, exit 0 |
| `3a6c7ce` (current) | 810 passed, 0 failed, 5 ignored | no output, exit 0 |

## 7. All still-open nits

N2 (`at` re-emitted as a float), N6 (`~` via `$HOME` only), N11 (a `meeting.json` that cannot be read and has no Markdown files is not counted), N12 (one message for missing and unusable settings), N13 (settings read-then-write race on first launch), N14 (USER-GUIDE line on the macOS Documents prompt, after the click-through), N15 (test client reply matching), N16 (tokio `full`), N24 (parent-folder race in the guard; comment overclaims), N25 (guard clean-up deletes a temporary-name entry it did not make), N26 (parent-link message advises removing `~/Library`), N27 (guard does not itself refuse the real data folder), N28 (single `os.write`).
Closed this round: S5, S6, N9, N20, N21, N22, N23.

## 7a. Click-through

`docs/delivery/clickthrough/F13.md` step 21 now removes the Claude Code entry with `claude mcp remove --scope user notewright-dev`, matching the user-scope add (P-7). Steps 3, 8 and 19 were already updated by the fix round and are accurate.

## 8. Not checked

The Dev app, the Settings card on screen, the signed server inside `Notewright Dev.app`, a real Claude client (including that `--scope user` makes `notewright-dev` appear in another folder: click-through step 19), the macOS Documents prompt, and `dev-build.sh`, `dev.sh` and `release.sh` end to end (read only). The S6 sequence was checked through the unit test and by reading the scripts, not by re-staging binaries with those scripts.
