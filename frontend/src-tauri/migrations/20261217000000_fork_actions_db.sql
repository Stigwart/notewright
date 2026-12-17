-- FORK: redesign phase 3 (RD-1, RD-2) - one actions database.
--
-- NOT additive: `fork_actions` is rebuilt so an action no longer needs a
-- meeting (SQLite cannot drop NOT NULL in place). Every existing row is
-- copied. There are no down migrations in this app: to reverse this one,
-- restore the automatic backup taken before it ran (<app data>/backups/, see
-- fork/db_backup.rs). A build older than this one refuses the database.

-- People I work with (RD-2). Filled from calendar attendees; later phases add
-- people by hand, pins and notes.
CREATE TABLE IF NOT EXISTS fork_people (
    id           TEXT PRIMARY KEY,               -- 'person-<uuid v4>'
    key          TEXT NOT NULL UNIQUE,           -- lower-cased email, else 'name:<lower-cased name>'
    name         TEXT,
    email        TEXT,
    notes        TEXT,
    pinned       INTEGER NOT NULL DEFAULT 0,
    pin_position INTEGER,
    origin       TEXT NOT NULL DEFAULT 'calendar', -- calendar | manual
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);

CREATE TABLE fork_actions_new (
    id          TEXT PRIMARY KEY,                -- 'action-<uuid v4>'
    meeting_id  TEXT REFERENCES meetings(id) ON DELETE CASCADE, -- NULL = standalone (typed or spoken)
    task        TEXT NOT NULL,
    owner       TEXT,                            -- display name; NULL = unknown
    owner_is_me INTEGER NOT NULL DEFAULT 0,
    person_id   TEXT REFERENCES fork_people(id) ON DELETE SET NULL,
    due         TEXT,                            -- 'YYYY-MM-DD' or NULL
    due_text    TEXT,
    at_seconds  REAL,
    done        INTEGER NOT NULL DEFAULT 0,      -- always status = 'done'
    done_at     TEXT,
    status      TEXT NOT NULL DEFAULT 'todo',    -- todo | doing | waiting | done
    notes       TEXT,
    source      TEXT NOT NULL DEFAULT 'meeting', -- meeting | voice | added
    origin      TEXT NOT NULL,                   -- summary | manual | voice (older rows: model | notes)
    edited      INTEGER NOT NULL DEFAULT 0,
    deleted     INTEGER NOT NULL DEFAULT 0,      -- 1 = a meeting action I deleted; kept so the summary does not bring it back (RD-27)
    owner_set   INTEGER NOT NULL DEFAULT 0,      -- 1 = I chose the owner; the summary no longer changes it (RD-10)
    due_set     INTEGER NOT NULL DEFAULT 0,      -- 1 = I chose the due date
    position    INTEGER NOT NULL,                -- order within the meeting; 0 for standalone
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    source_text TEXT
);

INSERT INTO fork_actions_new (id, meeting_id, task, owner, owner_is_me, person_id, due, due_text,
    at_seconds, done, done_at, status, notes, source, origin, edited, deleted, owner_set, due_set,
    position, created_at, updated_at, source_text)
SELECT id, meeting_id, task, owner, owner_is_me, NULL, due, due_text,
    at_seconds, done, done_at,
    CASE WHEN done = 1 THEN 'done'
         WHEN owner_is_me = 0 AND owner IS NOT NULL AND TRIM(owner) <> '' THEN 'waiting'
         ELSE 'todo' END,
    NULL, 'meeting', origin, edited, deleted, 0, 0,
    position, created_at, updated_at, source_text
FROM fork_actions;

DROP TABLE fork_actions;
ALTER TABLE fork_actions_new RENAME TO fork_actions;
CREATE INDEX idx_fork_actions_meeting ON fork_actions(meeting_id);
CREATE INDEX idx_fork_actions_open ON fork_actions(done, deleted);

-- RD-11: the actions a changed summary states, waiting for "Replace with new"
-- or "Keep current" (JSON), and the list I last chose to keep instead.
ALTER TABLE fork_action_runs ADD COLUMN pending_json TEXT;
ALTER TABLE fork_action_runs ADD COLUMN kept_key TEXT;
