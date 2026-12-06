# Final cross-feature review: F10 to F13

Branch `release/f10-f13`, code head `4dd4a2f`, 6 December 2026, macOS (Apple silicon).
Written by the lead (Fable). The code reading was delegated to Opus agents, as the budget rule requires; this file draws the conclusions from their reports and from the gate runs.

## Verdict

**Ready for Stuart's own testing in Notewright Dev. Not yet ready to release.**

- 0 blockers and 0 should-fix items are open on the merged branch.
- Release is held by two things that only Stuart can do or allow: a real recording in Notewright Dev (DEV-TESTING §4e) and the on-screen click-through that is still unfinished (F10 from step 11, all of F11, F12 and F13).

## What was reviewed

| Pass | File | Result |
|---|---|---|
| Per-feature reviews | `foundations-review-1/2`, `F10-review-1/2/3`, `F11-review-1/2`, `F12-review-1/2`, `F13-review-1/2/3/4` | each ended PASS |
| Direct fixes on release | `release-fixes-review-1.md` | PASS, one decision raised (P-13) |
| Cross-feature reading of the whole diff (101 files) | `final-review-reading.md` | 0 blockers, 1 should-fix (SF-1), 9 nits |
| Fixes from that reading, plus P-14, P-15, P-16 | `final-fixes-review-1/2/3.md` | round 3 PASS: 0 blockers, 0 should-fix, 4 nits |

## Cross-feature seams

All seven seams checked in the reading pass hold (evidence with file and line in `final-review-reading.md` §3):

1. Export files → MCP server reader: field for field compatible; deleted items never leave the app.
2. F12 pages use F10's actions, ticks and counts through the same queries and the same events.
3. F11 "Replace summary" is an edit, not a new summary: no second extraction, no second export.
4. Shared `fork::llm`: no global state; cancelling one feature's call cannot cancel another's.
5. Events and commands: 33 new commands, each registered once; every frontend call has a registered command; every listener is cleaned up.
6. Settings page: each feature's card sits under the right tab.
7. Migrations: five new, all additive, none edited. A backup is written before the first upgrade.

Every blocker and should-fix that an earlier review marked fixed is still fixed on the merged tree (reading §4).

## What the final review changed

- **SF-1 (P-13):** hand-added actions moved on "Extract again" in meetings with no checkbox lines. Fixed (`6868bd0`), with tests for the common case.
- **Hook tests:** the summary-completion wiring for F10 and F11 is now tested without the app (`a051796`).
- **Logs:** a failed move to the Trash no longer logs a path that contains a meeting title (`be29955`).
- **P-14:** a deleted meeting is always marked deleted in `meetings.jsonl`, so AI tools stop listing it (`81d6e84`).
- **P-15:** a delete made while the meetings folder is unavailable is finished when the folder is back, with one notice (`eaa266d`, then `c8fd62c`, `84acf7e`, `6686c2d`, `d2863b1`, `7fdf3c9`).
- **P-16:** the launch pass that marks meetings deleted in older versions is kept and made cheap (`f9e46f4`).
- **Docs:** N-F1 to N-F4, N-F6, N-F7 and the P-9 known issue (`b1deee4`, `0aedf25`, `6f7e7b5`).

The delete retry got the hardest look, because it moves folders to the Trash. Round 3 tried the root itself, `..`, symlinks, a reused folder, two meetings sharing a folder, a re-imported meeting, a live meeting and concurrent index writes. None trashed or marked the wrong thing.

## Gates on `4dd4a2f` (run by the merge agent after the merge)

| Check | Result |
|---|---|
| App Rust tests (`cargo test --lib`), run twice | 864 passed, 0 failed, 5 ignored, both times |
| App clippy | unchanged baseline: exit 101 from upstream `audio/capture/backend_config.rs:55`, 151 warnings, one known fork warning (`fork/export/service.rs:49`); none added |
| MCP server tests | 81 + 5 passed |
| MCP server clippy | 0 code warnings |
| `npx tsc --noEmit` | clean |
| bun tests, one file at a time | 18 files, 119 passed, 0 failed |
| `node tests/lib/onboarding-summary-model.test.mjs` | exit 0 |
| `pnpm run build` | exit 0 |
| Dev export guard tests | 61 of 61 |

ESLint is not a gate in this repo. No test, lint rule or type check was weakened.

## Not verified

- **A real recording in Notewright Dev.** Every meeting used so far was made up. The end-of-recording sequence, where the first extraction starts, has not run. Required before release.
- **On-screen click-through:** F10 steps 1 to 10 were seen on screen; the rest was not (screen access timed out or was interrupted four times). Database, file and log checks were done instead (`docs/delivery/clickthrough/*results.md`).
- **Real calendar** in Dev (needs a Dev sign-in), **Open in Mail**, **Claude Code / Claude Desktop** against the Dev server.
- **A larger model** for extraction: the Dev app's small local model returned no actions for the test meetings.
- **The real Trash** on external, network or exFAT drives; unplugging a drive during a delete.
- **Upgrade from v1.0.3:** read from code only, never run on a copy of a v1.0.3 database.
- **`scripts/release.sh`** has never run with its new MCP server step.

## Known issues carried into the release

None blocks. Full lists are in the review files; the ones a user could notice:

**Deletes and the index (final-fixes review 3)**
1. One safety check compares folder paths as written. It only matters with a hand-made link inside the meetings folder and "Metadata (JSON)" off.
2. If the database write that ends a delete fails, its notice repeats.
3. The docs say an unwritable index is "not retried"; the launch pass does retry it at each launch.
4. The "meetings folder changed" notice can give the wrong reason when the index was removed.
5. A pending delete is not retried if the meetings-folder setting changed, or the folder is under an earlier folder. The user is told once (documented).
6. The "folder not removed" notice shows the folder path, with the title, on screen (not in logs).

**F10 actions**
7. P-9: a box ticked in the notes and unticked in the app is ticked again by the next extraction (deferred by decision; documented).
8. A model's owner or due date is not applied to a notes line that is already ticked.
9. Near a small model's limit, extraction can fail as "too long" even with a short transcript.
10. D-11 (accepted): "Run after export" runs twice after a summary.

**F11 quick actions**
11. Replace summary does not re-extract actions, and updates files only with "Update files on edit" on (documented).
12. After Stop, a click on another action does nothing until the run has stopped.

**F12 upcoming**
13. With a personal Gmail account, every other Gmail user counts as "internal".
14. "Met before" also shows for title-only matches.
15. No Undo after ticking an action on the prep and person pages (Open actions has one).

**F13 MCP server and scripts**
16. Actions reach AI tools only when "Metadata (JSON)" is ticked (documented).
17. `release.sh` builds the MCP server after it has rewritten the three version files. If that build fails, the files stay changed until restored with `git checkout`. Suggested follow-up: build first.

**Pre-existing, found in passing**
18. If the Dev app's settings store fails to load, it falls back to the real `~/Documents/Meetings`. Worth its own fix.
19. "Run after export" command output is logged in full.

**Upgrade**
20. Once this build has opened a database, v1.0.3 cannot open it. A backup is written first. The release must include F9 (its migration is part of the set).

## Before release

1. Stuart: one real recording in Notewright Dev, start to summary, and check actions appear.
2. Finish the on-screen click-through (`docs/delivery/clickthrough/F10.md` from step 11, `F11.md`, `F12.md`, `F13.md`).
3. Stuart's explicit yes to push `release/f10-f13` and open a pull request into `main`.
