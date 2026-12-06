# Foundations review, round 2

Branch `feature/f10-13-foundations` at `94fb765`, reviewed 6 December 2026 on macOS (arm64). The reviewer wrote none of this code and did not do round 1. Round 1 is `docs/delivery/reviews/foundations-review-1.md` (at `a25d53b`); the fixes are `28916a5` (S1), `5f5ea7d` (S2), `115a750` (S3), `94fb765` (nits). The specs were read from `release/f10-f13` (`docs/specs/architecture-f10-f13.md` §3, §4, §8, §9 and `docs/specs/F10.md`), which were updated after round 1. Everything below was run or read in the worktree.

## 1. Gate results

| Gate | Command | Result |
|---|---|---|
| Rust tests | `cargo test --lib` in `frontend/src-tauri`, `ffmpeg` link first on `PATH` | **580 passed, 0 failed, 5 ignored**, exit 0 (round 1: 569; the 11 new tests are the restore, two-step replace, wrong origin, id clash, deleted meeting, run status, cancellation, classification and log-cause tests). |
| Rust lint | `cargo clippy --lib` | Exit **101**: 1 error, 151 warnings. The error is in `audio/capture/backend_config.rs:55`, not in this branch (see §2). Under `src/fork` the only warning is `large_enum_variant` at `fork/export/service.rs:43` (last changed in `67c48af`, before this branch). **0** clippy hits in any of the 12 `src/fork` files this branch changes. |
| Rust lint, error allowed | `cargo clippy --lib -- -A clippy::inherent_to_string_shadow_display` | Exit 0, the same 151 warnings: the deny-level lint is the only thing failing clippy. |
| Rust format | `rustfmt --edition 2021 --check` on the 12 changed `src/fork` files | No output, exit 0. |
| Types | `npx tsc --noEmit` in `frontend` | No output, exit 0. |
| Frontend build | `pnpm run build` in `frontend` | Static export completed, exit 0. |
| Frontend tests | each file alone with `bun test` (DEV-TESTING §4a loop) | **13 files pass, 60 tests, 0 fail**; `tests/lib/onboarding-summary-model.test.mjs` 0 pass 0 fail (no bun tests). Matches architecture §8 and the updated DEV-TESTING line. |
| Dependencies | diff of `Cargo.toml`, `Cargo.lock`, `package.json`, `pnpm-lock.yaml` against `release/f10-f13` | Unchanged. |
| Leftovers | added lines since `a25d53b`: `TODO`, `FIXME`, `dbg!`, `println!`, `console.log`; `unwrap()`/`expect(` outside `#[cfg(test)]` in `store.rs` and `llm.rs` | None. |

## 2. The clippy exit code

**Proven: it pre-dates the branch and the branch adds no clippy warning or error.**

- `git diff release/f10-f13...HEAD --stat -- frontend/src-tauri/src/audio` prints nothing; `git diff release/f10-f13 HEAD -- frontend/src-tauri/src/audio/capture/backend_config.rs` is 0 lines. The file is identical to the base.
- The error, verbatim from the log:
  `error: type audio::capture::backend_config::AudioCaptureBackend implements inherent method to_string(&self) -> String which shadows the implementation of Display` at `backend_config.rs:55:5`, lint `clippy::inherent_to_string_shadow_display`, "`#[deny(clippy::inherent_to_string_shadow_display)]` on by default".
- With that one lint allowed, clippy exits 0 with the same 151 warnings, so nothing else is deny-level.
- Every warning location was intersected with the branch's changed `.rs` files: 0 in all 12 `src/fork` files. `lib.rs` has 15 and `summary/service.rs` 9, none on a changed line: the changed hunks are `lib.rs` 600–602 and `service.rs` 213–225, 386–399, 583–723; the `service.rs` hits are at lines 25–35, 301, 348 (`too_many_arguments` on `process_transcript_background`, whose signature is identical on the base) and 560 (unused `error`, in unchanged code). Clippy was not run on the base itself; the attribution rests on the identical file and the line intersection.

## 3. Should-fix items from round 1

### S1 – Undo after deleting an extracted item: **FIXED**

