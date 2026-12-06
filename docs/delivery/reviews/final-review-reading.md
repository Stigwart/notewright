# Final cross-feature review: reading pass

Read-only pass over `release/f10-f13` at `3322b7a` (code head `1d7b07a`), 6 December 2026, macOS. Diff read: `git diff 67c48af..HEAD -- . ':!docs/delivery'` (101 files). I ran no build, test or script (a Dev build is running in this worktree) and read no real app data. Gate results quoted are the lead's (819 Rust app tests, 85 server tests, 18 bun files / 119 tests, tsc and build clean), not mine.

## 1. Summary verdict proposal

**CHANGES REQUIRED: 0 blockers, 1 should-fix, 9 new nits.**

The one should-fix is in the unreviewed P-13 commits: on any meeting with no notes actions (the usual case: no `- [ ]` lines in the notes), every extraction still moves the model's actions below my hand-added ones, so "an action you added yourself stays exactly where it was" (CHANGELOG, USER-GUIDE, Stuart's decision P-13) is false for most meetings. It is a small, contained fix in one function, with a test.

Every other seam I checked holds: the export → MCP contract, F12's use of F10's actions and tick, F11's Replace summary against the F10 trigger and D-11, the shared `fork::llm`, events and commands, settings tabs, the migrations, privacy, and the scripts. Every blocker and should-fix that an earlier review marked fixed is still fixed on the merged tree (spot-checked, §4).

## 2. Findings

### Should-fix

**SF-1. P-13 is not met when a meeting has no notes actions: hand-added actions still move on every extraction.**

- `frontend/src-tauri/src/fork/actions/store.rs:783-785`: `anchor` is the first non-deleted `notes` row. It is `None` when the meeting has no notes actions, or only deleted ones.
- `store.rs:817-822`: with `anchor == None`, every replaceable `model` action goes into `model`.
- `store.rs:828-829`: `model` is then appended after all other rows.
- `service.rs:262-263` calls `save_notes` → `replace_notes_actions` on **every** run, including runs whose notes have no checkboxes (`mine` empty, `order` empty).

Walk-through. Stored actions are `[Model A, Model B, Mine]`, there are no checkboxes in the notes, and I click Extract again.
1. Step 1 (`replace_notes_actions(&[], &[])`): `anchor = None`, so the order becomes `others = [Mine]` followed by `model = [A, B]`, giving `[Mine, A, B]`.
2. Step 2 (`replace_model_items`): `first_replaceable` now finds index 1, so the new model group goes after `Mine`, giving `[Mine, A', B']`.

My action has jumped from last to first. If the model call fails, step 1 alone has already moved it. A model action I ticked moves too: with `[A, B✓, Mine]` the result is `[B✓, Mine, A', …]`.

