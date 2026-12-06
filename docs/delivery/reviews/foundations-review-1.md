# Foundations review, round 1

Branch `feature/f10-13-foundations`, diff `release/f10-f13...HEAD` (6 commits, `3b0c8c3`..`d60cadb`), reviewed 6 December 2026 on macOS (arm64). The reviewer wrote none of this code. Everything below was run or read in the worktree; nothing was taken on trust from commit messages.

## 1. Gate results

| Gate | Command | Result |
|---|---|---|
| Rust tests | `cargo test --lib` (ffmpeg link first on PATH) | **569 passed, 0 failed, 5 ignored.** New tests seen passing: 18 in `fork::actions`, 13 in `fork::llm`, 2 new keychain, 1 google series id, 1 model back-compat. All 24 `summary::service::tests` pass, unchanged. |
| Rust lint | `cargo clippy --lib` | **No warning under `src/fork`** from the new code (the only `src/fork` hit is the existing `large_enum_variant` in `fork/export/service.rs:43`, untouched). No warning on changed lines of `summary/service.rs` or `lib.rs`. Clippy exits 101 because of a deny-by-default lint `inherent_to_string_shadow_display` in `audio/capture/backend_config.rs:55`; that file is not in the diff, so the failure exists on the base too. |
| Rust format | `rustfmt --edition 2021 --check` on the 14 changed `.rs` files | All 12 `fork/**` files clean. `lib.rs` and `summary/service.rs` not clean. Checked the builder's claim by formatting base and head copies through stdin (no child modules): `lib.rs` 16 hunks on base and on head, `service.rs` 35 and 35; the new `lib.rs` lines (597–601) and the new destructuring block in `service.rs` (386–402) are clean. The moved body of `resolve_provider` (head lines ~598–709) is not rustfmt-clean, exactly as the same lines were not at their old place: no new debt, but "no changed line is affected" is not literally true (see N8). |
| Types | `npx tsc --noEmit` | No output, exit 0. |
| Frontend build | `pnpm run build` | Static export completed, exit 0. |
| Frontend tests | each file alone with `bun test` | 14 files: **13 pass (60 tests), 0 fail**, 1 with no bun tests (`onboarding-summary-model.test.mjs`). `tests/lib/analytics.test.ts` no longer exists (removed by `67c48af`), and `summary-generation` (16) and `meeting-details-refresh` (3) now pass. Matches the builder's "13 files pass (60 tests)"; DEV-TESTING's "Known state" line is stale (N9). |
| Scripts | `bash -n` on `dev-build.sh`, `setup-worktree.sh` | Both OK. |
| `setup-worktree.sh` run | no argument / missing path / own path / empty binaries folder / real main checkout, under `/bin/bash` 3.2 | Each failure stops with a plain message and exit 1; the real run installed dependencies and copied `ffmpeg` and `llama-helper`; `git status` stayed clean. |
| X-1 reproduction | throwaway WAL database in the scratchpad with the exact `fork_search` / `fork_search_docs` definitions and 300 made-up documents | Script SQL (`DELETE` ×4, `'rebuild'`, `VACUUM`): **0** made-up words in the database, `-wal` and `-shm` files (`strings`), 0 index matches, `fork_search_data` down to 2 rows. Without the `'rebuild'` line: 10 made-up words still in the file and 134 data rows. The rebuild is needed and works. |
| Dependencies | diff of `Cargo.toml`, `Cargo.lock`, `package.json`, `pnpm-lock.yaml` | Unchanged. No new dependency. |
| Leftovers | `TODO`/`FIXME`/`dbg!`/`println!`/`console.log` in added lines | None. |

## 2. Requirement checklist (architecture §3, §4.1–4.5, X-1, X-2)

