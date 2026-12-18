#!/usr/bin/env python3
"""BL4968 (loop13/tour-motion-captures): motion helper for the PC3 screen tour.

The tour's motion captures need screen states the plain tour steps cannot reach:

  * a detailed wallpaper (broad bright shapes + fine 4 px detail) under a
    floating window, so parallax and shimmer are visible in the capture;
  * a wallpaper *change*, so the fade BL4798/WP2 runs and a mid-transition
    frame can be grabbed (the fade is 220 ms, so the tour grabs right after
    the change is observed and again once it has settled);
  * the reduced-motion state (desktop.json reduce_motion), where the same
    change swaps or cross-fades instead of the full fade.

One state file (tour-motion-state.json, next to the tour's captures by
default) holds the original desktop.json bytes and the generated wallpaper
identifiers, so `end` restores exactly what was there before, verified
against the compositor's inspect report like bl1227-scenes.py does.

Subcommands:
  begin      install the detailed wallpaper set (A) and record the original state
  swap       switch to wallpaper B and wait until it is observed (a new fade starts)
  reduce on|off   set reduce_motion in desktop.json (top-level and theme),
                  poke the compositor and wait for the report to reflect it
  settled    wait until no wallpaper fade is in progress (a plain, stable state)
  end        restore the original desktop.json and remove the generated files
  check-clean  BL9997: exit 1 when desktop.json's wallpaper_per_output still
               points at a generated bl*-motion-* wallpaper, else exit 0

BL9997: a run killed by `timeout` (SIGTERM) or by any failure used to leave
wallpaper_per_output {"HDMI-A-1": "bl4968-motion-…"} in desktop.json forever —
PC3's captures showed the generated checkerboard from 10 Dec until the
coordinator cleared it by hand on 16 Dec. Every step that changes desktop.json
now arms a restore guard: at exit (atexit), on SIGTERM/SIGINT, and on any
uncaught failure the ORIGINAL desktop.json bytes (wallpaper_per_output
included) are written back and the generated wallpapers are removed. begin also
refuses to run on a desktop.json that still carries a generated wallpaper, so
a contaminated config can never be recorded as the "original".

Every step verifies against the inspect report (wallpaper path stem, and the
fade record when the report carries one) and fails loudly with a non-zero
exit: a tour capture taken from the wrong screen is worse than a failed run.
"""
import argparse
import atexit
import json
import os
import signal
import subprocess
import sys
import time
import uuid
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

try:
    from runtime_dir import compositor_sock
except ImportError as e:  # BL4627: a broken deployment must be loud
    sys.stderr.write("tour-motion: broken deployment: %s\n" % e)
    sys.exit(2)


WALLPAPER_FADE_MS = 220  # compositor/src/shell/mod.rs WALLPAPER_FADE_TOKEN


def fail(msg):
    sys.stderr.write("tour-motion: FAIL: %s\n" % msg)
    sys.exit(1)


def report(path=None):
    path = path or compositor_sock()
    s = socket_connect(path)
    data = b""
    while True:
        chunk = s.recv(65536)
        if not chunk:
            break
        data += chunk
    return json.loads(data)


def socket_connect(path):
    import socket
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(path)
    return s


