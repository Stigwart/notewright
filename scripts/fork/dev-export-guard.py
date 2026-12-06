# FORK: D-13 - run by scripts/fork/dev-build.sh on every build.
#
#   python3 scripts/fork/dev-export-guard.py <home folder> <Dev data folder>
#
# Makes sure Notewright Dev saves meeting files in <home>/Documents/Meetings Dev
# and never in the real <home>/Documents/Meetings.
#
# - No export_settings.json in the Dev data folder: creates it, pointing at the
#   Dev meetings folder with "run after export" off.
# - No "root" (or null): sets it to the Dev meetings folder, other keys kept.
# - Otherwise the root passes only if, with "~" expanded and symlinks and ".."
#   resolved, it is the Dev meetings folder or inside it, and it is not the
#   real meetings folder, inside it, or a folder that holds it. Anything else
#   (relative, empty, not text, another folder) stops the build.
# - It also stops when the Dev meetings folder itself resolves into the real
#   one (for example a "Meetings Dev" symlink to it).
#
# Writes only <Dev data folder>/export_settings.json. Of the real meetings
# folder it only resolves the path (stat/readlink); it never lists or reads it.
# Exit 0 = fine, 1 = stopped (message on stderr).
import json
import os
import sys

FIX = ("To fix it, run: scripts/fork/dev-build.sh --reset-data  (this starts the Dev "
       "app's data again from a fresh copy; the real Notewright is not touched).")


def stop(why, fix=FIX):
    sys.stderr.write("\nSTOPPED: %s %s\n" % (why, fix))
    sys.exit(1)


def inside(path, folder):
    """`path` is `folder` or below it (both resolved, compared as text)."""
    return path == folder or path.startswith(folder.rstrip(os.sep) + os.sep)


def ancestors(path):
    """`path` and each folder above it, nearest first."""
    while True:
        yield path
        parent = os.path.dirname(path)
        if parent == path:
            return
        path = parent


def same_place(a, b):
    """Both exist and are the same folder (stat only: catches another letter
    case or a hard-linked path that the text comparison would miss)."""
    try:
        return os.path.samefile(a, b)
    except OSError:
        return False


def touches_real(path, real):
    """`path` (resolved) is the real folder, inside it, or holds it."""
    folded, real_folded = os.path.normcase(path).casefold(), os.path.normcase(real).casefold()
    if inside(folded, real_folded) or inside(real_folded, folded):
        return True
    if any(same_place(p, real) for p in ancestors(path)):
        return True
    return any(same_place(p, path) for p in ancestors(real))


def resolve(text, home):
    """The absolute, symlink-free form of a settings path, or None when it is
    not an absolute or "~/" path. os.path.realpath resolves the part that
    exists and appends the rest, so a folder not made yet still resolves."""
    if text == "~" or text.startswith("~/"):
        text = home + text[1:]
    if not os.path.isabs(text):
        return None
    return os.path.realpath(text)


def main():
    if len(sys.argv) != 3:
        sys.stderr.write("usage: dev-export-guard.py <home folder> <Dev data folder>\n")
        sys.exit(2)
    home, dev = sys.argv[1:3]
    meetings = os.path.join(home, "Documents", "Meetings Dev")
    real = os.path.realpath(os.path.join(home, "Documents", "Meetings"))
    dev_resolved = os.path.realpath(meetings)
    wrong_place = ("Notewright Dev would save meeting files in %r, which is not the Dev meetings "
                   "folder %s (or a folder inside it). It could mix test meetings with the real ones.")

    if touches_real(dev_resolved, real):
        stop("The Dev meetings folder %s leads to %s, which is or holds the real meetings "
             "folder, so Notewright Dev would use a folder that is not the Dev meetings folder."
             % (meetings, dev_resolved),
             "To fix it, replace %s with an ordinary, empty folder of that name (it is a link "
             "now), then run scripts/fork/dev-build.sh again." % meetings)

    path = os.path.join(dev, "export_settings.json")

    def write(data):
        with open(path, "w") as f:
            json.dump(data, f, indent=2)

    if not os.path.exists(path):
        write({"settings": {"root": meetings, "run_after_enabled": False}})
        print("Created the Dev export settings: files go to " + meetings)
        return
    try:
        with open(path) as f:
            data = json.load(f)
    except (OSError, ValueError):
        stop("Notewright Dev's export settings (%s) could not be read, so it is not certain "
             "they use the Dev meetings folder %s." % (path, meetings))
    settings = data.get("settings") if isinstance(data, dict) else None
    if not isinstance(settings, dict):
        stop("Notewright Dev's export settings (%s) are not in the expected form, so it is not "
             "certain they use the Dev meetings folder %s." % (path, meetings))
    if settings.get("root") is None:
        settings["root"] = meetings
        write(data)
        print("Set the Dev export folder: files go to " + meetings)
        return
    root = settings["root"]
    full = resolve(root, home) if isinstance(root, str) else None
    if full is None or not inside(full, dev_resolved) or touches_real(full, real):
        stop(wrong_place % (root, meetings))
    print("Dev files go to " + full)


if __name__ == "__main__":
    main()
