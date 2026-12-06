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

## Addendum, 7 December 2026: faults found by Stuart's real recording

Code head is now `5107350`. Stuart ran the checklist in Notewright Dev, including a real solo recording, and reported it passing with two faults. The investigation (`speaker-label-investigation.md`) proved the cause of both and found a third. All three are older than F10 to F13 (F8 and F3; present in v1.0.3). Stuart decided to fix all three in this release (P-17, P-18, P-19).

| Fault | Cause | Fix |
|---|---|---|
| His own speech labelled "Them" after a long unbroken stretch | The final-transcript pass counted microphone pieces, a later step split pieces over 25 s again, and the extra pieces were labelled as the other side | Each piece carries its own label; safety net: no speech on the computer's sound means every line is his (P-17) |
| "Them" written as a person's name in the summary and an action | Models were sent lines marked "Them:" with nothing saying it is a label | Models are sent "Other speaker"; all prompts say a label is never a name; an owner of "Them" is stored as no owner. Screen, exports and stored data unchanged (P-18) |
| Meeting renamed back to "ddmmyy hh:mm Recording" minutes after the summary titled it | A late calendar retry applied its title over the newer one | A retry renames only while the title is still the automatic one, judged by its shape (P-19) |

Reviews: `speaker-fixes-review-1.md` (FAIL on one should-fix: time-zone change), `speaker-fixes-review-2.md` (PASS: 0 blockers, 0 should-fix, 5 nits). The reviewers confirmed the moved 25-second split cuts the audio exactly as the upstream loop did.

Gates on `5107350`: 886 app Rust tests passed twice (5 ignored); server 81 + 5; bun 18 files, 119 passed; guard 61 of 61; tsc, node test and build clean; clippy at the unchanged baseline. Notewright Dev rebuilt from `5107350`, signed, launched clean on 21 migrations and 11 meetings; the real app untouched.

Not verified, and required before release: P-17 changes what runs after a recording stops, so a new real recording in Notewright Dev is needed (alone, a minute of speech without a pause). Whether a real model stops writing "Them" as a name is also unchecked until then.

Added known issues:
21. After a late calendar match that keeps the summary's title, Regenerate Summary no longer renames that meeting.
22. A title typed back into the exact "ddmmyy hh:mm Recording" shape, a typed title in the upstream "Meeting 2" style (pre-existing), or an AI title of exactly "Recording" counts as automatic, so a late retry can replace it.
23. On long transcripts summarised in chunks, the label rule reduces the model's room to answer per chunk (about 447 to 337 tokens); the combine step has no rule.
24. The owner filter misses unusual wrappers such as "—Them—"; the result is a stray owner, never "mine".
25. The safety net cannot change an outcome as the code is wired today; it is kept as a guard.

The on-screen click-through by an agent was abandoned after six attempts (input aborted or approval cards timing out); Stuart did the on-screen checks himself.

