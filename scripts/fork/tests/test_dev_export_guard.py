# FORK: D-13 / review F13-2 S3 - tests for scripts/fork/dev-export-guard.py,
# the check dev-build.sh runs on where Notewright Dev saves meeting files.
#
#   python3 scripts/fork/tests/test_dev_export_guard.py
#
# Every case runs in a made-up home folder under a temporary folder (HOME is
# pointed there too); the real home, data and meetings folders are never used.
# Prints one line per case and "N cases, N passed"; exits 1 if any failed.
#
# Review F13-3 S5: every case also checks that nothing outside the Dev data
# folder was created or changed (the whole temporary folder, home included, is
# compared before and after), and that a settings file that is a link is left
# exactly as it was.
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
GUARD = os.path.join(os.path.dirname(HERE), "dev-export-guard.py")
DEV_ID = "com.stigwart.notewright.dev"
MISSING = object()  # no settings file at all
NO_KEY = object()  # settings without a "root" key

results = []


def snapshot(top, skip):
    """Every path under `top` with its type, size and content, except `skip`."""
    seen = {}
    for folder, dirs, files in os.walk(top):
        for name in dirs + files:
            path = os.path.join(folder, name)
            if path == skip:
                continue
            if os.path.islink(path):
                seen[path] = ("link", os.readlink(path))
            elif os.path.isdir(path):
                seen[path] = ("dir",)
            else:
                with open(path, "rb") as f:
                    seen[path] = ("file", f.read())
    return seen


def run_case(name, expect, root, setup=None, raw=None, says=(), never_says=(), fix=True):
    """Runs the guard once. `expect` is "pass" or "stop"; `root` is the
    settings "root" value (MISSING / NO_KEY for the special forms); `setup`
    gets the home folder and may make folders and links; `raw` replaces the
    whole settings file text. A stop message must contain every text in
    `says` and none in `never_says` (case ignored); with `fix` False it need
    not name a fix (review F13-4 N26: no advice for a system folder)."""
    with tempfile.TemporaryDirectory() as tmp:
        home = os.path.join(os.path.realpath(tmp), "home")
        real = os.path.join(home, "Documents", "Meetings")
        dev_meetings = os.path.join(home, "Documents", "Meetings Dev")
        data = os.path.join(home, "Library", "Application Support", DEV_ID)
        os.makedirs(os.path.join(real, "2026-12-01 Real meeting"))
        with open(os.path.join(real, "meetings.jsonl"), "w") as f:
            f.write('{"id":"real"}\n')
        os.makedirs(dev_meetings)
        os.makedirs(data)
        if setup:
            setup(home)
        path = os.path.join(data, "export_settings.json")
        if raw is not None:
            with open(path, "w") as f:
                f.write(raw)
        elif root is not MISSING:
            settings = {"run_after_enabled": False, "keep": "me"}
            if root is not NO_KEY:
                settings["root"] = root
            with open(path, "w") as f:
                json.dump({"settings": settings, "other": 1}, f)
        top = os.path.realpath(tmp)
        before = snapshot(top, path)
        link_before = os.readlink(path) if os.path.islink(path) else None
        env = dict(os.environ, HOME=home)
        proc = subprocess.run(
            [sys.executable, GUARD, home, data],
            env=env,
            capture_output=True,
            text=True,
        )
        after = snapshot(top, path)
        link_after = os.readlink(path) if os.path.islink(path) else None
        got = "pass" if proc.returncode == 0 else "stop"
        problems = []
        if got != expect:
            problems.append("expected %s, got %s (%s)" % (expect, got, (proc.stderr or proc.stdout).strip()))
        if before != after:
            changed = sorted(set(before) ^ set(after)) + sorted(
                k for k in set(before) & set(after) if before[k] != after[k])
            problems.append("something other than the Dev settings file changed: %s" % changed[:3])
        if link_before != link_after:
            problems.append("the settings link was changed: %r -> %r" % (link_before, link_after))
        if got == "stop":
            names_fix = ("--reset-data" in proc.stderr or "ordinary, empty folder" in proc.stderr
                         or "ordinary folder" in proc.stderr)
            if (fix and not names_fix) or "Meetings Dev" not in proc.stderr or "STOPPED" not in proc.stderr:
                problems.append("the stop message does not name the Dev folder and the fix: %r" % proc.stderr)
            message = " ".join(proc.stderr.split()).lower()
            for text in says:
                if text.lower() not in message:
                    problems.append("the stop message does not say %r: %r" % (text, proc.stderr))
            for text in never_says:
                if text.lower() in message:
                    problems.append("the stop message says %r: %r" % (text, proc.stderr))
            if proc.returncode != 1:
                problems.append("exit code %d" % proc.returncode)
        if got == "pass":
            with open(path) as f:
                saved = json.load(f)
            settings = saved["settings"]
            if root in (MISSING, NO_KEY, None):
                if settings.get("root") != dev_meetings:
                    problems.append("root not set to the Dev folder: %r" % settings.get("root"))
            elif settings.get("root") != root:
                problems.append("root was changed")
            if root is MISSING:
                if settings.get("run_after_enabled") is not False:
                    problems.append("run_after_enabled not off")
            elif saved.get("other") != 1 or settings.get("keep") != "me":
                problems.append("other settings were not kept")
        results.append((name, expect, got, problems))


