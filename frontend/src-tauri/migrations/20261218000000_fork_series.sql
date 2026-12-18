-- FORK: redesign phase 5 (RD-17, RD-33 to RD-35) - series, pins and an
-- assignee on every action.
--
-- Additive: one new table and new columns; no existing row is changed. There
-- are no down migrations in this app: to reverse this one, restore the
-- automatic backup taken before it ran (<app data>/backups/, see
-- fork/db_backup.rs). A build older than this one refuses the database.

-- A recurring calendar series I have recorded (RD-17). Rows are made from the
-- calendar events matched to recordings; `name` and the pin are mine.
CREATE TABLE IF NOT EXISTS fork_series (
    key          TEXT PRIMARY KEY,   -- '<lower-cased calendar account>|<recurring event id>'
    title        TEXT,               -- the title of its latest recorded meeting's calendar event
    name         TEXT,               -- my name for it; NULL = use `title`
    pinned       INTEGER NOT NULL DEFAULT 0,
    pin_position INTEGER,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);

-- The series a recording belongs to, worked out from its matched calendar
-- event. VIRTUAL: nothing is stored, so it can never disagree with the event.
ALTER TABLE fork_meeting_calendar ADD COLUMN series_key TEXT GENERATED ALWAYS AS (
    CASE WHEN status = 'matched' AND json_valid(event_json)
              AND TRIM(COALESCE(json_extract(event_json, '$.recurring_event_id'), '')) <> ''
         THEN LOWER(TRIM(COALESCE(json_extract(event_json, '$.account'), ''))) || '|'
              || json_extract(event_json, '$.recurring_event_id')
    END) VIRTUAL;

-- RD-34: the series I put an action of my own in. NULL for a meeting's
-- action: that one belongs to its meeting's series.
ALTER TABLE fork_actions ADD COLUMN series_key TEXT;

-- RD-33: how an owner the summary did not name was filled in.
-- NULL = named by the summary or chosen by me | 'model' = the summary model
-- picked me or the other person | 'default' = given to me, to be checked.
ALTER TABLE fork_actions ADD COLUMN owner_guess TEXT;

-- RD-35: 1 = I changed the name or email; the calendar no longer overwrites it.
ALTER TABLE fork_people ADD COLUMN name_set INTEGER NOT NULL DEFAULT 0;
ALTER TABLE fork_people ADD COLUMN email_set INTEGER NOT NULL DEFAULT 0;
