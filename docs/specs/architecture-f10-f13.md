# Architecture for F10–F13

Status: approved by Stuart on 6 December 2026, including every assumed answer in §1. Source: `docs/fork/SPEC.md` §9 (F10–F13) and `docs/delivery/codebase-survey.md` (called "the survey" below). Read the survey first; this document only says what is new.

Branches: integration `release/f10-f13` (from `f9-live-notes` `67c48af`). Never touch `main` or `f9-live-notes`.

## 1. Product decisions this design assumes

The spec leaves these open. The design uses the **Assumed** answer. None is final until Stuart confirms; a changed answer changes the feature spec named in the last column. Once confirmed they are recorded in `docs/fork/DECISIONS.md` by the feature's builder.

| ID | Question | Assumed | Why | Affects |
|---|---|---|---|---|
| F10-1 | Extraction: separate call or one combined call | (a) separate call after the summary | Reliable JSON, especially with small local models | F10 |
| F10-2 | Tick actions done in the app | (a) yes, stored and exported | Needed for "what's still open?" | F10, F12, F13 |
| F11-1 | Quick-action outputs | (a) saved to the meeting and its folder | Spec's "Done when" needs them in the export folder | F11 |
| F11-2 | "Open in Mail" for the follow-up email | yes | Small; nothing is sent | F11 |
| F12-1 | AI-written brief | (a) none: local assembly only | Keeps F12 free of model calls; can be added later as a quick action | F12 |
| F12-2 | Notification before meetings | leave out | The app has no way to open a page from a notification click, and macOS notifications here cannot carry buttons (decision P2-1) | F12 |
| F12-3 | People view | in this iteration | The same history query powers "met N times"; F13 `list_people` wants it | F12, F13 |
| F12-4 | Feed previous open actions into the next summary | no | Keeps summaries tied to the transcript | F12 |
| F12-5 | Notes before the meeting | no (later) | Touches the end-of-recording sequence, the app's most fragile path; deserves its own iteration with a real recording test | F12 |
| F12-6 | How far ahead Upcoming looks | next 7 days | A prep tool needs more than tomorrow | F12 |
| F12-7 | Title-only matches | show, labelled, ranked last | Cheap, and clearly marked | F12 |
| F13-1 | MCP data source | (a) the export folder | Works with the app closed, exposes only what was exported, cannot reach the API keys held in the database, no coupling to the internal schema. The app's search index is updated lazily by the app, so a database reader would see stale results anyway | F13 |
| F13-2 | MCP implementation | (a) Rust binary, official Rust MCP SDK, bundled | No Node needed on the Mac | F13 |
| F13-3 | Transcripts over MCP | included, only on request, paged | "What did we decide about pricing" often needs the transcript | F13 |
| X-1 | `scripts/fork/dev-build.sh` leaves the real meetings' search text in the Dev database (survey §9) | fix in foundations: also clear `fork_search` and `fork_search_docs`; clean the existing Dev database once with Stuart's yes | Real content must not be in the test app | Foundations |
| X-2 | Real and Dev apps share one calendar Keychain entry | fix in foundations: the Keychain service name is derived from the app identity, so Dev gets its own entry; the real app's entry name is unchanged | F12 must be tested with a calendar connected in Dev | Foundations |

Engineering decisions (D-n) are in `docs/delivery/DECISIONS.md`.

## 2. Overview

| Piece | Rust | Frontend | Storage |
|---|---|---|---|
| Foundations | `fork::llm`; `fork::actions::{model,store}`; migrations; calendar `recurring_event_id`; Keychain service per identity | `lib/forkActions.ts` types | 3 migrations |
| F10 | `fork::actions::{extract,service,commands}`; export fields | Actions & decisions section; Open actions page | `fork_actions`, `fork_decisions`, `fork_action_runs` |
| F11 | `fork::quick_actions` | Quick actions menu and panel; settings list | `fork_meeting_outputs`, `fork_summary_undo`, `quick_action_settings.json` |
| F12 | `fork::upcoming` | Upcoming section, upcoming page, People page | `fork_upcoming_cache`, `upcoming_settings.json` |
| F13 | new crate `notewright-mcp`; `fork::mcp` | Settings → Integrations | none (reads the export folder) |

