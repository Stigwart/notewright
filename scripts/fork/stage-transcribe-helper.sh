#!/usr/bin/env bash
# FORK: CT-3 - builds the speech-to-text helper (notewright-transcribe, package
# notewright-transcribe-helper) from this checkout and stages it where Tauri
# bundles it from, with a hash of the sources it was built from beside it (as
# for the MCP server; see mcp-source-hash.sh). Used by setup-worktree.sh,
# dev-build.sh, dev.sh and release.sh.
#
#   scripts/fork/stage-transcribe-helper.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TARGET="$ROOT/frontend/src-tauri/binaries"
TRIPLE="$(rustc -vV | sed -n 's/^host: //p')"
HASH="$("$ROOT/scripts/fork/mcp-source-hash.sh" "$ROOT/notewright-transcribe")"
# The same oldest macOS as the app (frontend/src-tauri/.cargo/config.toml).
(cd "$ROOT" && MACOSX_DEPLOYMENT_TARGET=14.2 CMAKE_OSX_DEPLOYMENT_TARGET=14.2 \
  cargo build --release -p notewright-transcribe-helper)
mkdir -p "$TARGET"
cp "$ROOT/target/release/notewright-transcribe" "$TARGET/notewright-transcribe-$TRIPLE"
printf '%s\n' "$HASH" > "$TARGET/notewright-transcribe.sources-sha256"
printf '    %s\n' "notewright-transcribe-$TRIPLE"