def link(target, at):
    def setup(home):
        full = os.path.join(home, at)
        if os.path.isdir(full) and not os.path.islink(full):
            os.rmdir(full)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        os.symlink(os.path.join(home, target) if not target.startswith("/") else target, full)
    return setup


def write_file(at, text):
    def setup(home):
        full = os.path.join(home, at)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "w") as f:
            f.write(text)
    return setup


def link_outside_home(name, text, at):
    """A link at `at` to a file beside (not inside) the home folder."""
    def setup(home):
        target = os.path.join(os.path.dirname(home), name)
        with open(target, "w") as f:
            f.write(text)
        os.symlink(target, os.path.join(home, at))
    return setup


def move(src, dst):
    def setup(home):
        full = os.path.join(home, dst)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        os.rename(os.path.join(home, src), full)
    return setup


def mkdirs(*folders):
    def setup(home):
        for folder in folders:
            os.makedirs(os.path.join(home, folder), exist_ok=True)
    return setup


def both(*setups):
    def setup(home):
        for s in setups:
            s(home)
    return setup


def absolute(rest):
    """A root given as an absolute path: filled in once the home is known."""
    return ("ABS", rest)


def main():
    # Accepted forms.
    run_case("~ form", "pass", "~/Documents/Meetings Dev")
    run_case("~ form, trailing slash", "pass", "~/Documents/Meetings Dev/")
    run_case("subfolder of the Dev folder", "pass", "~/Documents/Meetings Dev/Sub", mkdirs("Documents/Meetings Dev/Sub"))
    run_case("subfolder of the Dev folder, not made yet", "pass", "~/Documents/Meetings Dev/Later/Deeper")
    run_case("Dev folder with ./", "pass", "~/Documents/./Meetings Dev")
    run_case("settings file missing (created)", "pass", MISSING)
    run_case("root missing (filled in)", "pass", NO_KEY)
    run_case("root null (filled in)", "pass", None)
    run_case("Dev folder not made yet", "pass", "~/Documents/Meetings Dev",
             lambda home: os.rmdir(os.path.join(home, "Documents", "Meetings Dev")))
    for trailing in ("", "/"):
        run_absolute("absolute form" + (", trailing slash" if trailing else ""), "pass",
                     "Documents/Meetings Dev" + trailing)

    # The real folder, however it is reached.
    run_case("real folder, ~ form", "stop", "~/Documents/Meetings")
    run_case("real folder, trailing slash", "stop", "~/Documents/Meetings/")
    run_absolute("real folder, absolute form", "stop", "Documents/Meetings")
    run_case("Meetings Dev inside the real folder", "stop", "~/Documents/Meetings/Meetings Dev",
             mkdirs("Documents/Meetings/Meetings Dev"))
    run_case("Meetings Dev inside the real folder, not made yet", "stop", "~/Documents/Meetings/Meetings Dev")
    run_case("a \"Meetings Dev\" symlink to the real folder", "stop", "~/Documents/LinkMeetings Dev",
             link("Documents/Meetings", "Documents/LinkMeetings Dev"))
    run_case("inside the Dev folder, through a symlink to the real folder", "stop",
             "~/Documents/Meetings Dev/Real", link("Documents/Meetings", "Documents/Meetings Dev/Real"))
    run_case("inside the real folder, through another symlink", "stop", "~/Documents/Elsewhere/Sub",
             link("Documents/Meetings", "Documents/Elsewhere"))
    run_case("Meetings Dev/../Meetings", "stop", "~/Documents/Meetings Dev/../Meetings")
    run_case("a folder that holds the real folder", "stop", "~/Documents")
    run_case("real folder, other letter case", "stop", "~/documents/meetings")

    # The Dev folder itself pointing into the real folder.
    run_case("Dev folder is a symlink to the real folder", "stop", "~/Documents/Meetings Dev",
             link("Documents/Meetings", "Documents/Meetings Dev"))
    run_case("Dev folder is a symlink to the real folder, settings missing", "stop", MISSING,
             link("Documents/Meetings", "Documents/Meetings Dev"))
    run_case("Dev folder is a symlink to the real folder, root null", "stop", None,
             link("Documents/Meetings", "Documents/Meetings Dev"))
    run_case("Dev folder is a symlink into the real folder", "stop", "~/Documents/Meetings Dev",
             both(mkdirs("Documents/Meetings/Sub"), link("Documents/Meetings/Sub", "Documents/Meetings Dev")))
    run_case("Dev folder is a symlink to a folder that holds the real folder", "stop",
             "~/Documents/Meetings Dev", link("Documents", "Documents/Meetings Dev"))

    # Anything that is not the Dev folder.
    run_case("relative", "stop", "Meetings Dev")
    run_case("empty", "stop", "")
    run_case("number", "stop", 5)
    run_case("true", "stop", True)
    run_case("list as root", "stop", ["~/Documents/Meetings Dev"])
    run_case("object as root", "stop", {"path": "~/Documents/Meetings Dev"})
    run_case("other folder", "stop", "~/Desktop/Exports", mkdirs("Desktop/Exports"))
    run_case("another folder named Meetings Dev", "stop", "~/Desktop/Meetings Dev", mkdirs("Desktop/Meetings Dev"))
    run_case("a name that starts like the Dev folder", "stop", "~/Documents/Meetings Dev2")
    run_case("the home folder", "stop", "~")
    run_case("~user form", "stop", "~nobody/Documents/Meetings Dev")
    run_case("Dev folder, other letter case", "stop", "~/documents/meetings dev")
    run_case("settings not JSON", "stop", None, raw="{not json")
    run_case("settings are a list", "stop", None, raw="[]")
    run_case("settings value not an object", "stop", None, raw='{"settings": 3}')

    # Review F13-3 S5: never read or write the settings through a link, and
    # never use a Dev data folder reached through a link.
    real_data = "Library/Application Support/com.stigwart.notewright"
    dev_data = "Library/Application Support/" + DEV_ID
    settings_at = dev_data + "/export_settings.json"
    run_case("settings file is a broken link into the real data folder", "stop", MISSING,
             both(mkdirs(real_data), link(real_data + "/export_settings.json", settings_at)))
    run_case("settings file is a link to a real-data file with no root", "stop", MISSING,
             both(write_file(real_data + "/export_settings.json", '{"settings":{}}'),
                  link(real_data + "/export_settings.json", settings_at)))
    run_case("settings file is a link to a real-data file with the Dev root", "stop", MISSING,
             both(write_file(real_data + "/export_settings.json",
                             '{"settings":{"root":"~/Documents/Meetings Dev"}}'),
                  link(real_data + "/export_settings.json", settings_at)))
    run_case("settings file is a broken link, target folder missing", "stop", MISSING,
             link("Nowhere/At/All/export_settings.json", settings_at))
    run_case("settings file is a broken link to nothing", "stop", MISSING,
             link(dev_data + "/gone.json", settings_at))
    run_case("settings file is a link to another file in the Dev data folder", "stop", MISSING,
             both(write_file(dev_data + "/other.json", '{"settings":{"root":"~/Documents/Meetings Dev"}}'),
                  link(dev_data + "/other.json", settings_at)))
    run_case("settings file is a link to a file outside the home folder", "stop", MISSING,
             link_outside_home("outside.json", '{"settings":{}}', settings_at))
    run_case("settings file is a link to itself", "stop", MISSING, link(settings_at, settings_at))
    run_case("settings file is a folder", "stop", MISSING, mkdirs(settings_at))
    # The Dev data folder itself may be replaced: its message says how.
    dev_link_fix = ("is a link", "remove the link", "--reset-data")
    run_case("Dev data folder is a link to the real data folder", "stop", MISSING,
             both(mkdirs(real_data), link(real_data, dev_data)), says=dev_link_fix)
    run_case("Dev data folder is a link to another folder", "stop", MISSING,
             both(mkdirs("Elsewhere/data"), link("Elsewhere/data", dev_data)), says=dev_link_fix)
    # Review F13-4 N26: a system folder above it (~/Library, ~/Library/
    # Application Support) that is a link is not supported; the message must
    # not tell anyone to remove or replace it, which would cut every app off
    # from its data.
    system_link = dict(fix=False,
                       says=("is a link", "will not write through", "not supported"),
                       never_says=("remove", "delete", "replace", "--reset-data",
                                   "ordinary folder"))
    run_case("Application Support is a link", "stop", MISSING,
             both(move("Library/Application Support", "Elsewhere/AS"),
                  link("Elsewhere/AS", "Library/Application Support")), **system_link)
    run_case("Application Support is a broken link", "stop", MISSING,
             both(move("Library/Application Support", "Elsewhere/AS"),
                  link("Gone/AS", "Library/Application Support")), **system_link)
    run_case("Library is a link", "stop", MISSING,
             both(move("Library", "Elsewhere/Lib"), link("Elsewhere/Lib", "Library")), **system_link)
    run_case("Dev data folder is a broken link", "stop", MISSING, link("Gone/data", dev_data),
             says=dev_link_fix)

    # Review F13-3 N22: a "Meetings Dev" that is not a folder stops.
    def dev_meetings_file(home):
        dev = os.path.join(home, "Documents", "Meetings Dev")
        os.rmdir(dev)
        with open(dev, "w") as f:
            f.write("not a folder")
    run_case("Dev folder is a file", "stop", "~/Documents/Meetings Dev", dev_meetings_file)
    run_case("Dev folder is a file, settings missing", "stop", MISSING, dev_meetings_file)
    run_case("Dev folder is a link loop", "stop", "~/Documents/Meetings Dev",
             link("Documents/Meetings Dev", "Documents/Meetings Dev"))
    run_case("Dev folder is a broken link", "stop", MISSING,
             link("Documents/Gone", "Documents/Meetings Dev"))

    failed = 0
    for name, expect, got, problems in results:
        mark = "ok  " if not problems else "FAIL"
        print("%s %-4s %s" % (mark, got, name))
        for p in problems:
            print("       " + p)
        failed += bool(problems)
    print("%d cases, %d passed, %d failed" % (len(results), len(results) - failed, failed))
    sys.exit(1 if failed else 0)


def run_absolute(name, expect, rest):
    # The absolute path depends on the made-up home, which run_case creates;
    # the guard gets it through a settings file written in setup.
    holder = {}

    def setup(home):
        holder["root"] = os.path.join(home, rest)
        data = os.path.join(home, "Library", "Application Support", DEV_ID)
        with open(os.path.join(data, "export_settings.json"), "w") as f:
            json.dump({"settings": {"root": holder["root"], "run_after_enabled": False, "keep": "me"}, "other": 1}, f)

    run_case(name, expect, MISSING, setup)
    # run_case checked "root set to the Dev folder" for MISSING; for the
    # absolute form the right check is "unchanged", done here.
    name_, expect_, got, problems = results.pop()
    problems = [p for p in problems if not p.startswith("root not set") and p != "run_after_enabled not off"]
    results.append((name_, expect_, got, problems))


if __name__ == "__main__":
    main()
