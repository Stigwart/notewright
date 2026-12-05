-- FORK: two-pass transcription (decisions TR-1 to TR-9). One row per
-- recording whose transcript is written again with the chosen model after the
-- meeting ends. `status` is waiting | running | done | failed | cancelled.
CREATE TABLE IF NOT EXISTS fork_final_transcript (
    meeting_id TEXT PRIMARY KEY,
    status TEXT NOT NULL,
    error TEXT,
    quick_model TEXT,
    final_model TEXT,
    queued_at TEXT NOT NULL,
    finished_at TEXT,
    words_quick INTEGER,
    words_final INTEGER,
    words_changed INTEGER,
    FOREIGN KEY (meeting_id) REFERENCES meetings(id) ON DELETE CASCADE
);
