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
#   one (for example a "Meetings Dev" symlink to it), or exists but is not a
#   folder (a file, a link loop or a broken link).
#
# Writes only <Dev data folder>/export_settings.json. Of the real meetings
# folder it only resolves the path (stat/readlink); it never lists or reads it.
# Exit 0 = fine, 1 = stopped (message on stderr).
#
# Review F13-3 S5: it never reads or writes through a link. It stops when the
# settings file is a link (working or broken, wherever it points) or not an
# ordinary file, and when the Dev data folder, or any folder between the home
# folder and it, is a link. The Dev data folder is then opened once; O_NOFOLLOW
# refuses a link only for its last part (the Dev data folder itself), not for
# the folders above it, so a folder above it swapped for a link between the
# check and the open is not caught (review F13-4 N24: this guards against
# accidents, not against another program racing it). Every read and write
# goes through that open folder: reads refuse links (O_NOFOLLOW), a new file
# is made with O_EXCL, and a change is written to a new temporary file in the
# same folder and then renamed over the old one, which replaces the name and
# never writes through whatever it pointed at.
#
# Review F13-4 N26: when the link is a system folder above the Dev data folder
# (~/Library or ~/Library/Application Support), the message gives no removal
# advice: other apps keep their data there. Only a link at the Dev data folder
# itself, or at the settings file, gets "remove the link" / --reset-data.
import json
import os
import stat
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


def link_target(name, folder):
    try:
        return repr(os.readlink(name, dir_fd=folder))
    except OSError:
        return "somewhere that could not be read"


def open_dev_folder(home, dev, not_sure):
    """Opens the Dev data folder without following links and returns the open
    folder. Stops when it, or any folder between `home` and it, is a link or
    not a folder. `home` itself may be a link (macOS can place it anywhere)."""
    rel = os.path.relpath(dev, home)
    if rel == os.curdir or rel == os.pardir or rel.startswith(os.pardir + os.sep):
        stop("The Dev data folder %s is not inside the home folder %s, %s" % (dev, home, not_sure))
    here = home
    parts = rel.split(os.sep)
    for n, part in enumerate(parts):
        here = os.path.join(here, part)
        system_folder = n < len(parts) - 1  # above the Dev data folder
        try:
            mode = os.lstat(here).st_mode
        except OSError as e:
            stop("The Dev data folder %s could not be checked at %s (%s), %s"
                 % (dev, here, e.strerror or e, not_sure))
        if stat.S_ISLNK(mode) and system_folder:
            stop("%s is a link (to %r), so the Dev data folder %s may lead somewhere else, %s"
                 % (here, os.readlink(here), dev, not_sure),
                 "The Dev build will not write through links, and a system folder that is a link "
                 "(here %s) is not supported. Leave that folder as it is: other apps keep their "
                 "data in it. Ask for help if you need Notewright Dev on this Mac." % here)
        if stat.S_ISLNK(mode):
            stop("%s is a link (to %r), so the Dev data folder %s may lead somewhere else, %s"
                 % (here, os.readlink(here), dev, not_sure),
                 "The build will not write through a link. To fix it, remove the link %s, put an "
                 "ordinary folder of that name in its place, then run scripts/fork/dev-build.sh "
                 "--reset-data." % here)
        if not stat.S_ISDIR(mode):
            stop("%s is not a folder, %s" % (here, not_sure))
    try:
        folder = os.open(dev, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    except OSError as e:
        stop("The Dev data folder %s could not be opened (%s), %s" % (dev, e.strerror or e, not_sure))
    # The folder opened must be the one just checked: this catches the Dev data
    # folder itself being swapped, not a folder above it (N24, see the top).
    if not os.path.samestat(os.fstat(folder), os.lstat(dev)):
        stop("The Dev data folder %s changed while it was being checked, %s" % (dev, not_sure))
    return folder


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

    # Review F13-3 N22: something other than a folder (a file, a link loop, a
    # broken link) where the Dev meetings folder should be.
    if os.path.lexists(meetings) and not os.path.isdir(meetings):
        stop("%s is not a folder (it is a file or a link that leads nowhere), so Notewright Dev "
             "could not save meeting files in the Dev meetings folder." % meetings,
             "To fix it, replace %s with an ordinary, empty folder of that name, then run "
             "scripts/fork/dev-build.sh again." % meetings)

    name = "export_settings.json"
    path = os.path.join(dev, name)
    not_sure = "so it is not certain Notewright Dev uses the Dev meetings folder %s." % meetings
    unlink_fix = ("The build will not read or write through a link, because that could change a "
                  "file outside the Dev data folder (for example the real Notewright's settings). "
                  "To fix it, delete the link, or run: scripts/fork/dev-build.sh --reset-data  "
                  "(this starts the Dev app's data again from a fresh copy; the real Notewright "
                  "is not touched).")
    folder = open_dev_folder(home, dev, not_sure)

    def write(data, new):
        text = json.dumps(data, indent=2).encode()
        tmp = "%s.guard-%d.tmp" % (name, os.getpid())
        target = name if new else tmp
        try:
            fd = os.open(target, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o644,
                         dir_fd=folder)
            try:
                os.write(fd, text)
            finally:
                os.close(fd)
            if not new:
                os.rename(tmp, name, src_dir_fd=folder, dst_dir_fd=folder)
        except OSError as e:
            if not new:
                try:
                    os.unlink(tmp, dir_fd=folder)
                except OSError:
                    pass
            stop("Notewright Dev's export settings (%s) could not be saved (%s), %s"
                 % (path, e.strerror or e, not_sure))

    try:
        info = os.stat(name, dir_fd=folder, follow_symlinks=False)
    except FileNotFoundError:
        info = None
    except OSError as e:
        stop("Notewright Dev's export settings (%s) could not be checked (%s), %s"
             % (path, e.strerror or e, not_sure))
    if info is not None and stat.S_ISLNK(info.st_mode):
        stop("Notewright Dev's export settings file %s is a link (to %s), %s"
             % (path, link_target(name, folder), not_sure), unlink_fix)
    if info is None:
        write({"settings": {"root": meetings, "run_after_enabled": False}}, new=True)
        print("Created the Dev export settings: files go to " + meetings)
        return
    try:
        if not stat.S_ISREG(info.st_mode):
            raise OSError("not an ordinary file")
        fd = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=folder)
        with os.fdopen(fd, "rb") as f:
            if not stat.S_ISREG(os.fstat(f.fileno()).st_mode):
                raise OSError("not an ordinary file")
            data = json.loads(f.read().decode("utf-8"))
    except (OSError, ValueError):
        stop("Notewright Dev's export settings (%s) could not be read, so it is not certain "
             "they use the Dev meetings folder %s." % (path, meetings))
    settings = data.get("settings") if isinstance(data, dict) else None
    if not isinstance(settings, dict):
        stop("Notewright Dev's export settings (%s) are not in the expected form, so it is not "
             "certain they use the Dev meetings folder %s." % (path, meetings))
    if settings.get("root") is None:
        settings["root"] = meetings
        write(data, new=False)
        print("Set the Dev export folder: files go to " + meetings)
        return
    root = settings["root"]
    full = resolve(root, home) if isinstance(root, str) else None
    if full is None or not inside(full, dev_resolved) or touches_real(full, real):
        stop(wrong_place % (root, meetings))
    print("Dev files go to " + full)


if __name__ == "__main__":
    main()
