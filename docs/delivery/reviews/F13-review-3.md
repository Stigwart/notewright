# F13 review, round 3

VERDICT: FAIL (0 blockers, 2 should-fix, nits listed at the end)

Reviewer: fresh reviewer, did not write the code. Date: 6 December 2026. Platform: macOS (Darwin 25.6.0), Apple silicon, Python 3.9.6.
Scope: `git diff 1b443da..HEAD` on `feature/f13-mcp` (head `f6a910b`, 5 commits, 11 files, +713/−65): S3, S4, N17, N18, N19. Plus one pass over the whole F13 diff against `release/f10-f13` (merge base `0efad9a`, 39 files).
Read first: `CLAUDE.md`, `AGENTS.md`, `docs/fork/DEV-TESTING.md`, `docs/specs/architecture-f10-f13.md`, `docs/specs/F13.md`, `release-f10-f13:docs/delivery/DECISIONS.md` (D-3, D-10, D-13), `F13-review-1.md`, `F13-review-1-response.md`, `F13-review-2.md`.

Every guard attack ran in temporary folders with `HOME` pointed at a made-up home; those folders were deleted afterwards. No real or Dev data folder or meetings folder was opened or listed. `dev-build.sh` was not run.

## 1. Gates

`scripts/fork/setup-worktree.sh /Users/studavis/repos/meeting-recorder` ran first (exit 0, server staged, hash `ee77482…` saved). The `ffmpeg` link was first on PATH. The app suite ran on its own.

| Gate | Result |
|---|---|
| `cargo test -p notewright-mcp-server` | 80 unit passed, 5 integration passed, 0 failed (round 2: 76 + 5) |
| `cargo clippy -p notewright-mcp-server --all-targets` (after `touch main.rs` so it re-linted) | 0 lint warnings (only the two existing cargo manifest notices about `patch`/`profiles` in a non-root package) |
| `cargo build --release -p notewright-mcp-server` | built |
| `cargo test --lib` (frontend/src-tauri), 5 runs | 596 passed, 0 failed, 5 ignored, each run (3.4–4.2 s). `a_hanging_server_times_out_and_is_killed` and `the_real_server_passes_the_test_run_on_a_made_up_folder` passed in all 5. `open_actions_stay_fast_with_two_thousand_rows` is not on this branch. |
| (first 5 runs, discarded) | each failed only `the_real_server_passes_…` at `fork/mcp/mod.rs:682` with the "run setup-worktree.sh again" message. Cause: my own `touch notewright-mcp/src/lib.rs` had created an empty, untracked `lib.rs`, which changes the source hash. The N19 check was right to fail. After deleting it, the hash was back to `ee77482…`, and with `main.rs` touched after staging (so the time fallback alone would have failed) the check passed: that confirms N19 works. |
| `cargo clippy --lib` | exit 101 from the known `audio/capture/backend_config.rs:55`; "generated 151 warnings"; the only diagnostic under `src/fork` is the known `fork/export/service.rs:43`. Nothing new. |
| `rustfmt --edition 2021 --check` on the 4 Rust files changed since 1b443da | no output, exit 0 |
| `npx tsc --noEmit` | no output, exit 0 |
| bun, one file at a time (14 test files under `tests/`) | 64 pass, 0 fail (per file: 2, 4, 8, 2, 3, 8, 16, 2, 3, 1, 3, 3, 5, 4) |
| `node tests/lib/onboarding-summary-model.test.mjs` | no output, exit 0 |
| `pnpm run build` | exit 0 |
| `bash -n` on `dev-build.sh`, `setup-worktree.sh`, `mcp-source-hash.sh` | exit 0 |
| `python3 -m py_compile scripts/fork/dev-export-guard.py` | ok |
| `python3 scripts/fork/tests/test_dev_export_guard.py` | 42 cases, 42 passed, 0 failed, exit 0 |
| `git status --porcelain` after all gates | clean apart from this round's two doc files |

## 2. Round-2 findings

