# F11 review, round 1

Reviewer: independent review agent (did not write the code). Date: 6 December 2026.
Branch `feature/f11-quick-actions`, worktree `/Users/studavis/repos/meeting-recorder-wt/f11-quick-actions`, HEAD `e776499`.
Diff reviewed: `git diff release/f10-f13...HEAD` (5 commits, 30 files, +4,978 / −6). Merge base `0efad9a`.
Platform: macOS (Darwin 25.6.0, Apple silicon). The app was not run; no microphone, Keychain, mail client or real data was touched.

## 1. Gates (run by me)

| Gate | Command | Result |
|---|---|---|
| Rust tests | `cargo test --lib` in `frontend/src-tauri` (temp `ffmpeg` link first on `PATH`) | **640 passed, 0 failed, 5 ignored** (baseline 580; +60 new) |
| Rust lint | `cargo clippy --lib` | Exit 101 from the known deny lint `audio/capture/backend_config.rs:55` (unchanged). 151 warnings in total; the only one under `src/fork` is the known `fork/export/service.rs:43`. **No warning or error points at any file F11 changed** (the `lib.rs` warnings are at lines 9–34, the pre-existing perf macros; F11's `lib.rs` edit is at 825–838). |
| Rust format | `rustfmt --edition 2021 --check` on `fork/quick_actions/*.rs`, `fork/export/{document,gather,hooks,settings,writer}.rs`, `fork/mod.rs` | No output, exit 0 |
| Types | `npx tsc --noEmit` in `frontend` | No output, exit 0 |
| Frontend build | `pnpm run build` in `frontend` | Exit 0. `/meeting-details` 585 kB / **815 kB** first load; `/settings` 24.8 kB / 260 kB |
| Bundle comparison | same build of `release/f10-f13` (extracted with `git archive` into the scratchpad, same `node_modules`) | `/meeting-details` 581 kB / 809 kB; `/settings` 23.3 kB / 257 kB. **F11 adds about 6 kB to the meeting page and 3 kB to Settings**: the panel reuses BlockNote, which the page already loads. |
| Frontend tests | each file on its own with `bun test` (DEV-TESTING §4a loop) | **14 files pass, 74 tests, 0 fail**; `onboarding-summary-model.test.mjs` has no bun tests (as before). Baseline 13 files / 60 tests + new `fork-quick-actions.test.ts` (14 tests). |
| New dependencies | diff of `Cargo.toml`, `Cargo.lock`, `package.json`, `pnpm-lock.yaml` | None changed. `open` is already a dependency (`Cargo.toml:126`) and already used by `fork/calendar/google.rs:230`, `fork/export/commands.rs:80`, `fork/autorecord/commands.rs:154`. |

## 2. Acceptance criteria

| # | Criterion | Status | Evidence |
|---|---|---|---|
| 1 | Menu shows four built-ins and saved prompts; panel shows progress then result with the model's name | MET in code; NOT VERIFIABLE WITHOUT THE APP for the screen | `ForkQuickActionsMenu.tsx:221-239` (built-ins, separator, saved, separator, "Manage quick actions…"); `ForkQuickActionPanel.tsx:317-324` ("Writing… This can take a minute.", "Written by <model>", `aria-live="polite"`); `builtin.rs` test `there_are_four_built_ins_with_the_spec_s_ids`; `service.rs` test `a_run_returns_the_trimmed_answer_with_the_model_and_output_kind` |
| 2 | Follow-up email: attendees by name, first person, lists actions when F10 data exists, never sends | MET for what code can show; tone and content NOT VERIFIABLE WITHOUT THE APP and a real model | Prompt `builtin.rs:14-22`; header with attendees and "Me:" `input.rs:73-86` (test `the_header_names_the_meeting_the_date_the_attendees_and_me`); actions included `input.rs:127-129` (test `the_email_and_slack_built_ins_also_get_the_actions`); nothing sends: Open in Mail only opens a `mailto:` draft |
| 3 | Copy, Regenerate, Save to meeting, Replace summary, Open in Mail, Cancel behave as specified, with confirms | **NOT MET (Cancel)**; others MET in code | Copy/toast "Copied" `Panel:181-189`; Regenerate without confirm `Panel:382-386`; Save confirm "Replace the saved Follow-up email?" `Panel:417-424`; Replace confirm text exact `Panel:425-432`; Open in Mail `Panel:244-273`. Cancel: the specified neutral "Cancelled." state is never visible because Stop also closes the sheet (finding S2). |
| 4 | Saved prompt create/edit/duplicate/delete/export/import; validation messages; runs on any meeting | MET (logic); UI NOT VERIFIABLE WITHOUT THE APP | `settings.rs` tests: `names_must_be_one_to_sixty_characters_after_trimming`, `names_the_file_name_sanitiser_would_change_are_rejected_saying_why`, `no_path_separator_or_parent_reference_can_pass_validation`, `prompt_input_and_output_are_checked`, `duplicate_names_are_rejected_ignoring_case_including_built_ins`, `saving_assigns_ids_trims_and_edits_in_place`, `built_ins_cannot_be_edited_or_deleted`, `at_most_fifty_prompts`, `import_adds_valid_entries_with_new_ids_and_reports_counts`, `a_file_of_the_wrong_shape_is_rejected_and_changes_nothing`, `an_invalid_entry_rejects_the_whole_file`, `import_never_goes_over_fifty`, `export_then_import_round_trips` |
| 5 | Outputs listed, survive restart, deleted with meeting, exported as `outputs/<name>.md` + `meeting.json` `outputs`; deleted one's file removed at next export | MET (logic); list on screen NOT VERIFIABLE WITHOUT THE APP | `store.rs` tests `saving_the_same_name_again_replaces_the_output_ignoring_case`, `outputs_are_listed_by_name_per_meeting`, `outputs_and_undo_go_with_the_meeting` (cascade via real migrations); `writer.rs` tests `saved_outputs_are_written_to_the_outputs_folder_and_listed_in_meeting_json`, `a_deleted_output_s_file_goes_at_the_next_export_and_nothing_else_does`, `the_outputs_folder_goes_when_its_last_file_does`; `document.rs` tests `output_file_has_front_matter_with_action_and_model`, `meeting_json_lists_outputs_and_an_empty_list_when_none` |
| 6 | Replace summary undoable exactly once, never after a newly generated summary | MET | `store.rs` tests `replace_keeps_the_old_summary_and_undo_restores_it_exactly_once` (byte-for-byte restore), `a_second_replace_keeps_only_the_summary_just_before_it`, `clearing_forgets_the_kept_summary`, `replace_is_one_transaction`; hook `export/hooks.rs:47-48` → `service.rs:271-291`. The hook itself is not under test (nit N11). |
| 7 | Missing / too-long inputs give the specified messages; `all` drops transcript with notice | MET | `input.rs:164-198`; tests `missing_material_gives_the_specified_messages`, `all_drops_a_transcript_that_does_not_fit_and_says_so`, `too_long_inputs_fail_with_the_model_s_name`, `the_margin_is_twenty_percent_of_the_threshold` |
| 8 | No meeting content, prompt or output in logs | **NOT MET** | `commands.rs:323-324` logs the `open` crate's error, which on a launcher failure contains the whole `mailto:` URL (finding B1). All other new `log::` calls log ids, counts, statuses or causes only. |
| 9 | `EXPORT-FORMAT.md` documents output files and fields; old `export_settings.json` without `export_outputs` loads (default on) | MET (one inaccuracy, N4) | `EXPORT-FORMAT.md` diff (layout, update rules, front matter, `outputs` row); `export/settings.rs` test `settings_saved_before_quick_actions_export_outputs` |

## 3. Scope

Every changed file against F11.md "Files":

| File | In list? | Judgement |
|---|---|---|
| `fork/quick_actions/{mod,builtin,settings,input,store,service,commands}.rs` | Yes (create) | OK |
| `frontend/src/lib/forkQuickActions.ts`, `components/ForkQuickActionsMenu.tsx`, `ForkQuickActionPanel.tsx`, `ForkMeetingOutputs.tsx`, `ForkQuickActionSettings.tsx`, `tests/lib/fork-quick-actions.test.ts` | Yes (create) | OK |
| `fork/mod.rs`, `src/lib.rs` | Yes | One line and a 14-line block, marked `// FORK: F11` |
| `fork/export/{document,gather,writer,settings,hooks}.rs`, `components/ForkExportSettings.tsx` | Yes | Fork files; additions marked |
| `app/meeting-details/page-content.tsx` | Yes | Upstream file: 3 imports, a 9-line reload callback, the menu mount, a wrapper `<div>`, a `key` and the outputs mount; every addition marked (the closing `</div>` sits on the line after a marked one). Small. |
| `app/settings/page.tsx` | Yes (Templates tab mount) | Mount plus the `?tab=` reader (see iii). Marked. |
| `docs/fork/{CHANGELOG,USER-GUIDE,EXPORT-FORMAT,DECISIONS,SPEC}.md` | Yes | OK |
| `docs/delivery/DECISIONS.md`, `docs/delivery/PROGRESS.md` | Not in F11.md, but required by PROGRESS.md "minor choice … log it in DECISIONS.md" and "PROGRESS.md updated" | Acceptable (see v) |

Nothing touched under migrations, `fork::llm`, `fork/actions/**`, `summary/**`, `audio/**`, `backend/`.

The extra items:

- **(i) `fork_quick_actions_open_mail` (F11-a).** Acceptable in principle and better than the alternatives: `open_external_url` (`api/api.rs:~1180`) accepts https only, and widening it would loosen an upstream security control. It reuses the `open` crate, no new dependency. But it must be fixed: it logs the URL on failure (B1) and its Rust-side check is too loose (S3).
- **(ii) `settings/page.tsx` reading `?tab=`.** Acceptable. Five marked lines; only accepts a tab value that exists in `GROUPS`; needed for "Manage quick actions… (opens Settings → Templates)".
- **(iii) `ForkConfirm` inside `ForkQuickActionPanel.tsx`.** Acceptable. It is a thin wrapper on the existing `ui/dialog`, shared by the three F11 components; putting it in the panel file avoids a new file outside the list.
- **(iv) `key` remount of `SummaryPanel` (F11-f).** Acceptable as a two-line, marked change; it avoids the editor flagging freshly loaded text as an unsaved edit. It must be checked in the Dev app (click-through steps 22–27), including that the model-settings registration and template selector still work after a remount.
- **(v) Delivery docs.** Acceptable, but they now conflict with `release/f10-f13`, which moved on with orchestrator commits (`git merge-tree release/f10-f13 HEAD`: conflicts in `docs/delivery/DECISIONS.md` and `docs/delivery/PROGRESS.md`, both one-line appends; trivial).

## 4. Builder decisions

- **F11-a – own `open_mail` command.** Approach sound; `open` is a real, existing dependency used by the calendar sign-in. The URL is built only by `forkBuildMailto` (`forkQuickActions.ts:228-264`) from parts each passed through `encodeURIComponent`, so model output or attendee data cannot add a header: `&`, `?`, `=`, `,` and newlines are encoded, and `forkParseEmail` collapses whitespace in the subject. Tested in `every part of the mailto URL is percent-encoded`. Rust check `is_mailto` (`commands.rs:331-337`): case-insensitive scheme, rejects leading spaces/control characters (they make `get(..7)` differ), rejects any whitespace or control character, length ≤ 10,000. It does **not** restrict what follows `mailto:`: `mailto:?attach=/etc/passwd`, `mailto:x?attachment=…`, arbitrary header names and non-ASCII are accepted, so the command is a general "open any mailto" primitive for any code in the webview (S3). Failure logging leaks the URL (B1).
- **F11-b – duplicated save SQL.** Line by line against `SummaryProcessesRepository::update_meeting_summary` (`database/repositories/summary.rs:21-67`): same meeting-exists check, same `UPDATE summary_processes SET result = ?, updated_at = ? WHERE meeting_id = ?` with `Utc::now()`, same `UPDATE meetings SET updated_at`. Differences: upstream rolls back when no `summary_processes` row is updated (F11 refuses earlier with "This meeting has no summary yet."), and the upstream **command** (`summary/commands.rs:93-108`) first rejects summaries that are not renderable or contain `<think>` markers; F11 has no such guard (S1). Stored shape: `{"markdown": …}`. Generated summaries store `markdown` plus `english_cache`, `reasoning_stripped`, `normalization_fallback` (`summary/service.rs:158-170`); the editor stores `{markdown, summary_json}`. All readers take `markdown` (`fork::export::summary_md::extract`, `parseSummaryContent`, search via the table trigger and dirty flag). Dropping `english_cache` is what a hand edit does too. Undo restores the stored string byte for byte (pinned by `replace_keeps_the_old_summary_and_undo_restores_it_exactly_once`), so a `{markdown, summary_json}` summary comes back intact. If upstream later changes what a save writes (another column, an index update inside the repository function), F11 will silently diverge; nothing pins the equivalence (N11). A compensating design (insert undo row, call the upstream function, delete the undo row if it fails) is possible but not atomic across a crash; the builder's transactional version is the better trade. **Sound, with S1 and a pin test.**
- **F11-c – extras only for the built-ins.** Sound and documented, but a duplicated Follow-up email silently loses notes, actions and Open in Mail; say so in `USER-GUIDE.md` (N7).
- **F11-d – whole-file rejection on an invalid entry.** Consistent with F11.md: "validates every entry", "rejected with a clear message and changes nothing"; duplicate names are still skipped and counted. Sound.
- **F11-e – menu in its own row; greyed during any recording.** Sound: `ForkMeetingHeading.tsx` is not in the list, and greying out during any recording is stricter than the spec, not looser.
- **F11-f – module-level signal and remount.** Sound; follows F9's pattern. Needs the Dev-app check above.
- **F11-g – two-click delete in Settings.** Sound; matches the Templates card and keeps BlockNote out of the Settings bundle (confirmed: Settings grew only 3 kB).
- **F11-h – `meeting.json` lists outputs with the switch off.** Sound. With the switch off no output **text** is exported: `meeting.json` carries only name, model, updated and `file` (`document.rs` `meeting_json`). `file` is set only when a file from an earlier export still exists, the same rule the other per-file switches use (`writer.rs:368-371`). Architecture §6 adds the `outputs` array without tying it to the switch. One doc sentence is inaccurate (N4).

## 5. Behaviour checks (by reading code and tests)

- One run per meeting: `service.rs:27-60` (guard freed on drop, also on error or panic); tests `a_second_run_on_the_same_meeting_is_refused_and_another_meeting_is_not`, `preparation_errors_are_returned_and_free_the_meeting`. Cancel during material gathering and during the model call: tests `cancelling_while_the_material_is_gathered_stops_before_the_model`, `cancelling_stops_the_run_with_cancelled`. Previews rejected in the command and in `run_core`.
- Input assembly per kind, fit with 20% margin (`threshold*4/5`), `all` drops the transcript with "Transcript left out: too long for this model.", other kinds error naming the model: as specified.
- Empty answer "The model returned nothing."; 100,000-character cap with notice; `save_output` refuses longer text. As specified.
- Built-in prompts match the F11.md table (test `prompts_say_what_the_spec_requires`); every run's system prompt has the shared rules (`input.rs:10-12`).
- Saved-prompt names: the sanitiser is asked character by character (`settings.rs:48-86`); `/`, `\`, `:`, `*`, `?`, `"`, `<`, `>`, `|`, control characters, leading dot, trailing dot or space, double spaces are all refused. I tried to get a separator or `..` to the writer: names are validated on save (prompt) and again in `fork_quick_actions_save_output` (`commands.rs:186`), and the writer passes the stored name through `sanitize_title` again (`writer.rs:468`), test `output_names_can_never_leave_the_outputs_folder` (`"../../evil"` lands as `outputs/evil.md`). No path reaches outside `outputs/`.
- Import: 1 MB size check before reading (`commands.rs:76-84`), `deny_unknown_fields` on file and entries, version check, no path taken from the file.
- Outputs upsert with `COLLATE NOCASE` (ASCII only; N5). Stale removal: only `.md` files directly in `outputs/`, not hidden, via the existing `move_to_trash` (NsFileManager); folder removed when empty; nothing removed when the switch is off. Test covers sub-folder, `.txt`, hidden `.md` and a sibling file.
- `export_outputs` default true for old files: `#[serde(default)]` on the struct plus `Default` impl; tested.
- Undo cleared on `summary_completed`; replace and undo refused while status is `PENDING`/`processing`; UI also refuses while generating or while the editor has unsaved edits.
- `meeting_edited` after save/delete output, replace, undo; `fork-quick-outputs` event after save/delete output.
- Nothing is sent anywhere except through `fork::llm::complete` (the configured summary provider). Open in Mail only opens a draft.
- **Model answers are not cleaned** the way summaries are (S1).

## 6. Quality

- Conventions (survey §4): commands `fork_quick_actions_*`, generic over `R: Runtime`, `try_state` pool, plain-English errors, causes logged with the meeting id; invoke wrappers in `lib/forkQuickActions.ts`, no direct `invoke` in components except two existing calendar/notes reads (`fork_calendar_for_meeting`, `fork_calendar_status`, `fork_notes_get`), which mirror existing components.
- Rendering: read-only BlockNote (`Panel:100-115`) via `tryParseMarkdownToBlocks`. BlockNote 0.36 converts Markdown with `remark-rehype` without `allowDangerousHtml` and parses the HTML in a detached document (`createHTMLDocument`), so raw HTML in model output is neither kept nor executed. "Show source" is a React-escaped `<pre>`. Safe.
- Logging: every new `log::` call read. Only B1 leaks content. `writer.rs:500` logs the path of an output file that could not be trashed; the path contains the meeting folder name (date and title) and the action name. Existing export logging already logs meeting folder paths (`export/service.rs:191-194`, `509`), so it is consistent; logging the meeting id instead would be better (N1).
- Accessibility: Radix sheet traps focus; Escape and outside click while running ask "Stop this quick action?"; focus returns to the menu button (`onCloseAutoFocus`); progress in `aria-live="polite"`; icon buttons labelled ("Open <name>", "Delete <name>"); form fields labelled, errors linked with `aria-describedby`; disabled menu reachable by keyboard for its tooltip.
- No TODOs, debug prints or commented-out code in the diff. No dead code found.
- Docs: accurate except N4 and N7.

## 7. Tests

Every test group in F11.md "Tests to write" is present, and the assertions check exact values, not just `is_ok()`. Missing edge cases: `is_mailto` with `attach=`/`attachment=`, a leading space or tab, and non-ASCII; the `summary_completed` hook path (only `store::clear_undo` is tested); a pin test of F11's summary write against `update_meeting_summary`; an answer containing `<think>…</think>` or a fenced ```` ```markdown ```` block (after S1); command-level checks in `fork_quick_actions_save_output` (name validation, length cap).

## 8. Trial merge with F10

`git merge-tree --write-tree feature/f10-actions HEAD` (neither branch changed). F10 head `f664f5f`; both branches share merge base `0efad9a`.

| File | Conflict | Difficulty |
|---|---|---|
| `fork/export/document.rs` | 4 hunks: `MeetingDoc` fields (F10 `actions`, `decisions` vs F11 `outputs` + `OutputDoc`), `meeting_json` keys, `test_support::sample_doc` fields, adjacent new tests | Easy: keep both sides in every hunk |
| `fork/export/gather.rs` | `load` struct fields; adjacent new tests | Easy: keep both |
| `src/lib.rs` | command lists | Easy: keep both blocks |
| `app/meeting-details/page-content.tsx` | imports (both import from `@/lib/summary-content`: merge into one line); summary wrapper (F10 `<>…</>` vs F11 `<div className="flex … flex-col">`) | Easy–moderate: use F11's `div` and put both `ForkActionsSection` and `ForkMeetingOutputs` inside it, then check the layout in the Dev app (the summary editor now shares its column with two sections) |
| `docs/fork/CHANGELOG.md`, `DECISIONS.md`, `EXPORT-FORMAT.md` | adjacent additions | Easy: keep both |
| `fork/export/writer.rs`, `hooks.rs`, `docs/fork/SPEC.md`, `USER-GUIDE.md`, `docs/delivery/PROGRESS.md` | auto-merged | – |

Semantic checks that would not show as text conflicts:
- `MeetingDoc`/`FileRefs` literals: in the merged tree all literals are in `document.rs`/`gather.rs`/`writer.rs` (inside the hunks above) or use `sample_doc()` (`final_transcript/service.rs:505`, F11's `with_outputs`, F10's `with_items`); once the hunks keep both sides, it should compile. Not compiled by me.
- Front matter: F10 adds `actions:`/`decisions:` only when `kind == "meeting-summary"`, so F11's exact `output_md` expectation (`ends_with("updated: …\naction: …")`) still holds.
- `hooks.rs` `summary_completed`: merged order is F11 (clear undo), export, F10 (extraction). Replace/undo call `meeting_edited`, and F10 extracts only from `summary_completed`, so Replace does not re-run extraction, as specified.
- After the merge `gather::load` loads actions into `doc.actions`, and F11's `prepare` loads them again (N9).

## 9. Findings

### Blocker

**B1. Open in Mail failure logs the whole email.** `frontend/src-tauri/src/fork/quick_actions/commands.rs:323-324`
`log::error!("Could not open the mail app: {}", e)` prints the `open` crate's error. In `open` 5.3.3 a launcher that exits non-zero gives `format!("Launcher {cmd:?} failed with {:?}", status)` (`open-5.3.3/src/lib.rs:316`), and `cmd` includes the argument: the full `mailto:` URL with attendee addresses, subject and percent-encoded body. `/usr/bin/open` exits non-zero when no app handles `mailto:`. This breaks acceptance criterion 8 and the privacy rule (architecture §9).
Fix: log without the error text, e.g. `log::error!("Could not open the mail app: {:?}", e.kind())`, and keep the user message as it is.

### Should-fix

**S1. Model answers are not cleaned like summaries, so Replace can store `<think>` blocks.** `frontend/src-tauri/src/fork/quick_actions/service.rs:133-137`, `commands.rs:248-253`
Summaries pass through `summary::processor::clean_llm_markdown_detailed` (strips `<think>/<thinking>` envelopes and a wrapping ```` ```markdown ```` fence) and the editor's save refuses text with reasoning markers (`summary/commands.rs:298-317`). Quick-action answers go out raw: a reasoning model (custom OpenAI endpoint, built-in model) shows its reasoning in the panel, saves it to the meeting and the export, and "Replace summary" writes it into `summary_processes`. After that, saving any hand edit of the summary fails with "Summary contains no visible content or model reasoning markers and was not saved."
Fix: in `run_core`, run the answer through `crate::summary::processor::clean_llm_markdown_detailed`, return "The model returned nothing." if nothing visible is left, and refuse (or strip) a remaining `contains_reasoning_marker`; apply the same check in `fork_quick_actions_replace_summary`. Add tests for a `<think>` answer and a fenced answer.

**S2. Cancel never shows the "Cancelled." state.** `frontend/src/components/ForkQuickActionPanel.tsx:275-281` (with `ForkQuickActionsMenu.tsx:142-149`)
The Cancel button opens "Stop this quick action?"; Stop calls `onCancelRun()` and then `onClose()`, so the sheet closes before the run returns "Cancelled." The cancelled view (`Panel:340-342`, "You stopped this quick action. Nothing was kept." with "Try again") can never be seen. F11.md: "the panel shows it as a neutral state". If the run finishes while the question is open, Stop also throws away a finished result without saying so.
Fix: for the Cancel button, cancel and keep the sheet open (it then shows "Cancelled." and Try again); keep cancel-and-close for Escape, the close button and outside clicks. In `answerQuestion`, if the state is no longer `running`, just close the question.

**S3. The Rust check on `fork_quick_actions_open_mail` accepts any mailto content.** `frontend/src-tauri/src/fork/quick_actions/commands.rs:331-337`
The TypeScript builder is safe, but the command hands any `mailto:` string to the OS: `mailto:?attach=/Users/…/file`, `mailto:x?attachment=…`, unknown header names and non-ASCII all pass. Some mail clients honour attachment parameters. The command should enforce what the meeting page builds, not just the scheme (the brief for this review and F11.md's "imported/model output is untrusted" rule).
Fix: require ASCII; split once on `?`; the address part may contain only unreserved characters, `%XX` and `,`; the query may contain only `subject=` and `body=`, each at most once, each value only unreserved characters and `%XX`; refuse `%0A`/`%0D` in the subject. Add tests for `attach=`, `attachment=`, `cc=` (if not allowed), duplicate keys, a leading space or tab, and non-ASCII.

### Nits

- **N1.** `fork/export/writer.rs:500` logs the full path of an output file it could not trash (meeting folder name and action name). Consistent with existing export logs, but logging the meeting id and "an output file" would be kinder to the privacy rule.
- **N2.** `fork/quick_actions/settings.rs` `from_value` gives a stored entry without an id a new random id on every load, so the menu's id and the run's id differ and the run says "This quick action no longer exists." Only reachable with a hand-edited file; persist the id or derive it from the name.
- **N3.** `settings.rs` `save()` validates every stored prompt, so one invalid stored entry (hand edit, or a future rule change) blocks every save with an error about another prompt. Consider dropping or naming the bad entry on load.
- **N4.** `docs/fork/EXPORT-FORMAT.md` `outputs` row says `file` is "null when it has not been written ("Quick-action outputs" unticked)". With the box unticked, `file` still points at a file left from an earlier export, whose text may be out of date (same rule as the other files). Say so.
- **N5.** `fork/quick_actions/store.rs` upsert uses `COLLATE NOCASE` (ASCII only) while names are compared with Unicode `to_lowercase` elsewhere and APFS folds Unicode case: outputs "Ärger" and "ärger" become two rows written to one file. Compare in Rust with `to_lowercase` (or `lower()` on both sides).
- **N6.** Attendees in the prompt (`service.rs:172-197`) exclude only my account emails; Open in Mail (`Panel:252-255`) also excludes the event's own account. Use the same rule in both.
- **N7.** A duplicated Follow-up email or Slack update reads only its chosen input and has no Open in Mail (F11-c). Say this in `USER-GUIDE.md` next to Duplicate.
- **N8.** If recipients plus subject alone exceed 8,000 characters, `forkBuildMailto` returns a URL over the limit; above 10,000 the Rust check fails with "Only an email draft can be opened here.", which is misleading. Drop recipients or shorten the subject in that case, or give a clearer message.
- **N9.** After the F10 merge, `service.rs:198-211` should use `doc.actions` from `gather::load` instead of a second query.
- **N10.** Open in Mail calls `fork_calendar_status`, which may read the Google client from the Keychain just to list account emails. A lighter accounts-only call would avoid that.
- **N11.** Missing tests: `is_mailto` edge cases (S3); the `summary_completed` hook clearing undo; a pin test that F11's summary write leaves the same `result`/`updated_at` columns as `SummaryProcessesRepository::update_meeting_summary` for the same markdown, so an upstream change is caught.
- **N12.** `docs/delivery/DECISIONS.md` and `PROGRESS.md` now conflict with `release/f10-f13` (orchestrator commits after the branch point); rebase or resolve at merge.

## 10. Not verified

Anything on screen: the menu, panel states, focus behaviour, the outputs list, the settings card, file dialogs, Open in Mail, the `SummaryPanel` remount, and the combined F10 + F11 layout after merge. These are in `docs/delivery/clickthrough/F11.md` for the Dev-app check. The quality of real model output was not judged. The merged F10 + F11 tree was not compiled.

VERDICT: CHANGES REQUIRED
