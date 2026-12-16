#!/usr/bin/env python3
"""BL4627: unit tests for tour_shell_proof.py with synthetic captures."""
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from tour_shell_proof import SHELL_STEPS, body_below_bar, read_png, same


def write_grab(path, body_rgb, size=(1920, 1080), bar_rgb=(20, 20, 20)):
    """Write a minimal 8-bit RGB PNG grim-style: bar rows then body rows."""
    import struct
    import zlib
    w, h = size
    def chunk(kind, data):
        c = struct.pack(">I4s", len(data), kind) + data
        return c + struct.pack(">I", zlib.crc32(kind + data) & 0xffffffff)
    ihdr = struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)
    raw = b""
    for y in range(h):
        px = bar_rgb if y < 28 else body_rgb
        raw += b"\x00" + bytes(px) * w
    png = (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr)
           + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))
    Path(path).write_bytes(png)


def test_same_bodies_match():
    with tempfile.TemporaryDirectory() as t:
        write_grab(t + "/a.png", (30, 30, 30))
        write_grab(t + "/b.png", (30, 30, 30))
        assert same(body_below_bar(read_png(t + "/a.png")), body_below_bar(read_png(t + "/b.png")))


def test_different_bodies_do_not_match():
    with tempfile.TemporaryDirectory() as t:
        write_grab(t + "/a.png", (30, 30, 30))
        write_grab(t + "/b.png", (90, 60, 40))
        assert not same(body_below_bar(read_png(t + "/a.png")), body_below_bar(read_png(t + "/b.png")))


def test_missing_capture_fails_the_check():
    with tempfile.TemporaryDirectory() as t:
        write_grab(t + "/01-01-desktop.png", (30, 30, 30))
        r = subprocess.run([sys.executable, "-I", str(Path(__file__).resolve().parent.parent / "tour_shell_proof.py"), t], capture_output=True, text=True)
        assert r.returncode != 0
        assert "MISSING capture for 02-launcher-search" in r.stderr


def test_bare_desktop_capture_fails_the_check():
    with tempfile.TemporaryDirectory() as t:
        write_grab(t + "/01-01-desktop.png", (30, 30, 30))
        write_grab(t + "/04-03-launcher-grid.png", (30, 30, 30))
        write_grab(t + "/08-04-bar-notifications.png", (30, 30, 30))
        r = subprocess.run([sys.executable, "-I", str(Path(__file__).resolve().parent.parent / "tour_shell_proof.py"), t], capture_output=True, text=True)
        assert r.returncode != 0
        assert "BARE DESKTOP" in r.stderr


def test_open_surfaces_pass_the_check():
    with tempfile.TemporaryDirectory() as t:
        write_grab(t + "/01-01-desktop.png", (30, 30, 30))
        # every SHELL_STEPS id, each a distinct body colour so none reads as the bare desktop
        cols = [(70, 60, 90), (10, 80, 20), (120, 40, 10), (200, 30, 30), (30, 200, 30),
                (30, 30, 200), (200, 200, 30), (30, 200, 200), (200, 30, 200), (100, 100, 30),
                (100, 30, 100), (30, 100, 100), (150, 150, 60), (60, 150, 150),
                (150, 60, 150), (90, 90, 90), (45, 45, 45)]
        for i, key in enumerate(SHELL_STEPS):
            write_grab(t + "/%02d-%s.png" % (i + 2, key), cols[i % len(cols)])
        # the distinct-state pair: 20-settings-focus-ring must differ from 20-settings-display
        write_grab(t + "/21-20-settings-display.png", (5, 5, 5))
        r = subprocess.run([sys.executable, "-I", str(Path(__file__).resolve().parent.parent / "tour_shell_proof.py"), t], capture_output=True, text=True)
        assert r.returncode == 0, r.stderr
        assert "ok" in r.stdout