def config_path():
    return Path(os.environ.get("TOUR_MOTION_CONFIG",
                os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config"))) / "sankasi" / "desktop.json"


def read_config(path):
    try:
        return json.loads(path.read_bytes() or b"{}")
    except Exception as e:
        fail("desktop.json at %s is unreadable: %s" % (path, e))


def is_motion_wallpaper(value):
    """BL9997: a wallpaper id this helper (or a sibling motion row) generated:
    `bl*-motion-*`, e.g. bl4968-motion-<hex>-<seed>."""
    s = str(value or "")
    return s.startswith("bl") and "-motion-" in s


def contaminated_per_output(cfg):
    """BL9997: the (output, wallpaper) pairs of `wallpaper_per_output` that point
    at a generated bl*-motion-* wallpaper."""
    per = cfg.get("wallpaper_per_output")
    if not isinstance(per, dict):
        return []
    return [(name, value) for name, value in per.items() if is_motion_wallpaper(value)]


# --------------------------------------------------------------------------
# BL9997: the restore guard. Armed by every command that writes desktop.json
# (begin/swap/swap-to/end); on atexit, SIGTERM, SIGINT or an uncaught failure
# it writes the ORIGINAL bytes back and removes the generated wallpapers, so a
# killed run (screen-tour.sh wraps every call in `timeout 30`, whose SIGTERM
# is exactly how the test machine kept the checkerboard from 10 Dec) never leaks a
# wallpaper_per_output entry.
# --------------------------------------------------------------------------
_GUARD = {"armed": False, "done": False, "cfg_path": None, "original": None,
          "existed": True, "paths": [], "keep_state": False}


def _guard_fire():
    if _GUARD["armed"] and not _GUARD["done"]:
        _restore_now()


def _restore_now():
    g = _GUARD
    g["done"] = True
    try:
        if g["existed"]:
            write_config(g["cfg_path"], g["original"])
        else:
            g["cfg_path"].unlink(missing_ok=True)
    except OSError as e:
        sys.stderr.write("tour-motion: FAIL: could not restore %s: %s\n" % (g["cfg_path"], e))
    for p in g["paths"]:
        try:
            Path(p).unlink(missing_ok=True)
        except OSError:
            pass
    if not g["keep_state"]:
        try:
            state_path().unlink(missing_ok=True)
        except OSError:
            pass


def _guard_signal(signum, frame):
    _guard_fire()
    sys.exit(128 + signum)


def arm_guard_from_state(state):
    """Arm the guard from a recorded motion state (swap/swap-to/end), or from
    the values begin captured before it wrote anything."""
    original_text = state.get("original_config") or ""
    existed = bool(state.get("config_existed", bool(original_text.strip())))
    _GUARD.update({
        "armed": True, "done": False,
        "cfg_path": Path(state["config_path"]),
        "original": json.loads(original_text) if original_text.strip() else {},
        "existed": existed,
        "paths": [p for _, p in state.get("wallpapers", [])],
        "keep_state": False,
    })
    for sig in (signal.SIGTERM, signal.SIGINT):
        try:
            signal.signal(sig, _guard_signal)
        except ValueError:
            pass  # not the main thread; atexit still covers the normal exits


def disarm_guard():
    _GUARD["armed"] = False


atexit.register(_guard_fire)


def write_config(path, value):
    # atomic replace (bright-glass-check.py's pattern): a torn desktop.json
    # would leave the compositor on the previous wallpaper with no way back
    tmp = path.with_suffix(".json.bl4968-tmp")
    tmp.write_text(json.dumps(value))
    os.replace(tmp, path)
    fd = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def poke_compositor():
    """SIGUSR1: the compositor re-reads the config and invalidates the wallpaper
    cache (WP2); it also polls desktop.json's mtime every 250 ms, so the poke is
    a speed-up, not the only path."""
    rows = subprocess.run(["ps", "-u", str(os.getuid()), "-o", "pid=,comm="],
                          capture_output=True, text=True).stdout
    for line in rows.splitlines():
        pid, _, comm = line.strip().partition(" ")
        if comm.strip() == "sankasi-compositor":
            try:
                os.kill(int(pid), signal.SIGUSR1)
            except OSError:
                pass


def wallpaper_reported(rep, identifier):
    return Path(str((rep.get("wallpaper") or {}).get("path", ""))).stem == identifier


def wait_wallpaper(identifier, seconds=20):
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        try:
            if wallpaper_reported(report(), identifier):
                return
        except Exception:
            pass
        time.sleep(0.1)
    fail("wallpaper %s was not observed in the inspect report" % identifier)


def wait_restored(identifier, seconds=10):
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        try:
            if not wallpaper_reported(report(), identifier):
                return
        except Exception:
            pass
        time.sleep(0.1)
    fail("wallpaper %s is still shown after restore" % identifier)


def detailed_wallpaper(size, seed):
    """Broad bright shapes with fine detail, like bl1227's showcase wallpaper:
    parallax and shimmer need both, and a mid-fade frame needs a second
    picture visibly different from the first (seed flips the palette)."""
    palette_a = [(232, 238, 244), (80, 160, 228), (238, 176, 128)]
    palette_b = [(244, 240, 232), (228, 120, 96), (96, 168, 144)]
    palette = palette_b if seed else palette_a
    return RawImage(size, palette, seed)


class RawImage:
    """BL9027: the wallpaper as raw rows, written to PNG with the standard library only. It used `PIL.Image`; PC4 (the owner's laptop, where nothing
    is installed for the tour) has no python3-pil, so `tour-motion.py begin` failed and steps 36, 37 and 38 were never captured."""

    def __init__(self, size, palette, seed):
        self.size, self.palette, self.seed = size, palette, seed

    def rows(self):
        w, h = self.size
        for y in range(h):
            row = bytearray()
            for x0 in range(0, w, 4):
                base = self.palette[(x0 // 160 + y // 180 + (self.seed and 1)) % len(self.palette)]
                detail = 8 if (x0 // 4 + y // 4) % 2 else 0
                row += bytes(min(255, c + detail) for c in base) * min(4, w - x0)
            yield bytes(row)

    def save(self, fileobj, format="PNG"):
        import struct
        import zlib
        w, h = self.size

        def chunk(kind, data):
            body = kind + data
            return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

        raw = b"".join(b"\x00" + r for r in self.rows())
        fileobj.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                      + chunk(b"IDAT", zlib.compress(raw, 1)) + chunk(b"IEND", b""))


def install_wallpapers(state, report_obj):
    data_dir = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local/share")) / "backgrounds"
    data_dir.mkdir(parents=True, exist_ok=True)
    size = (int(report_obj["output"]["physical_w"]), int(report_obj["output"]["physical_h"]))
    paths = []
    for seed in (0, 1):
        identifier = "bl4968-motion-%s-%d" % (uuid.uuid4().hex, seed)
        path = data_dir / (identifier + ".png")
        with path.open("xb") as f:
            detailed_wallpaper(size, seed).save(f, format="PNG")
        paths.append((identifier, str(path)))
    state["wallpapers"] = paths


def apply_wallpaper(cfg, state, index):
    identifier, _ = state["wallpapers"][index]
    cfg["wallpaper"] = identifier  # the resolver maps a registered id to its file
    cfg["wallpaper_slideshow_minutes"] = 0
    per_output = cfg.setdefault("wallpaper_per_output", {})
    for name in state.get("outputs", []):
        per_output[name] = identifier


def outputs_of(report_obj):
    return [o.get("name") for o in report_obj.get("outputs", []) if o.get("name")]


def reduce_state(cfg, on):
    # both places the compositor reads it: the top-level flag (BL1006) and the
    # theme's motion token (compositor/src/theme.rs reduce_motion)
    cfg["reduce_motion"] = bool(on)
    if isinstance(cfg.get("theme"), dict):
        cfg["theme"]["reduce_motion"] = bool(on)


def state_path():
    return Path(os.environ.get("TOUR_MOTION_STATE", Path.home() / "tour" / "tour-motion-state.json"))


def load_state():
    p = state_path()
    try:
        return json.loads(p.read_text())
    except Exception:
        fail("no motion state at %s (run `tour-motion.py begin` first)" % p)


def save_state(state):
    p = state_path()
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(json.dumps(state))


def check_clean(cfg_path):
    """BL9997: exit 1 (loud) when desktop.json still carries a generated
    bl*-motion-* wallpaper in wallpaper_per_output; the tour's preflight and
    begin both call this, because PC3 kept one such entry from 10 Dec."""
    try:
        raw = cfg_path.read_bytes()
    except FileNotFoundError:
        return {}  # no desktop.json yet: nothing to contaminate
    try:
        cfg = json.loads(raw or b"{}")
    except Exception as e:
        fail("desktop.json at %s is unreadable: %s" % (cfg_path, e))
    offenders = contaminated_per_output(cfg)
    if offenders:
        fail("desktop.json wallpaper_per_output still points at a generated "
             "motion wallpaper (%s); restore it before running the tour "
             "(tour-motion.py end, or delete the wallpaper_per_output entry)"
             % ", ".join("%s=%s" % (n, v) for n, v in offenders))
    return cfg


def cmd_check_clean(args):
    check_clean(config_path())
    print("clean")


def cmd_begin(args):
    cfg_path = config_path()
    # BL9997: refuse a desktop.json that a killed run left contaminated, so the
    # contaminated bytes can never be recorded as the "original" state.
    cfg = check_clean(cfg_path)
    existed = cfg_path.exists()
    original = cfg_path.read_bytes().decode("utf-8", "replace") if existed else ""
    rep = report()
    state = {
        "config_path": str(cfg_path),
        "original_config": original,
        "config_existed": existed,
        "outputs": outputs_of(rep),
    }
    install_wallpapers(state, rep)
    # arm BEFORE the config write: a failure or a SIGTERM from here on must put
    # the original desktop.json (wallpaper_per_output included) back
    arm_guard_from_state(state)
    apply_wallpaper(cfg, state, 0)
    write_config(cfg_path, cfg)
    poke_compositor()
    wait_wallpaper(state["wallpapers"][0][0])
    save_state(state)
    disarm_guard()
    print(state["wallpapers"][0][0])


def cmd_swap(args):
    state = load_state()
    arm_guard_from_state(state)  # BL9997: a killed swap must not leak wallpaper B
    cfg_path = Path(state["config_path"])
    cfg = read_config(cfg_path)
    apply_wallpaper(cfg, state, 1)
    write_config(cfg_path, cfg)
    poke_compositor()
    # the fade starts the moment the compositor re-reads the config (<= 250 ms
    # poll + this poke); the tour grabs its mid-transition frame immediately
    # after this returns.
    wait_wallpaper(state["wallpapers"][1][0])
    disarm_guard()
    print(state["wallpapers"][1][0])


def cmd_swap_to(args):
    """BL5149 (loop50/motion-mid-duplicate): swap to a specific wallpaper index
    (0 = A, 1 = B). The plain `swap` always goes to B, which is a no-op when B
    is already displayed — producing a byte-identical capture. This command lets
    the tour swap back to A under reduce_motion so the reduced capture shows a
    visually distinct wallpaper from the settled (B) capture."""
    state = load_state()
    idx = int(args.index)
    if idx < 0 or idx >= len(state.get("wallpapers", [])):
        fail("swap-to index %d out of range (have %d wallpapers)" % (idx, len(state.get("wallpapers", []))))
    arm_guard_from_state(state)  # BL9997
    cfg_path = Path(state["config_path"])
    cfg = read_config(cfg_path)
    apply_wallpaper(cfg, state, idx)
    write_config(cfg_path, cfg)
    poke_compositor()
    wait_wallpaper(state["wallpapers"][idx][0])
    disarm_guard()
    print(state["wallpapers"][idx][0])


def cmd_reduce(args):
    # BL5589: `reduce` also works without a `begin` (step 42 turns reduce_motion on for its own capture, after step 38 has ended its state)
    try:
        cfg_path = Path(load_state()["config_path"])
    except SystemExit:
        cfg_path = Path(config_path())
        if not cfg_path.exists():
            cfg_path.parent.mkdir(parents=True, exist_ok=True)
            cfg_path.write_text("{}")
    cfg = read_config(cfg_path)
    on = args.mode == "on"
    reduce_state(cfg, on)
    write_config(cfg_path, cfg)
    poke_compositor()
    # the report may not carry a reduced-motion record; the config write itself
    # is verified by re-reading it, and the tour's own captures prove the look
    time.sleep(0.5)
    got = read_config(cfg_path)
    if bool(got.get("reduce_motion")) is not on:
        fail("reduce_motion=%s did not stick in %s" % (on, cfg_path))
    print("reduce_motion=%s" % on)


def cmd_settled(args):
    # wait out any fade in progress so the next capture is a stable state
    time.sleep(WALLPAPER_FADE_MS / 1000.0 + 0.4)
    rep = report()
    if isinstance(rep.get("wallpaper_fade"), dict) and rep["wallpaper_fade"].get("active"):
        fail("a wallpaper fade is still in progress")
    print("settled")


def cmd_end(args):
    state = load_state()
    # BL9997: end arms the same guard, so even a SIGTERM landing inside end
    # (screen-tour.sh's `timeout 30`) still restores the original bytes,
    # wallpaper_per_output included, and removes the generated files.
    arm_guard_from_state(state)
    cfg_path = Path(state["config_path"])
    identifiers = {i for i, _ in state.get("wallpapers", [])}
    write_config(cfg_path, json.loads(state["original_config"]) if state["original_config"].strip() else {})
    poke_compositor()
    for identifier in identifiers:
        wait_restored(identifier)
    _restore_now()  # original bytes back, generated wallpapers and state file gone
    disarm_guard()
    print("restored")


def main():
    p = argparse.ArgumentParser(description="BL4968 motion helper for the screen tour")
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("begin", help="install the detailed wallpapers, record the original state")
    sub.add_parser("swap", help="switch to the second wallpaper (starts a fade)")
    swap_to = sub.add_parser("swap-to", help="BL5149: switch to a specific wallpaper index (0=A, 1=B)")
    swap_to.add_argument("index", help="wallpaper index to switch to")
    red = sub.add_parser("reduce", help="set reduce_motion on or off")
    red.add_argument("mode", choices=("on", "off"))
    sub.add_parser("settled", help="wait until no fade is in progress")
    sub.add_parser("end", help="restore the original desktop.json and clean up")
    sub.add_parser("check-clean", help="BL9997: fail if desktop.json still points wallpaper_per_output at a generated motion wallpaper")
    args = p.parse_args()
    {"begin": cmd_begin, "swap": cmd_swap, "swap-to": cmd_swap_to,
     "reduce": cmd_reduce, "settled": cmd_settled, "end": cmd_end,
     "check-clean": cmd_check_clean}[args.cmd](args)


if __name__ == "__main__":
    main()
