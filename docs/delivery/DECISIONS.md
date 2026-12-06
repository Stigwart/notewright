# F10–F13 delivery: decisions log

Architecture and process decisions for this delivery, with reasons. Product decisions stay in `docs/fork/DECISIONS.md`.

| ID | Date | Decision | Reason | Decided by |
|---|---|---|---|---|
| P-1 | 6 Dec 2026 | Commit the finished F9 work on `f9-live-notes` (`67c48af`, local only) and branch `release/f10-f13` from it, not from `main`. | F10, F12 and F13 depend on F9's notes, and F9 adds a migration the new ones must follow. `main` has no F9. | Stuart |
| P-2 | 6 Dec 2026 | State and spec files are committed on `release/f10-f13`, not on `main`. | Keeps local `main` identical to GitHub, which `scripts/release.sh` requires. | Stuart |
| P-3 | 6 Dec 2026 | "Preview deploy" is read as the Notewright Dev build. | Desktop app; there is no web deploy. `docs/fork/DEV-TESTING.md` forbids testing in the real app. | Orchestrator (minor) |
| P-4 | 6 Dec 2026 | Usage checkpoints compare per-model token counts from `/usage`, not weekly percentages. | Stuart's `/usage` output shows shares and token counts by model. | Orchestrator (minor) |
