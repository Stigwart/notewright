# F11 review, round 2

Reviewer: independent review agent (did not write the code, did not do round 1). Date: 6 December 2026.
Branch `feature/f11-quick-actions`, worktree `/Users/studavis/repos/meeting-recorder-wt/f11-quick-actions`, HEAD `49e3d0d`.
Fix commits reviewed: `abe5ff8..49e3d0d` (`git diff 21f11cd..HEAD`, 12 commits, 17 files, +1,445 / −220). Whole feature re-read where the fixes touch it (`git diff release/f10-f13...HEAD`, 33 files).
Platform: macOS (Darwin 25.6.0, Apple silicon). The app was not run; no microphone, Keychain, mail client, `mailto:` URL or real data was touched.

## 1. Gates (run by me)

| Gate | Command | Result |
|---|---|---|
| Rust tests | `cargo test --lib` in `frontend/src-tauri`, temp folder with `ffmpeg` link first on `PATH` | **664 passed, 0 failed, 5 ignored** (round 1: 640) |
| Rust lint | `cargo clippy --lib` | Exit 101 from the known deny lint `audio/capture/backend_config.rs:55`. 151 warnings, the same count as round 1. Only one under `src/fork`: the known `fork/export/service.rs:43`. The `lib.rs` warnings are at lines 9–34, 250–251, 675–732 (pre-existing); F11's `lib.rs` block is at 825–839. **No warning in any file F11 changed.** |
| Rust format | `rustfmt --edition 2021 --check` on `fork/quick_actions/*.rs` (incl. new `mail.rs`), `fork/export/{document,gather,hooks,settings,writer}.rs`, `fork/mod.rs` | No output, exit 0 |
| Types | `npx tsc --noEmit` in `frontend` | No output, exit 0 |
| Frontend build | `pnpm run build` in `frontend` | Exit 0. `/meeting-details` 585 kB / 816 kB first load; `/settings` 24.8 kB / 260 kB (round 1: 815 kB / 260 kB) |
| Frontend tests | each file on its own with `bun test` (DEV-TESTING §4a loop) | **14 files pass, 88 tests, 0 fail**; `onboarding-summary-model.test.mjs` has no bun tests. `fork-quick-actions.test.ts`: 28 tests (round 1: 14) |
| New dependencies | `Cargo.toml`, `Cargo.lock`, `package.json`, `pnpm-lock.yaml` | None changed |
| Leftovers | grep for `console.`, `TODO`, `FIXME`, `dbg!`, `println!` in F11 files | None |

## 2. Round-1 blocker and should-fixes

### B1 – mail failure logged the whole email: **FIXED**

- `commands.rs:335-337` logs only `mail_open_failure(&e)`, which is `format!("Could not open the mail app: {:?}", error.kind())` (`commands.rs:346-348`). The join error logs a fixed sentence (`:332`). The UI gets the fixed `MAIL_NOT_OPENED`.
- The test `a_mail_app_failure_is_logged_without_the_draft` (`commands.rs:355-364`) builds an `io::Error` with the launcher text `open` 5 produces and checks the line has no marker word and no `mailto`. It tests the helper, not the command (which cannot run without opening a mail app), but the command calls exactly that helper on its only failure branch, so the failing path is covered.
- I read every `log::` call in `fork/quick_actions/**`:
  - `settings.rs:394-397` (count only), `:402-405`, `:414-417`, `:430-433` log `store_error_kind`, which never prints the store error's text (`:443-453`; test `settings_file_errors_are_logged_without_the_file_s_text` proves a `serde_json` error that quotes the file is not printed).
  - `service.rs:201`, `:220`, `:308`, `mail.rs:44`, `commands.rs:154`, `:207`, `:231`, `:256`, `:280`, `:304` log the meeting id or output id plus a `sqlx::Error` (database errors; no row content) or a `gather::load` string (pre-existing export sentences).
  - `service.rs:268-282` logs action id, meeting id, time, `answer_chars` and, on failure, the returned error. Every error that can reach it is a fixed sentence: `LlmError` displays only three constants (`fork/llm.rs:42-49`), `llm::resolve` returns `NO_MODEL`, `input::build` names only the model label, and `clean` returns `REASONING_LEFT`/`EMPTY_ANSWER`.
  - `summary::processor::clean_llm_markdown_detailed` (now called by F11) logs only lengths.
