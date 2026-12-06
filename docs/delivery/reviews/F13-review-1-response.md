# F13 review 1: response (fix round 1)

Branch `feature/f13-mcp`. One commit per finding, each test-first (the new test was run and seen to fail before the fix).

| Finding | Commit | What changed |
|---|---|---|
| B1 | `0f78c84` | `strip_note_times` cuts only with `strip_suffix`/`rsplit_once`; `Person::from_display` likewise. Tests: accented, CJK and emoji lines ending in `]` (unit) and the reviewer's reproduction end to end over stdio. |
| S1 | `20ccac1` | The cache never evicts an entry used in the current pass. Test: limit + 7 meetings, each repeat pass reads exactly 7 from disk (counted). |
| S2 / D-13 | `0329a21` | `dev-build.sh`, every run, Dev data folder only: creates Dev `export_settings.json` (root `~/Documents/Meetings Dev`) when missing, fills a missing root, stops with a plain message naming `--reset-data` when the root is not in a "Meetings Dev" folder. Checked by `bash -n` and by running the extracted check against 13 temp-folder cases. The script itself was not run. DEV-TESTING updated. |
| N1 | `58c09f9` | Actions and decisions without their text are dropped at parse time. |
| N3 | `f37f751` | Non-regular files are absent; every read checks the type before opening and on the open file. Test: FIFOs as `meeting.json`, `summary.md` and `meetings.jsonl`, with a 10 s limit. |
| N4 | `f4f925f` | Caps: 32 MB per meeting file, 64 MB index, 1 MB settings, enforced while reading; plain messages. Snippets stream the field once and hold only the snippet; checked against the previous algorithm on 378 generated texts. Also N7. |
| N5 | `cd37191` | `NOTEWRIGHT_MCP` honoured only when `cfg!(debug_assertions)` (dev mode and Notewright Dev). |
| N10 | `a929a6e` | The app's real-server test stops with "run `setup-worktree.sh` again" when the staged binary is older than `notewright-mcp/`. Seen failing that way, then passing after re-staging. |
| N8 | `9aabaa8` | One-line note in `docs/specs/F13.md`. |

## Panic audit (B1)

Every slice, index, `unwrap`/`expect`, cast and subtraction in the server's non-test code was checked. Fixed: `strip_note_times` (B1) and `Person::from_display` (now no byte slicing). The rest are safe: front-matter offsets come from `split_inclusive`; float-to-integer casts saturate; fixed-size array indexes; page arithmetic runs after the range checks; the new snippet code uses saturating arithmetic only.

Two guards so that a future fault can neither break every tool nor print meeting text:
- Each meeting is read inside `catch_unwind`; a panic skips that meeting only.
- `main.rs` installs a panic hook that prints only `notewright-mcp: internal error at <file>:<line>`, never the panic message. The default message can quote the text being read (B1 printed `inside 'é'`).

## Left as they are

N2 (`at` re-emitted as a float), N6 (`~` uses `$HOME` only), N9 (`lib.rs:826` mark), N11 (unreadable meetings not counted), N12 (one message for missing and unusable settings), N13 (settings read-then-write race), N14 (USER-GUIDE Documents prompt, after the click-through), N15 (test client reply matching), N16 (tokio features). N7 was fixed as a side effect of N4.

## Noticed

`fork::mcp::tests::a_hanging_server_times_out_and_is_killed` failed once in a parallel run: the pid file was missing because the fake server was killed within 500 ms, before its shell wrote the file. It passed 5 runs out of 5 on its own and in the full run. This code was not changed in this round.