| # | Requirement | Status | Evidence |
|---|---|---|---|
| 3.1 | Three migrations, names and timestamps as §3 | MET | `migrations/20261208000000_fork_actions.sql`, `20261209000000_fork_quick_actions.sql`, `20261210000000_fork_upcoming.sql` |
| 3.2 | Columns, types, defaults, FKs with `ON DELETE CASCADE`, `UNIQUE (meeting_id, name)`, `CHECK (id = 1)` exactly as §3 | MET | compared column by column; e.g. `fork_actions.sql:9-26`, `fork_quick_actions.sql:8-17`, `fork_upcoming.sql:7-11` |
| 3.3 | Enumeration comments; indexes `idx_fork_actions_meeting`, `idx_fork_actions_open`, `idx_fork_decisions_meeting` | MET | `fork_actions.sql:20,27-28,34,38,42` |
| 3.4 | Additive only; header explains reversal via `<app data>/backups/` | MET | header lines 1-5 of each file; only `CREATE TABLE/INDEX IF NOT EXISTS` |
| 3.5 | `dev-build.sh` delete list gains the six tables plus `fork_search`, `fork_search_docs` | MET | `scripts/fork/dev-build.sh:48-51`; every content table in `migrations/` is in the list (checked against all `CREATE TABLE` names) |
| X-1 | Search text cleared (`fork_search` is a regular FTS5 table with its own content; `'rebuild'` re-reads its now empty content table and drops the old segments) | MET | `dev-build.sh:54-57`; reproduction above |
| 4.1a | `ResolvedModel` with `label()`, `token_threshold()` | MET | `fork/llm.rs:25-50` |
| 4.1b | `resolve(app, pool)` from the summary model in Settings (same source as `fork::autosummary`) | MET | `llm.rs:71-97`; `autosummary.rs:130` reads the same `get_model_config` |
| 4.1c | Provider resolution extracted **in place** into one `pub(crate)` function marked `// FORK: F10 - shared with fork::llm`; summary calls it; not copied | MET | `summary/service.rs:213-224` (struct), `386-402` (call), `583-722` (function); line-by-line comparison in §3 below |
| 4.1d | `complete` wraps `generate_summary`; no other fork code calls it | MET | `llm.rs:101-138`; `grep generate_summary src/fork` finds only `llm.rs` |
| 4.1e | `Debug` hides the key; nothing logs prompt or answer | MET | `llm.rs:52-67`, test `llm.rs:270-277`; the only logs are `llm.rs:86` (settings read error) and `130-134` (label and error length) |
| 4.1f | `estimate_tokens` = the summary's estimate; `extract_json` | MET | `llm.rs:142-196` |
| 4.1g | Errors plain English | PARTLY MET | see S3: failures return the raw transport/provider text |
| 4.1h | Tests: `extract_json` (fenced, prose, nested, none), `label`, Ollama and cloud resolution on an in-memory DB, `complete` against a local OpenAI-compatible server | MET | `llm.rs:206-463`; the server test checks the model name and both messages in the real request body |
| 4.2a | `Action`, `Decision`, `Run`, `OpenAction` (flattened), `ORIGIN_*`, `STATUS_*`, snake_case serde | MET | `fork/actions/model.rs:8-77`; flatten test `model.rs` `open_action_serialises_flat_with_snake_case_fields` |
| 4.2b | Store API: `actions`, `decisions`, `open_actions`, `open_actions_for`, `open_count`, insert/update/set_done/delete for actions, insert/update/delete for decisions, `replace_extracted` in one transaction, `run`, `set_run`; `*_including_deleted` | MET | `fork/actions/store.rs:132-701` |
| 4.2c | Tombstones never returned except by `*_including_deleted` | MET | every read filters `deleted = 0` (`store.rs:134,168,216,259,415,449`); update/set_done also refuse tombstones |
| 4.2d | `open_actions`: not done, not deleted, joined to title and start, due ascending with NULL last, then meeting start descending; previews skipped | MET | `store.rs:188-236`; tests `store.rs:863-930` |
| 4.2e | `update_action` sets `edited = 1`; `set_done` sets/clears `done_at`; `delete_action` tombstones model/notes and removes manual | MET | `store.rs:338-408`; tests `store.rs:719-804` |
| 4.2f | `replace_extracted` atomic; "kept" rule equals F10.md merge rules | MET | `store.rs:567-618` and `model.rs` `action_is_kept`/`decision_is_kept`; F10.md:84-88 (kept = edited, done, manual, tombstone; others replaced; appended after kept). Rollback test `store.rs:1067-1093` |
| 4.2g | Validation: task 1–500 after trim, owner ≤ 100, `due` real `YYYY-MM-DD`, `due_text` ≤ 100, decision 1–1,000 | MET | `model.rs` `validate`; tests cover characters-not-bytes, trimming, leap days, `2026-1-5`, empty string |
| 4.2h | Tests with `test_support` and real migrations: CRUD, cascade, ordering, tombstones, validation; 2,000 rows < 100 ms | MET | `store.rs:718-1171`; cascade test deletes the meeting and counts all three tables |
| 4.3a | `Event.recurring_event_id` with `#[serde(default)]`, read from `recurringEventId`; tests for old JSON and a series instance | MET | `calendar/model.rs:44-48`, `google.rs:454`, tests `model.rs` `events_stored_before_the_series_id_existed_still_read`, `google.rs` `an_occurrence_of_a_series_carries_the_series_id` (also blank id → `None`) |
| X-2a | Service from identifier; `com.stigwart.notewright` → `com.stigwart.notewright.calendar` (the old constant, unchanged) | MET | `keychain.rs:17-19`; `tauri.conf.json:5` identifier is exactly `com.stigwart.notewright`; test `keychain.rs` `the_released_app_keeps_...` |
| X-2b | Pure-function test; no Keychain access in tests | MET | tests call only `service_for`, `legacy_service_for`, parse/serialize |
| X-2c | `init` before any Keychain use | MET | `lib.rs:601` in `setup`, before the calendar service starts (`lib.rs:730`); all Keychain calls go through `calendar/service.rs:103,135,153,178`, reached only from that service and from commands. A call before `init` fails with "The calendar is not ready yet." and is not cached, so later calls work. |
| X-2d | Meetnote legacy fallback unchanged for the real app, off for Dev | MET | `keychain.rs:24-27,164-176`; for the released identity the code path is the same `get(service).or_else(get(old))` as before |
| 4.4 | `forkActions.ts` mirrors the Rust structs field for field | MET | `frontend/src/lib/forkActions.ts`: every field name matches; every `Option<T>` is `T \| null` (serde writes `null`); `ForkOpenAction extends ForkAction` matches the flatten |
| 4.5 | `setup-worktree.sh`: `pnpm install --frozen-lockfile`, copies (never moves) the staged binaries | MET | `scripts/fork/setup-worktree.sh:31-40`; run above |
| Docs | CHANGELOG (Unreleased) and DEV-TESTING updated | MET (one stale line, N9) | `docs/fork/CHANGELOG.md:17-19`, `docs/fork/DEV-TESTING.md:61` |
| Marks | Every upstream edit marked `// FORK` | MET | `lib.rs:600`, `summary/service.rs:213,386,583` |

