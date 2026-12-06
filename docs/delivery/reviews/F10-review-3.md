# F10 review, round 3

VERDICT: PASS (0 blockers, 0 should-fix, 6 new nits)

Branch `feature/f10-actions` at `525a78b`. Scope: `9792e97..HEAD` (4 commits: `fa567d6` SF1, `827c2a6` R2-N3, `2dbe2fe` R2-N2, `525a78b` R2-N5), plus one pass over the whole F10 diff against `release/f10-f13`. Reviewed 6 December 2026 on macOS (arm64) in `/Users/studavis/repos/meeting-recorder-wt/f10-actions`. The reviewer wrote none of this code. The app was not built or run. No real app data was read.

## 1. Gate results

| Gate | Command | Result |
|---|---|---|
| Rust tests | `cargo test --lib` in `frontend/src-tauri`, temp folder with an `ffmpeg` link first on `PATH` | **643 passed, 0 failed, 5 ignored**, exit 0 (round 2: 640; +3). |
| Rust lint | `cargo clippy --lib` | Exit **101**: 1 error, **151 warnings**, the known baseline. The error is the known one at `audio/capture/backend_config.rs:55`. Under `src/fork` the only hit is the known `large_enum_variant` at `fork/export/service.rs:48`. **Nothing new.** |
| Rust format | `rustfmt --edition 2021 --check` on the 3 fork `.rs` files changed since `9792e97` (`actions/service.rs`, `export/hooks.rs`, `export/service.rs`) | No output, exit 0. |
| Types | `npx tsc --noEmit` in `frontend` | No output, exit 0. |
| Frontend tests | `~/.bun/bin/bun test <file>`, one file at a time, 14 files | **14 files pass, 71 tests, 0 fail**. `fork-actions-section.test.tsx` 5, `fork-actions.test.ts` 11. |
| Node script | `node tests/lib/onboarding-summary-model.test.mjs` | No output, exit 0. |
| Frontend build | `pnpm run build` | Exit 0; `/actions` static, 5.85 kB. |
| Untouched | `backend/`, `Cargo.toml`/`Cargo.lock`, `package.json`, `pnpm-lock.yaml`, earlier migrations | No changes against `release/f10-f13`. Only migration change: the new `20261211000000_fork_actions_source.sql`. |
| Tests weakened | removed `assert`/`expect(` lines in files modified (not added) by F10 against `release/f10-f13` | **None.** Within the branch, `fork-actions.test.ts` (a file F10 adds) changed four expected strings from "Found …" to "Done: … listed." to match the R2-N2 wording. Same cases, same strictness. In `actions/service.rs` tests, `Trigger::Summary` became `Trigger::Summary { exports: true }`, and `exports: false` assertions were added. |
| Leftovers / logs | added `log::`, `console.*`, `println!`, `dbg!` since `9792e97` | None added. |

## 2. Round-2 findings

