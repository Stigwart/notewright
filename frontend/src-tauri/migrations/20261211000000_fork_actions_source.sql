-- FORK: F10 remember the text an action or decision was extracted with.
--
-- Additive: one new column on each of two tables; nothing existing is
-- changed. There are no down migrations in this app. To reverse this one,
-- restore the automatic backup taken before it ran (<app data>/backups/, see
-- fork/db_backup.rs).
--
-- Re-extraction compares new items with the ones I kept by their text. Once
-- I reword an extracted item, its original wording would otherwise come back
-- as a new item; source_text keeps that wording so it is recognised.

-- The task as extracted (from the model or a checkbox line in my notes).
-- NULL for actions I added. Never changed when I edit the action.
ALTER TABLE fork_actions ADD COLUMN source_text TEXT;

-- The decision as extracted by the model. NULL for decisions I added.
-- Never changed when I edit the decision.
ALTER TABLE fork_decisions ADD COLUMN source_text TEXT;

-- Extracted rows not edited yet still hold the text they were extracted with.
UPDATE fork_actions SET source_text = task WHERE origin IN ('model', 'notes') AND edited = 0;
UPDATE fork_decisions SET source_text = decision WHERE origin = 'model' AND edited = 0;
