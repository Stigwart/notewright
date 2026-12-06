-- FORK: F9 live notes that feed the summary.

-- My notes on a saved meeting. `line_times` is a JSON array with one entry per
-- line of `markdown`: seconds into the recording when that line was started,
-- or null (written outside a recording).
CREATE TABLE IF NOT EXISTS fork_meeting_notes (
    meeting_id TEXT PRIMARY KEY,
    markdown   TEXT NOT NULL,
    line_times TEXT NOT NULL DEFAULT '[]',
    updated_at TEXT NOT NULL,
    FOREIGN KEY (meeting_id) REFERENCES meetings(id) ON DELETE CASCADE
);

-- Notes typed while a recording runs, before it is saved as a meeting (there
-- is no meeting row yet). Keyed by the recording's folder, which is also how
-- the meeting is saved - normally or after a crash - so the notes are moved to
-- fork_meeting_notes then.
CREATE TABLE IF NOT EXISTS fork_live_notes (
    folder_path TEXT PRIMARY KEY,
    markdown    TEXT NOT NULL,
    line_times  TEXT NOT NULL DEFAULT '[]',
    updated_at  TEXT NOT NULL
);

-- F6 search gains a notes column. FTS5 tables cannot add columns, so the
-- index is rebuilt: every meeting is flagged and re-indexed before the next
-- search.
DROP TABLE IF EXISTS fork_search;
CREATE VIRTUAL TABLE fork_search USING fts5(
    title, attendees, summary, transcript, notes,
    tokenize = 'unicode61 remove_diacritics 2',
    prefix = '2 3'
);
INSERT INTO fork_search_dirty (meeting_id)
    SELECT id FROM meetings
    WHERE NOT EXISTS (SELECT 1 FROM fork_search_dirty d WHERE d.meeting_id = meetings.id);

CREATE TRIGGER fork_search_notes_ai AFTER INSERT ON fork_meeting_notes BEGIN
    INSERT INTO fork_search_dirty (meeting_id)
        SELECT new.meeting_id WHERE NOT EXISTS (SELECT 1 FROM fork_search_dirty WHERE meeting_id = new.meeting_id);
END;
CREATE TRIGGER fork_search_notes_au AFTER UPDATE OF markdown ON fork_meeting_notes BEGIN
    INSERT INTO fork_search_dirty (meeting_id)
        SELECT new.meeting_id WHERE NOT EXISTS (SELECT 1 FROM fork_search_dirty WHERE meeting_id = new.meeting_id);
END;
CREATE TRIGGER fork_search_notes_ad AFTER DELETE ON fork_meeting_notes BEGIN
    INSERT INTO fork_search_dirty (meeting_id)
        SELECT old.meeting_id WHERE NOT EXISTS (SELECT 1 FROM fork_search_dirty WHERE meeting_id = old.meeting_id);
END;