## 3. The riskiest change: provider resolution in `summary/service.rs`

Compared the removed block (base ~373–505) with `resolve_provider` (head 583–722) line by line.

- **Logic and texts identical.** Each `Self::fail_and_cleanup(&pool, &meeting_id, started_at, &err_msg).await; return;` became `return Err(err_msg)`, and the single caller (`service.rs:396-401`) does exactly that `fail_and_cleanup` + `return` on `Err`. The error texts are byte-for-byte the same: `LLMProvider::from_str` error, "API key not found for {}", "Failed to retrieve API key for {}: {}", "Custom OpenAI provider selected but no configuration found" (now `.to_string()`; same text), "Failed to retrieve custom OpenAI config: {}". `&model_provider` → `model_provider: &str` formats the same.
- **Order of effects unchanged.** Resolution still runs after the F9/F3/F5 prompt additions and before `app_data_dir`, language detection and the template load. Nothing between them was moved across an await that matters; no new await points, no new status writes.
- **Logging unchanged.** The same `info!` (custom endpoint origin, dynamic context, BuiltInAI context) and `warn!` (context fetch failure, unknown model) lines, now inside the function.
- **Fallbacks unchanged.** Ollama endpoint read failure still logs and uses `None`; context fetch failure still 4000; unknown BuiltInAI model still 1748; cloud still 100000.
- **Cancellation.** The old block did not check the token either; behaviour is the same.
- **Nothing swallowed or duplicated.** Every error path returns exactly once; the caller reports it exactly once.
- `fork::llm::resolve` adds its own "no model chosen" check before calling the shared function (the summary path gets provider and model from the frontend instead), which is correct.

