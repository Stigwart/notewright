# F13 review, round 2

VERDICT: FAIL (0 blockers, 2 should-fix, nits listed at the end)

Reviewer: fresh reviewer, did not write the code. Date: 6 December 2026. Platform: macOS (Darwin 25.6.0), Apple silicon.
Scope: `git diff 2261c79..HEAD` on `feature/f13-mcp` (10 commits, 12 files, +971/−149): B1, S1, S2/D-13, N1, N3, N4, N5, N7, N8, N10.
Read first: `CLAUDE.md`, `AGENTS.md`, `docs/fork/DEV-TESTING.md`, `docs/specs/architecture-f10-f13.md`, `docs/specs/F13.md`, `release-f10-f13:docs/delivery/DECISIONS.md` (D-3, D-10, D-13), `F13-review-1.md`, `F13-review-1-response.md`.

Every attack ran against fixtures under the session scratch folder (deleted afterwards). No real or Dev data folder or meetings folder was opened or listed. `dev-build.sh` was not run; its new check was extracted and run on its own with `HOME` pointed at a temp folder.

## 1. Gates

`scripts/fork/setup-worktree.sh /Users/studavis/repos/meeting-recorder` ran first (staged `notewright-mcp-aarch64-apple-darwin`). `ffmpeg` link first on PATH.

| Gate | Result |
|---|---|
| `cargo test -p notewright-mcp-server` | 76 unit passed, 5 integration (`tests/stdio.rs`) passed, 0 failed (round 1: 65 + 4) |
| `cargo clippy -p notewright-mcp-server --all-targets` | 0 warnings |
| `cargo build --release -p notewright-mcp-server` | built |
| Performance (`--release search_is_fast_on_a_thousand_meetings`) | first 330 ms, repeat 17.9 ms (limits 3 s / 300 ms): pass |
| `cargo test --lib` (frontend/src-tauri), 3 runs after re-staging | 595 passed, 0 failed, 5 ignored, each run |
| `cargo test --lib`, 3 earlier runs | each failed `the_real_server_passes_the_test_run_on_a_made_up_folder` (the new N10 staleness check; I had run `touch notewright-mcp/src/main.rs` for clippy after staging, see N19), and run 3 also failed `a_hanging_server_times_out_and_is_killed` at `fork/mcp/mod.rs:551` (S4) |
| `cargo clippy --lib` | exit 101 from the known `audio/capture/backend_config.rs:55` deny lint; "generated 151 warnings"; the only diagnostic under `src/fork` is the known `fork/export/service.rs:43`. Nothing new. |
| `rustfmt --edition 2021 --check` on the 9 Rust files changed since 2261c79 | no output, exit 0 |
| `npx tsc --noEmit` | no output, exit 0 |
| bun, one file at a time | 14 files with tests, 64 pass, 0 fail (unchanged from round 1) |
| `node tests/lib/onboarding-summary-model.test.mjs` | no output, exit 0 |
| `pnpm run build` | exit 0 |
| `bash -n scripts/fork/dev-build.sh` | exit 0 |
| `git status --porcelain` after all gates | clean |

## 2. Round-1 findings

