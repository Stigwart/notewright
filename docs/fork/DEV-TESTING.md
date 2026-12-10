# Working on Notewright: dev build, testing and working rules

For AI coding agents (any model) and anyone else changing this fork. Read it before writing code. `AGENTS.md` still applies; where the two differ on how to work with the owner, this file wins.

## 1. Who you are working for

Stuart Davis owns this fork and is not a coder.

- Explain each step in plain English. Say exactly what to click, paste or approve.
- **Decisions are his.** Before building, list every open decision with short pros and cons and a recommendation, then wait. Give each an ID and record the answer in `DECISIONS.md`. Raise new decisions the same way when they appear. A decision he has not answered is not answered: say what stays as it is.
- If the request turns out to be impossible, or would remove something he uses, stop and say why, with alternatives. Do not work around it silently.
- Keep updates short. End with one question only when the next move is his.
- Never say something works until you have built it, run it and seen it. Say what you saw.
- Never say he did, checked or approved something unless he said so in the conversation.

## 2. Two apps, never mixed

| | Notewright (real) | Notewright Dev (test) |
|---|---|---|
| Identity | `com.stigwart.notewright` | `com.stigwart.notewright.dev` |
| Installed from | A published release | `scripts/fork/dev-build.sh` |
| Data | `~/Library/Application Support/com.stigwart.notewright` | `~/Library/Application Support/com.stigwart.notewright.dev` |
| Meeting files | `~/Documents/Meetings` | `~/Documents/Meetings Dev` |
| Updates itself | Yes | Never |

**Unreleased code must never open the real data, and a test build must never replace the real app.** The database migrations only go forwards: once a newer build has opened a database, an older released build refuses to open it. So:

- Do not run `pnpm run tauri:dev` or `scripts/fork/dev.sh` without the Dev identity (see below). On their own they use the real data.
- Do not build a `.dmg` or `.app` with the real identity for testing, and never ask Stuart to install one over Notewright.
- Do not read, copy out or quote his real recordings, transcripts or summaries. Reading file names, folder paths, versions and job statuses to diagnose a fault is fine.
- The Dev app and its two folders are permanent. Do not delete them as "test leftovers".

## 3. The Dev build

```bash
scripts/fork/dev-build.sh
```

Run it from the repo root, in the background (5 to 10 minutes). It builds whatever is checked out, committed or not, signs it with the "Notewright Signing" certificate, and installs **Notewright Dev** in Applications. Both apps can be open at once. The window title still says "Notewright"; tell them apart by the Dock name.

The first run creates the Dev data: a copy of the real settings and models, no meetings, no calendar connection, auto-record and "run after export" off.

Every run also checks where Notewright Dev saves meeting files. If the Dev export settings are missing (the real app may never have saved any), it creates them pointing at `~/Documents/Meetings Dev`. Otherwise the build goes on only if the folder they name, once `~` is expanded and links and `..` are followed, is `~/Documents/Meetings Dev` or a folder inside it, and is not the real `~/Documents/Meetings`, a folder inside it, or a folder that holds it. Anything else stops the build with a message saying so: the real folder, a `Meetings Dev` folder inside the real one, a link that leads to the real one, a relative or empty setting, or any other folder. Run it again with `--reset-data` to fix that. It also stops if `~/Documents/Meetings Dev` is itself a link into the real folder, or is not a folder at all (a file or a broken link); replace it with an ordinary folder. It never reads or writes the Dev export settings through a link: if `export_settings.json` in the Dev data folder is a link (working or broken), or the Dev data folder or a folder between your home folder and it is a link, the build stops and says how to fix it (delete the link, or use `--reset-data`), and it changes nothing outside the Dev data folder. The check is `scripts/fork/dev-export-guard.py`; its test, `python3 scripts/fork/tests/test_dev_export_guard.py`, uses made-up folders only.

```bash
scripts/fork/dev-build.sh --reset-data
```

Use this when the Dev app will not open its data, or when the build stops because Notewright Dev is not saving to the Dev meetings folder. The first happens when the Dev data was last opened by a branch with a newer migration than the one you are building.

For a quick look while coding, the same identity works in dev mode:

```bash
TAURI_CONFIG='{"identifier":"com.stigwart.notewright.dev","productName":"Notewright Dev"}' pnpm run tauri:dev
```

Run that from `frontend/`. The screen-control tools cannot see a dev-mode window; they can see the installed Dev app.

## 4. Testing your own work, in order

Do all of these before telling Stuart a change is ready.