Verdict on this change: behaviour-preserving. Existing summary tests pass untouched.

## 4. Findings

### Blockers

None.

### Should-fix

**S1 – No way to undo deleting an extracted item.** `store.rs:390-408` (and `522-540` for decisions). F10.md:99 requires an "Undo" in the delete toast that re-saves the item. For a `model`/`notes` item the row becomes a tombstone, and every write refuses tombstones (`update_action` and `set_done` filter `deleted = 0`), while `insert_action` with the same id fails on the primary key. F10 could only re-insert a new `manual` copy, which loses `at_seconds` (the jump-to-transcript link), `origin` and the done state, and leaves the tombstone behind. F10 may not change the store without raising a blocking issue (F10.md "Already there"), so the gap would block it. **Fix:** add `restore_action(pool, id) -> Result<Option<Action>, sqlx::Error>` and `restore_decision` (`UPDATE … SET deleted = 0, updated_at = ? WHERE id = ? AND deleted = 1`, return the row), with a test that delete → restore gives back the identical item (including `at_seconds` and `done`). While there, consider returning the meeting id from `delete_action`/`delete_decision` (see N5).

**S2 – F10's "notes actions are saved before the model is called" has no direct store operation.** F10.md:79 and :115 together require: save the notes checkbox actions first, then call the model, and if the model fails leave the existing items unchanged. `replace_extracted` (`store.rs:567-618`) always deletes **all** replaceable model actions and decisions, so calling it with only the notes items wipes the previous model run; using `insert_action` instead duplicates the notes items from the last run. The only working route is the undocumented trick of passing every replaceable model action and decision back in by id, which resets their `created_at` and reorders them. **Fix (either):** (a) add `replace_notes_actions(pool, meeting_id, actions)` that, in one transaction, deletes only replaceable rows with `origin = 'notes'` and appends the given ones, with a test that model items and decisions are untouched; or (b) document the pass-back pattern in the `replace_extracted` doc comment and add a test proving a pass-back keeps model items and decisions identical apart from `created_at`. (a) is simpler for F10.

**S3 – `fork::llm::complete` failure text is not plain English and timeouts are not "The model did not answer."** `llm.rs:125-137`. A timeout returns "The model did not answer: LLM request timed out after N seconds"; an HTTP error returns "The model did not answer: LLM API request failed with status 500 Internal Server Error: {…raw provider body…}". Architecture §4.1 says errors are plain English, and F10.md:135 says "Model call cancelled or timed out → `failed`, 'The model did not answer.'". F10 and F11 may not touch `fork::llm`, so they would have to parse these strings. **Fix:** map a timeout to `NO_ANSWER` too, and give other failures a plain sentence with a short cause (e.g. "The model did not answer (the provider returned error 401)."), keeping the raw text out of the returned string; or return a small error enum (`Cancelled`, `TimedOut`, `Failed(String)`) whose `Display` is the plain sentence, so callers can tell cancel from failure without string matching. Add a test for the timeout or HTTP-error wording.

### Nits

**N1** `llm.rs:19-20`: `NO_MODEL` is documented as "the summary's own wording", but the summary UI says "Please select a model in Settings first" without a full stop (`components/EmptyStateSummary.tsx:63,71`), and no Rust summary path uses this text. Align the wording or the comment. Also `NO_ANSWER`'s doc says "The call was cancelled." while the text is used for "did not answer"; fine, but say both.

**N2** `llm.rs:454-463`: the cancellation test passes even if `complete` ignored the token (the pre-cancelled token plus a closed port gives an error, and `cancel.is_cancelled()` maps it to `NO_ANSWER`). Add a mid-flight test: a listener that accepts and never answers, cancel after ~50 ms, assert `NO_ANSWER` within a second. (Reading `llm_client.rs:274-277,404-421` confirms the token is honoured today; the test would keep it so.)