| Finding | Status | Evidence |
|---|---|---|
| B1 panic in `strip_note_times` | **Fixed** | `store.rs:512-541` cuts only with `strip_suffix`/`rsplit_once`; `Person::from_display` (`store.rs:165-187`) likewise. My own audit of all non-test code (grep for `[..`, `..]`, `unwrap(`, `expect(`, `as usize`, `split_at`, `chars().nth`, subtraction): remaining slices `store.rs:470` (offsets from `split_inclusive`, safe), `search.rs:141` (fixed array), `tools.rs:133`, `:290` (after range checks). Snippet code (`search.rs:227-265`) uses `saturating_*` only. Over stdio with the release binary: the round-1 line `PRIVATE-NOTE-TEXT agreed price é1234567]`, `x 🙂123456]`, `abcdefgh]`, `]`, ` [`, ` é]` in notes; 🙂 × 300 title; emoji organiser, attendee names, action task, decision; 450-segment transcript with emoji speaker; summary with `é`×199 then `🙂needle` (match on the snippet edge); paging (page 3 of 3 returned, page 4 a plain error). 16 stdout lines, all JSON-RPC; stderr had only two count lines; no panic. Note text `hello [12:34:56]` still loses its time. |
| S1 cache thrash | **Fixed** | `Store::keep` (`store.rs:902-924`) never evicts an entry used in the current pass. The test `above_the_limit_a_repeat_pass_rereads_only_the_excess` (`store.rs:1899`) counts real misses (`reads` is incremented only on the read path, `store.rs:867`) and checks passes 2–4 read exactly 7 and the cache stays at 2,000. Size is bounded: inserts happen only when below the cap, for an id already present, or after one removal. Staleness: a hit needs equal index entry, files and size+mtime stamps (`store.rs:858`); a changed file re-reads and overwrites; a failed re-read removes the entry (`store.rs:873`). |
| S2 Dev export folder | **Mostly fixed; residual S3** | `dev-build.sh:73-114` (see section 3). |
| N1 empty actions | **Fixed** | `store.rs:444-451`. Over stdio `{"bad":1}` and `{"task":""}` were dropped; `open_actions` 1 and `list_actions` total 1 agree. |
| N2 `at` as float | Open | `"at":3.0` seen over stdio. |
| N3 FIFO/non-regular | **Fixed, small residual (N18)** | `resolve_inside` requires a regular file (`paths.rs:197-205`); `read_limited` checks before and after open (`paths.rs:145-163`). Over stdio: FIFO as `meeting.json` and `summary.md`, a Unix socket, symlinks to `/dev/zero` and `/dev/random` all answered at once ("No meeting with that id."); the two device links counted as outside the folder. Test `fifos_named_in_the_index_are_skipped_without_waiting` (`store.rs:1738`). |
| N4 memory | **Fixed** | Caps 32 MB/64 MB/1 MB (`store.rs:32-39`, `paths.rs:131`), enforced while reading (`take(max+1)`). A 33 MB `meeting.json`: `get_meeting` gave "That meeting's files are too large to read (the limit is 32 MB per file)."; stderr "skipped 1 meeting(s) whose files are larger than 32 MB". Snippets stream (`search.rs:227`); `streaming_snippets_agree_with_the_previous_algorithm` keeps the old algorithm as a reference. |
| N5 override in release | **Fixed** | `override_for_build` (`fork/mcp/mod.rs:82-84`), called with `cfg!(debug_assertions)` (`commands.rs:20-23`); test `the_override_is_honoured_in_debug_builds_only`. Notewright Dev is built with `pnpm tauri build --debug` (`dev-build.sh:125`), so the override still works in Dev and in dev mode, and is off in releases. That is the intended split; nothing sets `NOTEWRIGHT_MCP` for the installed Dev app, so it does not matter there. |
| N6 `~` via `$HOME` | Open | |
| N7 `one_line` twice | **Fixed** | single definition `store.rs:315` |
| N8 spec record | **Fixed** | `docs/specs/F13.md:31` |
| N9 `lib.rs:826` mark | Open | |
| N10 stale staged server | **Fixed, with nit N19** | `assert_staged_server_is_current` (`fork/mcp/mod.rs:584-603`); seen failing with its plain message, then passing after re-staging. |
| N11–N16 | Open | as listed in round 1 |

Path-escape protections from round 1 re-run over stdio: `../outside/…`, the absolute path, a folder symlink out of the root, `good/../../outside/…`, `/etc/passwd`: all rejected; the marker text never reached stdout.

## 3. D-13 check in `dev-build.sh`

Read in full, not run. Extracted the `EXPORT_GUARD` Python and ran it with `HOME` and the Dev folder in a temp folder:

| Dev `root` | Result |
|---|---|
| `~/Documents/Meetings Dev`, with trailing `/`, or absolute | passes |
| `~/Documents/Meetings Dev/../Meetings` | stops |
| `~/Documents/Meetings`, `~/documents/meetings` | stops |
| `~/Documents/meetings dev` | stops (safe false alarm) |
| `""`, `"Meetings Dev"` (relative), `5` | stops |
| `null`, key missing | filled with the Dev folder, other keys kept |
| file missing | created with root and `run_after_enabled: false` |
| `[]`, not JSON | stops with a plain message |
| **`~/Documents/LinkMeetings Dev` (symlink to the real folder)** | **passes** |
| **`~/Documents/Meetings/Meetings Dev` (inside the real folder)** | **passes** |

(a) It writes only `$DEV/export_settings.json`; the real data folder is only read (copy, `sqlite3 .backup`), as before. (b) Yes, every build, after the create block. (c) Yes, plain message naming `--reset-data`. (d) Not fully: see S3. (e) `--reset-data` deletes only Dev folders, then the create block runs and the guard re-checks; correct by reading. `bash -n` passes. DEV-TESTING.md says "If they point anywhere else, such as the real `~/Documents/Meetings`, the build stops", which overstates (d).

## 4. Other checks

