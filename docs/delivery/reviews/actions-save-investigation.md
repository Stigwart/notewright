# Investigation: "The actions could not be saved." on the first extraction

Read-only investigation of the fault Stuart saw in Notewright Dev (built from 5107350). No code or data was changed. Only the Dev data was read (`com.stigwart.notewright.dev`), and only ids, times, statuses, counts and log lines. No transcript, summary, notes or action text was read.

## In plain English

**What went wrong.** It was the **new recording** (meeting `meeting-00000002-…`, recorded 20:15 to 20:17, folder now `061226 2015 Meeting Summary …`). It was **not** the repaired 19:07 meeting: its extraction at 20:13 finished fine.

When a summary finishes, the app starts two jobs at the same moment: it updates the meeting's files (the export), and it finds the actions. The export also writes a few small notes in the database. In that case it moved the folder to its new title and recorded the new path. The action finder had started a database transaction by *reading* first, and only then tried to *write*. SQLite does not let a reader become a writer while someone else is in the middle of writing. It refuses at once with "database is locked" and does not wait. The app's normal 5-second wait does not apply in this situation. The two jobs collided within 3 thousandths of a second, so the action finder gave up and showed the amber box. When Stuart clicked "Try again" 20 seconds later nothing else was writing, so it worked.

It is a timing accident: the same race happened after the 19:07 recording's summary (19:09:40) and after the repair (20:12:50) and did not collide those times. It can happen after any summary that updates the files, and most of all after a new recording's first summary.

**Is his data safe?** Yes. The failed attempt saved nothing: the database rolls back the whole attempt. The meeting now has 7 actions numbered 0 to 6 with no gaps or repeats, all saved by the "Try again" run at 20:20:05. It has no decisions and no left-over rows. The meeting's files were updated again at 20:20:10 ("Update files on edit" is on), after the actions were saved, so the exported files are not stale. No other meeting was affected. The log has only one "database is locked" in the whole of 6 December.

## Where the message comes from

`frontend/src-tauri/src/fork/actions/service.rs:39`: `NOT_SAVED = "The actions could not be saved."`. Every path that produces it maps a `sqlx::Error`, whatever its kind; the message does not say which:

