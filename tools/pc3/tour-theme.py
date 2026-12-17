#!/usr/bin/env python3
"""BL9955 (owner/light-dark-everywhere-sweep): the Light/Dark helper of the PC3 screen tour.

The loop's screen tour captures every surface in one theme; the owner asked for every app and every shell surface in Light AND
Dark, so a theme regression is caught like any other. This helper does what the tour cannot: it switches the platform theme
through the session's own user (the launcher's search runs `sankasi-settings --theme light`, the one change path that writes
desktop.json, the look file, gsettings and the compositor signal in one step), waits until the compositor reports the new theme,
and gives every capture a `light-` or `dark-` file-name prefix so the two runs of the tour never overwrite one another.

Subcommands (each exits non-zero and says why when it cannot do what was asked; a capture taken from the wrong theme is worse
than a failed run):
  set light|dark        switch the theme through the launcher; print the theme the compositor reports
  get                    print the theme the compositor reports ("light", "dark" or "unknown")
  prefix light|dark DIR  print the path of DIR with every *.png inside renamed with a "<theme>-" prefix (idempotent)
  check DIR              every png in DIR starts with light- or dark-: exit 1 and name the rest
  restore                restore the theme saved by the last `set` (the tour's EXIT trap calls it)

The inspect report is read for the answer (compositor/src/inspect.rs), not from desktop.json: a capture is judged by what the
compositor drew. When the report carries no theme at all, `get` prints "unknown" and `set` fails loudly instead of pretending.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

THEMES = ("light", "dark")
PREFIXES = ("light-", "dark-")
# what `sankasi-settings` answers on stdout for `--theme <mode>` (apps/settings/src/main.rs)
SETTINGS = "sankasi-settings"


def fail(msg):
    sys.stderr.write("tour-theme: FAIL: %s\n" % msg)
    sys.exit(1)


def config_path():
    base = os.environ.get("XDG_CONFIG_HOME") or str(Path.home() / ".config")
    return Path(base) / "sankasi" / "desktop.json"


def state_path():
    return Path(os.environ.get("TOUR_THEME_STATE", Path.home() / "tour" / "tour-theme-state.json"))


def read_config():
    p = config_path()
    try:
        return json.loads(p.read_bytes() or b"{}")
    except (OSError, ValueError) as e:
        fail("desktop.json at %s is unreadable: %s" % (p, e))


def write_config(value):
    """Replace desktop.json durably (bright-glass-check.py's pattern): a torn file would leave the compositor with no theme."""
    p = config_path()
    if p.is_symlink():
        fail("refusing to replace symlink %s" % p)
    p.parent.mkdir(parents=True, exist_ok=True)
    import tempfile
    tmp = None
    try:
        mode = p.stat().st_mode & 0o777 if p.exists() else 0o600
        with tempfile.NamedTemporaryFile(dir=p.parent, prefix=".desktop.json-tour-theme-", delete=False, mode="w", encoding="utf-8") as f:
            tmp = Path(f.name)
            os.fchmod(f.fileno(), mode)
            f.write(json.dumps(value, ensure_ascii=False))
            f.flush()
            os.fsync(f.fileno())
        os.replace(tmp, p)
    finally:
        if tmp is not None and tmp.exists():
            tmp.unlink()
    d = os.open(p.parent, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(d)
    finally:
        os.close(d)


def inspect_report():
    from runtime_dir import compositor_sock
    import socket
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(compositor_sock())
    data = b""
    while True:
        chunk = s.recv(65536)
        if not chunk:
            break
        data += chunk
    return json.loads(data)


def reported_theme(rep):
    """The theme the compositor is drawing: light/dark when the report says so, else None."""
    if not isinstance(rep, dict):
        return None
    for container in (rep, rep.get("theme") if isinstance(rep.get("theme"), dict) else None,
                      rep.get("appearance") if isinstance(rep.get("appearance"), dict) else None):
        if not isinstance(container, dict):
            continue
        for key in ("theme_mode", "themeMode", "mode"):
            v = container.get(key)
            if isinstance(v, str) and v in THEMES:
                return v
        for key in ("variant", "theme"):
            v = container.get(key)
            if isinstance(v, str):
                v = v.strip().lower()
                if v in THEMES:
                    return v
                if v.startswith("light") or v.endswith("-light"):
                    return "light"
                if v.startswith("dark") or v.endswith("-dark"):
                    return "dark"
    return None


def get_theme():
    try:
        return reported_theme(inspect_report()) or "unknown"
    except (OSError, ValueError, ImportError):
        return "unknown"


def wait_theme(want, seconds=15.0):
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        try:
            rep = inspect_report()
        except (OSError, ValueError, ImportError):
            rep = None
        got = reported_theme(rep)
        if got == want:
            return got
        if got is None:
            # the report carries no theme: the caller decides (set fails, get says unknown)
            return None
        time.sleep(0.2)
    return None


def key(chords):
    """Press keys with the tour's injector (sk-press through its daemon, like tools/pc3/screen-tour.sh)."""
    for chord in chords:
        r = subprocess.run([str(HERE / "sk-press"), chord], capture_output=True, text=True, timeout=15)
        if r.returncode != 0:
            fail("sk-press %s failed: %s" % (chord, (r.stderr or r.stdout).strip()))
        time.sleep(0.3)


def type_text(text):
    r = subprocess.run([str(HERE / "sk-press"), "--type", text], capture_output=True, text=True, timeout=30)
    if r.returncode != 0:
        fail("sk-press --type failed: %s" % (r.stderr or r.stdout).strip())


def launcher_opens(seconds=6.0):
    """Whether the launcher's band is up (the inspect report lists a sankasi-launcher band, like tour-state.py)."""
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        try:
            if any(b.get("namespace") == "sankasi-launcher" for b in inspect_report().get("bands", [])):
                return True
        except (OSError, ValueError, ImportError):
            pass
        time.sleep(0.1)
    return False


def close_launcher():
    key(("Escape",))
    until = time.monotonic() + 3
    while time.monotonic() < until:
        try:
            if not any(b.get("namespace") == "sankasi-launcher" for b in inspect_report().get("bands", [])):
                return True
        except (OSError, ValueError, ImportError):
            pass
        time.sleep(0.1)
    key(("Escape",))
    return True


def run_settings_theme(mode):
    """Settings is single-instance: `--theme` is handed to the running window, which makes the change there (apps/settings BL2708)."""
    env = dict(os.environ)
    env.setdefault("XDG_RUNTIME_DIR", "/run/user/%d" % os.getuid())
    r = subprocess.run([SETTINGS, "--theme", mode], capture_output=True, text=True, env=env, timeout=20)
    return r


def launcher_searches_settings(seconds=5.0):
    """Whether the open launcher lists Settings as its first result (the inspect report's bar tree carries a popup row
    naming it, like tour-state.py reads the launcher's tiles)."""
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        try:
            text = json.dumps(inspect_report()).lower()
            if SETTINGS in text:
                return True
        except (OSError, ValueError, ImportError):
            pass
        time.sleep(0.1)
    return False


def switch_through_launcher():
    """Super, type the search, Enter: the route a person takes. True when it ran without an error (the caller still checks
    the report for the theme)."""
    key(("Super",))
    if not launcher_opens():
        close_launcher()
        return False
    type_text("settings")
    launcher_searches_settings()
    key(("Return",))
    close_launcher()
    return True


def cmd_set(args):
    want = args.mode
    st = state_path()
    st.parent.mkdir(parents=True, exist_ok=True)
    if not st.exists():
        st.write_text(json.dumps({"original_config": read_config()}))
    else:
        saved = json.loads(st.read_text())
        if saved.get("original_config") is None:
            fail("the saved state at %s has no original_config; restore it by hand" % st)
    # through the session's launcher first (what a person does, and the only route for a session whose compositor it
    # does not own); the same change straight through the Settings binary when the launcher's route left the theme alone
    tried = []
    if switch_through_launcher():
        tried.append("launcher")
        if wait_theme(want, 4.0) == want:
            print(want)
            return
    r = run_settings_theme(want)
    tried.append("`sankasi-settings --theme %s` (exit %d)" % (want, r.returncode))
    got = wait_theme(want)
    if got != want:
        fail("the compositor still reports %s after switching to %s via %s" % (got, want, ", ".join(tried)))
    print(got)


def cmd_get(_args):
    print(get_theme())


def captures(d):
    """The tour's captures in DIR: *.png files only (a capture's .build.json sits beside it and is not a capture)."""
    return sorted(p for p in d.iterdir() if p.is_file() and p.name.endswith(".png"))


def prefix_files(directory, theme):
    """Rename every *.png in DIR to `<theme>-<name>.png` (already prefixed: left alone). Returns the new paths."""
    d = Path(directory)
    if not d.is_dir():
        fail("%s is not a directory" % d)
    out = []
    all_png = captures(d)
    unprefixed = [p for p in all_png if not p.name.startswith(PREFIXES)]
    taken_over = {p.with_name(theme + "-" + p.name) for p in unprefixed}  # the target each unprefixed capture renames onto
    for p in all_png:
        # a prefixed capture whose name an unprefixed one takes over is not listed: it is replaced below
        if p.name.startswith(PREFIXES) and p not in taken_over:
            out.append(p)
    for p in all_png:
        if p.name.startswith(PREFIXES) or p in out:  # already renamed onto (a stale target)
            continue
        target = p.with_name(theme + "-" + p.name)
        new_old = target.with_name(target.name + ".build.json")
        legacy = p.with_name(p.name + ".build.json")
        if target.exists() or target in out:
            # a leftover of a previous run under the same theme, or the tour wrote <theme>-<name> directly:
            # the fresh, unprefixed capture wins; the stale target never describes this one
            print("tour-theme: %s replaces the stale target with %s" % (target.name, p.name), file=sys.stderr)
            target.unlink()
            p.rename(target)
            if legacy.exists():
                legacy.rename(new_old)
            elif new_old.exists():
                new_old.unlink()
            out.append(target)
            continue
        if legacy.exists():
            legacy.rename(new_old)
        elif new_old.exists():
            new_old.unlink()
        p.rename(target)
        out.append(target)
    return out


def cmd_prefix(args):
    for p in prefix_files(args.dir, args.theme):
        print(p)


def cmd_check(args):
    d = Path(args.dir)
    bad = [p.name for p in sorted(captures(d)) if not p.name.startswith(PREFIXES)] if d.is_dir() else ["%s is not a directory" % d]
    if bad:
        fail("captures without a theme prefix: " + ", ".join(bad))
    print("ok: every capture in %s is prefixed light- or dark-" % d)


def cmd_restore(_args):
    st = state_path()
    try:
        saved = json.loads(st.read_text())
    except (OSError, ValueError):
        fail("no saved state at %s: nothing to restore" % st)
    original = saved.get("original_config")
    if original is None:
        fail("the saved state at %s has no original_config; restore it by hand" % st)
    write_config(json.loads(original))
    mode = (json.loads(original) or {}).get("theme_mode")
    if mode in THEMES:
        r = run_settings_theme(mode)
        got = wait_theme(mode)
        if got != mode:
            fail("desktop.json is restored but the compositor reports %s, not %s" % (got, mode))
    st.unlink(missing_ok=True)
    print("restored theme_mode=%s" % read_config().get("theme_mode"))


def main():
    p = argparse.ArgumentParser(description="BL9955: the Light/Dark helper of the screen tour")
    sub = p.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("set", help="switch the theme through the session's launcher")
    s.add_argument("mode", choices=THEMES)
    sub.add_parser("get", help="print the theme the compositor reports")
    pfx = sub.add_parser("prefix", help="rename the captures of DIR with a theme prefix")
    pfx.add_argument("theme", choices=THEMES)
    pfx.add_argument("dir")
    chk = sub.add_parser("check", help="every capture of DIR carries a theme prefix")
    chk.add_argument("dir")
    sub.add_parser("restore", help="restore the theme saved by the last set")
    args = p.parse_args()
    {"set": cmd_set, "get": cmd_get, "prefix": cmd_prefix, "check": cmd_check, "restore": cmd_restore}[args.cmd](args)


if __name__ == "__main__":
    main()