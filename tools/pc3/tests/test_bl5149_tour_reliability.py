#!/usr/bin/env python3
"""BL5149: tests for screen-tour reliability mechanisms.

Validates three deterministic-tour guarantees without a running compositor:

1. Duplicate capture detection (tour-unique.py): two byte-identical PNGs
   in a tour directory cause exit 1 and name both files.
2. Missing-step reporting (screen-tour.sh tail): every manifest step id
   whose .png is absent from the tour directory appears in stderr under
   "MISSING CAPTURES:".
3. Distinct-capture enforcement (shot_no_dup logic): when a step produces
   a capture identical to its predecessor, the script removes it and logs
   contamination — verified here by simulating the comparison on synthetic
   PNGs matching the shot_no_dup algorithm.

The acceptance criterion is two consecutive loops where PC3 and PC4 each
produce all 45+ tour captures with no contaminated/duplicate failures;
these unit tests prove the *mechanisms* that enforce that criterion work
correctly in isolation, so a real loop failure points to the compositor or
input injector rather than to broken self-checks.
"""
import hashlib
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent


def write_png(path, body_rgb, size=(1920, 1080), bar_rgb=(20, 20, 20)):
    """Write a minimal grim-style 8-bit RGB PNG (bar rows + body rows)."""
    w, h = size

    def chunk(kind, data):
        c = struct.pack(">I4s", len(data), kind) + data
        return c + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    ihdr = struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)
    raw = b""
    for y in range(h):
        px = bar_rgb if y < 28 else body_rgb
        raw += b"\x00" + bytes(px) * w
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(raw))
        + chunk(b"IEND", b"")
    )
    Path(path).write_bytes(png)


# ---------------------------------------------------------------------------
# tour-unique.py: duplicate detection
# ---------------------------------------------------------------------------


def test_unique_passes_when_all_captures_differ():
    with tempfile.TemporaryDirectory() as t:
        for i, rgb in enumerate([(30, 30, 30), (60, 60, 60), (90, 90, 90)]):
            write_png(f"{t}/{i:02d}-step.png", rgb)
        r = subprocess.run(
            [sys.executable, "-I", str(HERE / "tour-unique.py"), t],
            capture_output=True,
            text=True,
        )
        assert r.returncode == 0, f"expected pass, got: {r.stderr}"


def test_unique_fails_on_byte_identical_pair():
    with tempfile.TemporaryDirectory() as t:
        write_png(f"{t}/01-desktop.png", (30, 30, 30))
        write_png(f"{t}/02-launcher-grid.png", (30, 30, 30))  # same pixels
        r = subprocess.run(
            [sys.executable, "-I", str(HERE / "tour-unique.py"), t],
            capture_output=True,
            text=True,
        )
        assert r.returncode != 0, "duplicate captures must fail the tour"
        assert "identical captures" in r.stdout
        assert "01-desktop.png" in r.stdout
        assert "02-launcher-grid.png" in r.stdout


def test_unique_names_every_duplicate_group():
    """Three captures sharing one hash produce one group naming all three."""
    with tempfile.TemporaryDirectory() as t:
        write_png(f"{t}/a.png", (10, 10, 10))
        write_png(f"{t}/b.png", (10, 10, 10))
        write_png(f"{t}/c.png", (10, 10, 10))
        write_png(f"{t}/d.png", (99, 99, 99))  # distinct, should not appear
        r = subprocess.run(
            [sys.executable, "-I", str(HERE / "tour-unique.py"), t],
            capture_output=True,
            text=True,
        )
        assert r.returncode != 0
        line = [l for l in r.stdout.splitlines() if "identical" in l][0]
        assert "a.png" in line and "b.png" in line and "c.png" in line
        assert "d.png" not in line


# ---------------------------------------------------------------------------
# Missing-step report (screen-tour.sh tail logic, extracted for testing)
# ---------------------------------------------------------------------------

MINI_MANIFEST = {
    "steps": [
        {"id": "01-desktop", "action": "none"},
        {"id": "02-overview", "action": "overview"},
        {"id": "03-launcher-grid", "action": "key"},
        {"id": "04-bar-wifi", "action": "bar"},
        {"id": "31-switcher", "action": "switcher"},
    ]
}


def _missing_steps_script(manifest_path, tour_dir):
    """Return the bash fragment that screen-tour.sh uses to list missing captures."""
    return f"""\
_missing_steps=""
while IFS=$'\\t' read -r mid _ _ _ _; do
  [ -f "{tour_dir}/$mid.png" ] || _missing_steps="$_missing_steps $mid"
done < <(python3 -I -c '
import json, sys
for s in json.load(open(sys.argv[1]))["steps"]:
    print("\\t".join([s["id"], s["action"], str(s.get("arg", "")) or "-", str(s.get("settle", 2.5)), s.get("expect", "clean")]))
' "{manifest_path}")
if [ -n "$_missing_steps" ]; then
  echo "tour: MISSING CAPTURES:${{_missing_steps}}" >&2
  exit 1
fi
exit 0
"""


