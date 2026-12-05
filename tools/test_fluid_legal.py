#!/usr/bin/env python3
"""BL2065: a fixture with a deny-listed identifier fails naming it, the repository tree passes, and the deny-list file itself is
excluded from the scan."""
import importlib.util
import os
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("check_fluid_legal", HERE / "ci" / "check-fluid-legal.py")
cf = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cf)
DENY = HERE / "legal" / "fluid-deny-list.txt"


def tree(files):
    d = tempfile.TemporaryDirectory()
    root = Path(d.name)
    for rel, text in files.items():
        p = root / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)
    return d, root


class Legal(unittest.TestCase):
    def test_a_fixture_with_a_deny_listed_identifier_fails_naming_file_line_and_entry(self):
        d, root = tree({"shell/top-bar/src/blur.rs": "fn ok() {}\nlet v = NSVisualEffectView::new();\n", "docs/design/fluid.md": "# Fluid\nplain\n"})
        with d:
            hits = cf.scan(root, DENY)
            self.assertEqual(len(hits), 1, hits)
            self.assertTrue(hits[0].startswith("shell/top-bar/src/blur.rs:2: NSVisualEffectView:"), hits)

    def test_a_copied_timing_table_is_caught_and_a_whole_word_match_is_required(self):
        d, root = tree({"crates/motion/src/x.rs": "// timings copied from macOS spring curves\nlet CALayerDelegateish = 1;\n"})
        with d:
            hits = cf.scan(root, DENY)
            self.assertEqual(len(hits), 1, hits)
            self.assertIn("x.rs:1:", hits[0])

    def test_the_deny_list_file_is_excluded_even_when_it_sits_inside_a_scanned_directory(self):
        d, root = tree({"crates/motion/deny.txt": "NSVisualEffectView\n", "crates/motion/src/a.rs": "fn fine() {}\n"})
        with d:
            self.assertEqual(cf.scan(root, root / "crates/motion/deny.txt"), [])
        # and the real deny list names identifiers, so it would fail any scan that included it
        self.assertIn("NSVisualEffectView", DENY.read_text())

    def test_the_repository_tree_passes(self):
        self.assertEqual(cf.scan(HERE.parent), [])
        self.assertEqual(cf.main(["x", str(HERE.parent)]), 0)


if __name__ == "__main__":
    unittest.main()
