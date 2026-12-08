"""BL740: the TB1 bar-only-shell check's python logic is importable and its
verdicts are asserted here against real-shaped inspect reports, layouts and
screenshots — the shipped decision path, not a fake one-off.

The verdicts tb1_bar_only_check.check() must produce:
  PASS  one TopBar band at y=0, output-wide, 28 logical (or 28 x scale physical)
        high; no Dock/panel/taskbar/desktop-icons band or desktop surface; no
        short band glued to the bottom edge; the bar layout has the app grid,
        app menu, app icon, title and the BL4245 right cluster in order and
        inside the bar; the screenshot is a real PNG of the whole output.
  FAIL  for each of those conditions broken, and the messages name them.
"""
import importlib.util
import struct
import tempfile
import unittest
from pathlib import Path

PC3 = Path(__file__).parents[1]
spec = importlib.util.spec_from_file_location("tb1_bar_only_check", PC3 / "tb1_bar_only_check.py")
tb1 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tb1)


def make_png(w=1920, h=1080, fill=(30, 60, 90, 255)):
    """A minimal real PNG (IHDR + one IDAT of a solid image) of the given size."""
    import zlib
    # Uncompressible rows: a solid image zlib-compresses far below the
    # 20000-byte floor the shipped check asks of a real full-output grab.
    import os
    raw = b"".join(b"\x00" + os.urandom(3 * w) for _ in range(h))
    def chunk(tag, data):
        c = tag + data
        return struct.pack(">I", len(data)) + c + struct.pack(">I", zlib.crc32(c) & 0xFFFFFFFF)
    ihdr = struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(raw))
            + chunk(b"IEND", b""))


def report(scale=1.0, ow=1920, oh=1080, extra_bands=()):
    """A real-shaped inspect report: the output record and one TopBar band."""
    bands = [{"kind": "TopBar", "namespace": "sankasi-top-bar", "bounds": {"x": 0, "y": 0, "w": ow, "h": 28}}]
    bands.extend(extra_bands)
    return {"outputs": [{"scale": scale, "logical_w": ow, "logical_h": oh}], "bands": bands,
            "surfaces": {"desktop_plane": {"desktop_surfaces": 0}}}


def layout():
    """The bar layout in the shipped order (right cluster written right-to-left)."""
    items = [("appgrid", 8.0, 40.0), ("appmenu", 60.0, 90.0), ("appicon", 170.0, 40.0),
             ("title", 230.0, 200.0), ("datetime", 1850.0, 60.0), ("user", 1780.0, 40.0),
             ("power", 1720.0, 40.0), ("volume", 1660.0, 40.0), ("controlcenter", 1600.0, 40.0)]
    return [{"kind": k, "x": x, "w": w} for k, x, w in items]


