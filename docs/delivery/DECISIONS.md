# F10–F13 delivery: decisions log

Architecture and process decisions for this delivery, with reasons. Product decisions stay in `docs/fork/DECISIONS.md`.

| ID | Date | Decision | Reason | Decided by |
|---|---|---|---|---|
| P-1 | 6 Dec 2026 | Commit the finished F9 work on `f9-live-notes` (`67c48af`, local only) and branch `release/f10-f13` from it, not from `main`. | F10, F12 and F13 depend on F9's notes, and F9 adds a migration the new ones must follow. `main` has no F9. | Stuart |
| P-2 | 6 Dec 2026 | State and spec files are committed on `release/f10-f13`, not on `main`. | Keeps local `main` identical to GitHub, which `scripts/release.sh` requires. | Stuart |
| P-3 | 6 Dec 2026 | "Preview deploy" is read as the Notewright Dev build. | Desktop app; there is no web deploy. `docs/fork/DEV-TESTING.md` forbids testing in the real app. | Orchestrator (minor) |
| P-4 | 6 Dec 2026 | Usage checkpoints compare per-model token counts from `/usage`, not weekly percentages. | Stuart's `/usage` output shows shares and token counts by model. | Orchestrator (minor) |
| D-1 | 6 Dec 2026 | Feature specs are written with assumed answers to the spec's open product decisions (architecture §1); none is final until Stuart confirms. | One stop for approval instead of two; a changed answer edits one spec. | Orchestrator |
| D-2 | 6 Dec 2026 | One shared `fork::llm` helper; the provider resolution in `summary/service.rs` is extracted in place into a `pub(crate)` function rather than copied. | F10 and F11 both need it; a copy would drift from the summary's behaviour. Costs one marked edit to an upstream file. | Orchestrator |
| D-3 | 6 Dec 2026 | New dependency: `rmcp` (official Rust MCP SDK), only in the new `notewright-mcp` crate. Exact version to be pinned and recorded here by the F13 builder. | SPEC F13-2 (a); a hand-written protocol layer would be more code to maintain and test. | Orchestrator, pending Stuart's F13-2 |
| D-4 | 6 Dec 2026 | F12 keeps no people or series tables: the series id lives in the stored event JSON and history/people are computed in memory. | No backfill, no triggers, reuses the existing serde model; a few thousand events parse in milliseconds. | Orchestrator |
| D-5 | 6 Dec 2026 | The app build gate (`scripts/fork/dev-build.sh`) runs only on `release/f10-f13` after each merge, one at a time. Feature branches gate on tests, clippy, rustfmt, tsc, bun and `pnpm run build`. | The Dev build installs one shared app and takes 5–10 minutes; parallel branches would overwrite each other. | Orchestrator |
| D-6 | 6 Dec 2026 | ESLint is not a gate and is not added. | It is not installed in this repo (survey §6); adding it is a new dependency and would flag upstream code. | Orchestrator |
| D-7 | 6 Dec 2026 | Actions and decisions are not added to the ⌘K search index. | Not in the spec; an FTS column change means rebuilding the whole index. They usually appear in the summary, which is indexed. | Orchestrator |
| D-8 | 6 Dec 2026 | All three migrations are created in the foundations branch with fixed timestamps (`20261208`, `20261209`, `20261210`). | Fixes migration order before parallel work (survey §9). | Orchestrator |
| D-9 | 6 Dec 2026 | Build order: foundations; then F10, F11, F13 in parallel; then F12. Merge order: foundations, F10, F11, F13, F12. | F12 reuses F10's action row; F11 and F13 depend only on foundations and the export contract. | Orchestrator |
| P-5 | 6 Dec 2026 | Stuart approved the design and every assumed answer in architecture §1 (F10-1 a, F10-2 a, F11-1 a, F11-2 yes, F12-1 a, F12-2 leave out, F12-3 now, F12-4 no, F12-5 no, F12-6 7 days, F12-7 show labelled, F13-1 a, F13-2 a, F13-3 included paged, X-1 fix and clean the Dev database once, X-2 Dev gets its own Keychain entry). | His words: "Approve all". Feature builders copy their feature's answers into `docs/fork/DECISIONS.md`. | Stuart |