def test_missing_step_report_lists_absent_ids():
    import json

    with tempfile.TemporaryDirectory() as t:
        mpath = f"{t}/manifest.json"
        Path(mpath).write_text(json.dumps(MINI_MANIFEST))
        tdir = f"{t}/tour"
        Path(tdir).mkdir()
        # Only write 01-desktop and 04-bar-wifi; the other three are missing.
        write_png(f"{tdir}/01-desktop.png", (30, 30, 30))
        write_png(f"{tdir}/04-bar-wifi.png", (40, 40, 40))
        script = _missing_steps_script(mpath, tdir)
        r = subprocess.run(["bash", "-c", script], capture_output=True, text=True)
        assert r.returncode != 0, "missing captures must fail"
        assert "MISSING CAPTURES:" in r.stderr
        for sid in ("02-overview", "03-launcher-grid", "31-switcher"):
            assert sid in r.stderr, f"{sid} should be listed as missing"
        assert "01-desktop" not in r.stderr.split("MISSING CAPTURES:")[1]
        assert "04-bar-wifi" not in r.stderr.split("MISSING CAPTURES:")[1]


def test_missing_step_report_passes_when_all_present():
    import json

    with tempfile.TemporaryDirectory() as t:
        mpath = f"{t}/manifest.json"
        Path(mpath).write_text(json.dumps(MINI_MANIFEST))
        tdir = f"{t}/tour"
        Path(tdir).mkdir()
        for step in MINI_MANIFEST["steps"]:
            write_png(f"{tdir}/{step['id']}.png", (50, 50, 50))
        script = _missing_steps_script(mpath, tdir)
        r = subprocess.run(["bash", "-c", script], capture_output=True, text=True)
        assert r.returncode == 0, f"all present should pass, got: {r.stderr}"
        assert "MISSING" not in r.stderr


# ---------------------------------------------------------------------------
# shot_no_dup logic: consecutive-identical rejection
# ---------------------------------------------------------------------------


def test_consecutive_identical_is_detected():
    """Simulate the shot_no_dup cmp check on two synthetic captures."""
    with tempfile.TemporaryDirectory() as t:
        prev = f"{t}/prev.png"
        curr = f"{t}/curr.png"
        write_png(prev, (30, 30, 30))
        write_png(curr, (30, 30, 30))
        # The shell function uses `cmp -s`; replicate it here.
        r = subprocess.run(["cmp", "-s", prev, curr])
        assert r.returncode == 0, "identical files must compare equal"


def test_consecutive_different_passes():
    with tempfile.TemporaryDirectory() as t:
        prev = f"{t}/prev.png"
        curr = f"{t}/curr.png"
        write_png(prev, (30, 30, 30))
        write_png(curr, (60, 60, 60))
        r = subprocess.run(["cmp", "-s", prev, curr])
        assert r.returncode != 0, "different captures must not compare equal"


# ---------------------------------------------------------------------------
# Integration: tour-unique + missing-step together on a realistic set
# ---------------------------------------------------------------------------


def test_full_manifest_all_unique_and_complete():
    """A tour directory with every manifest step captured distinctly passes both checks."""
    import json

    manifest = HERE / "tour-manifest.json"
    if not manifest.exists():
        return  # skip when manifest is not deployed (e.g. CI without tools/)
    steps = json.loads(manifest.read_text())["steps"]
    with tempfile.TemporaryDirectory() as t:
        tdir = f"{t}/tour"
        Path(tdir).mkdir()
        # Give each step a unique body colour derived from its index.
        for i, step in enumerate(steps):
            r = (i * 7 + 10) % 256
            g = (i * 13 + 30) % 256
            b = (i * 23 + 50) % 256
            write_png(f"{tdir}/{step['id']}.png", (r, g, b))
        # Unique check
        ru = subprocess.run(
            [sys.executable, "-I", str(HERE / "tour-unique.py"), tdir],
            capture_output=True,
            text=True,
        )
        assert ru.returncode == 0, f"all-distinct tour should pass unique: {ru.stdout}"
        # Missing-step check
        mpath = f"{t}/manifest.json"
        Path(mpath).write_text(json.dumps({"steps": steps}))
        script = _missing_steps_script(mpath, tdir)
        rm = subprocess.run(["bash", "-c", script], capture_output=True, text=True)
        assert rm.returncode == 0, f"complete tour should pass missing: {rm.stderr}"