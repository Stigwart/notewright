#!/usr/bin/env bash
# FORK: builds "Notewright Dev" from whatever code is checked out (committed or
# not) and installs it in /Applications beside the real Notewright.
#
#   scripts/fork/dev-build.sh                build and install
#   scripts/fork/dev-build.sh --reset-data   also start again from a fresh copy of the data
#
# Notewright Dev is a separate app (com.stigwart.notewright.dev) with its own
# data folder, so a build that changes the database cannot lock the released
# app out of the real meetings. Its data starts as a copy of the real settings
# and models with no meetings; files go to "~/Documents/Meetings Dev";
# auto-record, "run after export" and the calendar connection are off.
# It never updates itself: run this script again to refresh it.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
IDENTITY="Notewright Signing"
DEV_ID="com.stigwart.notewright.dev"
PROD="$HOME/Library/Application Support/com.stigwart.notewright"
DEV="$HOME/Library/Application Support/$DEV_ID"
DEV_MEETINGS="$HOME/Documents/Meetings Dev"
INSTALLED="/Applications/Notewright Dev.app"
DB="meeting_minutes.sqlite"

say() { printf '\n==> %s\n' "$*"; }
fail() { printf '\nSTOPPED: %s\n' "$*" >&2; exit 1; }

[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
security find-identity -v -p codesigning | grep -q "\"$IDENTITY\"" \
  || fail "The signing certificate \"$IDENTITY\" is missing. Run scripts/fork/make-signing-cert.sh first."

if [ "${1:-}" = "--reset-data" ]; then
  pkill -f "$INSTALLED/Contents/MacOS/" 2>/dev/null || true
  rm -rf "$DEV" "$HOME/Library/Caches/$DEV_ID" "$HOME/Library/WebKit/$DEV_ID"
fi

if [ ! -d "$DEV" ]; then
  say "Setting up the Dev data folder (settings and models copied, no meetings)"
  [ -d "$PROD" ] || fail "The real Notewright data folder was not found."
  mkdir -p "$DEV" "$DEV_MEETINGS"
  for f in "$PROD"/*.json; do
    [ "$(basename "$f")" = "calendar_settings.json" ] || cp "$f" "$DEV/"
  done
  for d in models bin templates; do
    [ -d "$PROD/$d" ] && cp -cR "$PROD/$d" "$DEV/$d"   # -c: instant copy that uses no extra disk space
  done
  sqlite3 "$PROD/$DB" ".backup '$DEV/$DB'"
  for t in transcript_chunks transcripts summary_processes meeting_notes \
           fork_meeting_calendar fork_meeting_meta fork_final_transcript fork_meeting_notes fork_live_notes \
           fork_actions fork_decisions fork_action_runs fork_meeting_outputs fork_summary_undo fork_upcoming_cache \
           meetings fork_search_dirty fork_search fork_search_docs; do
    sqlite3 "$DEV/$DB" "DELETE FROM $t;" 2>/dev/null || true
  done
  # A deleted search document's words stay in the index's storage until the
  # index is rebuilt; with no documents left, the rebuild empties it.
  sqlite3 "$DEV/$DB" "INSERT INTO fork_search(fork_search) VALUES('rebuild');" 2>/dev/null || true
  sqlite3 "$DEV/$DB" "VACUUM;"
  python3 - "$DEV" "$DEV_MEETINGS" <<'PY'
import json, os, sys
dev, meetings = sys.argv[1:3]
def patch(name, **values):
    path = os.path.join(dev, name)
    if not os.path.exists(path):
        return
    data = json.load(open(path))
    data.setdefault("settings", {}).update(values)
    json.dump(data, open(path, "w"), indent=2)
patch("export_settings.json", root=meetings, run_after_enabled=False)
patch("autorecord_settings.json", enabled=False)
PY
fi

# FORK: D-13 - on every build, make sure Notewright Dev saves meeting files in
# the Dev meetings folder. Creates the Dev export settings when missing (the
# real data folder may have none to copy); stops unless the folder they name,
# with symlinks and ".." resolved, is "~/Documents/Meetings Dev" or inside it
# and is not the real meetings folder. Writes only the Dev data folder; see
# scripts/fork/dev-export-guard.py and its test in scripts/fork/tests/.
say "Checking where Notewright Dev saves meeting files"
[ "$DEV" != "$PROD" ] || fail "The Dev data folder is the real one; not touching it."
python3 "$ROOT/scripts/fork/dev-export-guard.py" "$HOME" "$DEV"

# FORK: F13 - the bundled MCP server; Tauri needs it staged before building.
say "Building the MCP server (notewright-mcp)"
TRIPLE="$(rustc -vV | sed -n 's/^host: //p')"
# FORK: F13 review 3 S6 - save the sources' hash with the staged server.
MCP_HASH="$("$ROOT/scripts/fork/mcp-source-hash.sh" "$ROOT/notewright-mcp")"
(cd "$ROOT" && cargo build --release -p notewright-mcp-server)
mkdir -p "$ROOT/frontend/src-tauri/binaries"
cp "$ROOT/target/release/notewright-mcp" "$ROOT/frontend/src-tauri/binaries/notewright-mcp-$TRIPLE"
printf '%s\n' "$MCP_HASH" > "$ROOT/frontend/src-tauri/binaries/notewright-mcp.sources-sha256"

# FORK: CT-3 - the speech-to-text helper for the Cohere models, staged the same way.
say "Building the transcription helper (notewright-transcribe)"
"$ROOT/scripts/fork/stage-transcribe-helper.sh"

say "Building Notewright Dev (5 to 10 minutes)"
CONFIG='{"identifier":"'"$DEV_ID"'","productName":"Notewright Dev","bundle":{"createUpdaterArtifacts":false,"macOS":{"signingIdentity":"'"$IDENTITY"'"}},"plugins":{"updater":{"endpoints":["https://localhost.invalid/notewright-dev-never-updates.json"]}}}'
(cd "$ROOT/frontend" && pnpm tauri build --debug --bundles app --config "$CONFIG" -- --features metal)

BUILT="$ROOT/target/debug/bundle/macos/Notewright Dev.app"
[ -d "$BUILT" ] || fail "The build did not produce the app."
codesign --verify --deep --strict "$BUILT" || fail "The app's signature did not verify."
[ "$(defaults read "$BUILT/Contents/Info" CFBundleIdentifier)" = "$DEV_ID" ] \
  || fail "The built app does not have the Dev identity; not installing it."

say "Installing in /Applications"
pkill -f "$INSTALLED/Contents/MacOS/" 2>/dev/null || true
rm -rf "$INSTALLED"
ditto "$BUILT" "$INSTALLED"

say "Done: open \"Notewright Dev\" from Applications. Data: $DEV   Files: $DEV_MEETINGS"