## 3. Data model and migrations

All three migrations are created **in the foundations branch** so their order is fixed before features start. Feature branches must not add, rename or edit a migration; a needed schema change is a blocking issue. Style as `20261207000000_fork_notes.sql`: header `-- FORK: Fx ...`, `CREATE TABLE IF NOT EXISTS`, a comment for every enumeration, times as RFC 3339 `TEXT`, booleans `INTEGER NOT NULL DEFAULT 0`.

Reversal: this codebase has no down migrations and sqlx refuses a database with an unknown applied migration. All three are additive (new tables only). Reversal is restoring the automatic pre-migration backup in `<app data>/backups/` (`fork/db_backup.rs`). Document this in the header of each file.

### `20261208000000_fork_actions.sql` (F10)

```sql
CREATE TABLE IF NOT EXISTS fork_actions (
    id          TEXT PRIMARY KEY,                -- 'action-<uuid v4>'
    meeting_id  TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
    task        TEXT NOT NULL,
    owner       TEXT,                            -- display name; NULL = unknown
    owner_is_me INTEGER NOT NULL DEFAULT 0,
    due         TEXT,                            -- 'YYYY-MM-DD' or NULL
    due_text    TEXT,                            -- the original wording ("next Friday") or NULL
    at_seconds  REAL,                            -- offset into the recording, or NULL
    done        INTEGER NOT NULL DEFAULT 0,
    done_at     TEXT,
    origin      TEXT NOT NULL,                   -- model | notes | manual
    edited      INTEGER NOT NULL DEFAULT 0,      -- 1 once I changed it by hand
    deleted     INTEGER NOT NULL DEFAULT 0,      -- 1 = I deleted an extracted item; kept so re-extraction does not bring it back
    position    INTEGER NOT NULL,                -- order within the meeting
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_fork_actions_meeting ON fork_actions(meeting_id);
CREATE INDEX IF NOT EXISTS idx_fork_actions_open ON fork_actions(done, deleted);

CREATE TABLE IF NOT EXISTS fork_decisions (
    id TEXT PRIMARY KEY,                         -- 'decision-<uuid v4>'
    meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
    decision TEXT NOT NULL, at_seconds REAL,
    origin TEXT NOT NULL,                        -- model | manual
    edited INTEGER NOT NULL DEFAULT 0, deleted INTEGER NOT NULL DEFAULT 0,
    position INTEGER NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_fork_decisions_meeting ON fork_decisions(meeting_id);

CREATE TABLE IF NOT EXISTS fork_action_runs (    -- last extraction per meeting
    meeting_id TEXT PRIMARY KEY REFERENCES meetings(id) ON DELETE CASCADE,
    status TEXT NOT NULL,                        -- running | done | failed
    error TEXT, model TEXT,                      -- 'provider:model'
    started_at TEXT NOT NULL, finished_at TEXT
);
```

### `20261209000000_fork_quick_actions.sql` (F11)

```sql
CREATE TABLE IF NOT EXISTS fork_meeting_outputs (
    id TEXT PRIMARY KEY,                         -- 'output-<uuid v4>'
    meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
    action_id TEXT NOT NULL,                     -- built-in or saved prompt id at the time
    name TEXT NOT NULL,                          -- the action's name; also the file name
    markdown TEXT NOT NULL,
    model TEXT,                                  -- 'provider:model'
    created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
    UNIQUE (meeting_id, name)                    -- saving again replaces
);
CREATE TABLE IF NOT EXISTS fork_summary_undo (   -- the summary before the last "Replace summary"
    meeting_id TEXT PRIMARY KEY REFERENCES meetings(id) ON DELETE CASCADE,
    result TEXT NOT NULL,                        -- summary_processes.result as it was
    saved_at TEXT NOT NULL
);
```

### `20261210000000_fork_upcoming.sql` (F12)