**N3** `llm.rs:149-166`: for an answer that is a top-level array, e.g. `[{"task":"x"}]`, `extract_json` returns the inner `{"task":"x"}`. If F10's strict struct defaults missing `actions`, that answer would silently become "nothing found". Either document it or skip objects nested inside a leading `[`. (The search is quadratic in the number of `{` in pathological input; irrelevant at model-answer sizes.)

**N4** `store.rs:599-615`: `replace_extracted` documents that new items must have origin `model`/`notes` but does not enforce it; a `manual` item passed in would be stored as a permanent kept row. Add a `debug_assert!` or skip/reject such items.

**N5** `store.rs:390,522`: `delete_action`/`delete_decision` return `bool`; F10's commands need the meeting id to call `hooks::meeting_edited` and emit `fork-actions`, so they must read the row first. Returning `Option<String>` (the meeting id) would save a query and a race.

**N6** `store.rs:863-919`: the ordering test has no two actions with the **same due date in different meetings** (the case where the meeting-start tie-break decides among dated items), and no meeting whose start cannot be parsed. Add both.

**N7** `keychain.rs:23-40`: on non-macOS builds `identifier()` and `legacy_service_for` are unused outside tests and will raise `dead_code` warnings. Gate them with `#[cfg(any(target_os = "macos", test))]` or `allow(dead_code)`. Logic compiles otherwise (the non-macOS `imp` ignores the identity).

**N8** `summary/service.rs:598-709`: the moved body is not rustfmt-clean (it was not at its old place either: 35 hunks before and after). Acceptable to keep it verbatim; just correct the claim that no changed line is affected.

**N9** `docs/fork/DEV-TESTING.md` §4a "Known state on 6 December 2026": says 11 files pass and three fail. Observed on this branch: 13 files pass (60 tests), 0 fail, 1 file with no bun tests; `tests/lib/analytics.test.ts` no longer exists. Architecture §8's frontend gate repeats the old numbers. Update both so later builders do not misread a pass as a change.

**N10** X-1 cleaning runs only when the Dev data folder does not exist (`dev-build.sh:37`). The existing Dev database is therefore not cleaned by this branch; P-5 approved cleaning it once. Make sure the merge agent does it, with Stuart's yes, by `scripts/fork/dev-build.sh --reset-data` (which also wipes any made-up Dev meetings), and say so in PROGRESS.md.

**N11** (spec question for F10, not a foundations defect): a notes checkbox that is ticked **in the notes** is stored with `done = 1`, which makes it "kept" for ever under the agreed rule. Unticking it or deleting the line in the notes later never reaches the action. F10.md:87 only promises this for items ticked **in the app**. Worth a sentence in F10's decisions, or a `done_in_app` distinction later.

**N12** `store.rs:646-686`: `set_run` accepts any status string; `set_done(id, true)` on an already done action moves `done_at` to now. Both harmless; a `debug_assert!` on the status and `done_at = COALESCE(done_at, ?)` when ticking would be tidier.

## 5. What the feature builders will hit (summary)

- F10: S1 (Undo after delete), S2 (notes first), S3 (timeout wording), N5, N11.
- F11: S3 (it shows `complete`'s error text to the user and must tell cancel from failure; today it can only compare with `NO_ANSWER`). Otherwise `resolve`, `complete`, `label`, `token_threshold`, `estimate_tokens` and `store::actions` cover F11.md:71-75.
- F12: `open_actions_for` and `recurring_event_id` cover F12.md:18-20,93,125. No gap found.
- F13: reads the export folder only; nothing needed from foundations.

## 6. Not checked

- No app build, no Dev build, no Keychain access, no microphone (all out of scope for this review by instruction). The Keychain change is verified by code reading and the pure-function tests only; a real sign-in in Notewright Dev and an unchanged sign-in in Notewright remain for the Dev-build checklist.
- Clippy on the base branch was not run; the deny-level error is attributed to the base because its file is not in the diff.

VERDICT: CHANGES REQUIRED