| ID | Status | Evidence |
|---|---|---|
| SF1 regenerated summary exported with "Update files on edit" off | **Fixed** | One rule in one function: `export/service.rs:429-436` `summary_completion_exports` returns `!had_summary_export(..) \|\| re_export_on_edit`. `export/service.rs:408-424` `summary_completed` reads the switch, decides once, calls `then(.., exports)` (which spawns the extraction with `Trigger::Summary { exports }`), and only then runs its own `export_now` when `exports` is true. The decision is a `bool` copied into the run, so the summary's own export (which writes `summary_status: generated`) cannot change it afterwards, and the two exports share no other state. `actions/service.rs:481-491` `export_after`: `Summary{exports:true}` → `Now` (`export_now`, ignores the switch), `Summary{exports:false}` → nothing, `User` → `Edited` (`meeting_edited`, debounced, honours the switch). First summary with the switch off: `had_summary_export` is false, so `exports` = true and the run exports `Now`: the original S1 still holds. Tests: `a_regenerated_summary_with_update_on_edit_off_does_not_update_the_files` (first summary true for both switch values; after an export, false with the switch off and true with it on) and `after_a_regeneration_with_update_on_edit_off_the_run_exports_nothing`, which drives the new `run_and_export` (the code `spawn_run` now calls) end to end: the first summary's run writes the actions, the regenerated run writes nothing, and a run I start asks for `Edited`. The only call site is `summary/service.rs:551` → `hooks::summary_completed`. Rare races remain: R3-N3 and R3-N4. |
| R2-N1 section hidden after first notes with export / "Update files on edit" off | **Open** (not in scope of this round) | No `fork-notes` event or `hasNotes` prop was added. |
| R2-N2 announcement on open, region inserted with text, wording | **Fixed** | `forkActionsAnnouncementOnChange` (`forkActions.ts:246-255`): nothing for the state the page opened in (`before === null`) or for hand edits. It speaks only when a run starts or ends. The effect (`ForkActionsSection.tsx:231-236`) waits for the first loaded `view`. The `role="status"` paragraph is now rendered also while the section is hidden (`:239-244`), as child 0 of the same fragment in both branches, so React keeps the same DOM node and the first "Finding…" is heard. Wording is now "Done: N actions and M decisions listed." Bun tests cover the helper and 3 component cases (open during run, open when finished, region present before the section). |
| R2-N3 stale row after "no longer exists" | **Fixed** | `ForkActionsSection.tsx:326-330` and `:359-363`: `void load()` in both delete catch blocks. One reload per failure; nothing on success. Component tests check the toast, that the row goes, and exactly two `fork_actions_get` calls. A load that resolves after unmount is ignored by React 18. A load that resolves after a switch to another meeting is R3-N2 (an existing pattern). |
| R2-N4 D-11 tests thin | **Fixed (mostly)** | The post-run step is now `run_and_export` (generic over the export closure) and is tested with a recording closure. The decision function is tested against a real pool. Still untested: the two thin closures in `spawn_run` and `hooks::summary_completed`, because they need an `AppHandle`. Acceptable. |
| R2-N5 second "Meeting export failed" | **Fixed** | `export/service.rs:180-194` `failed_notice_due`, used at `:250-267` only when not `quiet`. The key is the meeting id and the value is (exact message, time). A different meeting or a different message is always told, and so is the same one after 60 s. The suppressed failure still goes to `log::error!` (`:251`), still sets the stored status to failed (`export_core`, `:152`), and still emits the `fork-export` event with `status: "failed"` (`:268-273`), so the UI and logs keep it. Memory: entries older than 60 s are dropped on every failure, so the map holds at most the meetings that failed in the last minute (plus stale ones until the next failure). Message text is in memory only, never logged by this code. Quiet (backfill) failures do not enter the map (`!quiet && due()` short-circuits). Test `the_same_failure_is_notified_once_a_minute_per_meeting`. See R3-N1. |
| R2-N6 migration / Dev data | **Unchanged, for information** | See consolidated list. |

## 3. New findings

### Blockers

None.

### Should-fix

None.

### Nits