```sql
CREATE TABLE IF NOT EXISTS fork_upcoming_cache ( -- the last calendar fetch, for the offline view
    id INTEGER PRIMARY KEY CHECK (id = 1),
    events_json TEXT NOT NULL,                   -- Vec<calendar::model::Event>
    fetched_at TEXT NOT NULL
);
```

### `20261211000000_fork_actions_source.sql` (F10, added after review)

A fourth migration, added in the F10 branch by orchestrator decision D-12: `source_text TEXT` on `fork_actions` and `fork_decisions`, the text an item was extracted with (NULL for items I added; existing unedited extracted rows are filled from their text). Edits never change it, and re-extraction treats a new item matching a kept row's or tombstone's `source_text` as a duplicate, so an item I reworded does not come back in its original words. Internal: not exported and not sent to the frontend. Additive (two new columns, no new table); reversal is restoring the automatic backup as above. `scripts/fork/dev-build.sh` needs no change.

No people table and no series column: `calendar::model::Event` gains `recurring_event_id: Option<String>` with `#[serde(default)]` (stored inside the existing `fork_meeting_calendar.event_json`), and history and people are computed in Rust from the matched events (D-4).

### Dev data

`scripts/fork/dev-build.sh` delete list gains: `fork_actions`, `fork_decisions`, `fork_action_runs`, `fork_meeting_outputs`, `fork_summary_undo`, `fork_upcoming_cache`, and (X-1) `fork_search`, `fork_search_docs`.

## 4. Shared pieces (foundations)

### 4.1 `fork::llm` – one way to call the summary model

`frontend/src-tauri/src/fork/llm.rs` (or `llm/mod.rs`).

```rust
pub struct ResolvedModel { /* provider, model name, key, endpoints, token threshold, app data dir */ }
impl ResolvedModel {
    pub fn label(&self) -> String;          // "provider:model", same text as fork_meeting_meta.summary_model
    pub fn token_threshold(&self) -> usize;
}
/// The summary model chosen in Settings (the one fork::autosummary uses).
pub async fn resolve<R: Runtime>(app: &AppHandle<R>, pool: &SqlitePool) -> Result<ResolvedModel, String>;
/// One prompt, one answer. The error never carries provider text.
pub enum LlmError { Cancelled, TimedOut, Failed }   // Display: "Cancelled." / "The model did not answer." / "The model could not be reached or returned an error."
pub async fn complete(model: &ResolvedModel, system: &str, user: &str,
                      cancel: &CancellationToken) -> Result<String, LlmError>;
pub fn estimate_tokens(text: &str) -> usize; // the same estimate summary::processor uses
pub fn extract_json(text: &str) -> Option<&str>; // strips ``` fences and prose; the outermost {...}
```

Rules:
- **Single source of truth.** The provider resolution now inline in `summary/service.rs` (about lines 373–505: provider, API key, Ollama endpoint, custom OpenAI config, token threshold, app data dir) is extracted **in place** into one `pub(crate)` function in that file, marked `// FORK: F10 - shared with fork::llm`, and `process_transcript_background` calls it. `fork::llm::resolve` calls the same function. Summary behaviour, error texts and status updates must not change; the existing summary tests must pass untouched. Do not copy the logic.
- `complete` wraps `summary::llm_client::generate_summary`; no other fork code calls `generate_summary` directly.
- `Debug` for `ResolvedModel` must not print the API key. Nothing in `fork::llm` logs prompt or answer text.
- Tests: `extract_json` (fenced, prose around, nested braces, none); `label`; resolution for at least Ollama and one cloud provider against an in-memory database; `complete` against a local test HTTP server speaking the OpenAI-compatible format (the survey notes test servers exist; copy that pattern).

### 4.2 `fork::actions::model` and `fork::actions::store`

Types (all `Serialize`/`Deserialize`, snake_case fields; mirrored by hand in `frontend/src/lib/forkActions.ts`):