`store.rs:439-461` `restore_action`, `583-608` `restore_decision`.
- **Tombstone only:** `UPDATE … SET deleted = 0 … WHERE id = ? AND deleted = 1`; a live row, an unknown id and a manual item (which leaves no row) all return `None`. Tested at `store.rs:1025-1039` and `1064-1068`.
- **Position preserved:** only `deleted` and `updated_at` change. The test puts the item between two others and checks it comes back in the middle (`store.rs:1014-1018`), and `restored == item` covers origin `notes`, `done`, `done_at`, `owner`, `due` and `at_seconds` (`store.rs:1001-1013`).
- **Transaction:** the update and the read-back share one transaction (`store.rs:440-459`); an early `return Ok(None)` drops it, which rolls back a no-op.
- **Attack:** restoring cannot create a duplicate of a later extraction, because the F10 merge drops new items whose text equals a tombstone's, so the tombstoned text is not re-added while the tombstone exists. A restored, untouched model/notes item becomes replaceable again, which is the correct state for it.

### S2 – Notes actions saved before the model call: **FIXED**

`store.rs:610-796`: `replace_notes_actions` and `replace_model_items`.
- **Atomic:** each runs in one transaction; every error path uses `?` before `commit`, so the dropped transaction rolls back.
- **Replaceable predicate vs kept rule:** `REPLACEABLE_ACTION = "deleted = 0 AND edited = 0 AND done = 0 AND origin = ?"` bound to `notes` or `model` (`store.rs:637`) is exactly the negation of `action_is_kept` (`model.rs:109-114`: deleted ∨ edited ∨ done ∨ origin ∉ {model, notes}) restricted to one origin. `REPLACEABLE_DECISION = "deleted = 0 AND edited = 0 AND origin = ?"` bound to `model` (`store.rs:639`) is the negation of `decision_is_kept` (`model.rs:118-120`). Both match F10.md's merge rules (kept = edited, done, manual, tombstone; the rest replaced). All three flags are `NOT NULL`, so no NULL hole. **No disagreement.**
- **Ordering:** new items go at `MAX(position)+1` over all rows (tombstones included), so they always follow every kept row; `replace_notes_actions` then renumbers the replaceable model actions after the new notes actions (`store.rs:716-731`). Positions only grow and every write is at or above the current maximum, so no two rows share a position; gaps are harmless because every read orders by `position, rowid`. Test `both_steps_in_either_order_give_kept_then_notes_then_model` (`store.rs:1368-1446`) runs both call orders on a meeting with every kind of row and checks the same order and unique positions; I also traced the F10 "notes, model, notes again" sequence by hand: still kept, notes, model.
- **Wrong origin rejected before any write:** checked before `pool.begin()` (`store.rs:698-700`, `756-761`); test `store.rs:1448-1471` (notes call with a model item; model call with a notes action, a manual action and a manual decision) asserts every row is unchanged.
- **Id collision:** an id held by a kept row, a tombstone or (for the notes call) a surviving model action fails on the primary key and the whole call, including its `DELETE`, rolls back. Tested for a manual action, a decision tombstone and a model action (`store.rs:1473-1508`).
- **Deleted meeting:** `meeting_exists` inside the transaction returns `Ok(false)` before any write (`store.rs:702-704`, `763-765`); tested `store.rs:1510-1533`.
- **Decisions' positions:** `replace_notes_actions` never touches `fork_decisions`; `replace_model_items` deletes only replaceable model decisions and appends, so kept decisions keep their positions (`store.rs:1359-1365`).
- **A `done` or `edited` model row is never removed or moved:** both the `DELETE`s and the renumbering `SELECT` use the replaceable predicate.
- **Tombstones:** never deleted (predicate has `deleted = 0`), never updated, and their ids cannot be reused (primary key). Not resurrected, not duplicated.
- `replace_extracted` is gone: no reference in code or in `docs/fork`; `model.rs:106-108` now names the two new functions. (This worktree's own `docs/specs/` still say `replace_extracted`, but the branch does not change those files, so the merge takes the updated `release/f10-f13` versions.)

### S3 – `fork::llm::complete` errors: **FIXED**

`llm.rs:30-52` `LlmError { Cancelled, TimedOut, Failed }`, `133-171` `complete`, `176-225` `classify` and `cause`.
- **No provider text in the returned error:** `complete` returns only the enum; `Display` is one of three fixed sentences (`llm.rs:42-50`), exactly architecture §4.1. Test `a_failed_call_is_a_plain_error_without_the_provider_s_reply` (`llm.rs:550-569`) serves a real HTTP 500 with a marker word and checks neither the marker nor `500` appears.
- **No provider text, prompt or answer in the log:** the one log line (`llm.rs:161-167`) has the model label, the enum, `cause()` and the error's byte length. `cause()` builds its output only from fixed strings and the ASCII digits after `"LLM API request failed with status "` (`llm.rs:198-225`); every other branch returns a fixed word, the fallback is `"other"`. Test `llm.rs:659-670`. (`llm_client.rs:444,482` themselves log only the provider, the status and the body length.)
- **Classification branches:** cancelled token → `Cancelled` whatever the text; otherwise only the three exact timeout prefixes → `TimedOut`; everything else → `Failed` (`llm.rs:185-193`). Conservative: an HTTP error whose body mentions "timed out" stays `Failed` (tested).
- **Timeout strings match the sources:** `summary/llm_client.rs:411` and `:427` `"LLM request timed out after {} seconds"`, `:468` `"LLM retry request timed out after {} seconds"`; the built-in model's sidecar `summary/summary_engine/sidecar.rs:387` `anyhow!("Request timed out after {:?}", timeout)`, which `summary_engine/client.rs:209` (`result?`) and `llm_client.rs:298` (`.map_err(|e| e.to_string())`) pass through unwrapped, giving `"Request timed out after 900s"`. All three are in `TIMEOUT_PREFIXES` (`llm.rs:176-180`).
- **Cancellation honoured and tested properly:** `a_call_cancelled_while_waiting_for_the_model_stops_at_once` (`llm.rs:582-608`) has a server that accepts and never answers, cancels after 50 ms and requires the result within 1 s. If the token were ignored the call would wait for the 300-second `REQUEST_TIMEOUT_DURATION` (`llm_client.rs:9`) and the `expect` would fail. It passes; `llm_client.rs:404-421` races the request against `token.cancelled()`.

## 4. Round 1 nits listed as fixed

| Nit | Status | Evidence |
|---|---|---|
| N2 cancellation test | FIXED | `llm.rs:582-608` (see S3). |
| N3 `extract_json` arrays | FIXED | `llm.rs:239-255` returns `None` when the first parsing value is an array; non-JSON brackets in prose are skipped. Test `llm.rs:327-341`. |
| N4 wrong origin into replace | FIXED | Rejected with nothing written (S2). |
| N5 delete returns the meeting id | FIXED | `store.rs:390-431`, `576-578` return `Option<String>`; one transaction reads and deletes. Test `store.rs:954-963`, `984-987`. |
| N6 ordering tie-break test | FIXED (first half) | `store.rs:1132-1176`: `aaa-oldest` is read first by the query, so only the start-date tie-break puts `new soon` first; the assertion can fail. The second half of round 1's N6 (a meeting whose start cannot be parsed) is still untested; see n4 below. |
| N9 DEV-TESTING counts | FIXED | `docs/fork/DEV-TESTING.md:76`: 13 files, 60 tests, the `.mjs` file explained, `analytics.test.ts` gone. Matches what I ran. |
| N12 `set_run` status | FIXED | `store.rs:831-836` rejects anything but the three statuses before writing; test `store.rs:1535-1543`. (The other half of N12, `set_done(true)` on a done action moving `done_at`, is unchanged; harmless.) |
| N1 `NO_MODEL` text | FIXED | `llm.rs:19-22` `"Please select a model in Settings first"` equals `frontend/src/components/EmptyStateSummary.tsx:63` and `:71` exactly, no full stop. |
| N7 keychain cfg gating | FIXED for what N7 named | See below. |

**Keychain gating, reasoned per build:**
- *macOS, normal and test:* `RELEASED_IDENTIFIER` and `legacy_service_for` (`#[cfg(any(target_os = "macos", test))]`, `keychain.rs:8,24`) and `identifier()` (`#[cfg(target_os = "macos")]`, `:37`) are all used by the macOS `imp` (`keychain.rs:71-106`). Clippy on this Mac reports nothing in `keychain.rs`.
- *Non-macOS, test:* `legacy_service_for` and `RELEASED_IDENTIFIER` are compiled and used by the test at `keychain.rs:232-238`; `identifier()` is gated out and has no other user. No dead code from these.
- *Non-macOS, normal:* all three are gated out. `IDENTIFIER` is still written by the public `init`, and `service_for` is `pub` in a `pub mod` chain of an `rlib`, so neither warns.
- *Caveat:* `COMBINED_ACCOUNT`, `Secrets`, `parse_secrets` and `serialize_secrets` (`keychain.rs:56-68`) are used only by the macOS `imp` and tests, so a non-macOS non-test build still warns on them. They are identical on the base (where the old `SERVICE` constant was dead too), so this is not new; but the commit message's "other builds raise no dead-code warnings" is not literally true (n1). Not compiled for another target: only `aarch64-apple-darwin` is installed.

## 5. Regression check on round 1's MET items

- **Migrations:** `git diff a25d53b..HEAD --stat -- frontend/src-tauri/migrations` is empty: unchanged since round 1.
- **Summary service:** `git diff a25d53b..HEAD --stat -- frontend/src-tauri/src/summary` is empty: untouched since round 1.
- **Keychain real identity:** `service_for("com.stigwart.notewright")` is `format!("{}.calendar", …)` = `com.stigwart.notewright.calendar` (`keychain.rs:18-20`, test `:220-229`); `tauri.conf.json:5` identifier is still exactly `com.stigwart.notewright`.
- **`forkActions.ts` mirror:** unchanged since round 1, and the Rust structs are unchanged too (the only `model.rs` change since round 1 is the doc comment at `:106-108`). Still field for field.
- **Scripts:** `scripts/` unchanged since round 1.

## 6. New findings

### Blockers

None.

### Should-fix

None.

### Nits

**n1** `94fb765` commit message and `keychain.rs:56-68`: "other builds raise no dead-code warnings" overstates it. `COMBINED_ACCOUNT`, `Secrets`, `parse_secrets`, `serialize_secrets` are still dead on a non-macOS, non-test build (as on the base). Fix if wanted: gate them with `#[cfg(any(target_os = "macos", test))]` like the others. No effect on the macOS app.

**n2** `llm.rs:176-180, 207-219`: the three timeout prefixes are written twice, in `TIMEOUT_PREFIXES` and in `cause()`'s table. Build the `cause()` timeout entries from `TIMEOUT_PREFIXES` (or check `classify` first) so a future fourth timeout text cannot be added to one list only.

**n3** `llm.rs:185-193`: `reqwest`'s `.timeout()` covers the whole response, so a timeout while reading the answer body arrives as `"Failed to parse LLM response: … operation timed out"` (`llm_client.rs:491-508`) and is classified `Failed`, not `TimedOut`. Unlikely (the non-streaming providers send headers and body together) and the conservative choice is defensible; the user sees "could not be reached or returned an error" instead of "did not answer". Mention it in the `classify` doc comment, or accept as is.

**n4** `store.rs:186-199`, test `1127-1190`: an unparseable meeting start (`parse_db_time` → `None`) sorts after every readable start among equal due dates, and this is still untested (second half of round 1's N6). Add one row with a garbage `created_at` and assert where it lands.

**n5** (for F10, not a defect) `store.rs:320-329`: Undo after deleting a **manual** item re-inserts it with `insert_action`, which appends it at the end of the meeting's list, not in its old place (F10.md "for a manual item it re-saves it"). Acceptable; F10's toast test should not expect the old position.

**n6** (for F10, not a defect) `set_run` (`store.rs:824-870`) and `insert_*` on a meeting that has been deleted fail with a foreign-key error (foreign keys are on: the cascade test passes), whereas the two replace functions return `Ok(false)`. F10's "meeting deleted mid-run → discarded quietly" must treat that error as quiet. A sentence in `set_run`'s doc comment would help.

**n7** (for F10, not a defect) The pure merge reads `actions_including_deleted` outside the replace transaction, so an edit made between the read and the write is still kept (the SQL re-applies the kept rule) but the de-duplication against it uses the older text; the worst case is one duplicate-looking item. F10 can read inside the run's critical section or accept it.

## 7. Does the API give F10 what `F10.md` needs?

Yes. Checked against the integration-branch F10.md: `fork::llm::{resolve, complete, LlmError, NO_ANSWER, NO_MODEL, estimate_tokens, extract_json}` and `ResolvedModel::{label, token_threshold}`; `store::{actions, decisions, actions_including_deleted, decisions_including_deleted, insert_*, update_*, set_done, delete_* (meeting id), restore_action, restore_decision, replace_notes_actions, replace_model_items, open_actions, open_actions_for, open_count, run, set_run, fail_running}`; doc comments defining "replaceable" and the order, as F10.md's merge section expects. No remaining gap; n5–n7 are notes for the F10 builder.

## 8. Not checked

- No app build, Dev build, Keychain access, microphone or real model call (out of scope by instruction).
- Clippy was not run on `release/f10-f13` itself; §2 rests on the identical file and the line-by-line intersection.
- No non-macOS compile; the keychain reasoning in §4 is by reading.

VERDICT: PASS