- **Panic guard.** `catch_unwind` wraps only `load_meeting` (`store.rs:869-871`), which touches a local `Reader` and the entry; no lock is held inside and no `Store` field changes inside, so nothing is left half-updated. The release profile does not set `panic = "abort"`, so unwinding works. After a panic the cache entry is removed and counts are unaffected. The hook (`main.rs:66-68`) prints only `internal error at <file>:<line>` (test `a_panic_is_reported_by_place_only`). Weakness: N17.
- **Read-only.** No write, create, rename, delete, `Command`, socket or network call in non-test code (grep; all hits are under `#[cfg(test)]`). stdout only carries rmcp output.
- **No content in logs or errors.** New messages carry counts, sizes and the folder path only.
- **Tests.** No test deleted or weakened: the only removed lines in test code are imports. Twelve tests added in the server, one in the app.
- **Scope.** No change to `backend/`, `Cargo.toml`, `Cargo.lock`, `notewright-mcp/Cargo.toml` or `frontend/src` since 2261c79: no new dependencies. Upstream files untouched in this round (fork files only, plus the script marked `# FORK: D-13`).
- **Claude Code command (decision F13-4, still with the owner).** Unchanged since round 1 (`fork/mcp/mod.rs:122-133` not in the diff). The card shows, for Dev:
  `claude mcp add notewright-dev -- '/Applications/Notewright Dev.app/Contents/MacOS/notewright-mcp' --data-dir '/Users/<you>/Library/Application Support/com.stigwart.notewright.dev'`
  and for the real app `claude mcp add notewright -- '<app>/Contents/MacOS/notewright-mcp' --data-dir '<data folder>'`.

## 5. New findings

### Should-fix

**S3. The D-13 check can be passed by a symlink or a folder inside the real meetings folder** (`scripts/fork/dev-build.sh:109-110`).
It accepts any absolute path with a component containing "Meetings Dev" after `normpath`, which does not resolve symlinks. `~/Documents/Meetings/Meetings Dev` (a folder someone could pick in Dev's Storage & Export) and a "… Meetings Dev" symlink to `~/Documents/Meetings` both pass, so Dev would export into, and the Dev MCP server would serve, the real meetings folder. That is the outcome D-13 exists to prevent.
Fix: compare resolved paths. Pass only when `os.path.realpath(full)` equals `os.path.realpath(meetings)` or is inside it, and stop when it equals or is inside `os.path.realpath(os.path.expanduser("~/Documents/Meetings"))`. Correct the DEV-TESTING sentence to match.
Test: the extracted-guard run above with a symlink `"X Meetings Dev" -> Meetings` and `Meetings/Meetings Dev` must both stop, and the four passing forms must still pass.

**S4. `a_hanging_server_times_out_and_is_killed` flakes** (`frontend/src-tauri/src/fork/mcp/mod.rs:535-558`).
Seen: 1 failure in 6 full `cargo test --lib` runs, at `mod.rs:551` (`read_to_string(&pid_file).unwrap()`), the same failure the builder reported. Cause: the 500 ms timeout can end, and kill the fake server, before its shell has written the pid file under load. A flaky gate will block or be ignored.
Smallest correct fix (not made): stop depending on the shell writing a file in time. Either give this test a longer timeout (about 3 s, with the elapsed bound raised to match) so the shell starts well before the kill, or, race-free, have the check find the process by something it carries from the start: for example `exec sleep 30.<unique number>` and, after the kill, assert `pgrep -f "sleep 30.<unique>"` finds nothing.
Test: the test passing 20 runs out of 20 with `cargo test --lib` running in parallel with another build.

### Nits (new)

- **N17** `store.rs:872-878`: a meeting whose load panics becomes `Absent`: it vanishes from lists without a count, `get_meeting` says "No meeting with that id." though it is in the index, and it is re-read (and the hook line printed) on every call. Count it in `report_skipped` ("skipped N meeting(s) that could not be read") and give `get` a distinct message. No test drives the guard; a `#[cfg(test)]` trigger would let one.
- **N18** `paths.rs:145-152`: type check, then `File::open` without `O_NONBLOCK`. A regular file swapped for a FIFO in that gap blocks the server. Needs write access to the folder, so low risk. Open with `OpenOptionsExt::custom_flags(O_NONBLOCK)`; the check after open already catches the swap.
- **N19** `fork/mcp/mod.rs:584-603`: the staleness check compares modification times, so `touch` (the clippy re-check step in round 1) or a branch switch fails the app suite until `setup-worktree.sh` is run again. The message says exactly that, so this is acceptable; mention it in DEV-TESTING §4a beside the `setup-worktree.sh` line.

## 6. All still-open nits

N2 (`at` as float), N6 (`~` via `$HOME` only), N9 (`lib.rs:826` mark), N11 (unreadable meetings not counted), N12 (one message for missing and unusable settings), N13 (settings read-then-write race), N14 (USER-GUIDE Documents prompt, after the click-through), N15 (test client reply matching), N16 (tokio `full`), N17 (panicked meeting reporting), N18 (open without `O_NONBLOCK`), N19 (mtime staleness check).

## 7. Not checked

The Dev app, the Settings card, the signed binary inside `Notewright Dev.app`, a real Claude client, the macOS Documents prompt, and `dev-build.sh` end to end (only its check, extracted). Click-through step 3 is updated to match the new script and to catch S3 until it is fixed.
