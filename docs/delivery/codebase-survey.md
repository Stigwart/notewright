# Codebase survey for F10–F13

Written 6 December 2026 on branch `release/f10-f13` (base `67c48af`, F9 committed). Read-only survey: no code was changed, nothing was built or run. Every claim cites a file; where docs and code disagree the code wins and the difference is listed in section 9. Paths are relative to the repo root unless they start with `/`.

Short names used below: `TAURI` = `frontend/src-tauri`, `FORK` = `frontend/src-tauri/src/fork`, `FE` = `frontend/src`.

---

## 1. Stack and versions

### Rust (desktop core)

| Item | Declared | Resolved (`Cargo.lock`) | Where |
|---|---|---|---|
| Workspace | members `frontend/src-tauri`, `llama-helper`; edition 2021, `rust-version = "1.77"` | – | `Cargo.toml` |
| Crate | `notewright` 1.0.3, lib name `app_lib` (`staticlib`, `cdylib`, `rlib`) | – | `TAURI/Cargo.toml:1-16` |
| Toolchain on this Mac | – | rustc / cargo 1.100.1 | `rustc --version` |
| Tauri | `tauri = "2.6.2"` (features `macos-private-api`, `tray-icon`) | 2.11.1 | `TAURI/Cargo.toml` |
| Tauri plugins | fs 2.4, dialog 2.3, store 2.4, notification 2.3.1, updater 2.3, process 2.3, log 2.6, single-instance =2.3.7 | store 2.4.3, notification 2.3.3 | same |
| Database | `sqlx = "0.8"` features `runtime-tokio`, `sqlite`, `chrono` (no `macros` feature use: zero `query!` macros in the tree) | 0.8.6, libsqlite3-sys 0.30.1 | same |
| Async | `tokio = "1.32.0"` (`full`, `tracing`), `tokio-util` (CancellationToken), `async-trait` | tokio 1.52.3 | same |
| Serde | `serde 1` (derive), `serde_json 1` | serde 1.0.228 | same |
| Errors | `anyhow 1`, `thiserror 2.0.16` (comment says "for Parakeet"; no fork file uses either except `FORK/speakers/retranscribe.rs`) | – | same |
| HTTP | `reqwest 0.11` (blocking, multipart, json, stream) | 0.11.27 | same |
| Time | `chrono 0.4.31` (serde) | 0.4.44 | same |
| Fork-added crates | `base64` (OAuth PKCE, F3), `trash 5`, `similar 2`, `zip`, `sha2`, `security-framework 3` (macOS Keychain, F3) – each marked `# FORK` | security-framework 3.7.0 | same |
| Dev-deps | `tempfile`, `infer`, `criterion`, `memory-stats`, `strsim`, `futures` | – | same |
| Sidecar crate | `llama-helper` 0.1.0, `llama-cpp-2 =0.1.146`, features `metal`/`cuda`/`vulkan` | – | `llama-helper/Cargo.toml` |

No MCP SDK crate (`rmcp`) is in `Cargo.lock`.

### Frontend

| Item | Declared | Resolved (`pnpm-lock.yaml`, lockfile v9) |
|---|---|---|
| Next.js | `next ^14.2.25`, `output: 'export'` (static export, no server) | 14.2.35 |
| React | `react ^18.2.0` | 18.3.1 |
| TypeScript | `typescript ^5.7.2`, `strict: true`, path alias `@/* → ./src/*` (`frontend/tsconfig.json`) | 5.9.3 |
| Styling | Tailwind `^3.4.1` (+ `tailwindcss-animate`, `@tailwindcss/typography`, `container-queries`), CSS variables, `darkMode: ['class']` but the app is light-only (decision P2 in `docs/fork/DECISIONS.md`) | 3.4.19 |
| Components | shadcn/ui "new-york" style (`frontend/components.json`) over Radix (`@radix-ui/*` and `radix-ui`), icons `lucide-react`, toasts `sonner ^2`, command palette `cmdk`, `date-fns 4`, `zod 3` (used in one upstream file only), `react-hook-form` | – |
| Editors | BlockNote 0.36 (summary), Remirror, Tiptap (upstream) | – |
| Tauri JS | `@tauri-apps/api ^2.6`, plugin-fs/notification/os/process/store/updater | – |
| Tests | `@types/bun 1.3.14`, `react-test-renderer 18.3.1` | – |
| Package manager | pnpm 9.15.9 (AGENTS.md; `pnpm --version` = 9.15.9). `package.json` has no `packageManager` field. | – |
| Test runner | bun (installed at `~/.bun/bin`, version 1.4.5) | – |

`frontend/package.json` still says `"main": "electron/main.js"` (upstream leftover; no Electron in use).

---

## 2. Folder structure

```
Cargo.toml                      workspace (frontend/src-tauri + llama-helper)
llama-helper/                   local LLM sidecar (stdin/stdout JSON), built separately and staged
backend/                        dead upstream FastAPI archive – never touch
scripts/release.sh              release (real identity) – Stuart's yes only
scripts/fork/dev-build.sh       builds and installs "Notewright Dev" (the only allowed test build)
scripts/fork/dev.sh             dev mode WITH THE REAL IDENTITY – do not use without TAURI_CONFIG override
docs/fork/                      SPEC, DECISIONS, CHANGELOG, USER-GUIDE, EXPORT-FORMAT, DEV-TESTING, RELEASING, ...
docs/delivery/                  this delivery's state files
frontend/
  package.json, next.config.js, tailwind.config.js, components.json, tsconfig.json, eslint.config.mjs
  src/app/                      Next routes: page.tsx (home/recording), meeting-details/, settings/, notes/[id] (dead demo)
  src/components/               upstream components + Fork*.tsx; ui/ = shadcn primitives
  src/contexts/                 upstream React contexts (no fork contexts)
  src/hooks/                    upstream hooks + useFork*.ts; hooks/meeting-details/
  src/lib/                      helpers; fork*.ts
  src/services/                 upstream invoke wrappers (storageService, recordingService, transcriptService)
  tests/                        bun tests (components/, hooks/, lib/)
  src-tauri/
    tauri.conf.json             identity com.stigwart.notewright, externalBin, CSP, capabilities
    migrations/                 sqlx migrations, applied at startup
    templates/*.json            built-in summary templates (bundled as resources)
    binaries/                   gitignored; staged sidecars llama-helper-<triple>, ffmpeg-<triple>
    build.rs, build/            ffmpeg download + onnxruntime
    src/lib.rs                  Tauri builder, setup, command registration
    src/state.rs                AppState { db_manager }
    src/database/               DatabaseManager, setup, repositories/ (upstream)
    src/summary/                summary service, LLM client, templates, summary_engine (llama-helper sidecar)
    src/api/api.rs              upstream api_* commands (meetings CRUD, save transcript)
    src/audio/, whisper_engine/, parakeet_engine/   recording and transcription (upstream)
    src/tray.rs                 menu-bar menu (fork items marked)
    src/fork/                   all fork-only Rust
```

### Map of `FORK/` (`frontend/src-tauri/src/fork/`, 18,941 lines incl. tests)

| Module | Feature | What it does |
|---|---|---|
| `mod.rs` | – | Declares submodules; `prepare_data_dir` (one-time Meetily/Meetnote import, then pre-migration DB backup) runs before the DB opens |
| `commands.rs` | – | Misc commands: `fork_import_outcome`, `fork_ffmpeg_available`, `fork_ffmpeg_redownload` |
| `autorecord/` (`commands, detector, machine, rules, service, settings`) | F2 | Detects call apps using the mic, countdown state machine, starts/stops recordings, `#norecord` via calendar |
| `autosummary.rs` | F4 | Background summary after a meeting is saved; `transcript_text(doc)` builds `[mm:ss] Speaker: text` lines; emits `fork-summary-started` |
| `calendar/` (`apply, commands, details, google, keychain, matching, model, service, store`) | F3 | Google Calendar (read-only) via OAuth PKCE; Keychain secrets; matches a recording to an event; "Meeting details" section; summary context |
| `db_backup.rs`, `sqlite_snapshot.rs` | – | Snapshot DB to `<app data>/backups/` when the build has newer migrations; keeps 5 |
| `export/` (`commands, document, gather, hooks, naming, service, settings, store, summary_md, writer`) | F1 | Meeting folder export, `meetings.jsonl`, retry queue, run-after command; `hooks.rs` = one-line calls placed in upstream code; `store.rs` owns `fork_meeting_meta` and the shared test DB helpers |
| `ffmpeg_repair.rs` | N5 | Checksum-verified FFmpeg re-download |
| `final_transcript/` (`commands, compare, discard, live_model, service, settings, store`) | 1.0.2 two-pass | Queue that re-transcribes after a recording; status table `fork_final_transcript`; discards empty recordings |
| `legacy_import.rs`, `previous_name.rs` | D2 | Import from `com.meetily.ai` / earlier "Meetnote" identity |
| `notes/` (`commands, store, text`) | F9 | Live and saved notes; summary block; export text |
| `notices.rs` | – | `fork-notice` event + system notification for problems upstream only logged |
| `recordings.rs` | N2 | Recordings working folder |
| `retention/` | F7 | Audio clean-up after N days |
| `search/` (`commands, index, query`) | F6 | FTS5 index per meeting, dirty-flag triggers, `fork_search` command |
| `speakers/` (`cancel, commands, echo, live, retranscribe, settings, store`) | F8 | Me vs Them labels |
| `templates/` (`commands, library, preview, settings, starters/*.json`) | F4 | Custom template JSON files in `<app data>/templates/`, per-source defaults, "preview on a past meeting" |
| `vocabulary/` | F5 | Correction pairs and spelling reference for summaries |