class Tb1Verdict(unittest.TestCase):
    def setUp(self):
        self.png = tempfile.NamedTemporaryFile(suffix=".png", delete=False)
        self.png.write(make_png())
        self.png.close()

    def tearDown(self):
        Path(self.png.name).unlink()

    def verdict(self, rep=None, items=None, shot=None):
        return tb1.check(rep if rep is not None else report(), items if items is not None else layout(),
                         shot or self.png.name)

    def test_passes_on_a_real_shaped_report(self):
        v = self.verdict()
        self.assertTrue(v.startswith("PASS"), v)
        self.assertIn("TopBar band at y=0", v)
        self.assertIn("no dock, panel or desktop-icons surface", v)

    def test_accepts_28_x_scale_physical_height(self):
        rep = report(scale=2.0, ow=3840, oh=2160)
        rep["bands"][0]["bounds"]["h"] = 56
        wide = tempfile.NamedTemporaryFile(suffix=".png", delete=False)
        wide.write(make_png(3840, 2160))
        wide.close()
        self.assertTrue(self.verdict(rep=rep, shot=wide.name).startswith("PASS"), self.verdict(rep=rep, shot=wide.name))
        Path(wide.name).unlink()

    def test_fails_on_two_topbar_bands(self):
        dup = report(extra_bands=[{"kind": "TopBar", "namespace": "sankasi-top-bar", "bounds": {"x": 0, "y": 0, "w": 1920, "h": 28}}])
        v = self.verdict(rep=dup)
        self.assertTrue(v.startswith("FAIL"))
        self.assertIn("exactly one TopBar band, found 2", v)

    def test_fails_on_a_dock_band_and_on_a_bottom_dock_band(self):
        v = self.verdict(rep=report(extra_bands=[{"kind": "Dock", "namespace": "sankasi-dock", "bounds": {"x": 0, "y": 1000, "w": 1920, "h": 80}}]))
        self.assertIn("a Dock band exists", v)
        by_position = report(extra_bands=[{"kind": "Custom", "namespace": "innocent-name", "bounds": {"x": 0, "y": 950, "w": 1920, "h": 130}}])
        v2 = self.verdict(rep=by_position)
        self.assertIn("a short band sits on the bottom edge", v2)

    def test_fails_on_a_panel_named_band_and_on_desktop_icons(self):
        v = self.verdict(rep=report(extra_bands=[{"kind": "Custom", "namespace": "taskbar-panel-thing", "bounds": {"x": 0, "y": 40, "w": 100, "h": 20}}]))
        self.assertIn("named like a dock/panel", v)
        rep = report()
        rep["surfaces"]["desktop_plane"]["desktop_surfaces"] = 2
        self.assertIn("desktop-icons surface", self.verdict(rep=rep))

    def test_fails_on_bar_height_that_is_neither_reading(self):
        rep = report()
        rep["bands"][0]["bounds"]["h"] = 31
        self.assertIn("bar height 31", self.verdict(rep=rep))

    def test_fails_on_missing_or_out_of_order_bar_elements(self):
        items = [i for i in layout() if i["kind"] != "appmenu"]
        self.assertIn("the bar is missing: appmenu", self.verdict(items=items))
        # the check sorts by x, so the order is broken by moving x, not the list slot
        moved = layout()
        moved[0]["x"] = 100.0  # appgrid no longer the leftmost
        self.assertIn("the app grid is not the leftmost", self.verdict(items=moved))
        # the BL4245 right cluster must also read left-to-right
        swapped = layout()
        swapped[7]["x"], swapped[4]["x"] = swapped[4]["x"], swapped[7]["x"]  # power left of datetime
        self.assertIn("title/right cluster out of order", self.verdict(items=swapped))

    def test_fails_on_a_bar_element_outside_the_output(self):
        items = layout()
        items[4]["x"] = 1930.0  # datetime pushed past the output's right edge (its order stays sorted, so the outside check is what fires)
        self.assertIn("lies outside the bar", self.verdict(items=items))

    def test_fails_on_a_not_real_or_wrong_sized_screenshot(self):
        bad = tempfile.NamedTemporaryFile(suffix=".png", delete=False)
        bad.write(b"\x89PNG\r\n\x1a\nnot a real png body")
        bad.close()
        v = self.verdict(shot=bad.name)
        self.assertIn("not a real PNG", v)
        Path(bad.name).unlink()
        small = tempfile.NamedTemporaryFile(suffix=".png", delete=False)
        small.write(make_png(1920, 500))  # not the whole output
        small.close()
        v2 = self.verdict(shot=small.name)
        self.assertIn("not the whole output", v2)
        Path(small.name).unlink()


class ShellScriptWiresTheModule(unittest.TestCase):
    """The shipped check must run this logic, not a private inline copy."""

    def test_check_tub1_script_calls_the_module(self):
        sh = (PC3 / "check-tb1-bar-only-shell.sh").read_text()
        self.assertIn("tb1_bar_only_check.py", sh, "the TB1 check must run tb1_bar_only_check.py")


if __name__ == "__main__":
    unittest.main()