```rust
pub struct Action { id, meeting_id, task, owner: Option<String>, owner_is_me: bool, due: Option<String>,
                    due_text: Option<String>, at_seconds: Option<f64>, done: bool, done_at: Option<String>,
                    origin: String, edited: bool }
pub struct Decision { id, meeting_id, decision, at_seconds: Option<f64>, origin: String, edited: bool }
pub struct Run { status: String, error: Option<String>, model: Option<String>, started_at, finished_at }
pub struct OpenAction { #[serde(flatten)] action: Action, meeting_title: String, meeting_started_at: String }
pub const ORIGIN_MODEL/NOTES/MANUAL, STATUS_RUNNING/DONE/FAILED
```

Store functions take `&SqlitePool`, return `Result<_, sqlx::Error>`, never return rows with `deleted = 1` unless named `*_including_deleted`:
`actions(meeting_id)`, `decisions(meeting_id)`, `open_actions()` (not done, not deleted, joined to the meeting title and start, due date ascending with NULL last, then meeting start descending), `open_actions_for(meeting_ids)`, `open_count(meeting_id)`, `insert_action`, `update_action` (sets `edited = 1`), `set_done` (sets or clears `done_at`), `delete_action` (model/notes origin: `deleted = 1`; manual: row removed; returns the meeting id), `restore_action` (clears a tombstone), the same for decisions, `replace_notes_actions(meeting_id, actions)` and `replace_model_items(meeting_id, actions, decisions)`, each one transaction replacing only the replaceable rows of its own origin (§ F10 merge rules; resulting order: kept rows, notes actions, model actions), `run(meeting_id)`, `set_run(...)`.
Validation helpers on the model (`validate(&self) -> Result<(), String>`): task 1–500 characters after trimming; owner ≤ 100; `due` a real `YYYY-MM-DD` date; `due_text` ≤ 100; decision 1–1,000.

Tests with `fork::export::store::test_support` (in-memory database, real migrations): CRUD, cascade on meeting delete, ordering of `open_actions`, tombstones, validation limits.

### 4.3 Calendar additions

- `calendar::model::Event.recurring_event_id: Option<String>` (`#[serde(default)]`), read from Google's `recurringEventId` in `google.rs` `parse_event`. Test: old stored JSON without the field still parses; an instance of a series carries the id.
- X-2: the Keychain service name comes from the app identifier (`com.stigwart.notewright` → `com.stigwart.notewright.calendar`, unchanged; `com.stigwart.notewright.dev` → `com.stigwart.notewright.dev.calendar`). Test the name mapping as a pure function. Do not read or write any Keychain entry in tests.

### 4.4 Frontend

- `frontend/src/lib/forkActions.ts`: the TypeScript interfaces for §4.2 only. Each feature adds its own invoke wrappers in its own `lib/fork<Feature>.ts` (survey §9 item 3: wrappers, not direct `invoke` in components).

### 4.5 Worktree set-up script

`scripts/fork/setup-worktree.sh <path to the main checkout>`: runs `pnpm install --frozen-lockfile` in `frontend/` and **copies** (never moves) the staged sidecar binaries from the main checkout's `frontend/src-tauri/binaries/`. Every builder and reviewer runs it first. F13 extends it to build and stage `notewright-mcp`.

## 5. Command contracts

All commands follow survey §4.1: `fork_<feature>_<verb>`, generic over `R: Runtime`, `try_state` pool helper, `Result<T, String>` with a plain-English error, the technical cause logged with the meeting id only. JavaScript arguments are camelCase. Every per-meeting command and hook ignores template-preview meetings (`fork::templates::preview::is_preview`).