### Fork frontend files

| File | Role |
|---|---|
| `FE/components/ForkMeetingsHome.tsx` | Meetings page (launch screen): day-grouped list, search and record buttons. F12 "Upcoming" goes above this list |
| `FE/components/ForkSummaryNotesTabs.tsx`, `ForkNotesEditor.tsx`, `ForkLiveNotes.tsx` | F9 panes and editor |
| `FE/components/ForkMeetingHeading.tsx`, `ForkMeetingCalendar.tsx`, `ForkMeetingActions.tsx` | Meeting page heading, calendar picker, rename/delete dialogs (hook `useForkMeetingActions`) |
| `FE/components/ForkSearchPanel.tsx` | ⌘K search (opened by window event `fork-open-search`) |
| `FE/components/ForkSpeakers.tsx`, `ForkFinalTranscriptNote.tsx`, `ForkStartupNotices.tsx` | Speaker feed, final-transcript note, global toasts for `fork-notice` / `fork-export` |
| `FE/components/Fork*Settings.tsx`, `ForkAudioCleanup.tsx`, `ForkAutoSummarySwitch.tsx` | Settings panels (export, autorecord, calendar, templates, vocabulary, final transcript) |
| `FE/lib/forkNotes.ts`, `forkSpeakers.ts`, `forkMeetingList.ts` | Types, pure helpers, module-level signals, hooks |
| `FE/hooks/useForkFinalTranscript.ts`, `useForkFocusLine.ts` | Fork hooks |

Fork UI is mounted from upstream files with `// FORK` markers: `FE/app/layout.tsx:27-31,263-288`, `FE/app/page.tsx:23-24,192-233`, `FE/app/meeting-details/page-content.tsx:2-16,64-265`, `FE/app/settings/page.tsx:13-18,22-60,144-165`.

---

## 3. Naming conventions

| Thing | Convention | Examples |
|---|---|---|
| Rust fork module | `fork::<feature>` folder with `mod.rs` (doc comment `//! FORK: Fx - ...`), `commands.rs`, `store.rs` (SQL), `service.rs` (background work), `settings.rs` (Tauri store), pure logic in its own file | `FORK/notes/{mod,commands,store,text}.rs` |
| Tauri command (fork) | `fork_<feature>_<verb/noun>`, snake_case | `fork_notes_get`, `fork_live_notes_save`, `fork_calendar_day_events`, `fork_templates_preview_start`; one exception `fork_search` |
| Tauri command (upstream) | `api_*` and bare names | `api_get_meetings`, `api_process_transcript`, `start_recording` |
| Frontend invoke args | camelCase in JS, Tauri maps to snake_case Rust params | `invoke('fork_notes_save', { meetingId, notes })` → `meeting_id: String` (`FE/components/ForkSummaryNotesTabs.tsx:24-28`) |
| Event (Rust→UI) | `fork-<feature>[-<what>]`, kebab-case, declared as `pub const EVENT_*: &str` in the module | `fork-export`, `fork-export-backfill`, `fork-calendar-updated`, `fork-summary-started`, `fork-final-transcript`, `fork-speakers-changed`, `fork-autorecord-status`, `fork-notice`, `fork-open-notes` |
| Window CustomEvent (UI→UI) | `fork-<thing>` constant exported from the component | `FORK_OPEN_SEARCH = 'fork-open-search'` (`FE/components/ForkSearchPanel.tsx:16`) |
| Tray menu id | `fork_<feature>_<action>` | `MENU_OPEN = "fork_open_notes"` (`FORK/notes/mod.rs:15`) |
| TS fork files | Components `Fork<Name>.tsx` (PascalCase, named export `export function ForkX`), libs `fork<Name>.ts`, hooks `useFork<Name>.ts`; exported helpers prefixed `fork` | `forkFlushNotes`, `forkGroupMeetings` |
| DB tables | `fork_<noun>` snake_case; one row per meeting keyed `meeting_id TEXT PRIMARY KEY` | `fork_meeting_meta`, `fork_meeting_calendar`, `fork_meeting_notes`, `fork_final_transcript` |
| DB columns | snake_case; times are RFC 3339 `TEXT` (`*_at`); booleans `INTEGER NOT NULL DEFAULT 0`; enumerations as `TEXT` with allowed values in a SQL comment; JSON as `TEXT` (`*_json` or plain, e.g. `line_times`) | `fork_meeting_calendar.event_json`, `fork_meeting_notes.line_times` |
| Upstream columns | mixed camelCase (`settings.whisperModel`, `groqApiKey`) – do not copy | `TAURI/migrations/20250916100000_initial_schema.sql` |
| Migration files | `YYYYMMDDHHMMSS_<name>.sql`; fork ones are `2026120[3-7]..._fork_<feature>.sql`, header comment `-- FORK: ...`, one file per feature, forward only | `20261207000000_fork_notes.sql` |
| Settings keys | One Tauri store JSON per feature in the app data folder, single key `"settings"`; struct with `#[serde(default)]` + `Default` | `export_settings.json`, `template_settings.json`, `final_transcript_settings.json`, `retention_settings.json`, `speaker_settings.json`, `autorecord_settings.json`; exceptions `calendar_settings.json` key `"accounts"`, `vocabulary.json` key `"vocabulary"` |
| Status strings | `pub const STATUS_*: &str` in the store module | `FORK/export/store.rs:6-12`, `FORK/calendar/store.rs:9-14` |
| Upstream edit marker | `// FORK` or `// FORK: Fx - reason` on the changed line(s) | `TAURI/src/summary/service.rs:353,360,366,597,632,648` |

---

## 4. Patterns

### 4.1 "API routes" = Tauri commands

**Definition.** A free function with `#[tauri::command]` in `FORK/<feature>/commands.rs`, generic over `R: Runtime`, taking `AppHandle<R>` and plain-typed args, returning `Result<T, String>` (or `T` for infallible reads). DB access goes through a local `pool()` helper using `try_state` (dominant in fork):

```rust
// FORK/notes/commands.rs:10-14, 29-38
fn pool<R: Runtime>(app: &AppHandle<R>) -> Result<sqlx::SqlitePool, String> {
    app.try_state::<AppState>()
        .map(|state| state.db_manager.pool().clone())
        .ok_or_else(|| "The database is not ready yet.".to_string())
}
#[tauri::command]
pub async fn fork_notes_get<R: Runtime>(app: AppHandle<R>, meeting_id: String)
    -> Result<Option<Notes>, String> {
    store::get(&pool(&app)?, &meeting_id).await.map_err(|e| {
        log::error!("Could not read the notes of meeting {}: {}", meeting_id, e);
        "Your notes could not be loaded.".to_string()
    })
}
```

The same `pool()` helper is copy-pasted in `notes/commands.rs`, `templates/commands.rs:12-16`, `export/service.rs:153-156`, `calendar/service.rs:58-61`, `final_transcript/service.rs:94-97`. Upstream instead takes `state: tauri::State<'_, AppState>` (`TAURI/src/api/api.rs:359-363`). **New fork code: use `try_state`** – `AppState` is only managed after the DB opens, and on first launch it is managed later (`TAURI/src/database/setup.rs:14-37`), so `State<AppState>` can fail where `try_state` degrades cleanly.

Return types are `Serialize` structs defined next to the command (e.g. `LiveNotes`, `FORK/notes/commands.rs:56-61`; `SearchResponse`, `FORK/search/commands.rs:9-16`). Settings commands return the saved settings back (`fork_templates_set_settings` → `settings::load`, `FORK/templates/commands.rs:23-30`). File pickers use `tauri_plugin_dialog` with a oneshot channel and return `Option<String>` (`FORK/templates/commands.rs:60-82`).

**Registration.** Every command is listed in `tauri::generate_handler![...]` in `TAURI/src/lib.rs:755-821`, fork block at the end, first line of each feature tagged `// FORK: Fx`:

```rust
// TAURI/src/lib.rs:818-821
fork::notes::commands::fork_notes_get, // FORK: F9
fork::notes::commands::fork_notes_save,
fork::notes::commands::fork_live_notes_get,
fork::notes::commands::fork_live_notes_save,
```

Background services are started in `setup` after the DB is initialised (`TAURI/src/lib.rs:719-729`: `fork::export::service::start(&_app.handle());` etc.). There is no capability/permission list per command (Tauri 2 app commands are allowed by default; `tauri.conf.json` capabilities cover plugins only).

