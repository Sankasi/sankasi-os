#!/usr/bin/env python3
"""BL9955: tests of tools/pc3/tour-theme.py (python3 -m unittest discover -s tools/pc3 -p 'test_tour_theme.py')."""
import importlib.util
import json
import os
import tempfile
import unittest
from pathlib import Path

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("tour_theme", os.path.join(HERE, "tour-theme.py"))
tt = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tt)


class ReportedTheme(unittest.TestCase):
    def test_theme_modes_and_variants(self):
        cases = [
            ({"theme_mode": "light"}, "light"),
            ({"themeMode": "dark"}, "dark"),
            ({"theme": {"mode": "light"}}, "light"),
            ({"appearance": {"theme_mode": "dark"}}, "dark"),
            ({"theme": {"variant": "light"}}, "light"),
            ({"theme": {"variant": "sankasi-silver-light"}}, "light"),
            ({"theme": {"variant": "graphite-dark"}}, "dark"),
            ({"theme": {"variant": "obsidian-black"}}, None),
            ({"theme_mode": "auto"}, None),
            ({}, None),
            ({"theme": "not a dict"}, None),
        ]
        for rep, want in cases:
            self.assertEqual(tt.reported_theme(rep), want, rep)

    def test_not_a_report(self):
        self.assertIsNone(tt.reported_theme(None))
        self.assertIsNone(tt.reported_theme("text"))


class Prefix(unittest.TestCase):
    def setUp(self):
        self.d = Path(tempfile.mkdtemp())
        for name in ("01-desktop.png", "04-bar-wifi.png", "light-01-desktop.png", "dark-04-bar-wifi.png"):
            (self.d / name).write_bytes(b"x")
        (self.d / "01-desktop.png.build.json").write_bytes(b"{}")

    def test_prefixes_only_what_lacks_a_prefix_and_is_idempotent(self):
        first = [p.name for p in tt.prefix_files(self.d, "light")]
        self.assertEqual(sorted(first), ["dark-04-bar-wifi.png", "light-01-desktop.png", "light-04-bar-wifi.png"])
        names = [p.name for p in self.d.iterdir() if p.name.endswith(".png")]
        self.assertEqual(len(names), len(set(names)), "no capture listed twice")
        self.assertTrue((self.d / "light-01-desktop.png").exists())
        self.assertTrue((self.d / "light-01-desktop.png.build.json").exists())
        self.assertFalse((self.d / "01-desktop.png").exists())
        # a second run of the same theme changes nothing and fails on nothing
        second = sorted(p.name for p in tt.prefix_files(self.d, "light"))
        self.assertEqual(second, sorted(first))

    def test_check_names_the_capture_left_unprefixed(self):
        tt.prefix_files(self.d, "light")
        (self.d / "04-bar-printers.png").write_bytes(b"x")  # the tour added one and died before prefixing
        with self.assertRaises(SystemExit) as cm:
            tt.cmd_check(type("A", (), {"dir": str(self.d)})())
        self.assertNotEqual(cm.exception.code, 0)

    def test_check_accepts_a_fully_prefixed_dir(self):
        tt.prefix_files(self.d, "light")
        tt.cmd_check(type("A", (), {"dir": str(self.d)})())  # every capture is light- or dark-: no SystemExit
        (self.d / "99-untagged.png").write_bytes(b"x")
        with self.assertRaises(SystemExit) as cm:
            tt.cmd_check(type("A", (), {"dir": str(self.d)})())
        self.assertNotEqual(cm.exception.code, 0)

    def test_prefix_replaces_the_same_themes_stale_capture(self):
        (self.d / "light-01-desktop.png").write_bytes(b"stale from a previous light run")
        (self.d / "01-desktop.png").write_bytes(b"x")
        out = [p.name for p in tt.prefix_files(self.d, "light")]
        self.assertEqual(out.count("light-01-desktop.png"), 1)
        self.assertTrue((self.d / "light-01-desktop.png").exists())
        self.assertEqual((self.d / "light-01-desktop.png").read_bytes(), b"x")


class Config(unittest.TestCase):
    def test_write_config_is_atomic_and_keeps_the_other_fields(self):
        d = Path(tempfile.mkdtemp())
        p = d / "sankasi" / "desktop.json"
        p.parent.mkdir(parents=True)
        p.write_text(json.dumps({"theme_mode": "dark", "accent_colour": "#3569BD"}))
        old_home = os.environ.get("XDG_CONFIG_HOME")
        os.environ["XDG_CONFIG_HOME"] = str(d)
        try:
            self.assertEqual(tt.config_path(), p)
            self.assertEqual(tt.read_config()["accent_colour"], "#3569BD")
            value = tt.read_config()
            value["theme_mode"] = "light"
            tt.write_config(value)
            self.assertEqual(tt.read_config(), {"theme_mode": "light", "accent_colour": "#3569BD"})
            self.assertEqual(sorted(str(q.relative_to(d)) for q in d.rglob("*") if q.is_file()), ["sankasi/desktop.json"])
        finally:
            if old_home is None:
                os.environ.pop("XDG_CONFIG_HOME", None)
            else:
                os.environ["XDG_CONFIG_HOME"] = old_home


if __name__ == "__main__":
    unittest.main()