| Finding | Status | Evidence |
|---|---|---|
| S3 guard bypass by symlink / folder inside the real one | **Fixed** for every path attack (section 3). A new, separate hole: S5 below. | `dev-export-guard.py:68-77` resolves with `realpath`; `:58-65` rejects the real folder, anything inside it, anything that holds it, by text (case-folded) and by `samefile`; `:90-95` stops when `Meetings Dev` itself leads into the real folder. |
| S4 hanging-server test flake | **Fixed** | `fork/mcp/mod.rs:553-591` (test at `:554`). The pid comes from `child.id()`, not a file the shell writes. `run_spawned` (`:310-320`) calls `child.kill().await`, which in tokio kills and reaps, so `kill -0` cannot see a zombie. The `sleep 30.<pid><nanos>` marker exists only after `exec`; if the kill lands earlier, the shell dies and no sleep starts, so `pgrep` finds nothing either way. No race left. 5/5 full-suite passes. Production change: `run_test` now calls the private `run_test_with_pid` → `run_spawned`. Same spawn, same `kill_on_drop(true)`, same kill on every path, same messages. The pid is not exposed outside the module. Behaviour unchanged. |
| N17 panicked meeting reporting | **Fixed** | `store.rs:887-913`, `:1019`, `:1038`; `tools.rs:185-199`. The note is a count only ("1 meeting could not be read." / "N meetings could not be read."); stderr gives a count only; `get_meeting` gives "That meeting could not be read.". The failure is remembered by index entry, file list and size+mtime stamps (`:888`). Any change to the files, a different root (`:851`), removal from the index (`:855`) or a server restart clears it, so a repaired meeting cannot stay hidden. Tests `a_meeting_that_cannot_be_read_is_counted_not_hidden` (store) and `lists_and_searches_say_how_many_meetings_could_not_be_read` (tools) drive it through a `#[cfg(test)]` trigger (`store.rs:703-706`) that is not in release code. |
| N18 open without `O_NONBLOCK` | **Fixed** | `paths.rs:163-185`. The constants are correct (macOS `0x0004`, Linux `0o4000`). On macOS and Linux, `O_NONBLOCK` has no effect on regular-file reads (no EAGAIN), so `read_to_end` behaves as before. A FIFO now opens at once and is refused by the type check on the handle. Sockets fail to open, and devices were already refused before the open. Test `opening_a_fifo_never_waits_for_a_writer` (10 s limit) also reads a regular file in full. Nit N21 below. |
| N19 mtime staleness check | **Fixed, with a new hole (S6)** | `scripts/fork/mcp-source-hash.sh` is deterministic: the same hash from the repo root, from `/tmp`, and with an absolute or `..` path to the crate. It covers file names (relative) and contents under `LC_ALL=C` sorting. In a copy of the crate: touching every file kept the hash; a one-line edit changed it; a rename changed it. |
| N2, N6, N9, N11–N16 | Open | unchanged nits |

## 3. The D-13 guard under attack

Besides the 42 built-in cases, I ran 52 more against `dev-export-guard.py` in temp homes:

| Attack | Result |
|---|---|
| Nested symlinks `Meetings Dev/a → Documents/b → Meetings` | stops |
| Symlink loop inside Dev (self, two-link), `Meetings Dev` a self-loop, real `Meetings` a self-loop | passes. Harmless: nothing can be written through a loop. |
| `~/Documents` a symlink elsewhere: root `~/…/Meetings Dev` or its resolved form | passes. Root `~/Documents/Meetings` or its resolved form: stops. |
| `HOME` a symlink: root via link | passes. Real folder via resolved path: stops. Settings missing: created. |
| NFC/NFD: "Meetings Dev" is ASCII, so it has no variants. An accented home in the other normal form | stops for both Dev and real (a false alarm, safe; APFS keeps names as given) |
| Trailing space or dot (`Meetings Dev `, `Meetings Dev.`, `Meetings `) | stops. `Meetings/.` stops. `Meetings Dev/.` passes (correct). |
| `Meetings Dev` is a file (root set or settings missing) | passes. Harmless: export into it fails; nit N22. |
| Very long path (30 × 200-character parts, one 5,000-character part) under Dev | passes. The same under the real folder stops. |
| Embedded newline under Dev | passes (it is a legal name). `Meetings\n` stops. Embedded NUL: stops with the plain message. |
| Settings unreadable (mode 000) or a directory | stops: "could not be read …" |
| No `~/Documents` at all: root Dev / root real / settings missing | passes / stops / created |
| Real `Meetings` a symlink into `Meetings Dev/sub` | stops ("The Dev meetings folder … leads to …") |
| `~/DOCUMENTS/Meetings Dev/../Meetings` | stops |
| **Settings file is a dangling symlink into the real data folder** | **passes and creates the file at the link's target, in the real data folder** (S5) |
| **Settings file is a symlink to a real-data file with no `root`** | **passes and writes `root: …/Meetings Dev` into that real file** (S5) |
| Settings symlink to a real file whose root is the real folder | stops, nothing written |
| Settings symlink, dangling, target folder missing | Python traceback, exit 1 (stops, but not plain English; nit N23) |

