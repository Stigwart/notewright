# F10 review, round 1

Branch `feature/f10-actions` at `f664f5f` (7 commits on `release/f10-f13`), reviewed 6 December 2026 on macOS (arm64). The reviewer wrote none of this code. Everything below was run or read in the worktree `/Users/studavis/repos/meeting-recorder-wt/f10-actions`. The app was not built or run (not allowed in this round); anything that needs the app is marked so.

## 1. Gate results

| Gate | Command | Result |
|---|---|---|
| Rust tests | `cargo test --lib` in `frontend/src-tauri`, own temp folder with an `ffmpeg` link first on `PATH` | **625 passed, 0 failed, 5 ignored**, exit 0 (baseline 580: +45 F10 tests). |
| Rust lint | `cargo clippy --lib` | Exit **101**: 1 error, **151 warnings** (same count as foundations round 2). The error is the known `clippy::inherent_to_string_shadow_display` at `audio/capture/backend_config.rs:55` (file not touched). Under `src/fork` the only hit is the known `large_enum_variant` at `fork/export/service.rs:43`. `lib.rs` hits are at 9, 21, 33, 34, 250, 251, 675, 685, 718, 728–732; F10's lines are 733 and 826–835, none flagged (F10 passes `_app.handle()` without the extra `&`). **F10 adds no clippy warning or error.** |
| Rust format | `rustfmt --edition 2021 --check` on the 8 changed `src/fork` files | No output, exit 0. (`lib.rs` cannot be checked alone: rustfmt follows its `mod` lines into unformatted upstream files; none of its diffs are in fork files or F10 lines.) |
| Types | `npx tsc --noEmit` in `frontend` | No output, exit 0. |
| Frontend build | `pnpm run build` in `frontend` | Static export completed, exit 0; `/actions` is a static route (5.54 kB). |
| Frontend tests | each file alone with `bun test` (DEV-TESTING §4a loop) | **14 files pass, 68 tests, 0 fail** (baseline 13 / 60, plus `tests/lib/fork-actions.test.ts` with 8); `onboarding-summary-model.test.mjs` 0 pass 0 fail (no bun tests). |
| Dependencies | diff of `Cargo.toml`, `Cargo.lock`, `package.json`, `pnpm-lock.yaml` | Unchanged. |
| Leftovers | added lines: `TODO`, `FIXME`, `dbg!`, `println!`, `console.log` | None. Two `console.error` calls for background load failures, as the survey's §4.4 allows. |
| Forbidden files | migrations, `fork/llm.rs`, `fork/notes/**`, `summary/**`, `audio/**`, engines, `backend/` | Untouched. |

## 2. Acceptance criteria

