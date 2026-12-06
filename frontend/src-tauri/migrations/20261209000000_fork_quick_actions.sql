-- FORK: F11 quick actions on a meeting.
--
-- Additive: new tables only; nothing existing is changed. There are no down
-- migrations in this app. To reverse this one, restore the automatic backup
-- taken before it ran (<app data>/backups/, see fork/db_backup.rs).

-- Saved results of quick actions (a follow-up email, a Slack update...).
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