Other checks:
- **Reads of the real folder.** Only `realpath` (lstat/readlink) and `samefile` (stat). No listing, no open.
- **Exit codes stop the build.** `dev-build.sh:14` has `set -euo pipefail`, and `:81` runs the guard as a plain command, so exit 1 ends the script. It runs at `:81`, before the server build (`:86`), the app build (`:92`) and the install (`:100-103`). It runs on every build. With `--reset-data`, the Dev folders are deleted (`:32-35`), recreated (`:37-71`) and then checked.
- **Messages.** Plain English. Each names the Dev folder and the right fix: `--reset-data` for a wrong root, or "replace … with an ordinary, empty folder" when `Meetings Dev` is a link, which `--reset-data` would not fix.
- **DEV-TESTING.md (line 43).** Accurate for every path case above. It does not mention that the settings file is written through a symlink (S5), and it should say so once S5 is fixed (or the fix makes the sentence true as it stands).

## 4. Regression sweep (whole F13 diff against `release/f10-f13`)

- **Path escape.** No change to `resolve_inside` since round 2. The round-1/2 escapes stay covered by the existing tests, which pass.
- **Read-only.** Every `fs::write`, `create_dir`, `remove_*` and `Command::new` in `notewright-mcp/src` is inside `#[cfg(test)]` modules (`paths.rs:238+`, `store.rs:1060+`, `tools.rs:535+`). No sockets or network. No child processes in the server. The new `open_regular` opens read-only.
- **stdout.** No `println!`/`print!` in the server; diagnostics go to `eprintln!`, counts and paths only.
- **No meeting content in logs or errors.** The new texts are counts and fixed sentences.
- **Tests.** None deleted or weakened: the only removed test lines are the pid-file mechanics of the S4 test, which now checks more (`kill -0` and `pgrep`). Six tests added.
- **`// FORK` markers.** All upstream files touched by F13 are marked (`Cargo.toml`, `lib.rs:825`, `fork/mod.rs`, `settings/page.tsx`, `dev.sh`, `release.sh`, `dev-build.sh`), except `lib.rs:826` (N9) and `tauri.conf.json` (JSON cannot hold a comment).
- **`backend/`** untouched. `Cargo.toml`, `Cargo.lock`, `notewright-mcp/Cargo.toml` and `frontend/src` are unchanged since round 2: no new dependencies.
- **Claude Code command (decision F13-4, with the owner).** `claude_code_command` is not in this round's diff. The card text is unchanged.
- **F10/F11 interplay.** In the trial merge, `fork/export/settings.rs` (F13's `settings_in_use`) merged cleanly with F10/F11's new export toggles and compiled. The merged lib suite passed 743/0. The MCP server does not serve F11's `outputs/*.md`; that is outside the F13 spec, not a fault.

## 5. New findings

### Should-fix

**S5. The guard writes through a symlinked Dev settings file, including into the real data folder** (`scripts/fork/dev-export-guard.py:99-104`, `:103`, `:117-119`).
`write()` uses `open(path, "w")`, which follows a link. `os.path.exists` is False for a dangling link, so the "file missing" branch then creates the link's target. Seen in temp homes: a Dev `export_settings.json` linked to `<real data>/export_settings.json` caused two failures. When that file did not exist, the guard created it there. When it existed without a `root`, the guard rewrote it with `root = …/Meetings Dev`. Either way the real app's settings were changed, which "Writes only <Dev data folder>/export_settings.json" (`:18`) and D-13 rule out. It needs a link planted in the Dev data folder (`dev-build.sh` copies with plain `cp`, which makes regular files), so the risk is low. But this guard is the protection for the real data, and the fix is small.
Required fix: before reading or writing, if `os.path.islink(path)` (or the path is not a regular file when it exists), stop with a plain message ("… is a link; run `--reset-data`"). Write via `os.open(path, O_WRONLY|O_CREAT|O_TRUNC|O_NOFOLLOW, 0o644)`.
Test (add to `test_dev_export_guard.py`): (a) settings as a dangling link to `<home>/Library/Application Support/com.stigwart.notewright/export_settings.json` must stop, and the target must not exist afterwards; (b) a link to a real-data file `{"settings":{}}` must stop, and that file must be byte-identical afterwards. The current `snapshot` helper skips only the Dev settings path, so it would catch both cases.

**S6. The source-hash check can pass for a binary built from other sources** (`frontend/src-tauri/src/fork/mcp/mod.rs:628-640`).
`staged_is_current` trusts a matching saved hash whatever was staged afterwards. Only `setup-worktree.sh:55` writes the hash. `dev-build.sh:88`, `dev.sh:34` and `release.sh:76` re-stage the binary and leave the old hash. Sequence: setup saves hash H1 for sources S1. Sources change to S2, and `dev-build.sh` stages a binary built from S2 (the check passes through the time fallback, which is correct). Sources then return to S1 (a branch switch or revert). Now saved = current = H1, so the check says "current", but the staged binary is the S2 build. Before N19, the mtime-only check failed correctly here, because the checkout makes the sources newer than the binary. Effect: the app's real-server test may silently check the wrong server, which is the N10 problem coming back.
Required fix (test code only): trust the saved hash only when the hash file is at least as new as the staged binary (`mtime(sources-sha256) >= mtime(staged)`); otherwise use the time rule. Or have the other three scripts delete `notewright-mcp.sources-sha256` when they stage.
Test: extend `a_touched_source_with_the_same_content_is_still_current` with a hash-file time argument: saved = current, hash file older than the staged binary, sources older than the staged binary → current; hash file older than staged and sources newer than staged → not current.

### Nits (new)

- **N20** `docs/specs/F13.md:76` gives the note as `"N meeting(s) could not be read."`; the code says "1 meeting …" / "N meetings …" (`tools.rs:185-191`). Align the spec text.
- **N21** `paths.rs:164-167`: `O_NONBLOCK` is defined only for macOS, iOS, FreeBSD and Linux, so another Unix fails to compile. That is fine for this macOS-only app; a `compile_error!` or a comment would make it deliberate.
- **N22** `dev-export-guard.py`: a `Meetings Dev` that is a file, or a loop, passes. Nothing can be exported there, so it is harmless, but the build could stop with "`~/Documents/Meetings Dev` is not a folder".
- **N23** `dev-export-guard.py:99-101`: an `OSError` while writing (for example a missing target folder) ends in a Python traceback rather than a STOPPED sentence. It still stops the build. Wrap the write in `try/except OSError: stop(...)`. S5's fix covers the link case.

## 6. All still-open nits (rounds 1–3)

N2 (`at` re-emitted as a float), N6 (`~` via `$HOME` only), N9 (`lib.rs:826` mark), N11 (a `meeting.json` that cannot be read and has no Markdown files is not counted; N17 counts only panics), N12 (one message for missing and unusable settings), N13 (settings read-then-write race on first launch), N14 (USER-GUIDE line on the macOS Documents prompt, after the click-through), N15 (test client reply matching), N16 (tokio `full`), N20 (spec note wording), N21 (`O_NONBLOCK` platforms), N22 (`Meetings Dev` as a file or loop passes), N23 (traceback on write error). N17, N18 and N19 are closed (N19 replaced by S6).

## 7. Trial merge into `release/f10-f13`

Run in a temporary worktree (created under the session scratch folder, merged with `--no-commit`, then aborted and removed), and again with `git merge-tree` against the current tip `db4cd25`. Three conflicts, all "both sides added at the same place". Resolve each by keeping both sides:

| File | Conflict | Resolution |
|---|---|---|
| `frontend/src-tauri/src/lib.rs` (about line 826) | F10/F11 command registrations vs the two F13 ones | Keep all of the F10 and F11 lines, then `fork::mcp::commands::fork_mcp_info, // FORK: F13` and `fork_mcp_test` (adding `// FORK: F13` to the second closes N9). With that done, the merged tree compiled (`cargo check --lib --tests`) and `cargo test --lib` passed 743, failed 0, ignored 5. |
| `docs/fork/DECISIONS.md` (about line 176) | the F10 and F11 decision sections vs the F13 section | Keep both: F10, F11, then F13. |
| `docs/fork/USER-GUIDE.md` (about line 111) | the release branch's longer Storage & Export row (now lists quick-action outputs) vs F13's old row plus the new Integrations row | Take the release branch's Storage row, then add F13's `Integrations / AI tools` row. |

Everything else merged automatically (`docs/delivery/DECISIONS.md`, `PROGRESS.md`, `CHANGELOG.md`, `SPEC.md`, `docs/specs/F13.md`, `fork/export/settings.rs`, `fork/mod.rs`, `settings/page.tsx`).

## 8. Click-through

`docs/delivery/clickthrough/F13.md` step 3 is updated. It describes the new guard and its two stop messages, removes the stale "does not yet resolve symlinks" note, and adds a check that Dev's `export_settings.json` is an ordinary file, not a link (S5), before the existing resolved-path check.

## 9. Not checked

The Dev app, the Settings card, the signed binary inside `Notewright Dev.app`, a real Claude client, the macOS Documents prompt, and `dev-build.sh` end to end (only the guard, run on its own). The guard is a build-time check only: it cannot stop someone choosing the real folder in Dev's Storage & Export between builds (outside D-13's scope). The S6 sequence was worked through from the code, not reproduced, because reproducing it means re-staging binaries through `dev-build.sh`.
