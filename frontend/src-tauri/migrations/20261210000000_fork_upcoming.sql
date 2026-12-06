-- FORK: F12 upcoming meetings.
--
-- Additive: a new table only; nothing existing is changed. There are no down
-- migrations in this app. To reverse this one, restore the automatic backup
-- taken before it ran (<app data>/backups/, see fork/db_backup.rs).

CREATE TABLE IF NOT EXISTS fork_upcoming_cache ( -- the last calendar fetch, for the offline view
    id INTEGER PRIMARY KEY CHECK (id = 1),
    events_json TEXT NOT NULL,                   -- Vec<calendar::model::Event>
    fetched_at TEXT NOT NULL
);
