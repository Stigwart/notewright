# F13 review, round 1

Reviewer: fresh Opus reviewer (did not build the branch). Date: 6 December 2026.
Branch `feature/f13-mcp` at `94a7641`, diff `git diff release/f10-f13...HEAD` (11 commits, 31 files, +5,541/−40).
Platform: macOS (Darwin 25.6.0), Apple silicon, rustc/cargo 1.100.1, bun at `~/.bun/bin`.
Read: `CLAUDE.md`, `AGENTS.md`, `docs/fork/DEV-TESTING.md`, `docs/delivery/codebase-survey.md`, `docs/fork/EXPORT-FORMAT.md`, `release/f10-f13:docs/specs/architecture-f10-f13.md` (§6), `release/f10-f13:docs/specs/F13.md`, `release/f10-f13:docs/delivery/DECISIONS.md` (D-3, D-10), `docs/delivery/PROGRESS.md` (definition of done).

Every attack below ran against fixture folders I built under the session scratch folder; the real and Dev meetings folders and data folders were never opened. All temporary files were removed afterwards.

## 1. Gates (what I ran, what I saw)

`scripts/fork/setup-worktree.sh /Users/studavis/repos/meeting-recorder` was run first: it copied `ffmpeg` and `llama-helper` from the main checkout, rebuilt the server from this worktree (`Compiling notewright-mcp-server v0.1.0 … Finished release`) and staged `frontend/src-tauri/binaries/notewright-mcp-aarch64-apple-darwin`.

| Gate | Command | Result |
|---|---|---|
| Server tests | `cargo test -p notewright-mcp-server` | 65 unit passed, 4 integration (`tests/stdio.rs`) passed, 0 failed |
| Server lint | `cargo clippy -p notewright-mcp-server --all-targets` (after `touch src/main.rs` to force a re-check) | 0 warnings, 0 errors |
| Server release build | `cargo build --release -p notewright-mcp-server` | built |
| Performance | `cargo test --release -p notewright-mcp-server search_is_fast -- --nocapture` | `search on 1,000 meetings: first 213.6 ms, repeat 15.6 ms` (limits 3 s / 300 ms): pass |
| App tests | `cargo test --lib` in `frontend/src-tauri`, `ffmpeg` link first on PATH | **594 passed**, 0 failed, 5 ignored (baseline 580; +14 = 10 in `fork/mcp`, 4 in `fork/export/settings.rs`) |
| App lint | `cargo clippy --lib` | exit 101 from the known deny lint at `audio/capture/backend_config.rs:55`; 151 warnings in total. The only diagnostic under `src/fork` is the known one at `fork/export/service.rs:43`. **No diagnostic points into any file F13 changed** (`fork/mcp/*`, `fork/export/settings.rs`, `fork/mod.rs`, the two lines in `lib.rs`). I did not rebuild the baseline branch to compare totals; the claim rests on the locations. |
| Format | `rustfmt --edition 2021 --check` on `notewright-mcp/src/*.rs`, `notewright-mcp/tests/*.rs`, `fork/mcp/*.rs`, `fork/export/settings.rs` | no output, exit 0 |
| Types | `npx tsc --noEmit` in `frontend` | no output, exit 0 |
| Frontend build | `pnpm run build` in `frontend` | exit 0 |
| Frontend tests | DEV-TESTING §4a loop, each file on its own | 14 files with tests pass, **64 tests, 0 fail** (baseline 13 files / 60; the new `fork-mcp-settings.test.tsx` adds 4). `onboarding-summary-model.test.mjs` has no bun tests, as before. |
| Scripts | `bash -n` on `dev-build.sh`, `dev.sh`, `setup-worktree.sh`, `release.sh` | all exit 0 |
| Tree | `git status --porcelain` after all of the above | clean (staged binary and `target/` are git-ignored) |

**D-10 proof.** After `cargo test -p notewright-mcp-server`, `cargo build --release -p notewright-mcp-server` and the release performance test, the app's `cargo test --lib` built and passed without moving anything. Entries afterwards:

| Path | Kind |
|---|---|
| `target/debug/build/notewright-mcp` | **file** (Mach-O arm64, 4,551,936 bytes = the staged release server, copied there by tauri-build) |
| `target/debug/build/notewright-mcp-server/` | **folder** (the crate's own build folder) |
| `target/release/build/notewright-mcp-server/` | **folder** |
| `target/release/build/notewright-mcp` | absent (no release app build was run) |

So the package and the sidecar no longer compete for one name, as D-10 intended.

## 2. Acceptance criteria

| # | Criterion | Verdict | Evidence |
|---|---|---|---|
| 1 | Starts over stdio, `initialize`, exactly five tools with description and schema | MET | `tests/stdio.rs::the_server_speaks_mcp_over_stdio_and_leaves_the_folder_untouched` (names sorted and compared, l.266–269); my own stdio run listed the five with `inputSchema` and `annotations`; app test `fork::mcp::tests::the_real_server_passes_the_test_run_on_a_made_up_folder` reports "Working – 5 tools, 2 meetings." |
| 2 | Each tool returns the specified result; invalid arguments give tool errors | MET, with the blocker below | `tools.rs` tests (`search_returns_ranked_results_with_snippets`, `list_meetings_is_newest_first_with_counts`, `get_meeting_*`, `list_actions_*`, `list_people_aggregates_attendees_newest_first`, `search_rejects_bad_arguments_with_plain_messages`). My stdio run of 44 calls: every bad argument (limit 0/−1/201/1e30/2.5, `transcript_page` 0/−5/"2"/i64::MAX, unknown `include`/`status`, id of wrong type, missing id, empty/201-char/blank query, 11 terms, bad and reversed dates) came back as `isError: true` with a plain message. But see **B1**: one notes line makes four tools fail on every call. |
| 3 | Search: all terms, weights, `from`/`to`/`person`/`limit`, snippets | MET | `search.rs` tests (`every_term_must_occur_somewhere`, `fields_rank_by_weight`, `occurrences_count_up_to_five_per_field`, `snippets_cut_multi_byte_text_on_character_boundaries`, …); `tools.rs::search_respects_dates_person_and_limit`; my run: emoji with skin-tone modifier and `é` queries matched, snippets cut on character boundaries. |
| 4 | `get_meeting`: summary by default; notes, actions/decisions, paged transcript on request | MET | `get_meeting_returns_the_summary_and_nothing_else_by_default`, `get_meeting_adds_notes_actions_and_decisions_when_asked`, `the_transcript_comes_in_pages_of_200` (first, last, out of range, empty). My run: 401 segments → 3 pages, page 3 has 1 segment, page 4 is a tool error naming 3 pages. |
| 5 | `list_actions` reflects `actions` in `meeting.json` with status and owner filters | MET | `list_actions_shows_open_items_dated_first`, `list_actions_filters_by_status_owner_and_person`; field names match F10's real export (section 6). Nit N1 on empty tasks. |
| 6 | Deleted never appear; last line wins; changes picked up without restart | MET | `store.rs::the_last_line_per_id_wins…`, `deleted_meetings_are_dropped_unless_written_again`, `a_changed_index_is_picked_up_without_restarting`, `a_changed_meeting_file_is_picked_up…`; `tests/stdio.rs::changes_to_the_folder_and_the_settings_are_picked_up_without_restarting`. My run: `deleted:true` then a later live line for the same id → shown; deleted as last line → hidden; duplicate id → later line wins; CRLF index read; half-written last line skipped and counted on stderr. |
| 7 | Nothing outside the folder readable; nothing written; no network | MET | Section 4.1 (15 crafted index lines, 0 leaks, 9 rejections reported as a count); `grep` of the crate (section 4.2); `tests/stdio.rs` byte-for-byte snapshot (l.244, 358) and my own before/after snapshot (unchanged). |
| 8 | Works with Notewright quit; missing folder reported clearly | MET for the server | All server tests and my runs used no app. `a_missing_folder_is_reported_by_every_tool_and_the_server_keeps_running`, `paths.rs::a_missing_root_is_unavailable_and_recovers_when_it_returns`. "With Notewright quit" against a real Claude client is on the click-through. |
| 9 | Settings → Integrations: snippets for the running identity, privacy statement, Test with counts | NOT VERIFIABLE WITHOUT THE APP (code and unit level: met) | `fork/mcp/mod.rs` tests for server name, JSON round-trip, shell quoting through `/bin/sh`, test run against answering/hanging/exiting fake servers and the real staged server; `fork-mcp-settings.test.tsx` (4 tests: privacy text, both snippets, folder, Copy labels, toast, amber note, `aria-live` result). Click-through `docs/delivery/clickthrough/F13.md`. |
| 10 | Dev build contains the signed binary; all four scripts stage it | NOT VERIFIABLE WITHOUT THE APP (scripts: met by reading and `bash -n`; `setup-worktree.sh` run and seen to stage it) | `tauri.conf.json` `externalBin` gains `binaries/notewright-mcp`; signing in the bundle is checked in the click-through. |
| 11 | No meeting content on stderr or in the app log | MET, with a caveat | Server stderr only carries counts ("skipped N unreadable line(s)", "skipped N meeting(s) whose paths … lead outside"). App logs: counts and causes only (`fork/mcp/mod.rs:281, 298, 312, 316`). Caveat: the B1 panic prints a panic line to stderr naming one character of the note (`inside 'é'`). |

## 3. Scope

Every changed file against F13.md "Files":

| File | In scope? | Note |
|---|---|---|
| `notewright-mcp/**` (Cargo.toml, main, paths, search, store, tools, tests/stdio.rs) | yes | |
| `Cargo.toml` (root) | yes | one member line, `# FORK: F13` |
| `Cargo.lock` | yes (consequence of the dependency) | section 5 |
| `frontend/src-tauri/src/fork/mcp/{mod,commands}.rs` | yes | |
| `frontend/src-tauri/src/fork/mod.rs`, `src/lib.rs` | yes | `lib.rs:825` marked, `lib.rs:826` not (N9) |
| `frontend/src-tauri/tauri.conf.json` | yes | JSON cannot carry a `// FORK` mark |
| `frontend/src-tauri/src/fork/export/settings.rs` | yes ("only if needed for root resolution"; it was needed: the default root was not stored) | judged in 4.6 |
| `frontend/src/lib/forkMcp.ts`, `components/ForkMcpSettings.tsx`, `app/settings/page.tsx` | yes | page edits marked `// FORK: F13` |
| `frontend/tests/components/fork-mcp-settings.test.tsx` | **not listed** | Judged acceptable: it tests only the new card, follows the existing bun test layout, and covers the accessibility points the spec asks for. Record it (N8). |
| 4 scripts | yes | each adds only the build-and-stage block (and `NOTEWRIGHT_MCP` in `dev.sh`, which the spec's "dev mode" override needs) |
| `docs/BUILDING.md`, `docs/fork/{CHANGELOG,DECISIONS,DEV-TESTING,SPEC,USER-GUIDE}.md`, `docs/delivery/{DECISIONS,PROGRESS}.md` | yes | |

`McpInfo` returns two fields beyond the spec's list: `message` (the "clear message" the spec asks for when the binary is missing) and `meetings_folder` (the spec asks the card to show "the path of the meetings folder being served"). Both are needed by spec behaviour and contain no meeting content. Acceptable; the spec's field list should be updated (N8).

Must-not-touch list: no migration, database layer, `fork/export/{document,gather,writer}.rs`, `fork/search/**`, `audio/**`, `summary/**`, `backend/` or `llama-helper/` file is changed.

## 4. Security and privacy

### 4.1 Path escape (release binary over stdio, hand-written JSON-RPC)

Fixture: `Meetings/` (root), `outside/` beside it holding `meeting.json`, `summary.md`, `raw/meeting.json` and a `passwd`-like file, all containing a marker string. Index lines, each then requested with `get_meeting` (`include` all three), plus `list_meetings`, `search_meetings` for the marker, `list_people`, `list_actions status=all`:

| Index `paths` value | Result |
|---|---|
| `good/raw/meeting.json` (control) | served |
| absolute path to `outside/meeting.json` | "No meeting with that id." |
| `../outside/meeting.json`, `good/../../outside/meeting.json` | rejected |
| `linkdir/raw/meeting.json` where `linkdir` → `outside` (symlinked folder) | rejected |
| `m5/raw/meeting.json` that is a symlink to `outside/meeting.json` | rejected |
| `linkdir/passwd` (non-JSON outside, through the symlink) | rejected |
| `notjson.txt` inside the root as `metadata` | not parsed, no fallback, meeting absent |
| `/etc/passwd` | rejected |
| path with an embedded NUL then `../../outside/…` | absent (no read) |
| 6,000-byte path (`a/` × 3000) | absent |
| path with U+202E | absent |
| `summary: linkdir/summary.md` (Markdown fallback through the symlink) | rejected |
| `~/.ssh/id_rsa` | absent (`~` is not expanded for index paths) |
| `..\outside\meeting.json` | absent |

The marker never appeared on stdout; stderr said only `skipped 9 meeting(s) whose paths in meetings.jsonl lead outside the meetings folder`; a before/after snapshot of every regular file (bytes and mtime) was identical. Also tried: the root given as `~/…` through a **symlinked root folder** (served correctly: the root is canonicalised first, then every file path is canonicalised and checked with `starts_with` against the canonical root, `paths.rs:93-99, 139-155`), and the builders' own test of a symlinked `meetings.jsonl` leaving the root (`store.rs::an_index_that_is_a_symlink_out_of_the_root_is_not_read`). Canonicalisation is done on both sides and the check is on the final resolved path. A meeting folder that is itself a symlink to outside cannot be read.

Time-of-check/time-of-use (aside, as asked): the file is read by its canonical path a moment after the check, so someone who can write into the meetings folder could swap a path component for a symlink in between. Anyone with that access can already put any text in the folder; not a finding.

A FIFO inside the root named as `metadata` hangs the server for good (N3).

### 4.2 What the binary opens

Non-test code touches the file system only in: `paths.rs:22` (`metadata`), `:95` and `:150` (`canonicalize`), `:105` (`read_to_string` of `<data-dir>/export_settings.json`), `store.rs:553` (Markdown files), `:646` (`meeting.json`), `:722` (`meetings.jsonl`). All reads, by path resolved inside the root (except the settings file). No write, create, rename, delete, `Command`, socket or HTTP anywhere outside `#[cfg(test)]`; the only environment read is `HOME` (for `~` in the settings root, `paths.rs:108`). The database and every other data-folder file are never named. `rmcp` features are `server`, `macros`, `transport-io` (no HTTP/SSE/auth). Only `settings.root` is used from the settings file.

### 4.3 stdout, stderr, malformed input

- stdout: 46 lines for 44 calls + initialize + one ping; every line was JSON-RPC, including after the B1 panics. No `println!` in non-test code.
- stderr: counts only, except the panic line (B1).
- Not-JSON line, a truncated request, a 5 MB `ping`: the first two are dropped silently (no `-32700` reply; SDK behaviour), the ping is answered; the server keeps going.
- Unknown tool: JSON-RPC error `-32602 "tool not found"` (SDK). `arguments` that is a string: `-32601` (SDK's parse failure). `arguments` missing: treated as `{}`. `resources/list`, `prompts/list`: `-32601`. Extra unknown arguments are ignored.
- Close of stdin: process exits with status 0.
- 201-character query, 11 terms, empty/blank query, `.*(pricing` and an unbalanced quote: plain tool errors or ordinary results; no regex anywhere.
- Non-UTF-8 `meeting.json`: skipped (meeting disappears if it has no Markdown files). Non-UTF-8 index bytes are read lossily.
- 100,050-line index (50 ids rewritten 100,000 times): 41 ms first call, 1 ms repeat, 16 MB RSS.
- 53 MB `meeting.json` (100,000 segments): `get_meeting` page 500 in 0.21 s, but RSS 1.29 GB and every search 0.35–0.44 s even when cached (N4).

### 4.4 Panics, memory and the cache

Every `unwrap`/`expect`/slice/index/cast in non-test code:

| Place | Judgement |
|---|---|
| `store.rs:123-124` slices in `Person::from_display` | safe: `<` found by `rfind`, string ends with `>` |
| `store.rs:279`, `:388` float→int casts | saturating; safe |
| `store.rs:415` front-matter slice | offsets from `split_inclusive`; safe |
| `store.rs:461-462`, `:474` | safe (the byte before is an ASCII space) |
| **`store.rs:463` `&tail[1..9]`** | **panics** when the character 10 bytes from the end is multi-byte (B1) |
| `search.rs:211-217` snippet slicing | on `char_indices`; `total - SNIPPET_CHARS` guarded by the early return; safe |
| `search.rs:116`, `:181` fixed-size array index | safe |
| `tools.rs:133`, `:251`, `:282`, `:290` casts and page arithmetic | guarded by the range checks; `i64::MAX` page tried; safe |
| `tools.rs:439` mutex `unwrap_or_else(into_inner)` | survives poisoning; good |

Tool functions run in `spawn_blocking`, so a panic becomes "The request could not be completed." rather than killing the process.

Cache: capped at 2,000 with least-recently-used eviction (`store.rs:786-800`). Measured with 1,900 meetings: repeat search 22–24 ms. With 2,500: **every** repeat search 0.64–0.72 s (S1). Peak memory is not bounded by the cap: `all()` holds every meeting at once (RSS 193 MB at 1,900, 292 MB at 2,500 meetings with 400-segment transcripts).

### 4.5 Tool results and descriptions

Results contain only the fields F13.md lists (plus `found_in`/`snippet` as specified); no instructions are added to results. All five tools carry `readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false` and a title (seen in `tools/list`). Descriptions are use guidance only ("Ask for the transcript only when the summary and notes do not answer the question" is the strongest wording). Server info: name `notewright`, version `0.1.0` (crate version), one-paragraph instructions saying everything is read-only.

### 4.6 App side

- `claude_desktop_json` is built with `serde_json` and round-trips a data folder with `'` and a command with `"`, `$HOME`, backticks and spaces (`mod.rs::the_desktop_snippet_is_valid_json_that_round_trips_awkward_paths`).
- `claude_code_command` single-quotes the command and the folder (`'` written as `'\''`); the test passes the line through `/bin/sh` and gets the exact words back. Inside single quotes `$`, backticks, `"` and newlines are literal in sh/bash/zsh. `--data-dir` is left bare; the server name is one of two fixed words. Correct.
- Server name: `notewright-dev` only for identifiers ending `.dev` (`com.stigwart.notewright.devices` → `notewright`). Correct.
- `NOTEWRIGHT_MCP`: honoured in any build when it names an existing file (`mod.rs:80-88`), exactly as `MEETILY_LLAMA_HELPER` is in `summary_engine/sidecar.rs:110-117`. So a release app started with that variable would run, and put into the copied snippet, any binary it names. Setting a GUI app's environment already needs code running as the user, so this is not an escalation, and it is consistent with the existing helper. One difference worth a nit: this path ends up in the user's Claude configuration, where it outlives the variable (N5).
- `fork_mcp_test`: `stderr(Stdio::null())`; `kill_on_drop(true)`; `tokio::time::timeout` wraps all three requests (initialize, `notifications/initialized`, `tools/list`, `tools/call list_meetings {limit:1}`), then `child.kill().await`, which sends SIGKILL **and waits**, so no zombie. The builders' test `a_hanging_server_times_out_and_is_killed` checks the pid is gone. Spawn and kill sit outside the timeout but are bounded. Logs hold counts and the server's own error text (which can contain the meetings-folder path, never content).
- `initialize` sends protocol `2025-06-18`; rmcp 3.12.1 lists it in `KNOWN_VERSIONS` and `negotiate_protocol_version` echoes it (`rmcp-3.12.1/src/service/server.rs:478-484`). Reply matching is by `id`; notifications are skipped (tested with an interleaved `notifications/message`). Two weaknesses, both harmless against rmcp: a non-JSON stdout line aborts instead of being skipped, and a server-to-client request that reused id 1–3 would be taken for the answer (N15).
- **`fork/export/settings.rs` (`load` now records the folder).** `settings_in_use` (`settings.rs:133-156`) writes only when nothing is stored, or when a readable entry has no string `root`; it writes the same `ExportSettings` it returns, so where meetings go cannot change (tests `nothing_stored_records_the_default_folder`, `a_file_without_a_folder_gets_the_folder_in_use_and_keeps_the_rest`, `a_folder_already_named_is_never_rewritten` including `""` and `~/Meetings`, `an_unreadable_entry_is_left_alone`). Other keys are kept (they are read into the struct and written back; unknown future keys would be dropped, but the struct has no unknown keys today). It writes once: after that `root` is a string. The stored default is absolute (`dirs::document_dir()/Meetings`), so the server's `~` handling is not involved for it. Race: `load` is read-then-write without a lock against `save`; only while no `root` is stored (first launch), a first-ever save in Storage & Export landing between `store.get` and `store.set` would be overwritten by defaults (N13).
- Server-side root edge cases: relative, empty, non-string or missing `root`, `root` at top level, unreadable or missing file → "Notewright's meetings folder setting was not found in <data dir>. Open Notewright once, then try again." (`paths.rs::missing_or_unusable_settings_are_not_configured`). The app in those cases exports to the default folder (or fails, for empty/relative), so the server refuses rather than guessing: safe. `~` and `~/…` expand with `$HOME` only, where the app uses `dirs::home_dir()` (N6).

### 4.7 The `dev-build.sh` export-folder risk (reported by the builder; outside F13's code)

Reasoned from the code only; no settings file was opened.

- `dev-build.sh:41-43` copies `$PROD/*.json` into the new Dev data folder; `dev-build.sh:61-68` then patches `export_settings.json` with `root = ~/Documents/Meetings Dev`, but `patch()` **returns without doing anything when the file does not exist** (`if not os.path.exists(path): return`).
- Before F13, the real app wrote `export_settings.json` only from `save()` (Settings → Storage & Export → save). `load()` never wrote it. So a real data folder where Storage & Export was never saved has no such file.
- Condition: **the real data folder has no `export_settings.json` at the moment the Dev data folder is created (first `dev-build.sh` run, or any `--reset-data`)**. Then the Dev data folder has no file either, and Notewright Dev's `load()` returns `ExportSettings::default()`, whose `root` is `default_root()` = `~/Documents/Meetings`, the **real** meetings folder. That is a pre-existing hazard (Dev would export test meetings into the real folder). F13 makes it worse in two ways: Dev's first `load()` now writes `"root": "/Users/<you>/Documents/Meetings"` into Dev's own file, so the wrong folder is cemented and later Dev builds will not fix it (the patch runs only when the Dev folder is first created); and the Dev MCP server (`notewright-dev`) then serves the real meetings, which the Settings card would show as the folder being served.
- It cannot happen when the real file exists (the patch then sets the Dev root), nor after a release containing F13 has run once (its `load()` writes the real file). It can happen for the F13 Dev verification itself, which runs before that release.
- Minimal safe fix (script only; F13.md says "change nothing else in these scripts", so this needs the orchestrator's or Stuart's yes): let the patch create the file for export settings:

  ```python
  def patch(name, create=False, **values):
      path = os.path.join(dev, name)
      if os.path.exists(path):
          data = json.load(open(path))
      elif create:
          data = {}
      else:
          return
      data.setdefault("settings", {}).update(values)
      json.dump(data, open(path, "w"), indent=2)
  patch("export_settings.json", create=True, root=meetings, run_after_enabled=False)
  ```

  Settings keys that are not written are filled by `#[serde(default)]` in the app. To also repair an existing Dev data folder, run the same export-settings patch (or a check that stops the build when Dev's `root` is not `~/Documents/Meetings Dev`) **outside** the `if [ ! -d "$DEV" ]` block. Until then, the click-through checks Dev's `root` before anything else (S2).

## 5. Protocol and dependencies

- Built the way rmcp 3.12.1 intends: `#[tool_router]` on the impl, `#[tool(description, input_schema, annotations(...))]` per tool (attributes present in `rmcp-macros-3.12.1/src/tool.rs:70-74, 118-137`), `#[tool_handler]` with its default router `Self::tool_router()` (`tool_handler.rs:19-22`), `ServerHandler::get_info` returning `ServerConfig` with tools enabled, `serve(stdio())` and `waiting()`; EOF on stdin ends the session with exit 0 (seen). Tools take a raw `JsonObject` and validate themselves so bad arguments are tool errors, not protocol errors (documented at `tools.rs:3-6`); schemas are still advertised with `schema_for_input::<T>()`. Router and schemas are rebuilt per call (SDK default); cost is negligible at these sizes.
- New packages in `Cargo.lock` (14 plus the crate itself): `rmcp 3.12.1`, `rmcp-macros 3.12.1`, `darling`/`darling_core`/`darling_macro 0.24.1` (rmcp-macros), `pastey 0.2.3` (rmcp `server`/`macros`), `schemars_derive 1.2.1` (schemars, required by `server`), `sha2 0.11.3`, `digest 0.11.3`, `block-buffer 0.12.1`, `crypto-common 0.2.2`, `const-oid 0.10.3`, `hybrid-array 0.4.15` (sha2 is a non-optional rmcp dependency), `unicode-general-category 1.1.0` (non-optional rmcp dependency). Checked with `cargo tree -i`: every one is pulled by rmcp with the chosen features. D-3's "adds 14 packages" is correct.
- Features: `default-features = false`, `server` + `macros` + `transport-io`: minimal for a stdio server written with the tool macros. `tokio` comes from the workspace with `full` (process, fs, net enabled though unused); no new crate, but not minimal (N16). `chrono` uses `default-features = false, features = ["std"]`.

## 6. Contract with F10 and F11

Fixture and parser against architecture §6 and `EXPORT-FORMAT.md`: the `CONTRACT_MEETING_JSON` test fixture (`store.rs:1161-1217`) carries every documented field including F9, F10 and F11 additions, with the "update with the format" note. Against what the branches actually write (read-only):

| Field | F10 `feature/f10-actions` (`b1319bf`) | F13 reader | Match |
|---|---|---|---|
| `meeting.json.actions[]` | `id`, `task`, `owner` (null), `owner_is_me`, `due` (null), `due_text` (null), `at` (whole seconds `u64` or null), `done` (`document.rs:276-298`) | `Action` with all of these; `at: Option<f64>` reads integers | yes |
| `meeting.json.decisions[]` | `id`, `decision`, `at` | `Decision` | yes |
| `meetings.jsonl.open_actions` | count of not-done actions, integer (`writer.rs:420`) | `Value::as_u64` | yes |
| `paths.metadata/summary/transcript/notes` | relative to the root via `strip_prefix` (`writer.rs:448-452`) | joined to the root, must be relative | yes (an absolute fallback path would be rejected, which only happens if the file were outside the root) |
| `calendar.organiser` / `attendees[{name,email}]` | `CalendarInfo` (`document.rs:27-36`), organiser as `"Name <email>"` | `Person::from_display`, `Person` | yes |
| `start` | local time with offset | `parse_from_rfc3339`, local date in its own offset | yes |
| Actions of a meeting without a summary | only in `meeting.json` (front matter of `summary.md` only) | actions read only from `meeting.json`; Markdown fallback returns none | yes |
| F11 `outputs[]` (`feature/f11-quick-actions` `c0dc144`) | `name`, `file`, `model`, `updated` | not read (not required); unknown fields ignored | no conflict |

No mismatch that would make `list_actions`, `get_meeting` or `open_actions` wrong against real exports. Re-emitted `at` is a float (`754.0`) where F10 writes `754` (N2).

## 7. Trial merges (no branch changed)

| Command | Conflicts | Nature |
|---|---|---|
| `git merge-tree --write-tree feature/f11-quick-actions HEAD` | `frontend/src-tauri/src/lib.rs`, `docs/fork/DECISIONS.md`, `docs/fork/USER-GUIDE.md` | both branches append command registrations after `fork_live_notes_save` and append sections at the end of the docs; keep both. `app/settings/page.tsx`, `fork/mod.rs`, `fork/export/settings.rs`, `CHANGELOG.md`, `SPEC.md` merge cleanly; the merged page keeps F11's `?tab=` reader, which also accepts `?tab=integrations`. |
| `git merge-tree --write-tree feature/f10-actions HEAD` | `frontend/src-tauri/src/lib.rs`, `docs/fork/DECISIONS.md` | same kind; keep both |

All conflicts are additive and mechanical.

## 8. Quality

Code follows the fork's conventions (`// FORK: F13` marks, plain-English errors, tests beside the code, fixtures built in temp folders, no network). No leftover debug output, TODOs or commented-out code; `eprintln!` only for counts and start-up failures. Every "Tests to write" item in F13.md is present, and the assertions have teeth (exact JSON, exact messages, byte-for-byte folder snapshots, a real shell for quoting, a pid check for the kill); the one gap is `note_times_are_removed`, which never feeds a non-ASCII character, which is how B1 got through. Settings card: Copy buttons labelled "Copy the Claude Desktop configuration" / "Copy the Claude Code command"; code boxes are `<pre tabIndex={0}>` with `aria-label` and `select-text`; the privacy statement is visible text; the Test result is an `aria-live="polite"` span present before the first result. USER-GUIDE steps match Claude Desktop (Settings → Developer → Edit Config) and Claude Code; the card and the guide correctly say the Claude Code command adds the server "for that folder" (Claude Code's default local scope); `--scope user` is not mentioned, which is fine.

## 9. Findings

### Blocker

**B1. A notes line can disable four of the five tools: panic in `strip_note_times`** (`notewright-mcp/src/store.rs:461-463`).
`let inner = &tail[1..9];` is taken before `tail.starts_with('[')` is checked. When a line in `notes.md` ends with `]`, has a space 11 bytes from the end, and the next character is multi-byte, byte 1 is inside that character and the slice panics. Reproduced: a Markdown-only meeting (no `raw/meeting.json`, i.e. "Raw metadata" export off) whose `notes.md` has the line `PRIVATE-NOTE-TEXT agreed price é1234567]`. Result: `list_meetings` (called twice), `search_meetings`, `list_people` and `list_actions` all answered `isError: true, "The request could not be completed."` on **every** call, because the meeting is never cached and is re-parsed each time; stderr got `panicked at notewright-mcp/src/store.rs:463:34: start byte index 1 is not a char boundary; it is inside 'é'`. `get_meeting` for other meetings still worked; the process survived. The text is typed by the user, so any client of a user with metadata export off can hit this, and the fix is small.
Fix: check before slicing, and stay on character boundaries, e.g.
```rust
if let Some(rest) = line.strip_suffix(']') {
    if let Some((before, time)) = rest.rsplit_once(" [") {
        if time.len() == 8 && (time == "--:--:--" || is_clock(time)) { return before; }
    }
}
```
(or `line.get(..)` for every slice). Add a test with `"a é1234567]"`, `"x 🙂123456]"` and a line of exactly 10 bytes ending `]`. Optionally, in `Store::all`, catch a meeting that fails to load so one bad meeting can never take the others down.

### Should-fix

**S1. The 2,000-meeting cache thrashes above its cap, and does not bound memory** (`store.rs:756-800`, `816-829`).
`all()` visits every meeting in index order and inserts each into a least-recently-used cache capped at 2,000, so with N > 2,000 each pass evicts exactly the entries the next pass needs first: zero hits. Measured with the release binary: 1,900 meetings → repeat `search_meetings` 22–24 ms; 2,500 meetings → 640–720 ms on every call (the spec's 300 ms repeat target is missed from 2,001 meetings on). Meanwhile `all()` returns every parsed meeting at once, so peak memory grows with N regardless of the cap (RSS 292 MB at 2,500). Fix: keep a pass counter; when the cache is full, do not evict an entry already used in the current pass (skip caching the newcomer instead), so 2,000 stay warm and only the excess is re-read; and either document that the cap limits the cache, not peak use, or score and filter meetings one at a time instead of collecting them. Add a test with `CACHE_LIMIT + n` meetings asserting that a second `all()` re-reads at most `n`.

**S2. Notewright Dev can end up serving (and exporting to) the real meetings folder** (`scripts/fork/dev-build.sh:61-68`, made persistent by `fork/export/settings.rs:111-124`). Details and the minimal fix in 4.7. It breaks the rule "unreleased code must never open the real data" for the Dev MCP server whenever the real data folder had no `export_settings.json` when the Dev data was created. The script change is outside what F13.md allows, so it needs the orchestrator's or Stuart's decision; the click-through guards against it in step 3 in the meantime.

### Nits

- **N1** `store.rs:243-247`, `items()` at `:342-350`: an item such as `{"bad":1}` deserialises as an `Action` with empty id and task (all fields default). `get_meeting` returns such empty actions, and `open_actions` (when the index has no count) counts them, while `list_actions` skips them (my run: `open_actions: 3`, `list_actions` total 1). Drop items with an empty `task`/`decision` at parse time.
- **N2** `store.rs:185, 198`: `at` is `Option<f64>` and is re-emitted as `754.0`; F10 writes whole seconds. Serialise as an integer (`Option<u64>`, floor) so results match the export.
- **N3** `paths.rs:150-154`: a FIFO (or other non-regular file) inside the root named in the index blocks the server for good (my run: no answer in 5 s; killed). Require `canonical.is_file()` (metadata of the canonical path) before returning `Inside`.
- **N4** `search.rs:187-206`: `snippet` builds two `Vec<usize>` per character of the whole field plus a lowered copy, and `field_text` rebuilds the transcript for each hit. A 53 MB `meeting.json` took RSS to 1.29 GB and each search to 0.35–0.44 s. Work on a byte window around the first match (from the lower-case text already cached in `SearchText`).
- **N5** `fork/mcp/mod.rs:80-88`: `NOTEWRIGHT_MCP` is honoured in release builds (consistent with `MEETILY_LLAMA_HELPER`), and its path is written into the snippet the user pastes into Claude's configuration, where it outlives the variable. Consider honouring it only under `cfg!(debug_assertions)`; Notewright Dev is built with `--debug`, so dev mode and Dev builds keep it.
- **N6** `paths.rs:108`: `~` is expanded with `$HOME` only; the app uses `dirs::home_dir()` (falls back to the password database). Only matters for a hand-typed `~` root with `HOME` unset; use the same rule or document it.
- **N7** `one_line` is defined twice (`store.rs:268`, `search.rs:63`).
- **N8** Out of the Files list but sound: `frontend/tests/components/fork-mcp-settings.test.tsx`; `McpInfo.message` and `McpInfo.meetings_folder` beyond the spec's field list. Record both in the spec or `docs/delivery/DECISIONS.md`.
- **N9** `frontend/src-tauri/src/lib.rs:826`: the second registration line has no `// FORK: F13` mark (the first does).
- **N10** `fork/mcp/mod.rs:544-609`: the app test runs whatever is staged in `binaries/`; after a server change without re-staging it silently tests the old server. Say so in DEV-TESTING §4a ("run `setup-worktree.sh` again after changing `notewright-mcp/`") or rebuild in the test.
- **N11** A meeting whose `meeting.json` cannot be read (e.g. non-UTF-8) and that has no Markdown files disappears from every list without a count on stderr; consider counting it like the rejected ones.
- **N12** The `NotConfigured` message ("Open Notewright once") is also shown when `export_settings.json` exists but is unreadable or holds a relative root; a second message for that case would be clearer.
- **N13** `fork/export/settings.rs:114-123`: read-then-write without a lock; see 4.6. One-time window on first launch; re-reading the entry just before `set` would narrow it.
- **N14** USER-GUIDE: when Claude Desktop (or Terminal, for Claude Code) starts the server, macOS may ask whether that app may access the Documents folder; if it is refused, every tool reports the folder as not available. Not verified here; worth a line in the guide once the click-through confirms it.
- **N15** `fork/mcp/mod.rs:185-209`: a non-JSON line on the server's stdout aborts the test instead of being skipped, and a server-to-client request reusing id 1–3 would be taken for the reply (check for `result`/`error` and absence of `method`). Harmless with rmcp.
- **N16** `notewright-mcp/Cargo.toml:23`: `tokio = { workspace = true }` brings `full` (process, fs, net). No new crate, but a read-only server could declare `rt`, `io-std` and `io-util` only, which also documents that it spawns nothing.

## 10. Not tested here

The Dev app (Settings card, Copy, Test, signed binary inside `Notewright Dev.app`), a real Claude client, and the macOS Documents-folder prompt: these are in `docs/delivery/clickthrough/F13.md`. `scripts/release.sh` was only read and `bash -n` checked: the new block runs after the version files are rewritten and before the Keychain read, uses `set -e`, stages into a git-ignored folder, and cannot change what is signed or published other than adding the sidecar; a failed server build stops the release before any key is read (the version files are then left modified, the same as any later failure).

VERDICT: CHANGES REQUIRED