| Feature | Command | Arguments | Returns |
|---|---|---|---|
| F10 | `fork_actions_get` | `meeting_id` | `{ actions, decisions, run }` |
| F10 | `fork_actions_extract` | `meeting_id` | `()`; progress by event |
| F10 | `fork_actions_save_action` | `meeting_id`, `action: { id?, task, owner?, owner_is_me, due?, due_text? }` | `Action` |
| F10 | `fork_actions_set_done` | `id`, `done` | `Action` |
| F10 | `fork_actions_delete_action` | `id` | `()` |
| F10 | `fork_actions_save_decision` | `meeting_id`, `decision: { id?, decision }` | `Decision` |
| F10 | `fork_actions_delete_decision` | `id` | `()` |
| F10 | `fork_actions_open` | – | `Vec<OpenAction>` |
| F11 | `fork_quick_actions_list` | – | `Vec<QuickAction>` (built-ins then saved) |
| F11 | `fork_quick_actions_save_prompt` / `_delete_prompt` | `prompt` / `id` | `Vec<QuickAction>` |
| F11 | `fork_quick_actions_import` / `_export` | – (file dialog) | `Option<...>` as templates do |
| F11 | `fork_quick_actions_run` | `meeting_id`, `action_id` | `QuickResult { action_id, name, markdown, model, output, notice? }` |
| F11 | `fork_quick_actions_cancel` | `meeting_id` | `()` |
| F11 | `fork_quick_actions_outputs` | `meeting_id` | `Vec<Output>` |
| F11 | `fork_quick_actions_save_output` / `_delete_output` | `meeting_id, action_id, name, markdown, model` / `id` | `Vec<Output>` |
| F11 | `fork_quick_actions_replace_summary` / `_undo_replace` / `_can_undo` | `meeting_id, markdown` / `meeting_id` | `()` / `()` / `bool` |
| F12 | `fork_upcoming_list` | `refresh: bool` | `Upcoming { connected, events, fetched_at, stale }` |
| F12 | `fork_upcoming_get` | `event_key` | `UpcomingDetail` |
| F12 | `fork_upcoming_get_settings` / `_set_settings` | – / `settings` | `UpcomingSettings` |
| F12 | `fork_people_list` / `fork_people_get` | – / `person_key` | `Vec<PersonRow>` / `PersonDetail` |
| F13 | `fork_mcp_info` | – | `McpInfo { available, command, args, claude_desktop_json, claude_code_command }` |
| F13 | `fork_mcp_test` | – | `McpTest { ok, meetings, message }` |

Events (survey §4.1: `EVENT_*` constant, payload struct with `meeting_id`): `fork-actions` `{ meeting_id, status }` (status: `running | done | failed | changed`); `fork-quick-outputs` `{ meeting_id }`; `fork-upcoming` `{}` (cache refreshed).

Field-level shapes are in each feature spec.

## 6. Export format additions (the contract between F10, F11 and F13)

Fields are only added. Document each in `docs/fork/EXPORT-FORMAT.md` tagged with its feature.

`summary.md` front matter and `raw/meeting.json` (F10). Emitted with the existing hand-written YAML helpers (`yq`), one line per key; an empty list is `actions: []`:

```yaml
actions:
  - id: "action-1b2c…"
    task: "Send the pricing deck"
    owner: "Ed"            # or null
    owner_is_me: false
    due: "2026-12-11"      # or null
    due_text: "next Friday" # or null
    at: 754                # seconds into the recording, or null
    done: false
decisions:
  - id: "decision-9f…"
    decision: "Keep the annual plan at the current price"
    at: 1312               # or null
```

`meeting.json` uses the same keys and value types (JSON numbers for `at`). `meetings.jsonl` lines gain `"open_actions": <count>` (F10).

F11: files `outputs/<name>.md` in the meeting folder (front matter as other files, `type: meeting-output`, plus `action: "<name>"` and `output_model: "provider:model"` or null); `meeting.json` gains `outputs: [{ "name", "file", "model", "updated" }]` (`file` relative to `meeting.json`, e.g. `../outputs/Follow-up email.md`); `ExportSettings.export_outputs` (default true, `#[serde(default)]`).

F13 reads only what §6 and `EXPORT-FORMAT.md` describe.

## 7. Dependencies, build order, parallel work

```
foundations ──► F10 ──► F12
            ├─► F11
            └─► F13
```

- Foundations first; nothing starts until it is merged.
- Batch 1, in parallel: **F10, F11, F13**. F11 reads actions through `fork::actions::store` (foundations), so it does not wait for F10. F13 builds against §6 with fixture folders.
- Batch 2: **F12**, after F10 is merged, because it reuses F10's action-row component.
- Merge order into `release/f10-f13`: foundations, F10, F11, F13, F12.

Files more than one feature edits (keep each edit small and marked `// FORK: Fxx`; the merge agent resolves the overlaps):

