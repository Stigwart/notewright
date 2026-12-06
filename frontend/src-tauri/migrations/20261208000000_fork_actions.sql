-- FORK: F10 action items and decisions as data.
--
-- Additive: new tables only; nothing existing is changed. There are no down
-- migrations in this app. To reverse this one, restore the automatic backup
-- taken before it ran (<app data>/backups/, see fork/db_backup.rs).

-- Action items of a meeting: extracted by the model, taken from checkbox
-- lines in my notes, or added by me.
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

-- Decisions of a meeting: extracted by the model or added by me.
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
