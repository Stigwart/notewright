# F10–F13 delivery: progress

**NEXT ACTION:** Phase 3 batch 1 is running: three Opus builders in parallel (F10 in `../f10-actions` on `feature/f10-actions`, F11 in `../f11-quick-actions` on `feature/f11-quick-actions`, F13 in `../f13-mcp` on `feature/f13-mcp`; all under `/Users/studavis/repos/meeting-recorder-wt/`), plus an Opus agent doing the foundations Dev build (`scripts/fork/dev-build.sh --reset-data`) in the release worktree. As each builder reports: run the REVIEW LOOP for that branch (fresh Opus reviewer → `docs/delivery/reviews/FNN-review-N.md`). Merge order: F10, F11, F13, one at a time, each followed by gates + Dev build. After F10 is merged start F12 (`feature/f12-upcoming`). Usage check around this batch: reading taken at launch and again when the batch finishes. STATUS 6 Dec 12:00: F10 built, F10 review 1 running (also writes `docs/delivery/clickthrough/F10.md`); F11 and F13 builders still running. Note: the F10 builder added a row to its own copy of PROGRESS.md — at merge keep the `release/f10-f13` version of `docs/delivery/PROGRESS.md`. STATUS 12:00: F11 built, F11 review 1 running (also writes `docs/delivery/clickthrough/F11.md`). The F11 builder added rows F11-a…F11-h to ITS copy of `docs/delivery/DECISIONS.md` and edited its PROGRESS.md: at merge keep release's PROGRESS.md but carry the F11-a…h rows into release's DECISIONS.md. STATUS 12:01: F13 builder stopped on F13-B1 (package/sidecar name clash); decided D-10 (rename package to `notewright-mcp-server`); a second Opus builder is finishing F13 (rename, frontend card, docs, gates). STATUS 12:10: F10 review 1 = changes required; F10 fix round 1 running (S1–S3, nits, D-11, D-12); then a fresh reviewer (round 2). STATUS 12:10: F11 review 1 = changes required (B1 mail URL logged on failure; S1–S3); F11 fix round 1 running; then a fresh reviewer (round 2). Trial merge F10×F11: additive conflicts in export/document.rs, gather.rs, lib.rs, docs; moderate one in page-content.tsx (use F11's flex div with both sections inside, merge the two summary-content imports). STATUS 12:15: F13 built; F13 review 1 running (writes `docs/delivery/clickthrough/F13.md`). Open question put to Stuart (F13-4): add `--scope user` to the Claude Code command? Reported risk to verify: `dev-build.sh` may leave Dev without `export_settings.json` when the real app has none, so Dev would export to the real `~/Documents/Meetings`. STATUS 12:27: F11 fix 1 done; F11 review 2 running. At the F11 merge, `docs/delivery/DECISIONS.md` conflicts: take release's file and append the F11-a…F11-n rows from the F11 branch. STATUS 12:32: F10 fix 1 done (head `0be86c7`), F10 review 2 running (writes `F10-review-2.md`). F13 review 1 = changes required (B1 panic on multi-byte notes text in `store.rs` `strip_note_times`; S1 cache thrash above 2,000 meetings; S2 dev-build.sh can leave Dev exporting to the real `~/Documents/Meetings` when the real app has no `export_settings.json`); F13 fix 1 running, incl. D-13 (dev-build.sh creates/checks Dev export settings on every build). Then fresh F13 reviewer (round 2). Until F13 fix is merged: before ANY Dev click-through, check Dev's export root is `~/Documents/Meetings Dev`. Open for Stuart: F13-4 (`--scope user`), F10-N7 (prompt too large for model: fail or cut summary), F10-N4b (untick in app vs ticked in notes). F13 trial merges: additive conflicts in lib.rs, docs/fork/DECISIONS.md, USER-GUIDE.md. STATUS 12:45: F11 review 2 = PASS (head `0b19e82`). F11 is READY TO MERGE but waits for F10 (merge order F10, F11, F13). Open F11 nits for known-issues list: N1, N9 (do at merge: reuse F10's `doc.actions`), N12, N13–N17 (N14: quick action/Open silently does nothing while a stopped run is still stopping). STATUS 12:55: F10 review 2 = FAIL on one should-fix (SF1: D-11 export also fired for a regenerated summary with 'Update files on edit' off); F10 fix 2 running (SF1 to match the summary's own export rule exactly, plus R2-N2/N3/N5). Then fresh reviewer round 3 (LAST round: if it fails, stop and tell Stuart). Note R2-N6: once Dev runs F10 its database is at migration 20261211000000; Dev builds only ever come from `release/f10-f13` after merges, so no reset should be needed. STATUS 13:10: F10 fix 2 done (head `525a78b`); F10 review 3 running (LAST round; writes `F10-review-3.md` with a consolidated open-nits list). On PASS: launch Opus merge agent for F10 into `release/f10-f13`, then gates, then Dev build + click-through. STATUS 13:20: F13 fix 1 done (head `3f8693a`, incl. D-13 dev-build.sh check — not yet run); F13 review 2 running. Known flaky app test `a_hanging_server_times_out_and_is_killed` (500 ms setup race) — reviewer asked to assess. F13 nits left: N2, N6, N9, N11–N16. STATUS 13:30: F10 review 3 = PASS (head `c1a8c80`); Opus merge agent merging `feature/f10-actions` into `release/f10-f13` and re-running all gates. Open F10 nits (known-issues list): R2-N1, R3-N1…N4, N7, N4b; see `F10-review-3.md` consolidated list. Bun count to settle at merge: fixer saw 15 files/76 tests, reviewer 14/71 (probably missed `tests/components/`). After merge: ask Stuart to quit Dev, Dev build, click-through; then merge F11; start F12 worktree + builder. STATUS 13:40: F10 MERGED (`6362db6`). Running: F12 builder (worktree `../f12-upcoming`, branch `feature/f12-upcoming`); Opus agent doing Dev build of release + F10 click-through (writes `docs/delivery/clickthrough/F10-results.md`; it works IN the release worktree, so do NOT start the F11 merge until it reports); F13 review 2. NEXT after the Dev agent reports: merge F11 (PASS at `0b19e82`; resolve as noted; N9 reuse `doc.actions`), gates, Dev build. Flaky test to fix before finish: `fork::actions::store::tests::open_actions_stay_fast_with_two_thousand_rows` (100 ms wall-clock limit; failed at 205 ms under load) — replace timing with a query-plan/index check, not a looser limit. Usage checkpoint D is DUE: ask Stuart for `/usage`. STATUS 13:50: F13 review 2 = FAIL (S3: D-13 check in dev-build.sh foolable by `~/Documents/Meetings/Meetings Dev` or a symlink; S4: flaky test `a_hanging_server_times_out_and_is_killed`); F13 fix 2 running (resolved-path check + test script, race-free test, N17, N18). Then fresh reviewer round 3 (LAST). Card command today: `claude mcp add notewright-dev -- '<app>/Contents/MacOS/notewright-mcp' --data-dir '<data dir>'` (F13-4 `--scope user` still unanswered). STATUS 14:00: Dev build of release@F10 done and checked via database and files (`docs/delivery/clickthrough/F10-results.md`); Dev has 4 made-up meetings `meeting-f10-a…d`; Dev DB backup `meeting_minutes.sqlite.before-f10-clickthrough` in the Dev data folder. Dev summary provider is local (builtin-ai), so one extraction is allowed in click-through. NOT DONE: every on-screen step for F10 (screen access to Notewright Dev timed out twice — needs Stuart to approve the access card, or goes on his checklist). To look at later: exported start times for made-up meetings A and C earlier than inserted created_at (may be fixture artefact). F11 merge agent now running in the release worktree — nothing else may use that worktree until it reports. STATUS 14:15: F11 MERGED (`7e7f1c8`, N9 `4910367`); extra conflict resolved in `fork/export/hooks.rs` (F11 undo-clearing first, then export with F10 extraction callback). Opus agent now doing Dev build of release@F10+F11 and checks (writes `clickthrough/F11-results.md`) IN the release worktree — do not merge F13 until it reports. `feature/f12-upcoming` was branched before the F11 merge: expect conflicts in lib.rs/docs/page-content at its merge. Remaining order: F13 (after review 3 PASS), then F12. STATUS 14:25: F13 fix 2 done (head `f6a910b`; new `scripts/fork/dev-export-guard.py` + `scripts/fork/tests/test_dev_export_guard.py`, `scripts/fork/mcp-source-hash.sh`); F13 review 3 running (LAST round). TODO on release once the Dev agent frees the worktree: small Opus fix for flaky `open_actions_stay_fast_with_two_thousand_rows` (store.rs ~1226) — check the query plan uses the index instead of timing. STATUS 14:40: Dev build of release@F10+F11 done and checked via DB/files/log (`clickthrough/F11-results.md`, one screenshot in `clickthrough/shots/`). Dev now also holds made-up meetings 'QA quick actions', 'QA empty', 'QA long transcript'; backup `meeting_minutes.sqlite.before-f11-clickthrough`. Screen access was granted but both clicks returned 'Click aborted (user interrupt)', so the agent stopped: ALL on-screen steps for F10 and F11 remain undone → Stuart's checklist unless he says to retry. Opus agent fixing the flaky timing test IN the release worktree — wait for it before merging F13. STATUS 15:10: Stuart answered: P-7 (F13-4 yes `--scope user`), P-8 (N7 fail with message), P-9 (N4b later release). Flaky test fixed on release (`c9be871`). F12 built (`28943c2`), F12 review 1 running. N7 fix running on release (code only; the click-through agent uses the installed Dev app and only adds files under `docs/delivery/clickthrough/`). TODO when F13 review 3 reports: apply P-7 on `feature/f13-mcp` (card command + its test + docs) before merging F13. Still owed by Stuart: `/usage` reading for checkpoint D. STATUS 15:20: F13 review 3 = FAIL (S5: `dev-export-guard.py` writes through a symlinked Dev settings file — stop on link, write with O_NOFOLLOW, 2 test cases; S6: source-hash stale-binary check in `fork/mcp/mod.rs:628-640` can pass for a wrong binary — trust the hash only if the hash file is at least as new as the staged binary). THREE ROUNDS USED: per the REVIEW LOOP rule F13 is STOPPED and Stuart has been asked (extra fix round 4 incl. P-7 / merge with known issues / leave F13 out). Do nothing on `feature/f13-mcp` until he answers. Trial merge F13→release: conflicts lib.rs, docs/fork/DECISIONS.md, USER-GUIDE.md, keep both; merged tree 743 tests passed. STATUS 15:30: click-through retry got F10 steps 3–10 on screen (results `clickthrough/F10-F11-screen-results.md`), then clicks were aborted again; F10 11–49 and all F11 NOT done. FINDINGS to act on: (1) SHOULD-FIX to investigate once the N7 agent has finished in extract.rs: on 'F10 test – Pricing sync' with the local 4b model, model-found actions (Ed's pricing deck, book the room, Ana's contract) were missing and Ed's due date 2026-12-11 landed on the notes item 'Send Ed the numbers' — check how model items are matched/merged with notes items in `fork/actions/extract.rs` (possible wrong merge), reproduce with a unit test using that transcript/notes shape; (2) click-through fixtures in `clickthrough/F10.md` and `F11.md` must also insert a `transcript_chunks` row or summaries do not show (`database/repositories/summary.rs:81`) — fix the docs; Dev DB already patched for f10-a/b/d and f11-qa, backup `meeting_minutes.sqlite.before-f10f11-screen`; (3) nits: action order differs from notes order (positions start at 1), section scrolls under the summary editor in the default window, 'Meeting exported' toast covers the Add/Extract buttons, 'Summary completed' banner on every open of an old meeting (check whether upstream behaviour). STATUS 15:40: P-8 done on release (`2eac9a3`; fails when under 200 tokens of room remain). Opus agent investigating click-through fault 1 (model actions missing, due date on wrong item) IN the release worktree, and fixing the fixture docs. Dev build on release is now stale (built at `904b7e7`): rebuild before the next click-through. Waiting on Stuart: F13 option (a)/(b)/(c); `/usage` reading; whether remaining click-through goes on his checklist. STATUS 16:30 (after Stuart hit his usage limit and it reset — note for the usage check): Investigation: missing actions = small model's answer (log: 227 chars, 0 actions found before any merge); no code fault. F12 review 1: S1 = decision F12-8 for Stuart ('Last meeting' = newest same-series first, then shared attendees, then title?); S2 Join-link host check; S3 non-timing perf assertions. F12 fix 1 running for S2, S3, N1–N4 (S1 waits for Stuart). OPEN DECISIONS with Stuart: F13 option a/b/c; F12-8; F10-order (notes actions keep notes order? recommended yes); note F12-b = rest of today + 7 full days. Still owed: `/usage` reading. STATUS 16:45: P-10: Stuart allowed one more F13 round; F13 fix 3 running (S5, S6, P-7), then a fresh reviewer round 4. F12 fix 1 done (head `9fa3622`; Join hosts = meet.google.com, zoom.us, slack.com; query counts list 2 / prep 4 / people 1 / person 2). F12 review 2 NOT yet launched: waiting for Stuart's answer on F12-8 ('Last meeting' rule) so that fix can go in first; also open: F10-order (notes order). STATUS 16:55: Stuart answered P-11 (F12-8 same series first) and P-12 (notes order yes). Running: F13 fix 3; F12 P-11 change (then launch F12 review 2 covering fix 1 + P-11); F10 notes-order fix IN the release worktree. All Stuart decisions are now answered. Still owed by Stuart: `/usage` reading; remaining on-screen click-through (F10 11–49, F11 all, later F12/F13) — clicks were interrupted twice, so plan to put it on his checklist unless he says otherwise. Direct-on-release commits needing review in the final review: `c9be871`, `2eac9a3`, `2c5f46d`, `4910367`, and the P-12 commit. STATUS 17:05: P-11 done on F12 (`c6bbdc1`); F12 review 2 running. Stuart confirmed the limit he hit was the 5-hour limit, now reset, and said to carry on (the weekly usage reading for checkpoint D is still not provided). STATUS 17:20: usage checkpoint D = PASS. F13 fix 3 done (head `e70f0e0`; dev-build.sh/dev.sh/release.sh each gained 3 hash lines — not run); F13 review 4 running (extra round per P-10; if it fails again, stop and ask Stuart). STATUS 17:30: P-12 done on release (`47f4f38`). Fresh Opus reviewer checking the direct-on-release commits (`4910367`, `c9be871`, `2eac9a3`, `2c5f46d`, `47f4f38`) and the two merge resolutions → `docs/delivery/reviews/release-fixes-review-1.md`. Do not merge F12/F13 into release until this reviewer has finished its gate runs (it needs a stable tree). STATUS 17:40: F12 review 2 = PASS (head `bf636fd`). READY TO MERGE; waiting for the release-fixes reviewer to finish (stable tree), then merge whichever of F13/F12 is ready (no dependency between them; D-9 order F13 then F12 is preference only). F12 merge conflicts: lib.rs, docs/fork/DECISIONS.md, USER-GUIDE.md, keep both. Small spec edits owed (mine): F12.md:95 (month/weekday names only removed as part of a date), F12.md:141 → D-14. Tell Stuart: N5 (personal Gmail: other Gmail users count as internal), N7 ('Met before' also for title-only matches), R2-N1 (any meet.google.com path gets Join). STATUS 17:50: release-fixes review = PASS (`8dae0fe`). F12 merge agent running IN the release worktree (also fixes F12.md wording nits). Open decision put to Stuart (F10-place): anchor the notes group where its first row was, so a manual item never moves on Extract again (recommended). Release-fix nits for known issues: N1 (F10.md:88 + store.rs:665 comment describe old order — fix with F10-place), N3/N4 (200-token threshold; message says 'summary' when notes are the cause). STATUS 18:05: F12 MERGED (`383515b`). F13 review 4 = PASS (`04d92b0`); F13 merge agent running IN the release worktree (runs setup-worktree.sh). P-13: Stuart chose hand-added actions stay put. NEXT, in order, after the F13 merge reports: (1) Opus fix on release: P-13 (anchor notes group at its previous first position) + release-fix nits N1 (F10.md:88, store.rs:665 comment), N4 (too-long message wording when notes are the cause) + F13 N26 (guard message must not advise removing `~/Library` when a system folder is the link); (2) Dev build of the full release branch + DB/file/log checks; on-screen click-through → Stuart's checklist (clicks were interrupted twice) unless he asks for a retry; (3) Phase 4 final cross-feature review → `docs/delivery/reviews/final-review.md`; (4) FINISH report. Other worktrees (f10/f11/f12/f13/foundations) can stay; not needed again. STATUS 18:10: Stuart said "give it another try" for the on-screen click-through. Do it AFTER the full Dev build (step 2), covering F10 (from step 11), F11, F12, F13; tell Stuart just before it starts so he can leave the mouse and keyboard alone; if clicks are interrupted again, stop and put the rest on his checklist. STATUS 18:25: F13 MERGED (`795779a`). ALL FOUR FEATURES ARE ON `release/f10-f13`: gates 810 Rust (x3), server 85, 18 bun files/119. D-3 row updated with the as-built pin. Opus fix agent running IN the release worktree for P-13 + nits. Then: quick fresh review of that fix, Dev build, click-through retry (tell Stuart first), Phase 4. STATUS 18:40: P-13 (notes group), N4 message, N26 guard message done on release. Follow-up fix running IN the release worktree: model rows keep their place too (P-13 gap). After it: Dev build (needs a stable tree), click-through retry (tell Stuart first), and Phase 4 final review must cover the unreviewed direct commits `3da6781`, `b5af177`, `5d61424` and the model-rows commit.

Takeover: if you are a fresh session, read this whole file, then `docs/delivery/DECISIONS.md`, then carry on from NEXT ACTION. Also follow `CLAUDE.md`, `AGENTS.md` and `docs/fork/DEV-TESTING.md`.

## Setup facts

- Owner decisions on 6 December 2026: P-1 = commit F9 on `f9-live-notes` and branch from it; P-2 = state and spec files live on `release/f10-f13`, not `main`. See `DECISIONS.md`.
- Effective base branch: `f9-live-notes` at `67c48af` (F9 committed locally, not pushed). `main` is at `21dffc1` and is not touched.
- Integration branch: `release/f10-f13`, checked out in the worktree `/Users/studavis/repos/meeting-recorder-wt/release-f10-f13`. All state files are committed there.
- Put further worktrees under `/Users/studavis/repos/meeting-recorder-wt/`. The main folder `/Users/studavis/repos/meeting-recorder` stays on `f9-live-notes`; do not switch its branch (other conversations share it).
- Where the prompt says "base branch" or `[main]`, read: never push to or merge into `main` or `f9-live-notes`; the final pull request goes from `release/f10-f13` into `main` (after F9 is merged there).
- This is a desktop (Tauri) app. "Preview deploy" means the Notewright Dev build (`scripts/fork/dev-build.sh`), never the real app or real data.
- Spec: `docs/fork/SPEC.md` section 9, F10–F13 only. The spec lists open decisions inside each feature (e.g. F12-5, F13-3); these go to Stuart at the end of Phase 1.

## Checklist

[ ] todo / [~] in progress / [x] done

- [x] Setup: F9 committed (`67c48af` on `f9-live-notes`); `release/f10-f13` created; state files created
- [x] CHECKPOINT A recorded
- [x] Phase 0: survey → `docs/delivery/codebase-survey.md` (branch `release/f10-f13`)
- [x] CHECKPOINT B recorded and compared (pass)
- [x] Phase 1: `docs/specs/architecture-f10-f13.md`
- [x] Phase 1: `docs/specs/F10.md`, `F11.md`, `F12.md`, `F13.md`
- [x] Phase 1: design approved by Stuart on 6 Dec 2026 ("Approve all": every assumed answer in architecture §1 confirmed, incl. X-1 and X-2)
- [x] Phase 2: foundations built on `feature/f10-13-foundations` (last commit `d60cadb`; builder report: 569 Rust tests pass, 13 bun files pass, tsc and build clean)
- [x] Phase 2: foundations review loop PASSED in round 2 (reviews in `docs/delivery/reviews/foundations-review-{1,2}.md`; 580 Rust tests, 13 bun files pass); merged into `release/f10-f13` at `bb802e0`; gates pass on the merged result; Dev build done 6 Dec 2026 11:35 from `1cb509f` with `--reset-data` (P-6): installed, signed, Dev identity; fresh Dev DB has 0 meetings and 0 search rows (X-1 fix holds); app launched, migrated to `20261210000000`, six new tables empty; real app untouched. NOT done: screenshot of the main window (screen-access prompt timed out) and a calendar sign-in in Dev (X-2, Stuart's checklist)
- [~] Phase 3 batch 1 (parallel): F10 built (`f664f5f`), review round 1 running; / reviewed / merged (`feature/f10-actions`)
- [~] Phase 3 batch 1 (parallel): F11 built (`e776499`), review round 1 running; / reviewed / merged (`feature/f11-quick-actions`)
- [~] Phase 3 batch 1 (parallel): F13 built (`94a7641`), review round 1 running; / reviewed / merged (`feature/f13-mcp`)
- [x] Phase 3 batch 2: F12 built, reviewed (2 rounds), merged `383515b`. Was: F12 built / reviewed / merged (`feature/f12-upcoming`)
- [ ] After each merge: Dev build on `release/f10-f13` and DEV-TESTING §4b–c checks with made-up data (decision D-5)
- [x] Phase 3: usage check around the first batch (C → D: PASS)
- [ ] Phase 4: final review → `docs/delivery/reviews/final-review.md`; fixes; all gates pass
- [ ] FINISH report to Stuart

| Step | Branch | Last commit | Blocking issues |
|---|---|---|---|
| Setup | `release/f10-f13` | see `git log` | none |

## Blocking issues

None blocking the build.

Decided by Stuart on 6 Dec 2026 (P-6): at the foundations merge step, run `scripts/fork/dev-build.sh --reset-data` (Dev data rebuilt from scratch by the fixed script; no in-place clean-up). Notewright Dev must be quit first: if `pgrep -f "Notewright Dev"` finds it, ask Stuart to quit it; do not kill it.

## Usage readings

Stuart's `/usage` shows shares and token counts by model for the last 7 days, not the two "Weekly" percentages, so compare **output tokens and cache tokens per model** between checkpoints. Expected: Opus figures rise, Fable figures barely move.

| Checkpoint | When | Fable | Opus 5.5 |
|---|---|---|---|
| A (before Phase 0) | 6 Dec 2026, ~10:00 | 64.1% share; in 3.7k; out 2.4m; cache 413.5m read, 11.5m write | 31.8% share; in 2.4k; out 1.5m; cache 203.1m read, 7.3m write |
| B (after Phase 0) | 6 Dec 2026, ~10:20 | 61% share; in 3.7k; out 2.4m; cache 415.4m read, 11.5m write | 35% share; in 2.7k; out 1.6m; cache 235.4m read, 8.1m write |

Result A→B: PASS. Opus cache read +32.3m, out +0.1m; Fable cache read +1.9m, out unchanged. Sub-agents set to `opus` are charged to Opus.

| Checkpoint | When | Fable | Opus 5.5 |
|---|---|---|---|
| C (Phase 3 batch 1 just launched) | 6 Dec 2026 | 53% share; in 3.9k; out 2.7m; cache 427.6m read, 11.8m write | 44% share; in 4.1k; out 2.1m; cache 357.6m read, 11.7m write |
| D (batch 1 built, reviewed; F10+F11 merged; F12 built) | 6 Dec 2026 | 31% share; in 4.1k; out 3.0m; cache 455.0m read, 13.5m write | 67% share; in 10.4k; out 5.4m; cache 981.4m read, 24.8m write | PASS: since C, Fable +0.3m out / +27m cache read; Opus +3.3m out / +624m cache read. Sub-agents are charged to Opus. Stuart hit the 5-hour limit once (reset). |

B→C covers Phase 1 design by the orchestrator (Fable out +0.3m, cache read +12.2m) and the foundations build, two reviews, fix and merge by Opus (out +0.5m, cache read +122.2m). Consistent with sub-agents charged to Opus. At D compare with C: Opus should rise a lot, Fable only by the orchestrator's short turns.

## Sub-agent log

| Phase | Task | Model set | Start time | Finished (y/n) |
|---|---|---|---|---|
| 0 | Codebase survey | opus | 6 Dec 2026 10:05 | y |
| 2 | Foundations build | opus | 6 Dec 2026 10:43 | y |
| 2 | Foundations review 1 | opus | 6 Dec 2026 11:02 | y (CHANGES REQUIRED: 0 blockers, 3 should-fix) |
| 2 | Foundations fix 1 | opus | 6 Dec 2026 11:09 | y |
| 2 | Foundations review 2 | opus | 6 Dec 2026 11:19 | y (PASS) |
| 2 | Foundations merge + gates | opus | 6 Dec 2026 11:30 | y |
| 2 | Foundations Dev build + checks | opus | 6 Dec 2026 11:33 | y |
| 3 | F10 build | opus | 6 Dec 2026 11:33 | y (head `f664f5f`; builder: 625 Rust tests, 14 bun files/68 tests, tsc + build clean) |
| 3 | F10 review 1 | opus | 6 Dec 2026 12:00 | y (CHANGES REQUIRED: 0 blockers, 3 should-fix; `5b6c994`) |
| 3 | F10 fix 1 | opus | 6 Dec 2026 12:10 | n |
| 3 | F11 build | opus | 6 Dec 2026 11:33 | y (head `e776499`; builder: 640 Rust tests, 14 bun files/74 tests, tsc + build clean) |
| 3 | F11 review 1 | opus | 6 Dec 2026 12:00 | y (CHANGES REQUIRED: 1 blocker, 3 should-fix; `21f11cd`) |
| 3 | F11 fix 1 | opus | 6 Dec 2026 12:10 | y (head `49e3d0d`; 664 Rust tests, 14 bun files/88 tests) |
| 3 | F11 review 2 | opus | 6 Dec 2026 12:27 | y (PASS, 0 blockers, 0 should-fix; `0b19e82`; 664 Rust, 88 bun) |
| 3 | F13 build | opus | 6 Dec 2026 11:33 | y (stopped on blocking issue F13-B1 at `7460a0c`; resolved by D-10) |
| 3 | F13 build, part 2 | opus | 6 Dec 2026 12:01 | y (head `94a7641`; 65+4 server tests, 594 app tests, 14 bun files/64 tests) |
| 3 | F13 review 1 | opus | 6 Dec 2026 12:15 | y (CHANGES REQUIRED: 1 blocker, 2 should-fix, 16 nits; `2261c79`) |
| 3 | F13 fix 1 | opus | 6 Dec 2026 12:32 | y (head `3f8693a`; 76+5 server tests, 595 app tests, 14 bun files/64 tests) |
| 3 | F13 review 2 | opus | 6 Dec 2026 13:20 | y (FAIL: 0 blockers, 2 should-fix, 12 nits; `1b443da`) |
| 3 | F13 fix 2 | opus | 6 Dec 2026 13:50 | y (head `f6a910b`; 80+5 server tests; app 596 pass, but the actions timing test flaked in 2 of 7 runs under load; guard test 42/42) |
| 3 | F13 review 3 | opus | 6 Dec 2026 14:25 | y (FAIL: 0 blockers, 2 should-fix S5, S6, 4 nits; `db6af68`) |
| 3 | F10 fix 1 | opus | 6 Dec 2026 12:10 | y (head `0be86c7`; 640 Rust tests, 14 bun files/70 tests; N7 and N4b left) |
| 3 | F10 review 2 | opus | 6 Dec 2026 12:30 | y (FAIL: 0 blockers, 1 should-fix, 6 nits; `9792e97`) |
| 3 | F10 fix 2 | opus | 6 Dec 2026 12:55 | y (head `525a78b`; 643 Rust tests, 15 bun files/76 tests) |
| 3 | F10 review 3 | opus | 6 Dec 2026 13:10 | y (PASS: 0 blockers, 0 should-fix, 6 nits; `c1a8c80`; 643 Rust tests) |
| 3 | F10 merge | opus | 6 Dec 2026 13:30 | y (merge `6362db6`; 643 Rust tests, 15 bun files/76 tests, tsc + build clean; one timing test flaked once under load) |
| 3 | F12 build | opus | 6 Dec 2026 13:40 | y (head `28943c2`; 689 Rust tests, 16 bun files/84 tests; minor choices F12-a…g) |
| 3 | F12 review 1 | opus | 6 Dec 2026 15:05 | y (CHANGES REQUIRED: 0 blockers, 3 should-fix, 8 nits; `449c97c`) |
| 3 | F12 fix 1 (S2, S3, nits; not S1) | opus | 6 Dec 2026 16:30 | y (head `9fa3622`; 693 Rust tests, 16 bun files/87 tests) |
| 3 | F13 fix 3 (S5, S6, P-7; extra round per P-10) | opus | 6 Dec 2026 16:45 | y (head `e70f0e0`; guard test 60/60; 80+5 server tests; app 597 x3; 14 bun files/64) |
| 3 | F13 review 4 | opus | 6 Dec 2026 17:20 | y (PASS: 0 blockers, 0 should-fix, 5 nits N24–N28; `04d92b0`) |
| 3 | F12 Last-meeting rule (P-11) | opus | 6 Dec 2026 16:50 | y (`c6bbdc1`; 698 Rust tests) |
| 3 | F12 review 2 | opus | 6 Dec 2026 17:05 | y (PASS: 0 blockers, 0 should-fix, 6 nits; `bf636fd`; 698 Rust, 87 bun; trial merge 787 Rust tests) |
| 3 | F10 notes order (P-12, on release) | opus | 6 Dec 2026 16:55 | y (`47f4f38`; 738 Rust tests; done-in-notes vs done-in-app cannot be told apart without a migration, so model owner/due still not applied to a ticked notes line) |
| 3 | Review of direct-on-release fixes, round 1 | opus | 6 Dec 2026 17:30 | y (PASS: 0 blockers, 0 should-fix, 6 nits; `8dae0fe`; 738 Rust x2, 16 bun files/104) |
| 3 | F12 merge | opus | 6 Dec 2026 17:50 | y (merge `383515b` + spec wording `3a6c7ce`; 793 Rust tests, 17 bun files/115, tsc + build clean) |
| 3 | F13 merge | opus | 6 Dec 2026 18:05 | y (merge `795779a`; app 810 Rust tests x3; server 80+5; 18 bun files/119; guard 60/60; tsc + build clean) |
| 3 | Release fix: P-13 + nits (N1, N4, F13-N26) | opus | 6 Dec 2026 18:25 | y (`3da6781`, `b5af177`, `5d61424`; 817 Rust tests; guard 61/61; gap: model rows still re-appended at end) |
| 3 | Release fix: P-13 for model rows | opus | 6 Dec 2026 18:40 | n |
| 3 | F10-N7 fix on release (P-8) | opus | 6 Dec 2026 15:10 | y (`2eac9a3`; 730 Rust tests) |
| 3 | Investigate missing model actions / wrong due date (on release) | opus | 6 Dec 2026 15:40 | y (verdict: the model's answer, not code; tests `2c5f46d`, fixture docs `d921fde`; 732 Rust tests) |
| 3 | F10 Dev build + click-through | opus | 6 Dec 2026 13:40 | y (build ok; migration 20261211000000 applied; DB + files checked ok; NO screen click-through: screen access timed out; `2a64fb8`) |
| 3 | F11 merge | opus | 6 Dec 2026 14:00 | y (merge `7e7f1c8` + N9 fix `4910367`; 727 Rust tests, 16 bun files/104 tests, tsc + build clean) |
| 3 | F11 Dev build + checks | opus | 6 Dec 2026 14:15 | y (build ok at `904b7e7`; 21 migrations ok; log clean; DB + files ok; clicks aborted by user interrupt, no click-through; `3a6e617`) |
| 3 | Flaky actions timing test fix (on release) | opus | 6 Dec 2026 14:40 | y (`c9be871`; query-plan check; 727 Rust tests x2; single test 20/20) |
| 3 | F10+F11 on-screen click-through (retry, Stuart said "Retry click-through") | opus | 6 Dec 2026 14:50 | y (stopped after F10 step 10: clicks aborted twice by user interrupt; 8 steps done, 10 screenshots; `a2b2008`) |

---

# Rules, copied verbatim from the owner's prompt

BUDGET RULE — READ FIRST
Your own (Fable) usage is limited and may run out partway through. So:
1. Do yourself ONLY the work that needs top-level judgment: architecture, feature specs, and the final cross-feature review.
2. Hand everything else to sub-agents running on Opus: surveying the code, building, testing, fixing, first-pass reviews and merging. Use isolated worktrees for anything that writes code.
3. Don't read large amounts of code yourself. Ask an Opus sub-agent to read it and write a summary to a file, then read the summary.
4. Keep ALL state in files in the repo, never only in this conversation. If you stop at any point, a fresh Opus session must be able to read docs/delivery/PROGRESS.md and carry on without any loss.

USAGE CHECK — Opus sub-agents must not draw on my Fable allowance
You can't see my usage meter, so we'll check it together:
1. Every time you launch a sub-agent, set its model to Opus explicitly. Never leave the model unset (it may inherit Fable). Record each launch in a "Sub-agent log" table in PROGRESS.md with these columns: phase, task, model set, start time, finished (y/n).
2. CHECKPOINT A, before Phase 0: ask me to run /usage and paste the "Weekly · Fable" and "Weekly · all models" percentages. Record them in PROGRESS.md.
3. Launch the Phase 0 survey sub-agent. While it runs, do nothing else yourself, so your own Fable use stays near zero and doesn't muddy the reading.
4. CHECKPOINT B, when it finishes: ask me to run /usage again and paste both figures. Record them and compare with Checkpoint A:
   - Expected: "all models" goes up and "Fable" barely moves (allow a small rise for your own short turns).
   - Problem: Fable rises by a similar amount to "all models", or by more than about 2 percentage points.
5. If you detect a problem: STOP. Launch no more sub-agents. Mark it under "Blocking issues" in PROGRESS.md with the readings, and tell me plainly: "Opus sub-agents appear to be charged to your Fable allowance." Then give me these options and wait for my choice:
   (a) switch this whole session to Opus and continue with the takeover prompt;
   (b) carry on anyway and accept the Fable usage;
   (c) pause until I've investigated.

PHASE 0 — SURVEY (delegate to Opus; run Checkpoints A and B around it)
Send an Opus sub-agent to survey the existing codebase and write docs/delivery/codebase-survey.md covering: the stack and versions; folder structure; naming conventions; patterns for API routes, data access, validation, error handling, logging, state management, UI components and styling; the test framework, test layout and how tests are run; the lint, type-check and build commands; and any existing CLAUDE.md. Include short file-path examples of each pattern. Flag any inconsistencies in the existing code, and say which pattern is dominant.
If CLAUDE.md is missing or thin, the sub-agent should draft one from the survey: stack, conventions, the commands to run, and the definition of done (below).

PHASE 1 — DESIGN (you, Fable)
Read the spec (F10–F13 only), the survey and CLAUDE.md. Then write:
a) docs/specs/architecture-f10-f13.md: data model and schema changes (including migrations), API contracts (routes, request and response shapes, errors), shared components and utilities, how F10–F13 depend on each other, the build order, and which features can run in parallel. Reuse existing patterns. Only introduce a new pattern or dependency if it's clearly necessary, and log why in DECISIONS.md.
b) docs/specs/F10.md … F13.md, each with: purpose; in scope and out of scope; the files and folders it may create or change (and those it must not touch); dependencies on shared pieces or other features; detailed acceptance criteria; the acceptance tests to write (unit, integration and end-to-end where relevant); edge cases and error states; and security, performance and accessibility notes.
Each feature spec must be complete enough for an Opus engineer with no other context to build it correctly.
Commit the specs to the base branch, then update PROGRESS.md.
Then STOP and show me a short summary of the design and any open questions. Wait for my approval before building.

PHASE 2 — FOUNDATIONS (delegate to Opus)
Create the integration branch release/f10-f13 from the base branch. One Opus sub-agent, in a worktree on branch feature/f10-13-foundations (branched from release/f10-f13), builds the shared pieces from the architecture spec (schema and migrations, shared types, utilities and components) with tests. It commits after each meaningful step. Then the review loop runs, and the branch merges into release/f10-f13. Features don't start until the foundations are merged.

PHASE 3 — BUILD FEATURES (delegate to Opus; run the usage check around the first batch)
For each feature, in the dependency order from the architecture spec, start an Opus sub-agent in its own worktree on branch feature/fNN-short-name, branched from release/f10-f13. Run features with no dependencies between them in parallel, at most 3 at once. Builder instructions:
"Read CLAUDE.md, docs/delivery/codebase-survey.md, docs/specs/architecture-f10-f13.md and docs/specs/FNN.md. Follow existing conventions exactly. Write the acceptance tests first, then build until they pass. Touch only the files the spec allows. If the spec is wrong or ambiguous, don't guess: write the question in PROGRESS.md under 'Blocking issues' and stop. Commit after each meaningful step with clear messages (e.g. 'F11: add API endpoint with validation'). Finish only when the definition of done is met, then report what you built, any deviations, and the test results."

REVIEW LOOP, per branch (delegate to Opus)
A FRESH Opus reviewer sub-agent, which did not build the branch, gets the feature spec, the architecture spec, the survey and the branch's diff against release/f10-f13. It must:
- run lint, type-check, tests and build, and report the actual results
- check every acceptance criterion and mark each one met or not met, with evidence
- check consistency with existing conventions, error handling, input validation, security (auth checks, injection, secrets, data exposure), performance, accessibility, dead code, duplication, and test quality (meaningful assertions, edge cases covered)
- write the findings to docs/delivery/reviews/FNN-review-N.md, labelled blocker, should-fix or nit
Blockers and should-fixes go back to an Opus builder sub-agent on the same branch, and then a fresh reviewer checks again. At most 3 rounds; if it's still failing after that, flag it in PROGRESS.md and tell me.
Once a branch passes, an Opus sub-agent merges it into release/f10-f13 (one merge at a time), re-runs the full suite on the merged result, fixes any breakage on that branch, and commits.

PHASE 4 — FINAL REVIEW (you, Fable; if you're unavailable, a fresh Opus session does it)
Once all features are merged, review release/f10-f13 as a whole against the architecture spec: how the features fit together, consistency across them, shared-code quality, migration safety, security, and anything the per-feature reviews would miss. Delegate the reading to Opus sub-agents (e.g. "summarise all data-access code added in F10–F13 and flag inconsistencies") rather than reading the whole diff yourself. Write docs/delivery/reviews/final-review.md. Opus fixes go round the same review loop. Then confirm that every quality gate passes on the final branch.

DEFINITION OF DONE (every branch)
- All acceptance criteria met, and acceptance tests written and passing
- Lint, type-check, the full test suite and the production build all pass; no tests skipped or deleted to get there
- Follows the existing conventions in codebase-survey.md
- Proper error handling and input validation; no secrets in code; no leftover debug logging, commented-out code or TODOs
- No new dependencies unless justified in DECISIONS.md
- Migrations can be reversed, or the reason they can't is documented
- PROGRESS.md updated

GUARDRAILS
- Never push to or merge into [main] or the base branch (except committing the spec and state files in Phase 1), never deploy, and never run migrations against any real (non-local) database. Stop and ask me first.
- Never weaken tests, lint rules or type checks to make something pass.
- Ask me before adding paid services, changing auth, or deleting existing functionality.
- If something in the spec is ambiguous and the choice matters, ask me. For a minor choice, follow existing conventions and log it in DECISIONS.md.

FINISH
When everything is done, give me: a summary of what was built, a link to the final review, the usage readings, any known issues or follow-ups, and the exact steps for me to test it on a preview deploy and then open a pull request from release/f10-f13 into [main].