**Frontend invocation.** Three patterns exist:
1. Direct `invoke<T>('fork_x', {...})` inside the component, with the TS interface hand-written in the same file – **dominant in fork** (e.g. 16 calls in `ForkTemplateSettings.tsx`; `ForkFinalTranscriptSettings.tsx:9-31`).
2. Hooks/helpers in `FE/lib/fork*.ts` / `FE/hooks/useFork*.ts` that wrap invoke + listen (`useForkFinalTranscript`, `forkSpeakers.ts`).
3. Upstream singleton services in `FE/services/*Service.ts` (not used by fork code).

`FE/lib/forkNotes.ts` holds types and pure helpers but **no invoke wrappers** (the components call invoke). There is no generated TS from Rust types (no ts-rs/specta): every Rust struct crossing the bridge is duplicated by hand in TS, so field names must be checked on both sides. Recommendation for F10–F13: put the TS interface and thin invoke wrappers for a feature in `FE/lib/fork<Feature>.ts` (pattern 2) so several components share one definition.

**Events (Rust → UI).** Constant in the module, emitted with `app.emit(EVENT, payload)`, errors ignored (`let _ =`). Payloads are small `Serialize` structs that always carry `meeting_id` when meeting-scoped:

```rust
// FORK/export/service.rs:25, 56-63, 266-268
pub const EVENT_EXPORT: &str = "fork-export";
#[derive(Debug, Clone, Serialize)]
struct ExportEvent { meeting_id: String, status: &'static str, message: Option<String>, path: Option<String> }
if let (false, Some(event)) = (quiet, event) { let _ = app.emit(EVENT_EXPORT, event); }
```

Exceptions: `fork-speakers-changed` sends a bare string; `fork-open-notes` sends `()`; final transcript's constant is just `EVENT` (`FORK/final_transcript/service.rs:20`). Listener set-up and tear-down in React (`FE/hooks/useForkFinalTranscript.ts:35-66`):

```ts
const unlistenStatus = listen<ForkFinalTranscriptStatus>('fork-final-transcript', event => {
  if (cancelled || event.payload.meeting_id !== meetingId) return;
  setStatus(event.payload);
});
return () => { cancelled = true; unlistenStatus.then(stop => stop()); };
```

Global listeners are mounted once in `FE/app/layout.tsx` (`ForkOpenNotesListener`, `ForkStartupNotices`). Tests must mock `@tauri-apps/api/event` (`frontend/tests/hooks/summary-generation.test.tsx:17-20`).

### 4.2 Data access

- **Pool.** One `SqlitePool` in `DatabaseManager` (`TAURI/src/database/manager.rs:7-44`), opened with `SqlitePool::connect(path)` (sqlx defaults: WAL journal, foreign keys on – the F9 test `deleting_the_meeting_deletes_its_notes` relies on `ON DELETE CASCADE`). DB file: `<app data>/meeting_minutes.sqlite`. Reached via `app.try_state::<AppState>()` → `state.db_manager.pool()`.
- **Where queries live.** Fork: raw SQL strings in `FORK/<feature>/store.rs` as `pub async fn` taking `&SqlitePool` (testable without Tauri). Upstream: `TAURI/src/database/repositories/*.rs` as `impl XRepository { pub async fn ... }` with `#[derive(FromRow)]` models (`database/models.rs`). Fork **dominant style**: `sqlx::query_as::<_, (A, B, ...)>` into tuples, mapped by a `from_row`/`from_raw` function (`FORK/notes/store.rs:19-35`, `FORK/calendar/store.rs:25-51`); only 2 `FromRow` derives in fork. No compile-time checked `query!` macros anywhere.
- **Upserts.** `INSERT ... ON CONFLICT(key) DO UPDATE SET col = excluded.col` (`FORK/notes/store.rs:38-52`). Partial updates with `COALESCE(?, col)` (`FORK/export/store.rs:75-100`, `set_facts`).
- **Transactions.** `let mut tx = pool.begin().await?; ... .execute(&mut *tx) ...; tx.commit().await?` – 5 uses in fork, e.g. `FORK/notes/store.rs:127-147`, `FORK/search/index.rs:38-49,75-104`.
- **JSON in columns.** Serialized with `serde_json::to_string`, parsed leniently (`unwrap_or_default`) on read (`FORK/notes/store.rs:15-26`, `FORK/calendar/store.rs:33-40`).
- **Migrations.** `sqlx::migrate!("./migrations").run(&pool)` at every launch (`TAURI/src/database/manager.rs:39`); embedded at compile time. Before opening, `fork::prepare_data_dir` compares the highest embedded version with the highest applied one and snapshots the DB to `<app data>/backups/meeting_minutes-before-<version>-<stamp>.sqlite` if behind (`FORK/db_backup.rs:15-80`, keeps 5). **No down migrations exist** (no `.down.sql` files); sqlx refuses to open a DB that has an applied migration the build does not know, so migrations are forwards-only (DEV-TESTING §2). "Reversal" in practice = restore the automatic pre-migration backup. Fork migrations are additive (`CREATE TABLE IF NOT EXISTS`, `ALTER TABLE ADD COLUMN`), comment allowed values, and add indexes for lookups.
- **FTS changes.** FTS5 tables cannot gain columns; F9 dropped and recreated `fork_search` and flagged every meeting dirty (`TAURI/migrations/20261207000000_fork_notes.sql:24-34`). Triggers use `INSERT ... SELECT ... WHERE NOT EXISTS` rather than `INSERT OR IGNORE` (reason in `20261204000000_fork_search.sql:26-29`).

**Schema F10–F13 will read or extend** (from `TAURI/migrations/`):

```sql
-- upstream (20250916100000_initial_schema + later ALTERs)
meetings(id TEXT PK, title TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
         folder_path TEXT)                                   -- created_at = when the row was saved
transcripts(id TEXT PK, meeting_id TEXT NOT NULL → meetings ON DELETE CASCADE, transcript TEXT NOT NULL,
            timestamp TEXT NOT NULL, summary TEXT, action_items TEXT, key_points TEXT,   -- last three unused
            audio_start_time REAL, audio_end_time REAL, duration REAL, speaker TEXT)    -- 'mic' | 'system'
summary_processes(meeting_id TEXT PK → meetings CASCADE, status TEXT NOT NULL, created_at, updated_at,
            error TEXT, result TEXT /* JSON: markdown, summary_json, english_cache... */, start_time, end_time,
            chunk_count INTEGER, processing_time REAL, metadata TEXT,
            result_backup TEXT, result_backup_timestamp TEXT)   -- backup cleared on completion
transcript_chunks(meeting_id TEXT PK → meetings CASCADE, meeting_name, transcript_text NOT NULL,
            model TEXT NOT NULL /*provider*/, model_name TEXT NOT NULL, chunk_size, overlap, created_at)
settings(id PK, provider, model, whisperModel, groqApiKey, openaiApiKey, anthropicApiKey, ollamaApiKey,
         openRouterApiKey, ollamaEndpoint, customOpenAIConfig, geminiApiKey)   -- API KEYS IN PLAIN TEXT (N3)
meeting_notes(meeting_id PK, notes_markdown, notes_json, created_at, updated_at)   -- upstream, unused by any code

-- fork
fork_meeting_meta(meeting_id TEXT PK /* no FK: survives deletion */, source TEXT, auto_recorded INTEGER,
    started_at TEXT, ended_at TEXT, duration_seconds REAL, template_id TEXT, summary_model TEXT, language TEXT,
    export_status TEXT NOT NULL DEFAULT 'none', export_base_name TEXT, export_index_line TEXT, export_error TEXT,
    exported_at TEXT, deleted_at TEXT, created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
    layout INTEGER NOT NULL DEFAULT 1, audio_removed_at TEXT, audio_removed_days INTEGER,
    split_channels INTEGER NOT NULL DEFAULT 0)
fork_meeting_calendar(meeting_id TEXT PK /* no FK */, status TEXT NOT NULL /* pending|matched|none|cleared */,
    matched_by TEXT /* meet_code|call_link|overlap|manual */, event_json TEXT /* model::Event, description ≤2000 */,
    meet_code TEXT, applied_title TEXT, updated_at TEXT NOT NULL)
fork_meeting_notes(meeting_id TEXT PK → meetings CASCADE, markdown TEXT NOT NULL,
    line_times TEXT NOT NULL DEFAULT '[]', updated_at TEXT NOT NULL)
fork_live_notes(folder_path TEXT PK, markdown TEXT NOT NULL, line_times TEXT NOT NULL DEFAULT '[]', updated_at TEXT NOT NULL)
fork_final_transcript(meeting_id TEXT PK → meetings CASCADE, status TEXT NOT NULL /* waiting|running|done|failed|cancelled */,
    error, quick_model, final_model, queued_at NOT NULL, finished_at, words_quick, words_final, words_changed)
fork_search_docs(id INTEGER PK, meeting_id TEXT NOT NULL UNIQUE, started_at TEXT NOT NULL /* UTC Z */,
    source TEXT NOT NULL, has_summary INTEGER NOT NULL DEFAULT 0)
fork_search USING fts5(title, attendees, summary, transcript, notes, tokenize='unicode61 remove_diacritics 2', prefix='2 3')
fork_search_dirty(meeting_id TEXT PRIMARY KEY)   -- filled by triggers on meetings, transcripts, summary_processes,
                                                 -- fork_meeting_calendar, fork_meeting_meta(source, started_at), fork_meeting_notes
```