- **R3-N1. A success does not clear the remembered failure.** `export/service.rs:211-229` (Exported branch) leaves `LAST_FAILED_NOTICE` alone. If an export fails ("Disk full."), I free space, the next export succeeds, and a third export fails again with the same text within 60 s, the third failure gets no notification. Rare, and the status and log still record it. *Fix:* remove the meeting's entry on `Outcome::Exported`. *Test:* `failed_notice_due` after a "forget" call for the meeting returns true within the minute.
- **R3-N2. A late `load()` from the previous meeting can overwrite the view.** `ForkActionsSection.tsx:186-194` has no guard for the meeting it was started for. The new catch-block reloads (`:329`, `:362`) add two more callers, after the event-driven ones that already existed. If I switch meetings while one is in flight and it resolves after the new meeting's load, the old meeting's list shows under the new one until the next event. Tauri calls take milliseconds, so this is unlikely. *Fix:* keep the current `meetingId` in a ref and drop results for another id. *Test:* component test with a delayed `fork_actions_get` for m1, rerender with m2, resolve m1 last, and expect m2's items.
- **R3-N3. Overlapping runs.** (a) If the first summary's extraction is still running when a regenerated summary completes with the switch off, the regenerated run is dropped as `Busy` (`actions/service.rs:150-157`). The first run's `Now` export then writes the folder from the database as it is now, which already holds the regenerated summary. (b) The reverse case was noted in round 2: if a run I started is going when the first summary completes, that summary's run is `Busy`, and with the switch off its actions do not reach the files. Both need a click within seconds of a summary finishing. *Fix if wanted:* when a `Summary{exports:true}` request finds a run going, remember the meeting and do the `Now` export after that run. *Test:* service test with a gated model: a `User` run in progress, then a `Summary{exports:true}` request, and expect one `Now` after the first run ends.
- **R3-N4. Read window for the decision.** `summary_completion_exports` reads the stored export record after `summary_completed` is spawned. If another export path writes the meeting with the new summary between the summary row being saved and that read (the 30-second folder watcher delivering a queue, or a backfill), a first summary looks regenerated. With the switch off, its actions would then not reach the files. The window is one task spawn plus one settings read. Nothing to do unless it is seen. *Fix if wanted:* pass "first summary" from `summary/service.rs` (whether a summary existed before this generation) instead of inferring it from the export record.
- **R3-N5. Decision and spec text out of date (for the orchestrator).** `release-f10-f13/docs/delivery/DECISIONS.md` D-11 still says the meeting is exported "unconditionally". The code now exports only when the summary completion did. `docs/specs/F10.md:47` still says "on success `hooks::meeting_edited`". The user-facing docs are right: CHANGELOG, USER-GUIDE §Actions, EXPORT-FORMAT lines 39 and 41 all match the code.
- **R3-N6. Click-through step 44 relies on step 43 having turned the switch back on.** After SF1, "Run after export" runs twice after **Regenerate** only with "Update files on edit" on. With it off, it runs zero times. Step 44 should say so (added as step 49 below).

## 4. Overall pass over F10 (no new finding beyond the above)

- **Privacy.** Every `log::` call in `fork/actions` logs only meeting ids, counts, statuses or `sqlx` errors (`commands.rs:60` `logged`). No transcript, notes, task or title text is logged. The new notice map stores the export error message in memory only.
- **`// FORK` markers.** Upstream files changed by F10: `lib.rs` (start call and the command block, marked at its first line), `page-content.tsx` (all edits marked), `ForkMeetingsHome.tsx` (fork file). `hooks.rs` lost its `// FORK: F10` trailing comment, but it is a fork file (`src/fork/export/`), so no marker is required.
- **`backend/`** untouched. No earlier migration edited.
- **Docs vs code.** CHANGELOG: first summary always, regenerated only with the switch on, run-after twice, and once-a-minute failure notice. USER-GUIDE: the same. EXPORT-FORMAT line 39: the same, plus "A regenerated summary with 'Update files on edit' off updates neither". All of this matches `summary_completion_exports` and `export_after`.

## 5. Consolidated open nits, rounds 1–3 (for the known-issues list)

1. **R1-N4 (second half).** A notes line `- [x]` that I untick in the app comes back ticked on the next extraction.
2. **R1-N7.** The fixed part of the extraction prompt is large for small local models (agreed open).
3. **R2-N1.** With export off, or "Update files on edit" off, the section does not appear after my first notes until the meeting is reopened.
4. **R2-N6.** Rows edited before migration `20261211000000` have `source_text` NULL, so their original wording can come back once (Dev data only). After a Dev build of this branch, a Dev build of a branch without the migration needs `scripts/fork/dev-build.sh --reset-data`.
5. **R2 "Busy" / R3-N3.** Overlapping runs around a summary completion can drop or widen one export (see R3-N3).
6. **R3-N1.** A successful export does not reset the once-a-minute failure notice.
7. **R3-N2.** A late load from the previous meeting can show its list under the next one.
8. **R3-N4.** Small read window in which a first summary can look regenerated.
9. **R3-N5.** D-11 wording ("unconditionally") and `F10.md:47` out of date.
10. **R3-N6.** Click-through step 44 assumes the switch is on.
11. **Accepted behaviour (D-11), to tell Stuart.** "Run after export" runs twice after a summary that updates the files, also when the extraction failed or found nothing.

## 6. Only a Dev-app click-through can verify

Appended to `docs/delivery/clickthrough/F10.md` as section 11:

- the stale row going away after "no longer exists";
- a single "Meeting export failed" notification when both exports fail;
- the first "Finding…" being spoken when the section first appears with the first summary;
- the run-after count with the switch on and off.
