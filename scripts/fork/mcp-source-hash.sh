#!/usr/bin/env bash
# FORK: F13 - prints one SHA-256 over the MCP server crate's sources (the
# names and contents of notewright-mcp/src, notewright-mcp/tests and
# notewright-mcp/Cargo.toml). setup-worktree.sh saves it beside the staged
# server, and the app's test compares it with the current sources, so a file
# that was only touched (time changed, content not) does not count as a
# change (review 2, N19).
#
#   scripts/fork/mcp-source-hash.sh [crate folder]
set -euo pipefail
CRATE="${1:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)/notewright-mcp}"
cd "$CRATE"
find src tests Cargo.toml -type f -print0 | LC_ALL=C sort -z | xargs -0 shasum -a 256 \
  | shasum -a 256 | cut -d' ' -f1
