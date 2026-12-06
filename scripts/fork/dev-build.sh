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
# real data folder may have none to copy); stops when they name any other
# folder. Reads and writes only the Dev data folder.
say "Checking where Notewright Dev saves meeting files"
[ "$DEV" != "$PROD" ] || fail "The Dev data folder is the real one; not touching it."
python3 - "$DEV" "$DEV_MEETINGS" <<'EXPORT_GUARD'
import json, os, sys
dev, meetings = sys.argv[1:3]
path = os.path.join(dev, "export_settings.json")
fix = ("To fix it, run: scripts/fork/dev-build.sh --reset-data  (this starts the Dev "
       "app's data again from a fresh copy; the real Notewright is not touched).")
def stop(why):
    sys.stderr.write("\nSTOPPED: %s %s\n" % (why, fix))
    sys.exit(1)
def write(data):
    with open(path, "w") as f:
        json.dump(data, f, indent=2)
if not os.path.exists(path):
    write({"settings": {"root": meetings, "run_after_enabled": False}})
    print("Created the Dev export settings: files go to " + meetings)
    sys.exit(0)
try:
    with open(path) as f:
        data = json.load(f)
except (OSError, ValueError):
    stop("Notewright Dev's export settings (%s) could not be read." % path)
settings = data.get("settings") if isinstance(data, dict) else None
if not isinstance(settings, dict):
    stop("Notewright Dev's export settings (%s) are not in the expected form." % path)
if "root" not in settings or settings["root"] is None:
    settings["root"] = meetings
    write(data)
    print("Set the Dev export folder: files go to " + meetings)
    sys.exit(0)
root = settings["root"]
full = os.path.normpath(os.path.expanduser(root)) if isinstance(root, str) else ""
if not (os.path.isabs(full) and any("Meetings Dev" in part for part in full.split(os.sep))):
    stop("Notewright Dev is set to save meeting files in %r, not in a \"Meetings Dev\" "
         "folder such as %s. It could mix test meetings with the real ones." % (root, meetings))
print("Dev files go to " + full)
EXPORT_GUARD

# FORK: F13 - the bundled MCP server; Tauri needs it staged before building.
say "Building the MCP server (notewright-mcp)"
TRIPLE="$(rustc -vV | sed -n 's/^host: //p')"
(cd "$ROOT" && cargo build --release -p notewright-mcp-server)
mkdir -p "$ROOT/frontend/src-tauri/binaries"
cp "$ROOT/target/release/notewright-mcp" "$ROOT/frontend/src-tauri/binaries/notewright-mcp-$TRIPLE"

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