- Errors returned to the UI that embed crate text: `fork_quick_actions_import`/`_export` (`commands.rs:75-77, 86, 114-116`) put the picked file's path and an `io::Error` in the toast. Not logged, the user's own path; acceptable. `parse_file` maps every `serde_json` error to a fixed sentence (`settings.rs:333, 345`), so an import file's content is never echoed.
- Frontend: no `console.*` in any F11 file.

### S1 – answers not cleaned like summaries: **FIXED**

- `service.rs:101-111` `clean()` calls the upstream `crate::summary::processor::clean_llm_markdown_detailed` and `contains_reasoning_marker` (both public there); nothing is re-implemented. `run_core` applies it before the length cap (`:149-150`). Tests: `reasoning_is_removed_from_the_answer`, `an_answer_wrapped_in_a_markdown_fence_is_unwrapped`, `an_answer_that_is_only_reasoning_is_the_empty_answer_error`, `reasoning_that_cannot_be_removed_is_refused`.
- `store.rs:200-204` `usable_as_summary(md)` = `!contains_reasoning_marker(md) && !clean(md).markdown.is_empty()`. Upstream `summary_is_renderable({"markdown": md})` (`summary/commands.rs:298-308`): `summary_contains_reasoning_marker` on an object with key `markdown` → `contains_reasoning_marker(md)`; then `clean_llm_markdown_detailed(md).markdown` non-empty. **Equivalent for every string**; I found no input where they differ for the `{markdown}` shape. `replace_summary` checks it first (`store.rs:237-239`); tests `text_the_summary_editor_could_not_save_is_refused`, `a_replaced_summary_passes_the_editor_s_save_check`.
- Paths: a run (and so Regenerate and Try again) is cleaned in `run_core`; Save to meeting saves the cleaned result; Replace summary is checked again in Rust whatever the frontend sends; opening a saved output shows stored text, which was cleaned when it was run (outputs saved before this fix exist only in Dev data). `fork_quick_actions_save_output` does not clean what it is given, but its only caller passes a run's result.
- Edge cases (same behaviour as generated summaries, by design of F11-l):
  - Unclosed `<think>`: the envelope regex does not match, the marker stays, the run fails with `REASONING_LEFT`.
  - Literal `<think>` or `</thinking>` in prose or inside a code block: refused as reasoning (false positive). A matched `<think>…</think>` in prose is silently removed. See nit N13.
  - Nested fences: only a fence that starts the answer with ```` ``` ```` or ```` ```markdown ```` and a trailing ```` ``` ```` is removed; an answer that is one bare ```` ``` ```` code block loses its fence (```` ```sql ```` keeps it). Same as summaries. Part of N13.

### S2 – Cancel never showed "Cancelled.": **FIXED**

- The panel's state is one pure reducer, `forkPanelStep` (`lib/forkQuickActions.ts:192-238`). `ForkQuickActionsMenu.tsx:83-91` routes every change through it (`dispatch` keeps `modelRef` and React state in step and sends the cancel when the reducer says so). The bun tests import the same function (`tests/lib/fork-quick-actions.test.ts:11, 266`), so they test the reducer the component uses.
- Cancel button → `cancel`: stopping, panel stays open, one cancel sent (`:219-221`); `failed "Cancelled."` → `cancelled`, shown with "You stopped this quick action. Nothing was kept." and **Try again** (`Panel:336-338, 378-381`).
- States × events, checked by hand:
  - `start` always replaces; `run()` refuses to start while `running` (`Menu:150`), so no double run.
  - `finished`/`failed` only apply when the run id matches the running panel (`:207, :210`), so a late answer of an earlier run, or of a run on another meeting, is never shown (test "Try again after a cancel…").
  - Close while running → question; Stop → stopping and closed, one cancel; Keep running → back. A run that finishes or fails while the question is open clears the question and shows the result or error (tests). Close while stopping just closes, no second cancel.
  - Error while "Stopping…": `failed` with another message → error panel. Fine.
  - Cancel racing completion: if the result arrives first, Cancel is a no-op on a result; if Cancel arrives first in Rust, `run_core` checks the token after the model call (`service.rs:146-148`) and returns "Cancelled.". If Cancel is sent after the notes flush but before Rust registers the run, the cancel is lost and the result is shown (nit N15).
  - Cancel during the notes flush: the reducer marks stopping; `run()` sees it and reports Cancelled without starting (`Menu:159-162`).
  - Leaving the page or changing meeting: the cleanup cancels a running run and resets the panel (`Menu:129-135`); the old run's late events no longer match a running panel. Listeners: the saved-output listener and the notes-check interval are removed in their cleanups.
- Not stuck, but see nit N14: after Stop closes the panel and while the run is still stopping, menu choices and **Open** on a saved output do nothing.

### S3 – mail command accepted any `mailto:`: **FIXED**

`mail.rs:69-114` `check_draft`: length ≤ 10,000; ASCII only; scheme `mailto:` (any case) at byte 0; address part split on `,`, each percent-decoded strictly and passed through `plausible_email`; query fields only `subject` and `body` (name any case, each once), values strictly decoded (only `encodeURIComponent`'s unreserved set and `%XX`; UTF-8 required); subject refuses any control character; body refuses controls except CR, LF, tab. `fork_quick_actions_open_mail` calls it before `open::that` (`commands.rs:328-329`), and it is the only call to `open` in `quick_actions`.

What I tried (a copy of `check_draft` compiled outside the repo with `rustc`, plus reading the code):

| Input | Result |
|---|---|
| `MaIlTo:?subject=Hi` | Ok (scheme case-insensitive, as mail apps are) |
| BOM + `mailto:…` | `BAD_ENCODING` (not ASCII) |
| NUL + `mailto:…`, leading space/tab | `NOT_A_DRAFT` |
| `mailto://x` | `BAD_ENCODING` (`/` not allowed raw) |
| `mailto:%0A` | `BAD_ADDRESS` |
| `?SUBJECT=x` | Ok (header names are case-insensitive) |
| `?Attach=x`, `?ATTACH=x`, `?attachment=…`, `cc`, `bcc`, `to`, `from`, `in-reply-to` | `BAD_FIELDS` |
| `subject` twice, `subject` + `Subject` | `BAD_FIELDS` |
| `%73ubject=` (encoded name) | `BAD_FIELDS` |
| `?`, `?&subject=…`, `?subject=Hi&`, `?subject` | `BAD_FIELDS` |
| encoded `&`, `?`, `=` inside a value (`a%26cc%3Deve%40x.com`) | Ok: they stay inside the value; raw `=` or `?` in a value is `BAD_ENCODING` |
| body `a%0D%0ABcc%3A%20eve%40x.com` | Ok: it is body text; the mail app puts it in the body, it cannot become a header (only the query's field names make headers) |
| `%00` in subject / body | `BAD_SUBJECT` / `BAD_ENCODING`; `%7F`, `%C2%85` (NEL) in subject → `BAD_SUBJECT` |
| overlong UTF-8 `%C0%AF`, surrogate `%ED%A0%80`, `%C3` alone, `%2`, `%zz` | `BAD_ENCODING` |
| addresses with encoded `,` `;` `<>` `"` space, trailing comma, empty address | `BAD_ADDRESS` |
| `#fragment` | `BAD_ENCODING` |
| length 9,993 | Ok; 10,007 → `TOO_LONG` |
| raw non-ASCII | `BAD_ENCODING`; percent-encoded emoji/accents → Ok |
| subject `%E2%80%A8` (U+2028 line separator) | **Ok** (nit N16) |
| address `%E2%80%AEa%40x.com` (right-to-left override) | **Ok** (nit N16) |
| address `a%3Fcc%3Deve%40x.com` (decodes to `a?cc=eve@x.com`) | Ok: `?`, `=` and `&` are legal in an address's local part and stay percent-encoded in the address part, which RFC 6068 clients do not split on. Not a finding. |

Consistency with the builder (`forkBuildMailto`, `forkQuickActions.ts:372-403`):
- It encodes every part with `encodeURIComponent`, whose unreserved set equals `left_as_is` (`mail.rs:117-119`); recipients are filtered with `forkPlausibleEmail`; the subject's whitespace and control characters (JS `\s` includes U+2028/2029/FEFF) become one space; the body keeps only tab, LF, CR of the control characters and its line breaks become CRLF. So every builder URL passes `check_draft`.
- Length: the builder keeps every URL ≤ 8,000 (`FORK_MAILTO_LIMIT`): recipients are dropped if they alone do not fit, then the subject is cut, then the body; I could not find a path that returns more than the limit. URLs are ASCII, so JS `.length` equals Rust `len()`. The Rust 10,000 gives headroom; consistent.
- The four shared example URLs (`mail.rs:179-184` and `fork-quick-actions.test.ts:137, 139, 147, 149`) are byte-identical; the cut-body example is built the same way on both sides (`'%C3%A9'.repeat(1327)` + `%E2%80%A6`, 7,995 characters).
- `plausible_email` (`mail.rs:152-167`) vs `forkPlausibleEmail` (`ts:311-318`): same rule (one `@`, non-empty sides, no whitespace, C0/C1 controls or `,;:<>()[]\"`, domain of ASCII letters, digits, `-`, `.` not starting or ending with `.`). One difference: JS `\s` also rejects U+FEFF, Rust `is_whitespace` does not. The JS side is the stricter one, so the builder still only produces accepted addresses.

## 3. Nits said to be fixed

| Nit | Status | Evidence |
|---|---|---|
| N2 – stored entry without an id got a new id per load | FIXED | `settings.rs:354-389`: an entry with an empty id is left out (not given a random id); test `a_stored_prompt_without_an_id_is_left_out` |
| N3 – one bad stored entry blocked every save | FIXED | same function leaves out invalid, duplicate-id, built-in-id, duplicate-name and past-50 entries; tests `invalid_stored_prompts_are_left_out_and_never_block_saving_the_others`, `stored_prompts_past_the_fiftieth_are_left_out`. See nit N17. |
| N4 – EXPORT-FORMAT `file` with the switch off | FIXED | `EXPORT-FORMAT.md` `outputs` row now states the earlier-file rule and that its text may be older |
| N5 – ASCII-only `COLLATE NOCASE` | FIXED | `store.rs:93-105` compares names in Rust with `settings::same_name` (trimmed Unicode lowercase) inside the transaction begun at `:84`; test `names_that_differ_only_in_non_ascii_case_are_the_same_output`. The table still has `UNIQUE(meeting_id, name)` (binary, `migrations/20261209000000_fork_quick_actions.sql:16`), which is weaker than the Rust check, so it cannot create a second row on its own. Race: two saves at once both read inside deferred transactions; in WAL mode the second to write fails with a busy/snapshot error ("The result could not be saved.") rather than inserting a duplicate, and the panel's `busy` flag stops one panel saving twice. Remaining gap: composed vs decomposed accents (NFC/NFD) are different names to `same_name` but one file on APFS; only reachable with unusual input. Not worth a finding. |
| N6 – one rule for "mine" | FIXED | `mail.rs:12-28` `my_emails`/`is_mine`, used by the prompt (`service.rs:163-182, 199`) and by Open in Mail via `fork_quick_actions_my_emails` → `forkMailRecipients`; tests on both sides |
| N7 – USER-GUIDE on duplicated built-ins | FIXED | `USER-GUIDE.md` new paragraph "A copy reads only what its 'Reads' setting says…" |
| N8 – over-limit drafts | FIXED | `forkBuildMailto` drops recipients / cuts the subject; toast says so (`Panel:256-266`); bun tests "a draft whose recipients alone…", "a subject too long…"; Rust `TOO_LONG` message is now specific |
| N10 – Keychain read for account emails | FIXED | `fork_quick_actions_my_emails` (`commands.rs:316-322`) → `calendar::service::accounts` (`fork/calendar/service.rs:69-75`) reads only the calendar settings store file; plus the meeting's own event account from the database. No Keychain call (unlike `fork_calendar_status`, which calls `service::client()`). Returns only connected-account addresses (the list Settings → Calendar shows) and the account of the meeting's matched event. The panel no longer calls `fork_calendar_status`. |
| N11 – missing tests | FIXED | Mail checks: 9 tests in `mail.rs`. Hook: `a_newly_generated_summary_ends_undo_replace` (`service.rs:516`) tests `forget_undo_after_new_summary`, which the hook spawns (the one-line wiring in `export/hooks.rs:47-48` is not under test). Pin: `replace_writes_what_the_app_s_own_summary_save_writes` (`store.rs:686-731`) runs upstream `update_meeting_summary` and F11's `replace_summary` on two fresh databases and compares **every column** of `summary_processes` (via `pragma_table_info` and `quote()`) plus `meetings.updated_at`. If upstream changes the stored `result` shape, writes another column, or stops touching the meeting, it fails. It would not catch upstream writing to another table. Good enough. |

Not claimed fixed and still open: N1 (`writer.rs:500` logs a path containing the meeting folder and action name), N9 (post-merge only), N12 (delivery-doc conflicts, see §6).

## 4. Regression and new-problem check

- Everything round 1 marked MET still holds: I re-read the changed parts of `service.rs`, `store.rs`, `settings.rs`, `commands.rs`, the panel and menu; the old tests still pass (664 total).
- Scope additions: `mail.rs` (new file inside `fork/quick_actions/`, keeps mail rules out of `commands.rs`), `fork_quick_actions_my_emails` (needed for N6/N10; reads no secrets), `settings::same_name` made `pub` (used by `store.rs` for N5). All acceptable and small. No upstream file changed in the fix commits apart from one line in `lib.rs` (inside the block marked `// FORK: F11`).
- Dead code: none (clippy clean for F11 files; every new TS export is used by the lib, components or tests).
- Duplication: the summary cleaner is reused, not copied. The address rule exists twice (Rust and TS) by necessity, with cross-references and shared examples.
- Docs: CHANGELOG, USER-GUIDE, EXPORT-FORMAT updated and accurate against the code. `docs/delivery/DECISIONS.md` has F11-a…F11-n; F11-i…F11-n match the code (`from_value`, `same_name`, reducer, `clean`, `mail.rs`, `forkBuildMailto`).
- Click-through: step 14/15 already match the reducer and labels ("Stopping…", "Cancelled.", "You stopped this quick action. Nothing was kept.", **Try again**, "Keep running"/"Stop"). Step 13 did not mention the truncated and recipients-dropped toasts; I added them (exact wording from `Panel:259-261`).

## 5. Acceptance criteria (F11.md)

| # | Criterion | Status |
|---|---|---|
| 1 | Menu: four built-ins + saved prompts; panel progress then result with the model's name | MET in code; screen NOT VERIFIABLE WITHOUT THE APP |
| 2 | Follow-up email: attendees by name, first person, actions when F10 data exists, never sends | MET for what code can show (attendees now exclude me by the shared rule); tone NOT VERIFIABLE WITHOUT THE APP and a real model |
| 3 | Copy, Regenerate, Save, Replace, Open in Mail, Cancel with confirms | MET in code (Cancel now shows the neutral "Cancelled." state, S2); screens NOT VERIFIABLE WITHOUT THE APP |
| 4 | Saved prompts create/edit/duplicate/delete/export/import, validation, any meeting | MET (logic); UI NOT VERIFIABLE WITHOUT THE APP |
| 5 | Outputs listed, survive restart, deleted with meeting, exported, stale file removed | MET (logic); list NOT VERIFIABLE WITHOUT THE APP |
| 6 | Replace summary undoable once, never after a new summary | MET (now also refuses text the editor could not save; pin test) |
| 7 | Missing/too-long input messages; `all` drops transcript with notice | MET |
| 8 | No meeting content, prompt or output in logs | MET (B1 fixed; all `log::` calls read, §2) |
| 9 | EXPORT-FORMAT documents outputs; old settings load with default on | MET (N4 corrected) |

## 6. Trial merges (no branch changed)

`git merge-tree --write-tree release/f10-f13 HEAD` (release at `f2475fc`, merge base `0efad9a`):

| File | Resolution |
|---|---|
| `docs/delivery/DECISIONS.md` | `git diff release/f10-f13 HEAD -- docs/delivery/DECISIONS.md` is purely the 14 appended rows F11-a…F11-n (this branch already carries D-10…D-12 from the integration branch). Taking the integration file and appending F11-a…F11-n is a complete resolution; it equals this branch's file. |
| `docs/delivery/PROGRESS.md` | Take the integration branch's version (it is the orchestrator's file and already records "F11 fix 1 … y (head `49e3d0d` …)"); then add the review-2 result. |

No code conflicts.

`git merge-tree --write-tree feature/f10-actions HEAD` (F10 at `0be86c7`; may move):

| File | Resolution |
|---|---|
| `fork/export/document.rs` | Keep both sides in every hunk (F10 `actions`/`decisions`, F11 `outputs`/`OutputDoc`; `meeting_json` keys; `sample_doc` fields; adjacent tests) |
| `fork/export/gather.rs` | Keep both: F10's `actions`/`decisions` fields and F11's `outputs` in `load`; both new tests |
| `src/lib.rs` | Keep both command blocks |
| `app/meeting-details/page-content.tsx` | Imports: keep all, merge the two `@/lib/summary-content` imports into one (`hasVisibleSummaryContent, parseSummaryContent`). Summary slot: use F11's `<div className="flex min-h-0 min-w-0 flex-1 flex-col">` instead of F10's fragment, with `SummaryPanel`, then `ForkActionsSection`, then `ForkMeetingOutputs`; check the layout in the Dev app |
| `docs/fork/CHANGELOG.md`, `DECISIONS.md`, `EXPORT-FORMAT.md`, `docs/delivery/PROGRESS.md` | Keep both additions (PROGRESS: take the integration version) |

Semantic check: F11 calls `crate::fork::actions::store::actions(pool, meeting_id)` and reads `task`, `done`, `owner`, `owner_is_me`, `due`, `due_text`; F10's head has the same function signature and those fields (`fork/actions/model.rs:25-43`). After the merge, N9 still applies (use `doc.actions`). The merged tree was not compiled.

## 7. New findings

No blockers. No should-fixes.

### Nits

- **N13.** `fork/quick_actions/service.rs:101-111` applies the summary rules to every answer, also "New document" ones: an answer that mentions `<think>`/`</thinking>` in prose or code is refused as "still contained its reasoning", and an answer that is a single bare ```` ``` ```` code block loses its fence. Consistent with summaries (F11-l) and required for Replace summary; for document outputs it is stricter than needed. Fix if it bites: refuse leftover markers only when the action's output is `replace_summary` (the Rust check in `replace_summary` already guards that path), and leave a bare code block alone. Otherwise leave as is.
- **N14.** After **Stop** closes the panel, the run stays `running/stopping` until Rust answers. Until then, choosing a quick action does nothing (`ForkQuickActionsMenu.tsx:150`) and **Open** on a saved output does nothing (`lib/forkQuickActions.ts:235`), with no message. Usually a fraction of a second, longer if the provider is slow to stop. Fix: in those two places, show a toast "The last quick action is still stopping." (or let `start`/`show-saved` replace a run that is already stopping; the run-id check already ignores its late answer).
- **N15.** A Cancel sent after the notes flush but before Rust registers the run (`service.rs:127` `Running::start`) finds nothing to cancel; the run continues and its result is shown after "Stopping…". Harmless (nothing is lost or stored). Fix if wanted: remember a cancel for a meeting with no run for a moment, or start the run before the flush.
- **N16.** `mail.rs:99` refuses control characters in the subject but not Unicode line/paragraph separators (U+2028/U+2029), and `plausible_email` (`mail.rs:152-167`, same on the TS side) accepts bidirectional-override characters (U+202A–202E, U+2066–2069) in an address. The builder never puts a separator in the subject (JS `\s` folds it), so the Rust gate is a little weaker than the builder; with RFC-conformant mail apps neither can add a header. Fix: in the subject also refuse `c.is_whitespace() && c != ' '`; refuse bidi controls in addresses on both sides (attendee addresses come from calendar invites other people write).
- **N17.** `settings.rs:354-389` leaves out unusable stored prompts and the next save writes the file without them, with only a count in the log. A prompt the user wrote is then gone for good, for example if a later version tightens the name rules. Fix: keep left-out entries under a separate key (or a backup file) instead of dropping them, or name them in the Settings card.
- Still open from round 1: **N1** (`fork/export/writer.rs:500` logs the full output path), **N9** (after the F10 merge), **N12** (delivery-doc conflicts, trivial, §6).

## 8. Not verified

Everything on screen (menu, panel states including the new Cancel flow, focus, outputs list, settings card, dialogs, toasts), Open in Mail with a real mail app, the `SummaryPanel` remount, model output quality, and the merged F10 + F11 tree compiling and laying out. These are in `docs/delivery/clickthrough/F11.md` (steps 13 and 14–16 cover the changed parts) for the Dev-app check.

VERDICT: PASS
