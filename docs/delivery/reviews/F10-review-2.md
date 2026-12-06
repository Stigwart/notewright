# F10 review, round 2

VERDICT: FAIL (0 blockers, 1 should-fix, 6 nits)

Branch `feature/f10-actions` at `0be86c7`, compared with round 1's `5b6c994` (`git log 5b6c994..HEAD`: 14 commits). Reviewed 6 December 2026 on macOS (arm64) in the worktree `/Users/studavis/repos/meeting-recorder-wt/f10-actions`. The reviewer wrote none of this code. The app was not built or run. No real app data was read.

## 1. Gate results

| Gate | Command | Result |
|---|---|---|
| Rust tests | `cargo test --lib` in `frontend/src-tauri`, temp folder with an `ffmpeg` link first on `PATH` | **640 passed, 0 failed, 5 ignored**, exit 0 (round 1: 625; +15). |
| Rust lint | `cargo clippy --lib` | Exit **101**: 1 error, **151 warnings**, the same as round 1. The error is the known one at `audio/capture/backend_config.rs:55`. Under `src/fork` the only hit is the known `large_enum_variant` at `fork/export/service.rs:43`. **Nothing new.** |
| Rust format | `rustfmt --edition 2021 --check` on the 6 fork `.rs` files changed since `5b6c994` (`actions/{commands,extract,model,service,store}.rs`, `export/document.rs`) | No output, exit 0. No non-fork `.rs` file changed. |
| Types | `npx tsc --noEmit` in `frontend` | No output, exit 0. |
| Frontend tests | `~/.bun/bin/bun test <file>`, one file at a time, 14 files | **14 files pass, 70 tests, 0 fail** (round 1: 68; `fork-actions.test.ts` went from 8 to 10). The `error:` lines in `recording-controls-stop` and `summary-generation` are expected logs from passing tests. |
| Node script | `node tests/lib/onboarding-summary-model.test.mjs` | No output, exit 0. |
| Frontend build | `pnpm run build` | Exit 0; `/actions` is static (5.83 kB). |
| Untouched | `backend/`, `Cargo.toml`/`Cargo.lock`, `package.json`, `pnpm-lock.yaml`, earlier migrations | No changes (`git diff 5b6c994..HEAD --stat`). Only migration change: the new file `20261211000000_fork_actions_source.sql`. |
| Tests weakened | removed assertion lines in the diff | One: `<= 2_000` in `a_long_transcript_is_sent_in_several_calls_and_merged`, replaced by the stricter `system + prompt <= 1_600` (N3). No test was deleted. |
| Leftovers / logs | added `log::`, `console.*`, `println!`, `dbg!`, `TODO` | None added. |

## 2. Round-1 findings