Why it matters. This contradicts P-13 (Stuart's explicit choice) and the user docs. `docs/fork/CHANGELOG.md:18` says "an action you added yourself stays exactly where it was". `docs/fork/USER-GUIDE.md:99` says "**Extract again** never moves an action you added yourself". Commit `1d7b07a`'s title says "so hand-added actions never move". Most meetings have no checkbox lines, so the documented guarantee fails in the common case. `docs/specs/F10.md:89` actually describes this behaviour ("On the first extraction (no notes action yet) … replaceable model actions moved after it"). But "no notes action yet" is true on every run of a meeting without checkboxes, not only the first. The same rule also moves `Mine` above `Model A` on the first notes extraction of a meeting (`[A, Mine]` + first checkbox gives `[Mine, n1, A]`).

Why the tests missed it. `service.rs` `the_model_group_keeps_its_place_so_my_items_never_move` always has two checkbox lines (so `anchor` is `Some`). `store.rs` `model_items_go_where_the_first_replaceable_one_was` calls `replace_model_items` alone, never step 1. `the_notes_group_keeps_its_place_with_no_kept_notes_action` pins the moving behaviour for the first notes run.

Fix (small). In `replace_notes_actions`, stop moving replaceable model rows. When `anchor` is `None`, place the new notes group at the index of the first replaceable model action before the delete. That index is `rows.iter().position(origin == model && !deleted && !edited && !done)`, and every row above it is unchanged because no notes rows exist. If there is no such row, place the group last. This keeps "notes before model" on a first notes run, keeps "either order gives the same order", and never moves another row. Update the `store.rs:666-686` comment, `F10.md:89` and the pinned expectation in `the_notes_group_keeps_its_place_with_no_kept_notes_action`.

Test that would catch it, in `service.rs`:
- Meeting with no notes; the model answers `["A","B"]`. Add `Mine`. Run again with `["A","B","C"]`: expect `[A', B', C', Mine]` with `Mine` keeping its id, positions `0..n`.
- The same, but the second run fails (bad answer twice): expect `[A, B, Mine]` unchanged.
- In `store.rs`: `[A, Mine]` plus a first notes call with one item: expect `Mine` not to move above `A`.

### Nits (new; not in any earlier review)

- **N-F1.** `docs/fork/EXPORT-FORMAT.md:87` and the `meeting.json` table never say the order of `actions`/`decisions`. The order is the app's list order (`position`, P-12/P-13), which scripts and the MCP server pass on as is. *Fix:* add "in the order the meeting page lists them". *Test:* none (docs).
- **N-F2.** P-9 is not in the user docs. `USER-GUIDE.md:101` says "Anything you edited, **ticked**, … stays as it is". But a line ticked in the notes (`- [x]`) and unticked in the app is ticked again by the next extraction (P-9, deferred). *Fix:* one sentence in USER-GUIDE ("…except a box ticked in your notes: untick it in the notes too"), and record P-9 as a known issue in CHANGELOG. *Test:* none (docs).
- **N-F3.** `docs/fork/SPEC.md` F12 status line says "decisions F12-1 to F12-7", but `docs/fork/DECISIONS.md` has F12-8 (P-11). The four status lines still say "built on branch `feature/…`", not "merged into `release/f10-f13`". *Fix:* edit the lines.
- **N-F4.** `docs/fork/DEV-TESTING.md:78` "Known state on 6 December 2026: 13 files pass (60 tests)" is out of date. The merged tree has 18 bun files / 119 tests. A smaller model following the file would report a false regression. *Fix:* update the counts.
- **N-F5.** The prep page (`ForkUpcomingMeeting.tsx:129-149`) and the person page (`ForkPeople.tsx:147-167`) tick an action with no **Undo** toast, while Open actions (`ForkOpenActions.tsx:52-68`) offers Undo. F12.md:83 does not require Undo, but the same row behaves differently on three pages. *Fix:* reuse Open actions' toast. *Test:* a click-through step.
- **N-F6.** Replace summary / Undo replace (`quick_actions/commands.rs:265`, `:289`) go through `meeting_edited` only. They do not start an extraction and do not export when "Update files on edit" is off. This is consistent with "an edit", but neither USER-GUIDE nor EXPORT-FORMAT says so: a shortened summary reaches the files only with the switch on, and its actions stay those of the old summary. *Fix:* one sentence in USER-GUIDE under Quick actions. *Test:* none.
- **N-F7.** `docs/fork/USER-GUIDE.md` §"Asking AI tools" does not say that actions and decisions reach AI tools only when **Metadata (JSON)** is ticked. Without `raw/meeting.json` the server falls back to Markdown and returns no actions (`notewright-mcp/src/store.rs:651-653`, by design in F13.md:56). The fallback also ignores the `actions:` list that `summary.md` front matter does carry. *Fix:* one sentence in the guide; optionally parse the front-matter list later.
- **N-F8.** `release.sh` stages the MCP server (`scripts/release.sh:71-79`) after the version numbers have already been rewritten (`:60-69`). A failed `cargo build` stops the script (`set -e`) with modified version files, and the next run then fails the clean-tree check at `:50`. This is harmless (the owner can `git checkout` them), but the message does not say so. *Fix:* build and stage the server before the version swap.
- **N-F9.** The P-13 helper's final ordering comment (`store.rs:683-684`, "So, called one after the other in either order, the two give the same order") is true only while SF-1's model move exists. Revisit it with SF-1.

## 3. Cross-feature seam table

| # | Seam | Result | Evidence |
|---|---|---|---|
| 1 | Export → F13 reader contract | **OK** (doc nits N-F1, N-F7) | Index: F13 `IndexEntry` (`notewright-mcp/src/store.rs:83-106`) reads `id, title, start, end, source, summary_status, open_actions (any JSON → u64), deleted, paths.{summary,transcript,metadata,notes}`, all `#[serde(default)]`. The writer emits all of them (`export/writer.rs:440` `open_actions` = not-done, non-deleted count). `meeting.json`: F13 reads `title, start, end, duration_minutes (f64→round), source, summary_status, calendar.{organiser, attendees[name,email]}, summary_markdown, notes_markdown, segments[start_s, speaker, text], actions, decisions` (`store.rs:354-385`). The app writes `actions[{id,task,owner,owner_is_me,due,due_text,at,done}]` and `decisions[{id,decision,at}]` (`export/document.rs` `actions_json`). `at` is an integer (u64 floor) and F13 reads `Option<f64>`: compatible. Unknown keys (`outputs`, `export_version`, `notes_line_times`) are ignored. Deleted items are excluded at the source (`store::actions` `deleted = 0`, via `gather::load`). Order is `position, rowid` and is passed through unchanged. Lenient deserialisers skip bad items without dropping the meeting. `outputs/*` is not read by F13 (by spec). F13's `open_actions` prefers the index, else counts `!done` (`store.rs:288-295`): the same rule as the writer. EXPORT-FORMAT matches all fields; it omits only the order (N-F1). |
| 2 | F12 × F10 (open actions, ticks, counts) | **OK** (N-F5) | Prep page and person page: `upcoming/service.rs:442, :523` → `open_actions_for` → `actions::store::open_actions_for` (`store.rs:281-289`). This is the same SQL family as `open_actions` (`done = 0 AND deleted = 0`, previews filtered) and has the same sort. Mine/Theirs uses `owner_is_me` on both sides (`forkGroupOpenActions` `forkActions.ts:337-346`; F12 `split`). A tick calls `forkActionsSetDone` → `fork_actions_set_done`, which runs `changed()` (`actions/service.rs:450-453`): emit `fork-actions` + `hooks::meeting_edited`, exactly as on the meeting page. Counts: the header uses `forkActionsOpen().length` (`ForkMeetingsHome.tsx:26-34`), the Actions page uses the same list, the prep and person pages filter the same rows, and the export index uses `!done` over non-deleted rows. All agree for non-preview meetings, and previews are never exported. All three pages reload on `fork-actions` with clean-up. |
| 3 | F11 × F10 (Replace summary, undo, D-11, `summary_completed`) | **OK** (N-F6) | `export/hooks.rs:45-52`: F11's `summary_completed` (forget undo, own task) runs first, then one `service::summary_completed` with F10's callback. `exports` is decided once and the export runs at most once (release-fixes review, still true). Replace and Undo (`quick_actions/commands.rs:242-292`) call only `meeting_edited`. They are not a regeneration: no `summary_completed`, so no extraction, no D-11 export and no second run-after. The undo row is not touched by the summary hook path. The search index updates through the `summary_processes` UPDATE trigger (`migrations/20261204000000_fork_search.sql:64`). |
| 4 | Shared `fork::llm` (concurrency, cancel, errors, budgets, P-8) | **OK** | `llm.rs` keeps no global state: one `reqwest::Client` and one token per call (`:133-170`). F10 passes a fresh, never-cancelled token per call (`actions/service.rs:103`). F11 keeps one token per meeting (`quick_actions/service.rs:38-60`). Cancelling one cannot cancel the other. Errors: `LlmError` → fixed sentences. F10 maps `Cancelled`/`TimedOut` → `NO_ANSWER` and `Failed` → `FAILED` (`service.rs:425-430`); F11 uses `Display`, which gives the same texts. Budgets: both use 80 % of `token_threshold` (`extract.rs` `transcript_budget`; `quick_actions/input.rs:140`). P-8: F10 fails before any call when less than 200 tokens are left (`service.rs:363-371`); F11 drops the transcript with a notice (by spec). F10 runs one at a time (`RUN_LOCK`) and queues rather than drops other meetings (`Claim` per meeting). F10 and F11 can call the model at the same time; whether the built-in sidecar serialises that can only be seen in the Dev app (§7). |
| 5 | Events, listeners, commands | **OK** | Emitted: `fork-actions` (`actions/mod.rs:13`), `fork-quick-outputs` (`quick_actions/commands.rs:166`), `fork-upcoming` (`upcoming/commands.rs:40`). Listeners: `forkListenActions`/`listenForMeeting` (`forkActions.ts:161-185`), `forkListenUpcoming` (`forkUpcoming.ts:147-156`) and `ForkMeetingOutputs.tsx:33-41`. All return an unlisten in `useEffect` clean-up, with a `stopped` guard against late events. `lib.rs` has 33 new commands, each once, with no duplicates after the merges. Every `invoke('fork_…')` name in the fork frontend files (41 names) is registered (pre-existing ones: `fork_export_*`, `fork_notes_get`, `fork_calendar_for_meeting`, `open_external_url` at `lib.rs:774, 787, 822, 977`). Mismatches: none. |
| 6 | Settings page | **OK** (duplication remains, low risk) | `app/settings/page.tsx`: F12 card under the `calendar` tab, F11 card under `templates`, F13 a new `integrations` group/tab. `?tab=` accepts any tab value in `GROUPS` (`:75-79`); F11 links to `?tab=templates`. Duplication (F12 review N6, still open): the read-only BlockNote view is duplicated in `ForkQuickActionPanel.tsx:93-107` and `ForkUpcomingMeeting.tsx:46-65` (~15 lines each, identical behaviour). The "my addresses" rule is duplicated in `quick_actions/mail.rs:13-28` and `upcoming/history.rs:66-92` (~25 lines each). They give the same result today (connected accounts + the event's account, trimmed and lowercased). Risk: a later change to one (aliases, plus-addressing) would make Open in Mail and Met before disagree. Low. |
| 7 | Migrations / v1.0.3 upgrade | **OK** | New: `20261207` (F9 notes, from P-1), `20261208` actions, `20261209` quick actions, `20261210` upcoming, `20261211` actions source. All additive (CREATE TABLE IF NOT EXISTS, ADD COLUMN, UPDATE on new tables only). No pre-existing migration edited (`git diff --stat 67c48af..HEAD -- frontend/src-tauri/migrations` shows only the four new files). `fork/db_backup.rs` is unchanged: `latest_embedded_migration()` comes from `sqlx::migrate!`, so it is now `20261211000000`. **v1.0.3 walk-through:** v1.0.3 (`21dffc1`) ends at `20261206000000`. At first launch `backup_if_migrations_pending` sees 20261206 < 20261211 and writes `backups/meeting_minutes-before-20261211000000-<stamp>.sqlite` (keeping 5). sqlx then applies 07–11 in order. `20261211`'s UPDATEs touch empty tables. After this, v1.0.3 can no longer open the database (forwards only), and the backup is the way back. This release must also ship F9 (its migration is in the set). |

## 4. Earlier blocker / should-fix claims, re-checked on the merged tree

| Claim | Still true? | Evidence |
|---|---|---|
| Foundations S1 restore, S2 `replace_notes_actions`, S3 `LlmError` | yes | `store.rs:473`, `:767`; `llm.rs:33-50` |
| F10 S1 / SF1 D-11 export rule | yes | `actions/service.rs:497-506`, `:563-569` |
| F10 S2 announce result | yes | `ForkActionsSection.tsx:240` sr-only `role="status"` |
| F10 S3 YAML DEL/C1/U+2028 | yes | `export/document.rs` `yaml_escape` + test |
| F11 B1 mail URL in log | yes | `quick_actions/commands.rs:346-348` logs `error.kind()` only |
| F11 S1 answer cleaning, S2 Cancel state, S3 mailto check | yes | `quick_actions/service.rs:101`; `forkPanelStep`; `quick_actions/mail.rs` |
| F12 S1 (P-11), S2 Join host, S3 plan/count test | yes | `upcoming/service.rs:174-180` `is_genuine_call_link`; plan tests |
| F13 B1 `strip_note_times` panic | yes | `notewright-mcp/src/store.rs:512-528` (`rsplit_once` only) |
| F13 S2/S3/S5 Dev export guard, S6 hash freshness | yes | `scripts/fork/dev-build.sh` calls `dev-export-guard.py`; `fork/mcp/mod.rs:626-770` |
| Release-fixes N1 (order docs), N4 (message wording) | yes | `store.rs:666-686`; `extract.rs:25` |
| Release-fixes "Decision for Stuart" (P-13) | **partly**: see SF-1 | |

## 5. Unreviewed-commit review

**`3da6781` P-13 notes group.** One transaction (`store.rs:776-835`). The pre-delete `rows` gives `anchor`. Rows above `anchor` contain no live notes row, so they are not in `group`, and with `anchor` `Some` no model row is moved: `others[..anchor]` equals them, as the comment claims. Tombstones are excluded from `anchor`, `is_notes` and `group`, and stay in `others` at their place. Positions are renumbered from 0 over every row of the meeting, tombstones included (tests assert `0..n` with tombstones). Only `position` is written (`renumber`, `:850-869`), so `edited`/`done`/`source_text` are untouched. `merge_notes`, `blocking_keys` and `notes_order` are unchanged, so D-12 dedup and P-9 are unchanged (P-9 is pinned by the earlier service test, still present). `with_group_at` clamps `at`. Correct except SF-1 (the `anchor == None` branch).

**`1d7b07a` P-13 model group, decisions too.** `first_replaceable` (`:874-891`) runs in the same transaction before the deletes, for actions and decisions separately, and uses the same `REPLACEABLE_*` text the DELETE uses, so "replaceable" is defined once. Rows above the anchor are not replaceable model rows, so they are not deleted and their ids cannot be reused by new items: `others[..at]` is unchanged. `place_group` re-reads, excludes the group and renumbers. Decisions follow the same path. A kept (edited/done) or deleted model row stays in place. Ids reused by `merge_model` belong to deleted replaceable rows and are re-inserted, then grouped. Correct. `table` and `replaceable` in `format!` are fixed constants (comment says so). Cost: three extra reads per extraction, which is negligible. The test assumptions changed in two store tests are consistent with the new rule. Not covered: step 1's model move (SF-1).

**`b5af177` too-long message.** Text change in `extract.rs:25`, mirrored in CHANGELOG/USER-GUIDE/F10.md, plus a notes-only test (`service.rs:~1813-1842`). The message holds no content. Release-fixes N3 (false failure for a short transcript) is still open by design.

**`5d61424` guard message.** `dev-export-guard.py:111-131`. A link above the Dev data folder now stops with "not supported … Leave that folder as it is" and no removal advice. A link at the Dev data folder itself keeps the old advice. Comments narrowed to match behaviour (N24). There is no behaviour change other than the message, and the test was updated. Does it touch real data? No: it still only stops or writes inside the Dev folder through the opened descriptor. N25 and N27 are still open (§8).

## 6. Acceptance-criteria coverage gaps

Most criteria have an automated test or a numbered click-through step (`docs/delivery/clickthrough/F10.md`, `F11.md`, `F12.md`, `F13.md`). The following have neither, or only an untested wiring line:

- **P-13 (F10 merge rules, AC5 as amended):** "hand-added never moves" for a meeting without notes actions has no test and is wrong (SF-1).
- **F10 AC1:** "no extraction for cancelled or stale summaries". The hook wiring (`hooks.rs:45-52`, `spawn_run`) needs an `AppHandle` and has no test. The only evidence is the upstream call site. It needs a real summary run in the Dev app (cancel one mid-way).
- **F10 AC11 / F11 AC2:** live Ollama and cloud quality are checklist only (by spec).
- **F11 AC6 wiring:** "never after a newly generated summary". `forget_undo_after_new_summary` is tested, but the one-line hook call is not (F11 review 2 N11). It is covered only by a click-through step.
- **F12 AC3:** refresh every 5 min / on focus / at most once a minute. The throttle is unit-tested, but the timer and focus wiring is checked only by click-through step 9 (log watching).
- **F13 AC10:** signed binary in the Dev build and staging by all four scripts. Checked only by the running Dev build. `release.sh` staging has never run.

## 7. Consolidated open items by feature (de-duplicated; one line of user impact each)

**F10 actions and decisions**
- SF-1 (new): hand-added actions move on Extract again in meetings without checkbox lines. *Impact: the list reorders under him, against P-13.*
- P-9 / R1-N4b: a `- [x]` line unticked in the app is re-ticked by the next extraction. *Impact: a tick he removed comes back; not in user docs (N-F2).*
- R1-N7 / release N3: large fixed prompt; extraction can wrongly fail "too long" when within 200 tokens of a small model's limit with a short transcript. *Impact: rare false failure on small local models.*
- R2-N1: with export or "Update files on edit" off, the section appears after the first notes only after reopening the meeting. *Impact: looks missing until reopened.*
- R2-N6: rows edited before `20261211` have no `source_text`, so an old wording can come back once. *Impact: Dev data only.*
- R2 Busy / R3-N3, R3-N4: overlapping runs around a summary completion can drop or widen one export. *Impact: rare stale file until the next edit.*
- R3-N1: a successful export does not reset the once-a-minute failure notice. *Impact: one missed notification at most.*
- R3-N2: a late load can briefly show the previous meeting's list. *Impact: brief flicker when switching meetings fast.*
- D-11 (accepted): "Run after export" runs twice after a summary. *Impact: scripts run twice.*
- Release N2/N5: O(n²) reorder (fixed by `HashMap` in `1d7b07a` for renumber; `group.contains` remains, harmless); the plan test could fail if SQLite picks the other index. *Impact: none today.*
- N-F1, N-F9: docs/comment.

**F11 quick actions**
- N1: `export/writer.rs:501` logs an output file path (meeting folder name and action name) when trashing fails. *Impact: meeting title in the app log.*
- N13: document outputs that mention `<think>` in prose are refused. *Impact: rare refusal.*
- N14: after Stop, choosing an action or Open does nothing until the run has stopped. *Impact: a silent click.*
- N15: a very early Cancel is ignored. *Impact: the result appears after "Stopping…".*
- N16: subject accepts U+2028/2029 and addresses accept bidi controls. *Impact: theoretical with standard mail apps.*
- N17: unusable stored prompts are dropped for good on the next save. *Impact: a hand-edited prompt can vanish.*
- N-F6: Replace summary does not re-extract and exports only with "Update files on edit" on. *Impact: files and actions keep the old summary's view.*

**F12 upcoming, prep, people**
- N5: personal Gmail makes every other Gmail user "internal". *Impact: with the option on, such meetings hide.*
- N6: duplicated read-only view and "my addresses" rule (§3 row 6). *Impact: future drift.*
- N7: "Met before" also for title-only matches. *Impact: badge suggests he met the people.*
- N8: plus-addresses and aliases are separate people. *Impact: split counts.*
- R2-N1: any `meet.google.com` path gets Join. *Impact: low; Google's own host.*
- R2-N2: "1:1 Jan" and "1:1 June" normalise alike. *Impact: a labelled, last-ranked false "Similar title".*
- R2-N5: the query count is opt-in. *Impact: maintainability.*
- R2-N6: the placeholder flashes once after disconnecting. *Impact: cosmetic.*
- N-F5: no Undo after ticking on prep and person pages. *Impact: inconsistent with Open actions.*

**F13 MCP server and Dev scripts**
- N20: the spec wording for the skipped-meetings note differs from the code. *Impact: docs.*
- N21: `O_NONBLOCK` is known only on some platforms. *Impact: none on macOS.*
- N22: a `Meetings Dev` that is a file or a loop passes the guard. *Impact: harmless.*
- N23: a write `OSError` gives a traceback, not a sentence. *Impact: the build still stops.*
- N24 (narrowed to comment): parent-folder race not guarded. *Impact: needs an active attacker.*
- N25: on an `exists` failure the guard deletes a temp entry it did not make. *Impact: inside the Dev data folder only.*
- N27: the guard trusts `dev-build.sh`'s text check not to pass the real folder. *Impact: defence in depth only.*
- N28: single `os.write`. *Impact: theoretical.*
- N-F7: actions over MCP need "Metadata (JSON)" ticked; not in the guide. *Impact: AI tools say "no actions".*
- N-F8: `release.sh` builds the server after the version swap. *Impact: a failed build leaves modified version files.*

**Cross-cutting docs:** N-F3 (SPEC status lines), N-F4 (DEV-TESTING bun counts), release N6 (CHANGELOG blank line).

## 8. Privacy, security and project rules (item 8, 9)

- **Logs and errors.** I read every new `log::` call under `fork/{actions,quick_actions,upcoming,mcp}`, `llm.rs` and `export/{settings,gather}.rs`. They log ids, counts, statuses, `sqlx` errors, the model label, `error.kind()` and HTTP status codes only. There are no prompts, answers, notes, titles, mail URLs or tokens. The one exception is the open F11 N1 (an output path with the title), consistent with existing export path logs. `quick_actions/service.rs:260-275` logs `action.id` (a built-in or UUID), not the name.
- **MCP server.** It has no `sqlx`, `reqwest`, `Command` or network crates (`notewright-mcp/Cargo.toml`). It opens files read-only through `open_regular` (`paths.rs:188-199`). The only writes are in `#[cfg(test)]` helpers. Index paths are resolved through `paths::resolve_inside`, and a rejection skips the meeting (`store.rs:668-687`).
- **Secrets.** The diff has no key-shaped strings (grep for private-key headers, `sk-`, `AIza`, `GOCSPX`, `ghp_`, `xox`, minisign: none). The calendar Keychain service is per identity (`calendar/keychain.rs:14-27`). Only the released identity may adopt legacy entries, so Dev cannot read the real calendar tokens.
- **Scripts.** `dev-build.sh` reads the real data only to copy settings and models and to take `sqlite3 .backup` of the real DB into Dev. It runs the guard on every build, refuses `DEV == PROD`, and installs only a Dev-identity app (`:96-103`). The new table names (`fork_actions`, `fork_decisions`, `fork_action_runs`, `fork_meeting_outputs`, `fork_summary_undo`, `fork_upcoming_cache`) are in the reset list. The `release.sh` change only builds and stages the server into the git-ignored `binaries/` (`.gitignore:79`), so the clean-tree check is unaffected (N-F8 aside).
- **Upstream edits.** `lib.rs` (blocks marked at their first line), `summary/service.rs` (marked), `page-content.tsx` (marked; one closing `</div>` line carries no marker of its own, inside a marked block), `settings/page.tsx` (marked), `tauri.conf.json` and `Cargo.toml` (marked in Cargo.toml; JSON cannot hold comments). `backend/` is untouched (empty diff). No TODO/FIXME/`dbg!`/`console.log` was added. `println!` appears only in F12 test output, and `eprintln!` only in the MCP binary's stderr (correct for a stdio server).
- **Docs vs decisions P-7…P-13.** P-7: `--scope user` is in the code (`fork/mcp/mod.rs:122-128`) and the guide. P-8: code and docs agree. P-9: not in the user docs (N-F2). P-10: process only. P-11: code, F12-8 and CHANGELOG agree. P-12: code and docs agree. P-13: the docs promise more than the code does (SF-1).

## 9. Only the Dev app, a real recording, a calendar or a Claude client can verify

- SF-1 visually: list order before and after Extract again on a meeting without checkboxes, once fixed.
- F10 AC1: a cancelled or stale summary starts no extraction. The first summary's extraction on a **real recording** (end-of-recording sequence, DEV-TESTING §4e) is not yet done.
- F10 and F11 calling the model at the same time with the built-in model (sidecar) and with Ollama: no error and no cross-cancel.
- F11: Open in Mail opening a real draft; Replace and Undo with the summary editor open; outputs files appearing and being trashed in `~/Documents/Meetings Dev`.
- F12: a real Google calendar (Dev has its own Keychain entry, so it needs a Dev sign-in), the refresh timing, offline behaviour, and series ids on real recurring events.
- F13: Claude Desktop and Claude Code (`claude mcp add --scope user notewright-dev …`) connected to the bundled, signed Dev binary; the Test button; following a changed meetings folder.
- The v1.0.3 → this build upgrade and backup: the walk-through in §3 row 7 is from code. It is only proven by opening a copy of a v1.0.3 database in Dev (never the real one).
- `scripts/release.sh` MCP staging has never run.