| Path | file:line | Log line written |
|---|---|---|
| Step 1 of the save (my notes' checkbox actions): `save_notes` → `store::actions_including_deleted` or `store::replace_notes_actions` | service.rs:314-329 → `save_failed` service.rs:345-352 | `Could not save the extraction of meeting …: <error>` (service.rs:346) |
| Step 1 again after the model changed a checkbox (`overrides`) | service.rs:291-297 | same |
| Step 2 (the model's items): `save_model` → `actions_including_deleted`, `decisions_including_deleted`, `replace_model_items` | service.rs:332-343 → `save_failed` | same |
| Writing the run status (`running`, then `done`/`failed`) | service.rs:159-161 and 176-180 → `record_error` service.rs:191-201 | `Could not record the extraction status of meeting …: <error>` (service.rs:195) |

Each of these can carry any sqlx error: busy/locked (code 5), a constraint (code 19/1555/2067/787), I/O. The only error the code makes itself is `wrong_origin` (store.rs:775, 944), which is a programming error. "Meeting not found" is not an error: it returns `Ok(false)` and the run ends quietly as `Gone`.

## Evidence

Log `logs-dev/Notewright Dev.log`, line 36018:

```
[2026-12-06 20:19:18.274][ERROR][app_lib::fork::actions::service][…/service.rs:346] Could not save the extraction of meeting meeting-00000002: error returned from database: (code: 5) database is locked
```

- service.rs:346 is `save_failed`, so the error came from a save step, not from the status write.
- No `found N action(s)` line comes before it (that line is written before step 2, service.rs:283). So the failure was in **step 1** (`save_notes`), before the model was even asked. This rules out anything in the prompt or the model's answer.
- sqlx 0.8.6 reports `sqlite3_extended_errcode` (sqlx-sqlite error.rs:31). Code 5 is plain `SQLITE_BUSY`, not 517 (`BUSY_SNAPSHOT`, which only happens in WAL mode).
- The Dev database is in rollback-journal mode: `PRAGMA journal_mode` gives `delete`, and the header bytes are `01 01`. The pool is opened by `SqlitePool::connect(path)` (`database/manager.rs:33`), so sqlx's default `busy_timeout` of 5 s applies (sqlx-sqlite options/mod.rs:201), and every `pool.begin()` sends a plain deferred `BEGIN`.
- The failure came **3 ms** after the summary was saved. A plain lock wait would have waited up to 5 s, so this was the case where SQLite skips the wait.

`fork_action_runs` holds only the last run per meeting, so the failed run's row was overwritten by the successful retry: `done`, `builtin-ai:qwen3.5:4b`, started 20:19:38.043, finished 20:20:05.852. The failure itself survives only in the log.

## Timeline (6 Dec 2026, local time, Dev log)

| Time | What happened |
|---|---|
| 20:15:34 | Recording started |
| 20:17:39.030 | Recording stopped; audio saved 20:17:39.488 |
| 20:17:44.009-.047 | Meeting row `meeting-00000002…` created, 24 live lines saved, speaker labels, calendar `pending`, first export |
| 20:17:44.049 | Final-transcript pass (re-transcription) starts |
| 20:18:41.997 | Final transcript: "Updated 8 transcripts … in transaction" |
| 20:18:42.011-.019 | Final transcript written, export, automatic summary starts (local qwen3.5:4b) |
| 20:19:18.264 | Summary generated |
| 20:19:18.271 | "Summary saved successfully" (title applied before this line). The summary-completed hook runs: clears the F11 undo, decides `exports = true` (first summary), **spawns the extraction**, then **immediately starts `export_now`** on the same task (`fork/export/service.rs:421-437`) |
| 20:19:18.271-.274 | Extraction: `set_run(running)`, reads the meeting, `save_notes` → `replace_notes_actions`: `BEGIN` (deferred), `SELECT` meeting, `SELECT` action rows, then `DELETE` … At the same moment the export renames the folder to the new title and writes `UPDATE meetings SET folder_path` and then `fork_meeting_meta` (`ensure`, `set_exported`) (export/service.rs:131-139) |
| **20:19:18.274** | **`database is locked` (code 5) in step 1; run recorded `failed`** |
| 20:19:18.280 | Export from the summary hook finishes ("Exported meeting") |
| 20:19:18.283 | Second export, asked for by the failed run (`export_after(Summary{exports:true}, Failed)` = `Now`, service.rs:497-506); it contains no actions |
| 20:19:38.043 | Stuart clicks "Try again" (run `started_at`) |
| 20:20:05.847 | Model found 7 actions, 0 decisions; saved; `done` at 20:20:05.853 |
| 20:20:10.872 | Debounced "edit" export (5 s), now with the 7 actions; `fork_meeting_meta.exported_at` = 20:20:10.871 |

**Not running in those seconds:** the final-transcript pass (ended 36 s earlier), calendar apply/retry (no log line), notes saving (no log line), a second extraction for this meeting (the `Claim` set allows one per meeting, and the log shows only one), the P-15 delete loop (it runs only at launch), retention (last ran at 20:12:20). The window from the screen (5-second `api_get_summary` polling) only did reads, the last at 20:19:13.493 and the next at 20:19:18.495. The search-index triggers run inside the writing statement, not as a separate writer.

## Cause (proven for the mechanism; the colliding statement is very probable)

**Candidate (a) is the cause:** SQLite busy because another writer held the write lock, *and* the extraction's save upgrades from a read.

1. `store::replace_notes_actions` (store.rs:778-805) opens a **deferred** transaction (`pool.begin()`), reads first (`meeting_exists` store.rs:779, `action_rows` store.rs:782), and only then writes (`DELETE`, store.rs:796). `replace_model_items` (store.rs:950-979) has the same shape.
2. In rollback-journal mode, a connection that already holds a read lock and asks for the write lock while another connection holds it (RESERVED or PENDING) gets `SQLITE_BUSY` **at once**. SQLite deliberately does not call the busy handler here, because two readers both waiting to write would deadlock (`sqlite3BtreeBeginTrans` only retries when the connection has no transaction open). So the 5 s busy timeout never applies, and raising it would not help.
3. The other writer was the summary's own export, started in the same millisecond by `export::service::summary_completed` (`then(...)` spawns the extraction, then `export_now` runs straight away). For this meeting's first summary it renamed the folder to the new title and wrote `meetings.folder_path` and then `fork_meeting_meta`. Each of these is a separate autocommit write; its commit waits (with the busy timeout) for the extraction's read lock. While it waits it holds the lock the extraction needs. The export's log line (.280) comes 6 ms after the failure (.274), so its writes overlap the failure.

**Reproduced the mechanism** with a scratch script (Python's sqlite3, SQLite 3.51, rollback journal, 5 s timeout; not committed; in the scratchpad `lockrepro/repro.py`):

```
deferred BEGIN (what sqlx pool.begin() sends):
  BEGIN: extraction write FAILED after 0.000s: database is locked
  export-like UPDATE committed after 0.066s
BEGIN IMMEDIATE (write lock taken up front):
  BEGIN IMMEDIATE: extraction write OK after 0.000s
  export-like UPDATE committed after 0.064s
  other writer first, extraction BEGIN IMMEDIATE waited 0.152s then OK
```

What is not proven: which of the export's three statements (`folder_path`, `ensure`, `set_exported`) held the lock at .274. The logs do not have millisecond marks for each statement. Logging the statement and the export's write times would settle it, but it does not change the fix. The fix must work whichever writer collides: notes autosave, a user's edit and calendar apply all write the same database.

**Ruled out:**

- **(b) Constraint in P-12/P-13 renumbering.** The schema has no `UNIQUE(meeting_id, position)`; the only uniqueness is the `id` primary key. A constraint failure would be code 19/1555/2067, not 5. The stored rows have distinct ids and positions 0-6.
- **(c) Meeting or transcript rows replaced by re-transcription.** The final-transcript pass ended 36 s before. `fork_actions` references only `meetings(id)` (cascade on meeting delete), not transcripts. The meeting row still exists (created 20:17:44.007). A deleted meeting would have returned `Ok(false)`/`Gone`, not an error.
- **(d) Two runs for the same meeting.** `Claim::take` (service.rs:66) allows one; only one run is logged, and `RUN_LOCK` serialises runs app-wide.
- **(e) The speaker-label merge (5107350).** It failed before the model was asked (no `found` line), so the owner filter and the prompt never ran. The merge did not touch `fork/actions/store.rs` or the hook order.

## When it came in, and why testing missed it

- The read-then-write transaction has been there since the first actions store commit, **d85625a** ("Foundations: add fork::actions model and store"): `SELECT 1 FROM meetings` before `DELETE`. It was kept by 5f5ea7d (two-step save) and 3da6781 (P-13 reads the rows first).
- Running it at the same moment as the summary export came in with **8256f14** ("F10: run extraction after each summary"). fa567d6 (review SF1) kept that order.
- **Why the tests missed it:** every actions test uses `export::store::test_support::pool()` (export/store.rs:405-413), an in-memory database with **`max_connections(1)`**. With one connection, two writers can never collide, so no test can produce `SQLITE_BUSY`.
- **Why the made-up-data click-throughs missed it:** extraction there was started by hand ("Extract"/"Try again") or on a summary with no folder to move. Nothing else was writing.
- **Why the first real recording (19:07) and the 20:12 repair did not hit it:** the same race happened (export finished at 19:09:40.988 and 20:12:50.950, a few ms after each summary). The extraction's step 1 simply did not overlap the export's writes those times. This is the DEV-TESTING §4e lesson again: only the real end-of-recording sequence runs these steps at the same time, and even then only sometimes.

## Fix options, smallest first

| # | Option | Size and risk | Fixes it? | Touches end-of-recording sequence? |
|---|---|---|---|---|
| 1 | **Take the write lock up front:** `pool.begin_with("BEGIN IMMEDIATE")` (available in sqlx 0.8.6, sqlx-core pool/mod.rs:391) in `replace_notes_actions` and `replace_model_items`. With the write lock taken by `BEGIN`, SQLite *does* use the 5 s busy wait, and the export's short writes finish within it. Do the same for the other fork transactions that read before writing: `insert_action`, `set_done`, `restore_action`, `insert_decision`, `restore_decision` in actions/store.rs, and check `notes/store.rs`, `quick_actions/store.rs`, `vocabulary/service.rs`, `search/index.rs`, `upcoming/service.rs`. | A few lines, low risk. A transaction now waits up to 5 s for another writer instead of failing at once. No change to order or behaviour otherwise. | Yes, for every writer that finishes within 5 s (all of the app's writes do) | No change of order, but the code runs inside the sequence, so §4e applies: one real recording in Dev before release |
| 2 | **Retry the whole save on busy/locked** (code 5/6) in `save_notes`/`save_model`: up to 3 tries with 100/300/900 ms backoff, re-reading and re-merging each time, because the transaction was rolled back. | Small; low risk because the save is all-or-nothing. On its own it hides the cause, and other deferred transactions stay exposed. | Mostly; good as a second layer | Same as 1 |
| 3 | **Raise the busy timeout** | One line | **No.** SQLite skips the busy wait in this case, so a longer timeout changes nothing | No |
| 4 | **Serialise with the export:** in `export::service::summary_completed`, run `export_now` before spawning the extraction, or share a lock. | Changes the order of the end-of-recording sequence and the F10 export rule (SF1). Leaves other writers (notes autosave, edits, calendar) able to collide. | Only this collision | **Yes**: changes the sequence; §4e real recording required |
| 5 | **Switch the database to WAL mode** | Changes upstream database settings for both apps and the backup/snapshot code. A read-then-upgrade in WAL still fails (`BUSY_SNAPSHOT`). | No, not alone | Indirectly, app-wide |

**Recommendation:** Option 1, for both extraction saves and the other fork read-then-write transactions, plus Option 2 as a small safety net in the two extraction saves only. Also log the sqlx error kind (`database_error().code()`) on the run so the next fault report shows it. Not Option 4: it changes the sequence and leaves the general problem. Not Option 3: it does not work.

**Test that would catch it** (Rust, in `fork/actions/store.rs` tests): use a **file-backed** temporary database with a pool of 2+ connections (not `test_support::pool()`), the real migrations, and rollback-journal mode. Insert a meeting. On a second connection run `BEGIN IMMEDIATE; UPDATE meetings SET folder_path = 'x' WHERE id = ?`, and commit it from a spawned task after about 200 ms. Meanwhile call `store::replace_notes_actions(&pool, id, &[one notes action], &order)`. Today it returns `Err(database is locked)` at once. After Option 1 it must return `Ok(true)` after about 200 ms, with the row stored at position 0. Repeat for `replace_model_items`. A service-level twin, in which `run()` with the fake model and a concurrent writer gives `Outcome::Done`, covers Option 2. This Rust test was **not** run: building the app crate in a scratch copy was not cheap. The mechanism was reproduced with the Python script above.

After the fix, follow DEV-TESTING §4 in full, including §4e: one real recording in Notewright Dev, then check that the extraction finishes `done` with no `database is locked` in `logs-dev`. Because the race does not happen every time, a single clean recording does not prove the fix; the automated test does.