Note the mixed foreign-key policy: tables holding user content cascade with the meeting (`fork_meeting_notes`, `fork_final_transcript`); `fork_meeting_meta` and `fork_meeting_calendar` deliberately have no FK so export paths survive deletion (`20261203000000_fork_meeting_meta.sql:2-3`). Calendar attendees exist only inside `event_json` (`calendar::model::Event`, `FORK/calendar/model.rs:23-46`); there is no people table and no recurring-event ID (Google's `recurringEventId` is not parsed: `FORK/calendar/google.rs` `parse_event`).

The **canonical "load a whole meeting" function** is `fork::export::gather::load(pool, id) -> Result<Option<(MeetingDoc, Meta)>, String>` (`FORK/export/gather.rs:93`). It returns title, start/end, source, calendar info, summary markdown/status, segments with speaker labels, and notes (`gather.rs:250-253`). It also **writes** newly discovered facts to `fork_meeting_meta` (doc comment at `gather.rs:89-92`), so it is not a pure read.

### 4.3 Validation and input handling

There is no validation framework. Patterns in use:
- **Normalise on the way in.** `Notes::normalised()` fixes `line_times` length and drops invalid numbers (`FORK/notes/text.rs:19-28`); called before every write.
- **`validate(&self) -> Result<(), String>`** on settings/data structs, called by `save`, with user-readable messages (`FORK/export/settings.rs:86-103`; `Template::validate` in `TAURI/src/summary/templates/types.rs:38-60`).
- **Inline checks in the service** with plain-English errors (`FORK/calendar/service.rs:123-135`: client ID must end with `.apps.googleusercontent.com`).
- **Lenient reads**: unknown/missing settings fields fall back via `#[serde(default)]` (`FORK/export/settings.rs:21`, test at 157-170).
- **SQL safety**: always bound parameters; FTS user text goes through `query::fts_expression` so punctuation cannot break the MATCH (`FORK/search/query.rs:60`, test `the_fts_expression_cannot_be_broken_by_punctuation`). The one `format!` into SQL uses a fixed table list (`FORK/templates/preview.rs:37-42`).
- **Not present:** size limits on free text (notes have none), ID format checks on `meeting_id`. Frontend does light checks (empty title → toast, `ForkMeetingActions.tsx:42-46`); `zod` is only used upstream in `FE/lib/summary-content.ts`.

### 4.4 Error handling

- **Commands return `Result<T, String>`** (48 such signatures in fork `commands.rs` files). The `Err` string is shown to the user, so it is a plain-English sentence; the technical cause goes to the log first (`FORK/notes/commands.rs:34-37`, quoted in 4.1).
- **Internal layers**: store functions return `Result<_, sqlx::Error>`; services return `Result<_, String>`. Small hand-written enums with `Display` where the caller must branch: `ExportError { Unavailable, Failed }` (`FORK/export/writer.rs:17-31`), `GoogleError { SignInExpired, Other }` (`FORK/calendar/google.rs:33-46`). No `thiserror`/`anyhow` in fork code (anyhow is used by upstream `summary_engine`).
- **Never fail the upstream operation**: hooks spawn and log (`FORK/export/hooks.rs:1-2`); services swallow and log (`FORK/notes/store.rs:55-63`, `summary_block` returns `None` on error).
- **Surfacing to the UI**: (1) the command's `Err` string → `toast.error(title, { description: String(error) })` via `sonner` (58 `toast.` calls in Fork components; Toaster mounted at `FE/app/layout.tsx:289`); (2) background problems → `fork-notice` event shown as a toast by `ForkStartupNotices.tsx:76` plus a macOS notification (`FORK/notices.rs`); (3) per-meeting job state → status row + event (`fork_final_transcript`, `fork-final-transcript`). Load errors that are not user actions often only `console.error` (11 in Fork components, e.g. `ForkFinalTranscriptSettings.tsx:22`).
- **Retry in UI**: the notes editor keeps unsaved text and retries every ≥3 s, toasting once (`FE/components/ForkNotesEditor.tsx:58-98`).

### 4.5 Logging

- `log::info!/warn!/error!` directly (117 calls in fork). Upstream also aliases `use log::{error as log_error, info as log_info}` (`TAURI/src/lib.rs:61`).
- `perf_debug!` / `perf_trace!` (`TAURI/src/lib.rs:7-34`) compile to nothing in release; for hot paths only (audio). No fork code uses them; fork code is not on hot paths.
- **Privacy rule**: never log meeting content (notes, transcript, summary text, attendee data). F9 states it in module docs (`FORK/notes/mod.rs:1-4`, `store.rs:1-2`); errors log `meeting_id` and the error, not the text. Upstream logs an endpoint origin only (`url_origin_for_log`, `summary/service.rs` CustomOpenAI branch). Calendar logs "could not read an account" without the email (`FORK/calendar/service.rs` `fetch`). **Exception to watch**: run-after-export logs the user command's stdout/stderr (`FORK/export/service.rs` `run_after`).
- Logs go to `<app data>/logs/` (release, Info) or `logs-dev/` (debug) via `tauri-plugin-log` (`TAURI/src/lib.rs:143-160`; `docs/BUILDING.md`).

### 4.6 State management

**Frontend.**
- Upstream React contexts: `RecordingStateContext` (`useRecordingState`), `SidebarProvider` (`useSidebar`: meetings list, current meeting, record toggle), `ConfigContext`, `TranscriptContext`, `OnboardingContext`, `OllamaDownloadContext`, `ImportDialogContext` (`FE/contexts/`, `FE/components/Sidebar/SidebarProvider.tsx:47-49`).
- **Fork adds no contexts.** It uses: local `useState`/`useEffect` per component; custom hooks returning state + actions (`useForkFinalTranscript`, `useForkMeetingActions`); **module-level signals** for cross-component coordination (`FE/lib/forkNotes.ts:62-108`: `forkRegisterNotesFlush`/`forkFlushNotes`, `forkOpenNotesTab`, `forkFocusLiveNotes`); window `CustomEvent`s (`fork-open-search`). The meetings list is read from `useSidebar().meetings` (`ForkMeetingsHome.tsx:17`).
- Routing is static export: pages take the id from the query string (`/meeting-details?id=...`, `ForkMeetingsHome.tsx:76`). Dynamic `[id]` segments need `generateStaticParams` and cannot take runtime ids (the only one, `FE/app/notes/[id]`, is a dead demo). **F12's upcoming-meeting page must be a query-string route.**

**Rust.**
- Tauri managed state: `AppState { db_manager }` (`TAURI/src/state.rs`), plus upstream `ParallelProcessorState`, `NotificationManagerState`, `ModelManagerState` (`TAURI/src/lib.rs:577-582`).
- Fork prefers **module statics** over managed state: `static EXPORT_LOCK: tokio::sync::Mutex<()>` (one export at a time, `FORK/export/service.rs:37`), `static CACHE: Lazy<Mutex<Cache>>` for calendar tokens and `MATCH_LOCK` (`FORK/calendar/service.rs:50-56`), `static ACTIVE: Mutex<Option<Active>>` + `Notify` for the final-transcript queue (`FORK/final_transcript/service.rs:42-48`), `RwLock<Option<PathBuf>>` for the templates dir. Poisoned std mutexes are recovered with `unwrap_or_else(|e| e.into_inner())`.
- Background tasks: `tauri::async_runtime::spawn` loops started from `setup` (`FORK/calendar/service.rs:381-390`: sleep 30 s, then retry every 15 min); blocking work in `tokio::task::spawn_blocking` (22 uses; e.g. export writer, Keychain).
- **Job/status tracking pattern** (best model for F10 extraction): a table with `status TEXT` (`waiting|running|done|failed|cancelled`) + `error`, a `Status` struct sent in an event on every change, a command to read it, commands to cancel/retry (`FORK/final_transcript/{store,service,commands}.rs`, UI `useForkFinalTranscript.ts`). Summaries use upstream `summary_processes.status` polled by the meeting page via `api_get_summary` (`FE/app/meeting-details/page.tsx:184-221`), started by `fork-summary-started`.

### 4.7 UI components and styling

- Tailwind utility classes inline; shadcn primitives in `FE/components/ui/` (`button, dialog, dropdown-menu, popover, select, switch, tabs, tooltip, sheet, textarea, input, command, accordion, scroll-area, progress, visually-hidden`...). Fork components often use raw `<button>` with Tailwind instead of `ui/button` (`ForkMeetingsHome.tsx:27-44`; `ForkExportSettings.tsx:40-43` defines `buttonClass` strings).
- Palette in fork UI: grays, `blue-600` for selection/focus, `red-500` for record/delete, `amber-50/900` for warnings (`ForkFinalTranscriptSettings.tsx:58-61`).
- **Settings screens**: `FE/app/settings/page.tsx` is a Radix `Tabs` with a left nav built from `GROUPS` (`:22-60`); each fork panel is a `<TabsContent value="...">` rendering a `Fork*Settings` component (`:144-165`). A panel is a card `rounded-lg border border-gray-200 bg-white p-6 shadow-sm`, `h3` title with an `id`, explanatory `p.text-sm text-gray-600`, a `Switch` with `aria-labelledby`, and saves on change (`ForkFinalTranscriptSettings.tsx:38-56`). F11's "Quick actions" list belongs in the Templates tab (`ForkTemplateSettings.tsx`, 592 lines); F13's "Integrations" would be a new entry in `GROUPS`.
- **Dialogs**: Radix `ui/dialog` with `VisuallyHidden` title (`ForkMeetingActions.tsx:13-14`), upstream `ConfirmationModal` for deletes.
- **Tabs**: two patterns – Radix `ui/tabs` (settings page) and hand-rolled ARIA tabs (`role="tablist"`, `aria-selected`, `aria-controls`, both panels kept mounted) in `ForkSummaryNotesTabs.tsx:30-80`. The hand-rolled one exists so the summary editor never unmounts; follow it for meeting-page panes.
- **Accessibility present**: `aria-label` on icon buttons, `aria-hidden` on icons, `focus-visible:ring-2` rings, `aria-live="polite"` for save status (`ForkNotesEditor.tsx:182`), `section aria-label`, hover-revealed actions also shown on `group-focus-within` (`ForkMeetingsHome.tsx:86`). **Absent**: no automated a11y tests, no keyboard-shortcut documentation beyond ⌘K, arrow-key navigation not implemented in the hand-rolled tabs.
- Copy style: plain English, sentence case, first person for the user's content ("My notes", "Your notes could not be saved."), en dash `–` in UI strings.

### 4.8 Summaries and LLM calls (F10, F11)

Flow for a summary:
1. UI `api_process_transcript` (`FE/hooks/meeting-details/useSummaryGeneration.ts:365`) or background `fork::autosummary::meeting_saved` (`FORK/autosummary.rs:106`) → `summary::commands::start_summary(app, pool, text, provider, model, meeting_id, custom_prompt, template_id, language, chunk_size, overlap)` (`TAURI/src/summary/commands.rs:509-521`). It creates/resets the `summary_processes` row (status pending), stores `transcript_chunks`, and spawns `SummaryService::process_transcript_background`.
2. `process_transcript_background` (`TAURI/src/summary/service.rs:335`) prepends fork context to `custom_prompt` in order notes → calendar → vocabulary (`:353-370`), then **resolves the provider inline** (~120 lines): `LLMProvider::from_str`, API key from `SettingsRepository::get_api_key` (except Ollama/BuiltInAI/CustomOpenAI), Ollama endpoint from `get_model_config`, CustomOpenAI config, token threshold (Ollama context via `METADATA_CACHE`, BuiltInAI from the model registry, 100,000 for cloud), `app_data_dir` for BuiltInAI (`:373-505`).
3. `processor::generate_meeting_summary(...)` (`TAURI/src/summary/processor.rs:363`, `pub(crate)`, chunking + combine) → `llm_client::generate_summary(client, provider, model, api_key, system_prompt, user_prompt, ollama_endpoint, custom_openai_endpoint, max_tokens, temperature, top_p, app_data_dir, cancellation_token) -> Result<LlmCompletion, String>` (`TAURI/src/summary/llm_client.rs:240-275`, `pub(crate)`). Providers: OpenAI, Groq, OpenRouter, Ollama (`/v1/chat/completions`), CustomOpenAI, Claude (Anthropic API), Gemini, BuiltInAI. Timeout 300 s.
4. **BuiltInAI** = the local `llama-helper` sidecar: `summary_engine::generate_with_builtin(app_data_dir, model_name, system, user, token)` (`TAURI/src/summary/summary_engine/client.rs:133`) via a global `SidecarManager` that spawns the binary, talks JSON over stdin/stdout, and idles out (`summary_engine/sidecar.rs:24-56`). The binary is found via `MEETILY_LLAMA_HELPER`, else next to the executable with a target-triple suffix (`sidecar.rs:108-150`).
5. On success: F3 "Meeting details" section inserted, result JSON stored with `update_process_completed`, AI title applied, then `crate::fork::export::hooks::summary_completed(&_app, &meeting_id)` (`service.rs:597-648`).

**How a fork feature should run its own prompt** (none does yet; `templates/preview.rs` re-uses the whole summary pipeline on a hidden `fork-preview-*` meeting): call `crate::summary::llm_client::generate_summary` directly from `FORK/<feature>/` (same crate, so `pub(crate)` is reachable) with a system prompt and the input text. The blocker is step 2: provider/key/endpoint resolution is not a reusable function. F10 and F11 both need it, so the foundations should extract one helper (e.g. `fork::llm::resolve(pool, app) -> ResolvedModel` + `run(prompt, input, cancel)`) rather than copy those 120 lines twice; the summary service itself can be left untouched to keep upstream merges small. Inputs: transcript text from `fork::autosummary::transcript_text(&doc)` (`[mm:ss] Speaker: text`, `FORK/autosummary.rs:27-48`), summary from `doc.summary_markdown`, notes from `fork::notes::text::Notes::for_summary()` / `summary_block` (`FORK/notes/text.rs:73-97`), calendar context `fork::calendar::service::summary_context` (`FORK/calendar/service.rs:394-402`). Model shown to the user: `fork_meeting_meta.summary_model` / `transcript_chunks.model + model_name` (`gather.rs` reads the latter). Small local models and JSON (F10): `build_openai_compat_chat_body` sets `reasoning_effort: "none"` for Ollama (`llm_client.rs:79`); there is no JSON-mode/schema support in the client today.

The upstream templates already contain an "Action Items" section (`TAURI/templates/standard_meeting.json:16`, `project_sync.json:39`, `retrospective.json:34`), so the summary text and F10's extracted actions will overlap.

### 4.9 Export pipeline (F10, F13)

Per meeting folder (`docs/fork/EXPORT-FORMAT.md`; code `FORK/export/writer.rs:300-445`, `write_export` at `:313`): `summary.md`, `transcript.md`, `notes.md` (F9, only with notes), `raw/{audio.mp4, metadata.json, transcripts.json, transcript-quick.json, transcript-changes.json, meeting.json}`, plus `<root>/meetings.jsonl` (append-only, last line per id wins). Files are written as `.<name>.tmp` then renamed (`writer.rs:1-3`).

- **Builders** are pure functions in `FORK/export/document.rs`: `front_matter(doc, kind, refs)` hand-writes YAML (strings via `yq()` = JSON string escaping, `null` for none; nested lists are emitted line by line, e.g. attendees at `:138-154`); `summary_md`, `transcript_md`, `notes_md`, `meeting_json` (`:120-268`). New fields (F10 `actions:`/`decisions:`) must be emitted the same way and documented; the index line is built in `writer.rs:413-428` (F10's `open_actions` goes there).
- **Data in** comes only from `gather::load` → `MeetingDoc` (`document.rs:60-86`); F9 added `notes` there (`gather.rs:250`). F10 adds its rows the same way.
- **Triggers** (`FORK/export/hooks.rs`): `meeting_saved` (import), `recording_saved` (recording: adopt live notes → speakers → autorecord label → calendar match, then export, then final transcript or summary), `summary_completed`, `retranscribed`, `meeting_edited` (debounced 5 s, follows "re-export on edit"), `meeting_deleted`. Any F10 edit (tick, edit action) must call `crate::fork::export::hooks::meeting_edited(&app, &meeting_id)` exactly as `fork_notes_save` does (`FORK/notes/commands.rs:51-52`).
- Settings: `ExportSettings` per-file switches incl. `export_notes` (`FORK/export/settings.rs:21-40`). `EXPORT_VERSION = 1`; adding fields needs no bump (`FORK/export/mod.rs:14-17`).
- Run-after-export: `/bin/sh -c` with `MEETING_DIR`, `MEETING_JSON`, `MEETING_ID`, `MEETING_TITLE`; 120 s timeout; waits for the final transcript (`FORK/export/service.rs:196-201,270-320`).
- Template previews (`fork-preview-*`) are never exported or indexed (`service.rs:82-84`, `search/index.rs:54-56`) – any new per-meeting feature must skip them too (`fork::templates::preview::is_preview`).

### 4.10 Calendar integration (F12)

- **Provider**: Google Calendar REST, read-only, main calendar of each connected account, `singleEvents=true`, `orderBy=startTime`, `maxResults=250`, 10 s timeout (`FORK/calendar/google.rs:294-336`). Working-location/out-of-office entries skipped (`parse_event`).
- **Auth**: OAuth PKCE with a loopback `std::net::TcpListener` on `127.0.0.1:0` (`google.rs:120,218`), 5 min sign-in timeout. Client ID/secret are pasted by the user (P3-1).
- **Token storage**: macOS Keychain, service `com.stigwart.notewright.calendar`, **one combined JSON entry** `calendar-secrets` holding `google-client` and `google-account:<email>` refresh tokens (`FORK/calendar/keychain.rs:4-30`, decision P7-6). Read once per launch into an in-memory `CACHE` with access-token expiry (`service.rs:40-56`). Keychain calls run in `spawn_blocking`. **The Keychain service name is not identity-specific: Notewright Dev shares the real app's calendar secrets** (dev-build.sh leaves calendar disconnected by not copying `calendar_settings.json`, but connecting in Dev reads/writes the same Keychain entry).
- **Accounts list**: `calendar_settings.json` key `accounts` = `[{ email, needs_sign_in }]` (`service.rs:33-39,69-84`).
- **Fetching**: `service::fetch(app, from, to) -> Fetched { events, accounts, failures }` for any range (`service.rs:218-298`) – the function F12 needs. `events_for_day(app, meeting_id)` is meeting-scoped (`:414-447`), not "today". No caching of fetched events on disk (F12's "last events fetched" offline view needs a new cache).
- **Model**: `Event { id, account, title, start, end, all_day, declined, cancelled, description, organiser: Option<Person>, attendees: Vec<Person>, links, attachments }`, `Person { name, email }` (`FORK/calendar/model.rs:6-46`). Helpers: `conference_url()`, `trimmed_description()`, `no_record()`. No `recurring_event_id`, no attendee `self`/response status (only `declined` for me). Adding a field with `#[serde(default)]` is backward compatible with stored `event_json`.
- **Matching**: pure `matching::find(events, &Recording)` → `(event, MatchedBy)` with rules meet_code > call_link (±10 min) > overlap (5 min early join); ignores all-day, declined, cancelled (`FORK/calendar/matching.rs:1-120`). Result stored in `fork_meeting_calendar` via `store::save`; `fork-calendar-updated` event `{ meeting_id, title }`; retry loop for `pending` every 15 min.
- **Auto-record link**: `call_verdict` blocks auto-record for `#norecord` events or when the calendar is unreachable (P3-3) (`service.rs:473-532`).
- **Summary link**: `summary_context` (waits up to 20 s for `MATCH_LOCK`) and `with_details` (`service.rs:394-412`).
- Notifications: `tauri_plugin_notification` builder `.title().body().show()`; decision P2-1 records that notifications cannot show buttons on macOS. No click-handling code exists anywhere (no `onAction`), so F12-2's "notification that opens its page" is unproven.

### 4.11 Search (F13)

- One FTS5 document per meeting: `title, attendees, summary, transcript, notes`, bm25 weights `10, 5, 3, 1, 5` (`FORK/search/index.rs:259`). Snippets wrapped in private-use markers `\u{E000}`/`\u{E001}` (`index.rs:14-15`).
- **Lazy index**: triggers only flag `fork_search_dirty`; `index::sync(pool)` rebuilds flagged docs **before every search** (`FORK/search/commands.rs:28-31`). So the index is a write path: a read-only reader (F13 option b) would see stale or missing rows for anything changed since the app's last search.
- `search(pool, text, &Filters{from,to,source,has_summary}) -> Found { hits: Vec<Hit>, more }`, `LIMIT = 50` (`index.rs:111-200,224`). `Hit` gives `meeting_id, title, started_at, source, has_summary, found_in, snippet, transcript_id, transcript_seconds`. No person filter (F13 `person?` would filter on the `attendees` column or `fork_meeting_calendar.event_json`).
- Query parsing: words/phrases, last word is a prefix, punctuation-safe (`FORK/search/query.rs:14-84`). Test `search_is_fast_on_a_thousand_meetings` guards performance (`index.rs:588`).
- New searchable content (F10 actions/decisions) means another FTS rebuild migration like F9's, or folding the text into an existing column (e.g. `summary`), which needs no migration.

### 4.12 Sidecars, HTTP, CLI, IPC surfaces (F13)

- **Bundled sidecars** (`TAURI/tauri.conf.json` `bundle.externalBin`): `binaries/llama-helper`, `binaries/ffmpeg`. Tauri requires `binaries/<name>-<target-triple>` to exist at build time (`TAURI/build.rs`, `tauri_build::build()`); `frontend/src-tauri/binaries/` is gitignored (`.gitignore:79`). FFmpeg is downloaded by `build/ffmpeg.rs`; llama-helper is built and copied by hand (`docs/BUILDING.md` "First-run sidecar setup") or by `scripts/fork/dev.sh:10-18` (`cargo build --release -p llama-helper --features metal`, with `CMAKE_DISABLE_FIND_PACKAGE_OpenSSL=TRUE`). `scripts/release.sh` and `dev-build.sh` do **not** build sidecars; they rely on the staged files. A new MCP binary would be a third `externalBin` + workspace member + staging step in both scripts and `dev.sh`.
- **This worktree has no `frontend/src-tauri/binaries/`, no `frontend/node_modules`, no `target/`.** The main checkout has `ffmpeg-aarch64-apple-darwin` and `llama-helper-aarch64-apple-darwin` staged. Builders in a fresh worktree must stage both (copy, never move) and run `pnpm install --frozen-lockfile` before `cargo test`/`tsc` work (DEV-TESTING §4 expects the ffmpeg path to exist).
- **No HTTP server** in the app. Only ephemeral loopback listeners: OAuth callback (`calendar/google.rs:218`) and test servers. CSP `connect-src` allows `localhost:11434` (Ollama), `5167`, `8178`, `api.ollama.ai` (`tauri.conf.json`).
- **No CLI**: `clap` is a dependency but `main.rs` only runs the app; `TAURI/examples/fork_mic_probe.rs` is a dev probe.
- **Read-only DB access pattern already exists**: `SqliteConnectOptions::new().filename(p).read_only(true).connect()` (`FORK/db_backup.rs:25-31`), and `sqlite_snapshot.rs` copies a live WAL DB safely.
- **Data paths an out-of-process reader must resolve**: DB `~/Library/Application Support/<identifier>/meeting_minutes.sqlite` (identifier differs for Dev: `com.stigwart.notewright.dev`); export root from `<identifier>/export_settings.json` → `settings.root` (default `~/Documents/Meetings`, Dev `~/Documents/Meetings Dev`). An MCP binary must be told which identity it serves, or it will read the real data from a Dev build.

### 4.13 Secrets handling

- Calendar: macOS Keychain only (4.10), never files or logs (`keychain.rs:1-2`); errors about the entry never include its content (test `unreadable_combined_entry_is_an_error_without_its_content`, `keychain.rs:181`). Non-macOS builds return "The calendar feature needs macOS" (`:145-153`).
- LLM API keys: **plain text in the `settings` table** (upstream design, accepted as N3). Anything that exposes the DB (F13) must never read or return `settings`, `transcript_settings` or `licensing`.
- Release signing: updater key and "Notewright Signing" certificate in the login Keychain (`docs/fork/RELEASING.md`). Never print or commit.

---

## 5. Tests

**Rust.** Inline `#[cfg(test)] mod tests` at the bottom of each file; `#[tokio::test]` for async (251 tests under `FORK/`, 609 in `src/`). DB tests use an **in-memory SQLite with the real migrations**:

```rust
// FORK/export/store.rs:292-305 (pub(crate) mod test_support)
pub async fn pool() -> SqlitePool {
    let pool = SqlitePoolOptions::new().max_connections(1)
        .connect("sqlite::memory:").await.unwrap();
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();
    pool
}
```

plus fixtures `insert_meeting(pool, id, title, created_at, folder)`, `insert_segment(...)`, `insert_summary(...)` (`store.rs:307-368`). Use them via `use crate::fork::export::store::test_support::*;` (`FORK/notes/store.rs:152-153`). `max_connections(1)` is required: each in-memory connection is a separate DB. File-system tests use `tempfile` (`FORK/export/writer.rs` tests). Pure logic is tested with hand-built structs (`FORK/calendar/matching.rs:167-360`). Audio fixture: `TAURI/tests/fixtures/he_aac_48k_5s.m4a`.

Good example (behavioural name, real migrations, asserts both sides):

```rust
// FORK/notes/store.rs:192-226 (abridged)
#[tokio::test]
async fn live_notes_move_to_the_meeting_saved_from_the_same_folder() {
    let pool = pool().await;
    live_save(&pool, "/rec/one", &notes("- pricing", &[Some(12.0)])).await.unwrap();
    insert_meeting(&pool, "m1", "Sync", "2026-12-05T10:00:00+00:00", Some("/rec/one/")).await;
    assert!(adopt_live(&pool, "m1").await.unwrap());
    assert_eq!(get(&pool, "m1").await.unwrap(), Some(notes("- pricing", &[Some(12.0)])));
    assert!(!adopt_live(&pool, "m1").await.unwrap(), "nothing left to move");
}
```

**Frontend.** `bun:test` (`expect, test, mock`), files `frontend/tests/{components,hooks,lib}/*.test.{ts,tsx,mjs,js}`; components rendered with `react-test-renderer` `act/create`; Tauri modules replaced with `mock.module(...)` and restored in `afterAll` (`frontend/tests/components/recording-controls-stop.test.tsx:1-30`). Pure helpers tested directly (`frontend/tests/lib/fork-meeting-list.test.ts`). Because files replace shared modules, **run each file on its own** (DEV-TESTING §4). There are no tests for any `Fork*.tsx` component and none for `FE/lib/forkNotes.ts` `restampLines`.

**Commands** (DEV-TESTING §4; Rust needs a temporary folder with a link named `ffmpeg` → `frontend/src-tauri/binaries/ffmpeg-aarch64-apple-darwin` first on `PATH`):

| From | Command | Pass means |
|---|---|---|
| `frontend/src-tauri` | `cargo test --lib` | 0 failed |
| `frontend/src-tauri` | `cargo clippy --lib` | no warnings under `src/fork` |
| `frontend/src-tauri` | `rustfmt --edition 2021 <changed files>` | no output |
| `frontend` | `npx tsc --noEmit` | no output |
| `frontend` | `for f in $(find tests -name '*.test.*' \| sort); do echo "$f"; bun test "$f" 2>&1 \| grep -E '^ *[0-9]+ (pass\|fail\|error)'; done` | no new failures |

**Known frontend state** per DEV-TESTING §4: 11 files pass (41 tests); failing before F9: `tests/hooks/summary-generation.test.tsx` and `tests/hooks/meeting-details-refresh.test.tsx` ("window is not defined"); `tests/lib/onboarding-summary-model.test.mjs` has no bun tests. DEV-TESTING also lists `tests/lib/analytics.test.ts` as failing, but **that file was deleted in `67c48af`** (14 test files exist now: 11 + 2 failing + 1 empty). Not re-run for this survey.

---

## 6. Lint, format, type-check, build

- **Rust format**: `rustfmt --edition 2021` on changed files (no `rustfmt.toml`). **Lint**: `cargo clippy --lib`, zero warnings under `src/fork` (upstream warnings tolerated). No `clippy.toml`.
- **TypeScript**: `npx tsc --noEmit` from `frontend` (strict).
- **ESLint**: `pnpm run lint` = `next lint` with `eslint.config.mjs` (next/core-web-vitals + next/typescript), but `eslint`/`eslint-config-next` are **not** in `package.json` or the lockfile, so it is not runnable as-is and is not a DEV-TESTING gate. There is one `eslint-disable-next-line react-hooks/exhaustive-deps` in fork code (`ForkNotesEditor.tsx:135`).
- **CI**: `.github/workflows/*` are upstream (build-*, pr-main-check, release); the fork releases locally.
- **"Production build" here** means the **Notewright Dev build**: `scripts/fork/dev-build.sh` from the repo root, in the background (5–10 min). It runs `pnpm tauri build --debug --bundles app --config '{identifier: com.stigwart.notewright.dev, productName: "Notewright Dev", updater endpoint disabled, signing "Notewright Signing"}' -- --features metal`, verifies the signature and identity, installs `/Applications/Notewright Dev.app` (`scripts/fork/dev-build.sh:70-84`). `--reset-data` recreates Dev data. Requires the staged sidecars and the signing certificate.
- **Never** build with the real identity for testing: no plain `pnpm run tauri:dev`, `pnpm run tauri:build`, `scripts/fork/dev.sh`, or `scripts/release.sh` (release needs Stuart's yes, clean `main`). Dev mode is allowed only as `TAURI_CONFIG='{"identifier":"com.stigwart.notewright.dev","productName":"Notewright Dev"}' pnpm run tauri:dev` from `frontend/`.

---

## 7. Binding rules from CLAUDE.md / AGENTS.md / DEV-TESTING.md (summary)

`CLAUDE.md` imports `AGENTS.md` and `docs/fork/DEV-TESTING.md`; they are complete and current, so this survey does not redraft them.

1. Stuart owns the fork and is not a coder: plain English, exact steps; decisions are his – list options with pros/cons and a recommendation, wait, record in `DECISIONS.md` with an ID (DEV-TESTING §1).
2. Never claim something works until built, run and seen; never claim Stuart did or approved something he did not say (§1).
3. Two apps never mixed: unreleased code never opens real data (`com.stigwart.notewright`); test only in Notewright Dev (`.dev`, `~/Documents/Meetings Dev`); never install a test build over the real app (§2).
4. Migrations are forwards-only; a newer DB locks out older builds (§2).
5. Do not read, copy or quote real recordings, transcripts or summaries; file names, paths, versions and job statuses are fine (§2; AGENTS "Verification and Privacy").
6. The Dev app and its folders are permanent; do not delete them (§2).
7. Before saying "ready": cargo test, clippy (no fork warnings), rustfmt, tsc, each bun test file; then Dev build with made-up data (`say` audio, Dev DB only), check screen + Dev DB + `~/Documents/Meetings Dev`; screenshot every changed screen incl. failure/cancelled states (§4a-c).
8. Never switch on the microphone without asking; anything touching recording start/stop needs a real Dev recording before release and the report must say if it has not been done (§4d-e).
9. Report in the fixed 7-part shape (§5).
10. On a fault: check the installed version first, find the cause before changing, say whether data is safe, add a test (§6).
11. `git status` first; other work shares the folder; one branch per piece of work; local commits fine; push, PR, merge and release each need Stuart's explicit yes (§7; AGENTS "Issues, PRs").
12. Fork code in `src/fork/` and `Fork*`/`fork*` files; mark every upstream edit `// FORK`; never touch `backend/` (§7; AGENTS overview).
13. Every user-visible change updates `CHANGELOG.md` and, where relevant, `USER-GUIDE.md`, `EXPORT-FORMAT.md`, `DECISIONS.md`; remove code made unused (§7).
14. Never commit or print updater key, signing material, calendar secrets or tokens (§7).
15. Engineering guardrails: preserve both audio outputs, sample-rate conversions and shutdown flush; don't block async tasks/audio callbacks; `perf_debug!`/`perf_trace!` on hot paths; Tauri path APIs, no hardcoded platform paths; "microphone"/"system" wording; user-friendly errors, no private content in logs (AGENTS "Engineering Guardrails").
16. When a command fails, fix the cause; never weaken or delete a test to pass (§8).

---

## 8. Docs each user-visible change must update

| File | What goes in it | Current state |
|---|---|---|
| `docs/fork/CHANGELOG.md` | Bullet list under `## Unreleased`, bold feature heading e.g. `**Notes (F9)**`, user-facing wording | F9 entry at top of Unreleased |
| `docs/fork/USER-GUIDE.md` | How to use the feature, where in Settings | 89 lines |
| `docs/fork/EXPORT-FORMAT.md` | Any new file, front-matter key, `meeting.json` field, `meetings.jsonl` field; fields only added, each tagged with the feature (e.g. "(F9)") | F9 fields present |
| `docs/fork/DECISIONS.md` | A `## Fx decisions (<feature>, <date>)` table: `# | Decision | Answer | What it means` | F9-1..3 last |
| `docs/fork/SPEC.md` | Mark the feature "Status: built <date> on branch ..." (as F9, `SPEC.md:299`) | F10–F13 not started |
| `docs/delivery/DECISIONS.md` | Process/architecture decisions for this delivery (P-n) | P-1..P-4 |
| `scripts/fork/dev-build.sh` | **New meeting-content tables must be added to the `DELETE FROM` list** (`dev-build.sh:47-51`) so real data is not copied into Dev | not a doc, but required |

---

## 9. Inconsistencies, dead code, risks

**Two patterns for the same thing** (follow the bold one):
1. DB state in commands: **`app.try_state::<AppState>()`** (fork) vs `tauri::State<'_, AppState>` (upstream `api.rs`).
2. SQL location/shape: **`FORK/<f>/store.rs` free functions with tuple `query_as`** vs upstream `repositories/*` with `FromRow` structs.
3. Frontend calls: direct `invoke` in components (dominant) vs **`FE/lib/fork<Feature>.ts` wrappers** (recommended for new features with several consumers, as `forkSpeakers.ts`) vs upstream `services/*Service.ts`.
4. Tabs: Radix `ui/tabs` (settings) vs **hand-rolled ARIA tabs** (meeting page, keeps panels mounted).
5. Buttons: raw Tailwind `<button>` (dominant in fork) vs `ui/button`.
6. Event constant names: `EVENT_*` (dominant) vs plain `EVENT` (final transcript); payload struct with `meeting_id` (dominant) vs bare string (speakers).
7. Settings files: one `<feature>_settings.json` with key `settings` (dominant) vs `calendar_settings.json`/`accounts`, `vocabulary.json`/`vocabulary`.
8. FK policy: cascade for user content (notes, final transcript) vs none for meta/calendar. F10 actions are user content → cascade, unless the export history must survive deletion.

**Doc vs code differences** (code wins):
- DEV-TESTING §4 lists `tests/lib/analytics.test.ts` as a known failure; it was deleted in `67c48af`.
- `EXPORT-FORMAT.md` front-matter comment says `source: manual | import (auto-recording sources are added in a later phase)`; code also writes `zoom`, `google-meet`, `slack-huddle` (`20261203000000_fork_meeting_meta.sql:6`, `FORK/templates/settings.rs:15`).
- `fork_meeting_meta.export_base_name` comment says `"YYYY-MM-DD HHmm - Title"`; current names are `ddmmyy hhmm Title` (`EXPORT-FORMAT.md` "Names", `FORK/export/naming.rs`).
- SPEC F12 says "events fetched per day (`calendar::service::events_for_day`)" – that function is per meeting's day; the general one is `service::fetch(app, from, to)`.
- `docs/BUILDING.md` app-data paths still say `com.meetily.ai`; the fork uses `com.stigwart.notewright[.dev]`.

**Dead or unused code**: upstream `meeting_notes` table (no code reads it); `transcripts.summary/action_items/key_points` columns (only in `database/models.rs`); `FE/app/notes/[id]/page.tsx` (static demo); `TAURI/src/lib_old_complex.rs` and `audio_v2/` (present, check before touching); `FE/lib/analytics.ts` still has a full client class although analytics was removed (N1) and is still imported by `ForkMeetingActions.tsx:10`; `package.json` `"main": "electron/main.js"`; `clap` dependency.

**Fragile areas and F9 lessons for F10–F13**:
- **End-of-recording sequence** (`FORK/export/hooks.rs:16-43` → `service.rs:346-373`): adopt live notes → speakers → autorecord label → calendar match → vocabulary → (files moving guard) → final transcript or auto-summary → export. Several steps run concurrently with the frontend stop flow (`FE/hooks/useRecordingStop.ts:258` flushes notes first). 1.0.2 shipped a fault here that made-up data did not catch (DEV-TESTING §4e). F10 extraction should hook **after** the summary completes (`summary/service.rs:648` / `hooks::summary_completed`), never into the stop path; F12-5 (notes before a meeting carried into the recording) touches `adopt_live` and the calendar match order and therefore needs a real Dev recording.
- **Summary completion is the only post-summary hook.** Regenerate, background summary, template preview all pass through `process_transcript_background`; previews must be skipped (`is_preview`). The summary may be **cancelled** or **stale** (`Ok(false)` "Skipped stale summary completion", `service.rs:650`) – extraction must only run on `Ok(true)`.
- **Migration ordering**: last applied is `20261207000000`. New files must sort after it and after each other in merge order. sqlx applies an unapplied lower version silently, but `db_backup` only backs up when the DB is behind the **highest** embedded version, and a Dev DB opened by a branch with a migration another branch lacks will refuse to open there (`--reset-data` needed). Assign all F10–F13 migration timestamps up front (foundations), never edit a migration once any build has run it (sqlx checksums).
- **FTS rebuild cost**: adding a search column means DROP/CREATE + flag every meeting (F9 precedent); doing it twice in one release doubles the re-index work – batch any search schema change in the foundations migration.
- **`gather::load` writes** to `fork_meeting_meta`; it cannot be used from a read-only connection (F13 option b) without refactoring.
- **Search index is lazy and app-maintained** (4.11): an external reader sees only what the app last synced.
- **Identity leakage**: the Keychain service name is shared between real and Dev (4.10); an MCP binary must be parameterised by identity/data path; `dev-build.sh` copies every `*.json` settings file from the real app except `calendar_settings.json`, so new settings files flow into Dev automatically (fine) but new **tables** need adding to its delete list.
- **Existing Dev-data leak (finding, not fixed)**: `dev-build.sh:47-51` deletes `meetings` and then `fork_search_dirty`, but never `fork_search` or `fork_search_docs`, so the Dev DB keeps the real meetings' FTS text (titles, transcripts, summaries, notes) after first set-up. Raise with Stuart before F13 (search/MCP tests in Dev could surface real content).
- **No LLM helper**: provider resolution is inline in `summary/service.rs:373-505`; F10 and F11 would duplicate it without a shared fork helper. `generate_summary`'s 13 positional args make call sites error-prone.
- **No TS/Rust type sharing**: every new struct is hand-mirrored in TS; mismatched field names fail silently at runtime (no runtime validation).
- **Notifications**: no click-to-open support exists (F12-2); P2-1 already found macOS notifications cannot carry buttons.
- **Static export routing**: new pages must use `?id=` query routes.
- **API keys in plain text** in `settings` (N3): never expose through F13.
- **Time zones**: DB times are UTC RFC 3339; titles and export names use local time (`gather.rs` `local()`; `search/index.rs:160-168` converts local days to UTC). F10 due-date resolution ("next Friday") must use the meeting's local start date.

---

## 10. Recipe: adding a fork feature end to end

Modelled on F9 (`git show --stat 67c48af`: 42 files). Replace `<f>` with the feature (e.g. `actions`), `Fx` with its ID.

1. **Branch and check**: `git status`, confirm branch; never work on `main`/`f9-live-notes`. In a new worktree: `pnpm install --frozen-lockfile` in `frontend/`, copy the two staged binaries into `frontend/src-tauri/binaries/`.
2. **Decisions**: put open decisions to Stuart; record answers in `docs/fork/DECISIONS.md` (`## Fx decisions`).
3. **Migration**: `frontend/src-tauri/migrations/<timestamp after 20261207000000 and any sibling>_fork_<f>.sql`, header `-- FORK: Fx ...`; `CREATE TABLE IF NOT EXISTS fork_<f> (... meeting_id TEXT ... REFERENCES meetings(id) ON DELETE CASCADE ...)`, comments for every enum/JSON column, indexes for lookups; if it is searchable, add `fork_search_dirty` triggers (copy `20261207000000_fork_notes.sql:36-48`). Additive only.
4. **Rust module** `frontend/src-tauri/src/fork/<f>/`: `mod.rs` (`//! FORK: Fx - ...`, `pub mod ...;`, `EVENT_*`/menu constants), `store.rs` (SQL, `&SqlitePool`, tuple `query_as`, upserts, transactions, tests with `export::store::test_support`), pure logic file (no I/O, unit tests), `service.rs` if it runs in the background (spawned from `setup`, statics for locks, status row + event), `settings.rs` if it has settings (`<f>_settings.json`, `#[serde(default)]`, `validate`, `load`/`save` with rollback as in `export/settings.rs:104-141`), `commands.rs` (`fork_<f>_<verb>`, `try_state` `pool()`, `Result<T, String>` with plain-English errors, log `meeting_id` + error only, call `export::hooks::meeting_edited` after edits). Skip `templates::preview::is_preview` ids.
5. **Wire up**: `pub mod <f>;` in `FORK/mod.rs`; add commands to `generate_handler!` in `TAURI/src/lib.rs` (`// FORK: Fx` on the first line); start services next to `TAURI/src/lib.rs:719-729`. Any line added to an upstream file carries `// FORK: Fx - why`.
6. **Pipeline hooks**: post-summary work from `hooks::summary_completed` / `summary/service.rs:648` (only on `Ok(true)`); recording-time work only via `export/hooks.rs` `recording_saved` closure (needs a real Dev recording to verify).
7. **Export**: add the data to `MeetingDoc` (`FORK/export/document.rs:60-86`) and load it in `gather::load`; emit front matter with `yq`/`yq_opt` line by line; add `meeting.json` keys in `meeting_json`; index-line fields in `writer.rs:413-428`; a new file in `writer.rs` with an `ExportSettings` switch (`#[serde(default)]` keeps old settings files valid) and `ForkExportSettings.tsx`; tests in `document.rs`/`writer.rs`.
8. **Search** (if searchable): include the text in `search/index.rs` `index_meeting`; FTS column change needs a DROP/CREATE migration and the bm25 weight list (`index.rs:259`) and `Hit.found_in` handling.
9. **Frontend lib** `frontend/src/lib/fork<F>.ts`: TS interfaces mirroring the Rust structs exactly (snake_case fields), thin `invoke` wrappers (camelCase args), pure helpers, any module-level signals.
10. **Components** `frontend/src/components/Fork<Name>.tsx` (`'use client'`, header comment `// FORK: Fx - ...`, named export): Tailwind + `ui/*` primitives, `lucide-react` icons with `aria-hidden`, `aria-label`s, `focus-visible` rings, `aria-live` for async status, `toast.error(title, { description })` for failures, `listen` with cleanup for events. Mount from upstream pages with `// FORK: Fx` markers (`meeting-details/page-content.tsx`, `ForkMeetingsHome.tsx`, `app/layout.tsx`). New pages: query-string routes under `frontend/src/app/`.
11. **Settings panel**: `Fork<F>Settings.tsx` card; add a `TabsContent` and, if a new section, an entry in `GROUPS` in `frontend/src/app/settings/page.tsx`.
12. **Tests**: Rust unit + in-memory DB tests in each file; frontend bun tests for pure helpers in `frontend/tests/lib/fork-<f>.test.ts` (mock `@tauri-apps/api/*` with restore in `afterAll`); run section 5's commands and report counts.
13. **Dev data**: add new content tables to the `DELETE FROM` list in `scripts/fork/dev-build.sh`.
14. **Docs**: `CHANGELOG.md` (Unreleased), `USER-GUIDE.md`, `EXPORT-FORMAT.md`, `DECISIONS.md`, `SPEC.md` status line.
15. **Verify in Notewright Dev**: `scripts/fork/dev-build.sh` (background); made-up meeting in the Dev DB, `say`-generated audio; check screen, Dev DB, `~/Documents/Meetings Dev`; screenshots of every state; real Dev recording if the stop path is touched (ask before using the mic).
16. **Report** in the DEV-TESTING §5 shape; commit locally on the feature branch; no push/merge without Stuart's yes.
