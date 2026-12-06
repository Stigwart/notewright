#!/usr/bin/env bash
# FORK: prepares a fresh git worktree so the checks in docs/fork/DEV-TESTING.md
# section 4a can run in it.
#
#   scripts/fork/setup-worktree.sh <path to the main checkout>
#
# It installs the frontend dependencies (pnpm install --frozen-lockfile) and
# COPIES the staged sidecar binaries (ffmpeg, llama-helper) from the main
# checkout's frontend/src-tauri/binaries/ into this worktree. The main checkout
# is only read; nothing there is moved or changed. Safe to run again.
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

say "Done: this worktree is ready for the checks in docs/fork/DEV-TESTING.md section 4a."