| ID | Status | Evidence |
|---|---|---|
| S1 export with "Update files on edit" off | **Fixed, but goes further than needed: see SF1** | `service.rs:478-487` `export_after`; `:516-523` calls `export::service::export_now(&app, &id, false)` for `Trigger::Summary` and `hooks::meeting_edited` for `Trigger::User`. `export_now` returns at once when export is off (`export/service.rs:183`). A meeting deleted mid-run gives `Outcome::Gone` → no export; one deleted after the run → `export_core` → `gather::load` `None` → `Skipped`, nothing written. Both exports take `EXPORT_LOCK` and gather inside it, so whichever runs second writes current data. |
| S2 end of a run not announced | **Fixed** | `ForkActionsSection.tsx:380` hidden `role="status"` line; effect at `:228-238` announces on `running`, then once on leaving `running` (`wasRunning`). A finished state on page open is not announced. Text from `forkActionsAnnouncement` (`forkActions.ts`), bun-tested. See nit R2-N2. |
| S3 YAML and control characters | **Fixed** | `document.rs:117-147`: `yq` escapes U+007F–U+009F and U+FEFF as `\uXXXX`, U+2028/2029 as `\L`/`\P`, U+FFFE/FFFF as `�`. Against the YAML 1.2 printable set (tab, LF, CR, U+0020–U+007E, U+0085, U+00A0–U+D7FF, U+E000–U+FFFD, U+10000+) nothing raw is left. Ordinary text, quotes, backslashes, emoji and non-Latin text are unchanged (the early return keeps `serde_json`'s output). I parsed every expected output from `every_string_becomes_a_valid_yaml_string` with Ruby Psych: all load, with the right values; raw U+007F and U+0080 are still rejected. `clean()` (`model.rs:136-142`) removes only `char::is_control` (Cc) other than `\t` and `\n`. Accented, CJK and emoji text, U+2028 and NBSP stay. `\r` is removed, so CRLF becomes LF. |
| N1 section hidden after first notes | **Partly fixed** | Reloads on `fork-export` (`ForkActionsSection.tsx:203`). That event only fires when export is on, and for a notes edit also "Update files on edit" on (the default). See R2-N1. |
| N2 focus after delete | **Fixed** | `forkFocusAfterDelete` (bun-tested) plus `focusAfterDelete` in `requestAnimationFrame`. Focus goes to the next row's first control, otherwise the previous row's, otherwise "Add action"/"Add decision". |
| N3 80 % budget in test | **Fixed** | `service.rs` long-transcript test asserts `estimate(system) + estimate(prompt) <= 1_600`. |
| N4 reworded item comes back | **First half fixed (D-12); second half open as agreed** | `extract.rs` `blocking_keys` blocks on current text and `source_text`. Tests: `an_item_i_reworded_does_not_come_back_in_its_original_words`, `…_then_deleted_…`, `a_row_without_a_recorded_source_blocks_by_its_text_only`, service end to end `an_item_i_reworded_is_not_extracted_again_in_its_old_words`. Still open: a notes line `- [x]` that I untick in the app comes back ticked. |
| N5 long checkbox line dropped | **Fixed** | `extract.rs` `fit_task`: cut at a word boundary, "…", at most 500 characters; `source_text` stores the shortened text, so re-extraction matches. Test covers a cut between words, a cut inside a word, one long word, and an exact fit. |
| N6 delete of unknown id | **Fixed (backend)** | `commands.rs` `delete_action`/`delete_decision` return "This action/decision no longer exists."; tested. See R2-N3 for the screen. |
| N7 fixed prompt too large | **Open, as agreed** | Unchanged. |
| N8 `// FORK` markers | **Fixed** | `page-content.tsx:278` `{/* FORK: F10 … */}`. At `:314`, `// FORK: F10` comes after `/>`, so it is in a JS expression and the build accepts it (tsc and build pass). |
| N9 docs | **Fixed** | CHANGELOG, USER-GUIDE ("Extract again" keeps and replaces) and EXPORT-FORMAT (no `summary.md` without a summary). See SF1: EXPORT-FORMAT line 41 is now wrong. |

## 3. New findings

### Should-fix

**SF1. A regenerated summary now updates the files with "Update files on edit" off.** `actions/service.rs:478-487` and `:516-519`: every `Trigger::Summary` run that ends `Done` or `Failed` calls `export_now`, which checks only `settings.enabled`. `hooks::summary_completed` runs on every completed summary, including **Regenerate** (`summary/service.rs:551`). The summary's own export deliberately skips a regenerated summary when the switch is off (`export/service.rs:382`: `had_summary_export && !re_export_on_edit`). The extraction export then rewrites the folder a few seconds later anyway. It writes the regenerated summary, plus any title, notes or transcript edits held back while the switch was off, and "Run after export" runs.
- This contradicts `EXPORT-FORMAT.md:41`: files are updated "Again when … the summary is regenerated … (if 'Update files on edit' is on)". Line 39 now says the opposite for the extraction.
- D-11 asks for an export "the same way the summary completion exports it". The summary completion does not export a regeneration while the switch is off.
- S1 only needed the first summary's files to get their actions.

*Fix:* decide whether to export when the summary completes, not after the run. In `hooks::summary_completed`, before either task is spawned, read whether the meeting already had a summary export (`had_summary_export`) and the switch. Pass a `Trigger::Summary { first: bool }` (or an `ExportAfter` value) into `spawn_run`. Map a regenerated summary with the switch off to no export; `Edited` would do nothing then anyway. Read it before the summary's own export runs, because that export sets `summary_status: generated`. If Stuart would rather a regeneration update the files whatever the switch says, record that as a decision and correct `EXPORT-FORMAT.md:41` and the CHANGELOG instead.
*Test that catches it:* `export_after` (or the new helper) for `Trigger::Summary` with "already had a summary export" and switch off returns `None`. With switch on it returns `Now`, and on a first summary `Now` whatever the switch.

### Nits

- **R2-N1 (N1 remainder).** With export off, or with "Update files on edit" off, nothing emits `fork-export` when I save notes. A meeting with no summary still keeps the section hidden after my first notes until I reopen it. *Fix:* emit a small `fork-notes` changed event from the notes save command, or pass `hasNotes` down from the page. *Test:* a component test with a stand-in listener: a notes event makes the section appear.
- **R2-N2 (S2 follow-ups).** (a) If a run is already going when the page opens, "Finding actions and decisions…" is announced on open (the region mounts empty, then the effect fills it). That is defensible because a run really is going, but it is the only announcement on open. (b) When the section first appears at the same moment the run starts (first summary), the region is inserted with its text already set, and some screen readers skip that. (c) "Found 3 actions…" counts every item listed, including ones I added before. That is wording only. *Fix if wanted:* announce only on a change seen after mount, and say "Done: 3 actions and 1 decision listed." *Test:* the helper's strings in bun; mounting needs the click-through.
- **R2-N3 (N6 screen side).** When delete returns "This action no longer exists.", the toast shows it but the stale row stays on screen (`ForkActionsSection.tsx` catch blocks do not reload). *Fix:* `void load()` in the delete catch blocks.
- **R2-N4 (D-11 tests are thin).** `a_summary_triggered_run_updates_the_files_with_update_on_edit_off` calls `export_core` directly, and `export_core` never reads `re_export_on_edit`, so the "switch off" part proves nothing. The real wiring (`spawn_run` → `export_now`) has no test because it needs an `AppHandle`. *Fix:* factor the post-run step into a function taking the pool, the settings and a "first summary" flag, and test that (this also covers SF1).
- **R2-N5 (D-11 side effect).** When the export destination fails, a summary-triggered run now gives a second "Meeting export failed" notification a few seconds after the first. "Meetings folder unavailable" is already rate-limited; "failed" is not. Acceptable under D-11; tell Stuart, or suppress a repeat failure for the same meeting within a minute.
- **R2-N6 (D-12 migration, for the orchestrator).** The migration is additive and safe. It is two `ALTER TABLE … ADD COLUMN source_text TEXT` (nullable, no default) and two backfill `UPDATE`s, sqlx runs it once in a transaction, and it sorts after all three batch-1 fork migrations (`…08_fork_actions`, `…09_fork_quick_actions`, `…10_fork_upcoming`). No earlier migration was edited. `source_text` is not in `ACTION_COLUMNS`/`DECISION_COLUMNS`, so it never reaches `Action`/`Decision`, the UI JSON or the export (asserted in `the_extracted_text_is_kept_through_edits_deletes_and_restores`). Two points: (a) rows with `edited = 1` before the migration get `NULL`, so their original wording can still come back once. This only affects Dev data, because F10 is unreleased. (b) Once Notewright Dev has run a build of this branch, its database is at `20261211000000`. A Dev build of `release/f10-f13`, F11 or F13 made before F10 is merged will then refuse the Dev data and needs `scripts/fork/dev-build.sh --reset-data`.

## 4. Other checks (no finding)

- **Double export / run-after twice.** After a summary, "Run after export" runs twice: with the summary, then with the actions. It runs also when the run failed or found nothing (for example no transcript and no notes). D-11 accepts this and EXPORT-FORMAT/CHANGELOG say so. The TR-5 wait for a pending final transcript still applies (`export/service.rs:197`).
- **Busy.** A summary-triggered request that finds a run I started already going is dropped (`Busy` → no export). The running one exports as an edit, so with the switch off its result does not reach the files. Rare (I would have to click Extract just before the summary finishes); no change asked.
- **Privacy.** No log line was added in this round. New error strings are fixed English sentences ("This action no longer exists."). Nothing in them comes from meeting content.
- **Locks.** `edit_lock` is still held only around database work; the new test `an_action_i_change_during_an_extraction_is_kept` covers an edit during a run. It holds the model with a `Notify` gate and checks the edited row keeps its id, text and `edited` flag.
- **`// FORK` markers.** The only upstream file changed is `page-content.tsx` (two lines, both marked). `ForkActionRow.tsx`, `ForkActionsSection.tsx` and `forkActions.ts` are fork files.

## 5. Only a Dev-app click-through can verify

Appended to `docs/delivery/clickthrough/F10.md` as section 10: the screen-reader announcement (VoiceOver) at the end of a run; focus after Delete; the section appearing when the first notes are saved; the files after a first summary, and after a regenerated summary, with "Update files on edit" off (SF1); "Run after export" running twice; and Dev data after this branch's migration.