| File | F10 | F11 | F12 | F13 |
|---|---|---|---|---|
| `src-tauri/src/lib.rs` (command list, service start) | ✓ | ✓ | ✓ | ✓ |
| `src-tauri/src/fork/mod.rs` | – (foundations declare `actions`, `llm`) | ✓ | ✓ | ✓ |
| `fork/export/{document,gather,writer}.rs` | actions, decisions, `open_actions` | outputs | – | – |
| `fork/export/settings.rs`, `ForkExportSettings.tsx` | – | `export_outputs` | – | – |
| `fork/export/hooks.rs` / `summary/service.rs:648` | extraction after summary | clear undo after summary | – | – |
| `app/meeting-details/page-content.tsx` | section under the summary | menu and outputs list | – | – |
| `app/settings/page.tsx` | – | – | Upcoming options (Calendar tab) | Integrations group |
| `ForkMeetingsHome.tsx` | "Open actions" button | – | Upcoming section, "People" button | – |
| `tauri.conf.json`, `Cargo.toml` (workspace), `scripts/**` | – | – | – | ✓ |
| `docs/fork/{CHANGELOG,USER-GUIDE,EXPORT-FORMAT,DECISIONS,SPEC}.md` | ✓ | ✓ | ✓ | ✓ |

Any other upstream file is off limits unless the feature spec lists it.

## 8. Quality gates (what "lint, type-check, tests, build" mean here)

Run `scripts/fork/setup-worktree.sh` first. From survey §5–6:

| Gate | Command | Pass |
|---|---|---|
| Rust tests | `cargo test --lib` in `frontend/src-tauri` (with the `ffmpeg` link on `PATH`, DEV-TESTING §4a) | 0 failed |
| Rust lint | `cargo clippy --lib` | no warnings under `src/fork` |
| Rust format | `rustfmt --edition 2021 --check <changed files>` | no output |
| Types | `npx tsc --noEmit` in `frontend` | no output |
| Frontend tests | each file on its own with `bun test` (DEV-TESTING §4a) | 13 files pass (60 tests) plus any new ones; 0 fail; 1 file has no bun tests |
| Frontend build | `pnpm run build` in `frontend` | static export completes |
| F13 only | `cargo test -p notewright-mcp`, `cargo clippy -p notewright-mcp`, `cargo build --release -p notewright-mcp` | clean |
| App build | `scripts/fork/dev-build.sh` | **only on `release/f10-f13` after a merge, one at a time** (D-5) |

ESLint is not installed in this repo and is not a gate; do not add it (D-6).

After each merge the merge agent runs the Dev build and the DEV-TESTING §4b–c checks with made-up data. No one switches on the microphone. Nothing in F10–F13 changes what happens when a recording starts or stops; if a builder finds it must, that is a blocking issue.

## 9. Cross-cutting rules

- **Privacy.** Never log notes, transcript, summary, action, decision, prompt, model output, attendee or calendar text. Log ids, counts, statuses and error causes.
- **Previews.** Skip `fork-preview-*` meetings everywhere.
- **Export.** Every change to exported data calls `fork::export::hooks::meeting_edited(&app, &meeting_id)` (debounced re-export), as `fork_notes_save` does.
- **Errors.** User-facing strings are plain English sentences; failures are shown with `toast.error(title, { description })`; a background failure leaves a status the meeting page can show with a "Try again" action.
- **Accessibility.** Follow survey §4.7: labels on icon buttons, visible focus rings, `aria-live="polite"` for progress, full keyboard operation, no information by colour alone.
- **Copy.** Sentence case, first person for the user's things, en dash in UI strings.
- **No new dependencies** except `rmcp` (and what it strictly requires) in the `notewright-mcp` crate (D-3).
- **Docs.** Each feature updates `docs/fork/CHANGELOG.md` (Unreleased), `USER-GUIDE.md`, `EXPORT-FORMAT.md` where it adds fields, `DECISIONS.md` (`## Fxx decisions` table with the confirmed answers from §1), and the feature's status line in `SPEC.md`.
- **Secrets.** F13 never opens the database or any settings file other than `export_settings.json`.