**a. Automated checks.** In a fresh git worktree, first run `scripts/fork/setup-worktree.sh <path to the main checkout>`: it installs the frontend dependencies and copies the staged `ffmpeg` and `llama-helper` binaries in. It also builds and stages the MCP server (`notewright-mcp`, package `notewright-mcp-server`), which the app needs even for `cargo test` and `cargo clippy`; run it again in any worktree made before F13. It builds and stages the transcription helper for the Cohere models the same way (`notewright-transcribe`, package `notewright-transcribe-helper`; `scripts/fork/stage-transcribe-helper.sh`); the app's Cohere and speaker-separation tests need it staged, so run it again in any worktree made before CT-3 or CT-4 (the helper gained its `--speakers` mode then; its first build downloads the sherpa-onnx library from that project's GitHub release). The app's MCP test checks that the staged server was built from the current server sources (by a hash of their contents, saved beside it); if it says the server is out of date, run `setup-worktree.sh` again. Rust needs `ffmpeg` on the PATH: make a temporary folder holding a link named `ffmpeg` that points at `frontend/src-tauri/binaries/ffmpeg-aarch64-apple-darwin`, and put that folder first on the PATH.

| From | Command | Pass means |
|---|---|---|
| `frontend/src-tauri` | `cargo test --lib` | 0 failed |
| `frontend/src-tauri` | `cargo clippy --lib` | no warnings under `src/fork` |
| `frontend/src-tauri` | `rustfmt --edition 2021 <files you changed>` | no output |
| `frontend` | `npx tsc --noEmit` | no output |

The frontend tests under `frontend/tests/` run with `bun` (installed at `~/.bun/bin`; add it to the PATH if `bun` is not found). From `frontend`:

```bash
bun test
```

Known state on 6 December 2026: 18 files pass (119 tests), none fail. One more file, `tests/lib/onboarding-summary-model.test.mjs`, has no bun tests: bun reports 0 pass, 0 fail for it. `tests/lib/analytics.test.ts` no longer exists (the fork removed analytics). The `.mjs` file is a plain Node script: run `node tests/lib/onboarding-summary-model.test.mjs`; no output and exit code 0 means it passed. Report the counts you saw; a change must leave everything passing. If fork code adds an app-event listener to something these tests render, give the test a stand-in listener as `tests/hooks/summary-generation.test.tsx` does.

**b. Run it in Notewright Dev with made-up data.** Rebuild the Dev app. Make test audio with the Mac's `say` command and put a made-up meeting in the Dev database (never the real one). Check the result three ways: the app's screen, the Dev database, and the files in `~/Documents/Meetings Dev`.

**c. Click through every screen you changed** in the installed Dev app and take a screenshot of each state, including the failure and cancelled states.

**d. Do not switch on the microphone without asking.** A real recording captures the room. Anything that needs one goes on Stuart's checklist.

**e. Know what made-up data cannot show.** A meeting inserted by hand skips the real end-of-recording sequence, where several steps run at once. Version 1.0.2 shipped a fault for exactly this reason: the made-up test passed, and the first real recording failed. If a change touches what happens when a recording starts or stops, a real recording in the Dev app is required before release, and the report must say it has not been done until it has.

## 5. Reporting to Stuart

Use this shape every time:

1. **What changed**, in a sentence or two.
2. **What I tested, and what I saw**: real numbers, statuses and screens.
3. **Not tested**, and why.
4. **Anything that behaves differently from what he might expect.**
5. **His checklist**: numbered steps to run in Notewright Dev, each with what he should see.
6. **New decisions**, if any.
7. One closing question.

If a check failed or was skipped, say so plainly with the output.

## 6. When Stuart reports a fault

- Check which version is actually installed and running before diagnosing. A fix he has not installed yet looks like a fix that did not work.
- Find the cause in the code and the evidence (statuses, times, paths) before changing anything. Say what was wrong and why your earlier test missed it.
- Tell him whether his data is safe and what to click to recover.
- Add a test for the fault, then follow section 4 again.

## 7. Branches, commits and releases

- Run `git status` and check the branch first. Other conversations share this folder and may have uncommitted work in it. Do not commit, move or discard files you did not change without asking.
- One branch per piece of work. Local commits on that branch are fine. **Pushing, opening or merging a pull request, and releasing each need Stuart's explicit yes.**
- Fork code lives in `frontend/src-tauri/src/fork/` and in files named `Fork*` or `fork*`. Mark every edit to an upstream file with `// FORK`. Keep `backend/` untouched.
- Every user-visible change updates `CHANGELOG.md`, and `USER-GUIDE.md`, `EXPORT-FORMAT.md` and `DECISIONS.md` where they apply. Remove code a change makes unused.
- Release only from a clean, up-to-date `main` with `scripts/release.sh X.Y.Z` (see `RELEASING.md`). Run it in the background. Afterwards confirm the release exists and that the update feed reports the new version.
- Never commit or print the updater key, signing material, calendar secrets or tokens. They live in the macOS Keychain.

## 8. Notes for smaller models

- Follow the sections above in order. Do not skip section 4 because a change looks small.
- Read the code you are about to change, and its callers, before editing. Copy the patterns already in `src/fork/`.
- When unsure whether something is a decision, treat it as one and ask.
- When a command fails, read the error and fix the cause. Do not retry it unchanged, and do not weaken or delete a test to make it pass.
- Prefer one small, complete change over a large partial one. If the task is bigger than you can verify, say so and propose how to split it.
- Use a cheaper helper model for searching the code and running checks; keep design and fault-finding in the main conversation.
- Report only what you ran and saw. "Should work" is not a result.
