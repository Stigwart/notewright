#!/usr/bin/env bash
# FORK: prepares a fresh git worktree so the checks in docs/fork/DEV-TESTING.md
# section 4a can run in it.
#
#   scripts/fork/setup-worktree.sh <path to the main checkout>
#
# It installs the frontend dependencies (pnpm install --frozen-lockfile),
# COPIES the staged sidecar binaries (ffmpeg, llama-helper) from the main
# checkout's frontend/src-tauri/binaries/ into this worktree, and builds and
# stages this worktree's own MCP server (notewright-mcp, F13), which the app
# needs even for cargo test and clippy. The main checkout is only read;
# nothing there is moved or changed. Safe to run again.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

say() { printf '\n==> %s\n' "$*"; }
fail() { printf '\nSTOPPED: %s\n' "$*" >&2; exit 1; }

[ $# -eq 1 ] || fail "Give the path to the main checkout, for example: scripts/fork/setup-worktree.sh ~/repos/meeting-recorder"
[ -d "$1" ] || fail "The main checkout \"$1\" was not found."
MAIN="$(cd "$1" && pwd)"
SOURCE="$MAIN/frontend/src-tauri/binaries"
TARGET="$ROOT/frontend/src-tauri/binaries"

[ "$MAIN" != "$ROOT" ] || fail "That is this worktree itself; give the path to the main checkout."
[ -d "$SOURCE" ] || fail "No staged binaries in \"$SOURCE\". Stage them in the main checkout first (docs/BUILDING.md, first-run sidecar setup)."
shopt -s nullglob
BINARIES=("$SOURCE"/*)
shopt -u nullglob
[ ${#BINARIES[@]} -gt 0 ] || fail "\"$SOURCE\" is empty. Stage the binaries in the main checkout first (docs/BUILDING.md, first-run sidecar setup)."

say "Installing the frontend dependencies"
(cd "$ROOT/frontend" && pnpm install --frozen-lockfile)

say "Copying the staged binaries from the main checkout"
mkdir -p "$TARGET"
for f in "${BINARIES[@]}"; do
  [ -f "$f" ] || continue
  cp -p "$f" "$TARGET/"
  printf '    %s\n' "$(basename "$f")"
done

# FORK: F13 - built from this worktree's source (never copied), after the copy
# above so a stale copy from the main checkout is replaced. Only this crate is
# built, so the app's build (which needs the staged file) is not involved.
say "Building and staging the MCP server (notewright-mcp)"
command -v cargo >/dev/null || fail "Rust (cargo) is not installed."
TRIPLE="$(rustc -vV | sed -n 's/^host: //p')"
# The sources' hash, taken before the build, is saved beside the server so the
# app's test can tell a real change from a touched file (review 2, N19).
HASH="$("$ROOT/scripts/fork/mcp-source-hash.sh" "$ROOT/notewright-mcp")"
(cd "$ROOT" && cargo build --release -p notewright-mcp-server)
cp "$ROOT/target/release/notewright-mcp" "$TARGET/notewright-mcp-$TRIPLE"
printf '%s\n' "$HASH" > "$TARGET/notewright-mcp.sources-sha256"
printf '    %s\n' "notewright-mcp-$TRIPLE"

# FORK: CT-3 - the speech-to-text helper for the Cohere models, staged the same way.
say "Building and staging the transcription helper (notewright-transcribe)"
"$ROOT/scripts/fork/stage-transcribe-helper.sh"

say "Done: this worktree is ready for the checks in docs/fork/DEV-TESTING.md section 4a."
