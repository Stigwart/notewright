-- FORK: CT-13 speaker separation: which unnamed speaker said each line, and
-- the names I give those speakers in a meeting.
--
-- Additive: one new column and one new table; nothing existing is changed.
-- There are no down migrations in this app. To reverse this one, restore the
-- automatic backup taken before it ran (<app data>/backups/, see
-- fork/db_backup.rs).

-- 1, 2, 3... in the order the speakers first talk. NULL when the line is
-- mine, or the speakers of the meeting were not separated. Separate from
-- transcripts.speaker, which still says which side of the call a line is from.
ALTER TABLE transcripts ADD COLUMN voice INTEGER;

-- "Speaker 2" is shown as `name` in this meeting only.
CREATE TABLE fork_speaker_names (
    meeting_id TEXT NOT NULL,
    voice      INTEGER NOT NULL,
    name       TEXT NOT NULL,
    PRIMARY KEY (meeting_id, voice),
    FOREIGN KEY (meeting_id) REFERENCES meetings(id) ON DELETE CASCADE
);