| # | Criterion | Verdict | Evidence |
|---|---|---|---|
| 1 | Runs after a summary without user action; page shows running then result; none for cancelled, stale or preview | **MET by reading and tests; screen part NOT VERIFIABLE WITHOUT THE APP** | Hook only on `Ok(true)` (`summary/service.rs:551`; cancel/failure return earlier, `Ok(false)` stale at :553) → `export/hooks.rs:48` → `actions/service.rs:453`. Preview skipped in `extract` (:459) and `run` (:147), test `preview_meetings_are_skipped`. UI: `fork-actions` listener in `ForkActionsSection.tsx:192-208`. |
| 2 | Valid answer stored with owners, `owner_is_me`, resolved `due`, `due_text`, `at_seconds` | **MET** | `extract.rs` `parse_answer`; tests `a_clean_answer_is_read_with_every_field`, `owners_that_mean_me_are_stored_with_my_name`, `a_due_that_is_not_a_real_date_moves_to_the_wording`, `stamps_convert_to_seconds_and_bad_ones_become_null`; end to end `a_good_answer_is_stored_with_every_field`. |
| 3 | One retry with the error; two bad → `failed`, summary untouched, page text | **MET (Rust); page text by reading only** | `service.rs:384-406`; tests `a_bad_first_answer_is_retried_once_with_the_error` (2 calls, 2nd starts with 1st and has the error), `two_bad_answers_fail_and_leave_everything_as_it_was` (rows, decisions, summary row unchanged). Page: "Couldn't extract actions – Try again" at `ForkActionsSection.tsx:348-355`. |
| 4 | Checkbox line always my action, also on failure; model can change owner and due only | **MET** | `extract.rs:87-189`, saved before the model at `service.rs:261-266`; tests `notes_actions_exist_even_when_the_model_fails`, `no_model_chosen_fails_with_the_summary_message`, `the_model_can_change_a_checkbox_owner_and_due_date_only`, `a_model_item_pointing_at_a_checkbox_changes_only_owner_and_due`. |
| 5 | Re-extraction keeps edited, ticked, manual, deleted; adds only new | **MET** (within the spec's text-based rule; see N4) | `merge_notes` / `merge_model` (`extract.rs:590-691`); tests `re_extraction_keeps_edited_done_manual_and_deleted_items`, `decisions_follow_the_same_rules`, `a_notes_item_i_ticked_in_the_app_stays_done`, `model_items_repeating_my_notes_are_dropped`, end to end `re_extraction_keeps_my_changes_and_adds_only_new_items` (order: kept, then new). |
| 6 | Add, edit, delete, tick on the meeting page; persists, re-exports, survives restart | **Rust MET; UI NOT VERIFIABLE WITHOUT THE APP** | Commands `commands.rs:195-342` each call `service::changed` → event + `hooks::meeting_edited` (debounced). Tests `adding_and_changing_an_action_by_hand`, `decisions_are_added_and_changed`. Re-export depends on "Update files on edit" (see S1). |
| 7 | Open actions page: several meetings, Mine / Others', sorted, links | **MET by reading and helper tests; screen NOT VERIFIABLE WITHOUT THE APP** | `ForkOpenActions.tsx`; `forkGroupOpenActions`, `forkSortOpenActions` with bun tests (grouping, sort with and without dates). Link `router.push('/meeting-details?id=…')` (:49), jump via `forkJumpToTranscript`. |
| 8 | `summary.md` front matter valid YAML for any task text; `meeting.json`, `meetings.jsonl` fields; documented | **PARTLY MET** | Fields and types match §6 (`document.rs` `actions_yaml`, `actions_json`; `writer.rs:420`); tests `summary_front_matter_lists_actions_and_decisions_as_valid_yaml`, `meeting_json_lists_actions_and_decisions_with_the_same_keys`, `the_index_line_counts_open_actions`. I parsed the test's expected front matter with Ruby's YAML (Psych 3.1): every value round-trips. **Not** valid for every text: DEL and C1 control characters pass through unescaped and make the YAML unparseable (S3). Documented in `EXPORT-FORMAT.md`. |
| 9 | Long transcripts split; duplicates merged | **MET** | `transcript_budget`, `split_transcript` (`extract.rs:303-364`), `combine`; tests `a_long_transcript_is_split_at_line_ends_to_fit`, `a_long_transcript_is_sent_in_several_calls_and_merged`, `duplicates_across_pieces_are_merged`. |
| 10 | No content in logs; deleting a meeting deletes actions, decisions, run | **MET** | Every added `log::` call read (13): ids, counts, statuses, `sqlx::Error` causes only; the retry reason (which can quote the model's text via serde's error) is sent to the model, never logged. Test `deleting_a_meeting_deletes_its_actions_decisions_and_run`. |
| 11 | Works with local Ollama and a cloud model | **NOT VERIFIABLE WITHOUT THE APP** | Automated tests use a fake `Completer`; live check is on Stuart's checklist. |

## 3. Scope

Every changed file against F10.md "Files":

| File | Spec | OK? |
|---|---|---|
| `fork/actions/{extract,service,commands}.rs` | create | yes |
| `fork/actions/mod.rs` | change | yes (modules, `EVENT_ACTIONS`) |
| `src/lib.rs` | change | yes: service start (:733) and 10 commands (:826-835), first line tagged `// FORK: F10`; 8 spec commands + the 2 restore commands the spec asks for |
| `fork/export/hooks.rs` | change | yes, one line marked `// FORK: F10` |
| `fork/export/{document,gather,writer}.rs` | change | yes, small additive hunks |
| `app/meeting-details/page-content.tsx` (upstream) | change | yes; imports and hook marked; two lines of the fragment wrap unmarked (N8) |
| `components/ForkMeetingsHome.tsx` | change | yes |
| `ForkActionsSection.tsx`, `ForkActionRow.tsx`, `ForkOpenActions.tsx`, `app/actions/page.tsx`, `lib/forkActions.ts`, `tests/lib/fork-actions.test.ts` | create / add | yes |
| `docs/fork/{CHANGELOG,USER-GUIDE,EXPORT-FORMAT,DECISIONS,SPEC}.md` | change | yes |
| `docs/delivery/PROGRESS.md` | not listed | allowed (Definition of Done: "PROGRESS.md updated") |

No out-of-scope edits. **Existing test changed:** only the golden front-matter string in `document.rs` (`summary_md` test) gained `actions: []` and `decisions: []`; no line of any existing test was removed (`git diff` shows no removed lines in `.rs`/`.ts` other than two code lines in `page-content.tsx`, one import line and one comment). This extends coverage; nothing is weakened.

## 4. Behaviour deep-dive (notes behind the findings)

- **Trigger.** Correct as above. Extraction is spawned, never awaited by the summary or the export. `RUN_LOCK` (global `tokio::sync::Mutex`) gives one model run at a time; `Claim` (a set of meeting ids under a std mutex, never held across `.await`) drops a duplicate request (`Outcome::Busy`, tested). The run is marked `running` before it waits its turn, so a queued meeting shows "Finding…". Stale rows: `store::fail_running` at launch (`service.rs:440`), same pattern as the final-transcript queue.
- **Locks.** `EDIT_LOCK` is global (not per meeting) but is only held around the database reads and writes: in `save_notes`/`save_model` (`service.rs:318`, `:330`) and in each command around its store call (`commands.rs:224`, `239`, `256`, `275`, `293`, `307`, `326`). It is **never held across the model call**; the model call holds only `RUN_LOCK`, which no command takes. Lock order is always RUN → EDIT; commands take EDIT alone, nothing takes EDIT then RUN, so no deadlock. Ticking an action in another meeting during an extraction waits at most for one short transaction. No starvation concern: tokio's mutex is fair (FIFO).
- **Id reuse.** `merge_items` reuses the id of a row that the same store call deletes. The merge's "replaced" set (`!is_kept && origin == model`, or `notes`) is exactly the store's `REPLACEABLE_*` condition, and both read under `EDIT_LOCK`, so a reused id never collides with a row that stays (the store would refuse the whole transaction if it did). It helps the user: a row open in the inline editor keeps its React key and its save still finds the row. Safe.
- **Prompt and parse.** Strict structs (wrong types are errors, unknown fields ignored), per-item validation drops bad items, caps 50/30 applied after de-duplication. Budget = 80 % of the threshold minus system and fixed prompt (`transcript_budget`), correct; see N3 for the test.
- **Notes.** Code fences (``` and ~~~) skipped; `[N1]` numbering; overrides change owner, "mine", due, wording only; saved before the model call and again after it when the model changed something.
- **Export.** `at` exported as whole seconds rounded down: consistent with §6's integer example and with the `[mm:ss]` stamps the model is given. `due` string or null, `at` number or null, `[]` for empty, tombstones excluded (`store::actions`), `open_actions` = not done. `transcript.md`/`notes.md` front matter unchanged (tests).
- **Frontend.** The summary prop becomes a fragment with `SummaryPanel` first, stable across renders, so the editor does not remount. Listeners are cleaned up (`forkListenActions` returns the unlisten). All Tauri calls go through `lib/forkActions.ts`. Errors use `toast.error(title, { description })`. The jump reuses `forkFocusLine`/`useForkFocusLine` (the ⌘K mechanism) after mapping seconds to a segment id. Model text is rendered as React text only.

## 5. Findings

### Should-fix

**S1. With "Update files on edit" off, the extracted actions never reach the export.** `service.rs:475-477` calls `hooks::meeting_edited` after a run; `export/service.rs:430` returns early when `re_export_on_edit` is off. The first summary export (`export/service.rs:376-386`, "First summary: always export") runs immediately at `summary_completed`, before the extraction has finished, so `summary.md`, `meeting.json` and `meetings.jsonl` keep `actions: []` / `open_actions: 0` for good. The spec told the builder to use `meeting_edited`, so this is a spec gap, but it defeats the feature's purpose (AI tools reading the folder) for anyone with that switch off. *Fix:* treat the result of an automatic post-summary run like the first summary: add an export hook (e.g. `hooks::actions_extracted`) that re-exports an already exported meeting regardless of the switch when the run was started by `summary_completed`; keep `meeting_edited` for "Extract again" and hand edits. If Stuart prefers the files frozen with the switch off, record that as a decision and document it in `EXPORT-FORMAT.md` instead.

**S2. Finishing with items is not announced to screen readers.** `ForkActionsSection.tsx:338-361`: the `aria-live` region holds the running text, the failure and the empty text, but when a run ends with items the region simply empties, which screen readers do not announce. The spec (Security, performance, accessibility) requires status changes to be announced. *Fix:* put a visually hidden status line in the live region for the `items` state after a run (e.g. "Found 3 actions and 2 decisions."), shown only when the state changed from `running`.

**S3. YAML breaks on DEL and C1 control characters (AC8 "any task text").** `document.rs:115` `yq` is `serde_json::to_string`, which escapes only U+0000–U+001F, `"` and `\`. U+007F and U+0080–U+009F (except U+0085) are written raw, and YAML forbids them: Psych rejects `task: "bad <DEL> char"` with "control characters are not allowed". Model output is untrusted and now flows through this helper. *Fix (either):* strip control characters other than `\n`/`\t` in `Action::normalised`/`Decision::normalised` (one place, also protects the UI), or make `yq` escape U+007F–U+009F as `\uXXXX` (valid in both JSON and YAML double-quoted strings), with a test.

### Nits

- **N1.** `ForkActionsSection.tsx`: `hasNotes` is read only on load and on `fork-actions` events. A meeting with no summary stays hidden after I write my first notes until the page is reopened. *Fix:* also reload on the F9 notes-saved signal, or pass `hasNotes` from the page.
- **N2.** Focus after Delete falls to `<body>` (the row is gone). *Fix:* move focus to the next row's checkbox or to "Add action".
- **N3.** `service.rs` test `a_long_transcript_is_sent_in_several_calls_and_merged` asserts each prompt ≤ 2,000 tokens (the whole threshold), so losing the 20 % answer margin would not fail it. *Fix:* assert ≤ 1,600 (0.8 × threshold) for the first-attempt prompts.
- **N4.** (spec-level, worth a decision) Merging is by text. If I change the **text** of an extracted or notes action, the next extraction finds no kept row with the original text and adds the original again, so I get a duplicate. Likewise unticking in the app a line that is `- [x]` in my notes makes it replaceable, and the next run brings it back ticked. *Suggest:* raise with Stuart; one option is to remember the source text of edited rows and block on it too.
- **N5.** A checkbox line over 500 characters is silently not an action (`notes_actions` drops it on validation). *Fix:* truncate to 500 rather than drop, as the spec says every checkbox line is an action.
- **N6.** `fork_actions_delete_action`/`_decision` return `Ok(())` for an unknown id and the UI then says "Action deleted". Harmless; could return "This action no longer exists."
- **N7.** When summary + notes alone exceed 80 % of the model's limit, `MIN_PIECE_TOKENS` (200) still sends pieces that cannot fit. Rare with cloud models; possible with small Ollama contexts. *Fix:* fail with a plain message, or trim the summary in that case.
- **N8.** `page-content.tsx:278` (`summary={<>`) and `:314` (`</>} />`) are changed upstream lines without a `// FORK` marker; the comment above the section covers the block only.
- **N9.** Docs: CHANGELOG/USER-GUIDE "only adds new items" – untouched model items can also disappear when the model no longer returns them (that is the "Replaced" rule). `EXPORT-FORMAT.md` does not say that a meeting without a summary has no `summary.md`, so its actions are only in `meeting.json`.

### Merge notes for F11 / F13

All F10 edits to shared files are small, additive and unreformatted. Expect trivial textual conflicts at: the end of the fork block in `generate_handler!` (`lib.rs:826`); the next line after `service::start` calls (`lib.rs:733`); `hooks.rs` `summary_completed` (F11 adds its line in the same function); `MeetingDoc` fields after `notes` and the `meeting_json` keys before `"segments"` in `document.rs`, plus the golden front-matter test string; `page-content.tsx` where F11 will also put its menu/outputs inside the same `summary` fragment. No moved blocks.

## 6. Test quality

Every test listed in F10.md "Tests to write" is present (pure: prompt, clean/fenced/prose, wrong types, invalid items, stamps incl. beyond the recording, due, owner, checkboxes incl. fences, override, every merge rule, caps, duplicates; service: retry, two bad, notes after failure, preview, concurrent, long transcript; export: tricky strings, empty lists, `meeting.json` types, `open_actions`, tombstones via `gather`; commands: validation sentences; frontend: grouping, sort, overdue, due format). Assertions mostly have teeth: exact text, exact lists and orders, call counts, unchanged rows. Weak or missing: N3; no test for "very long text" in YAML (spec edge list); no test that an action edited during an extraction is kept (the reason `EDIT_LOCK` exists); no test for S3's characters.

VERDICT: CHANGES REQUIRED
