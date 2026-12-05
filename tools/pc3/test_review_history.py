#!/usr/bin/env python3
"""BL4456: tests of tools/pc3/review-history.py (python3 -m unittest tools/pc3/test_review_history.py)."""
import importlib.util
import io
import os
import tempfile
import unittest
from contextlib import redirect_stdout

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("review_history", os.path.join(HERE, "review-history.py"))
rh = importlib.util.module_from_spec(spec)
spec.loader.exec_module(rh)

RUN1 = """# Review
**01. 01-sankasi-calendar.png — Calendar, month view — 3/5**
text
**02. 02-sankasi-clock.png — World Clock — 3/5**
**03. 03-sankasi-maps.png — Maps — 1/5**
"""
# the next run: the tour index moved (a new app before Maps), one screen added, Clock down, Maps up, Calendar the same
RUN2 = """**01. 01-sankasi-calendar.png — Calendar, month view — 3/5**
**02. 02-sankasi-clock.png — World Clock — 2/5**
**03. 03-sankasi-files.png — Files — 2.5/5**
**04. 04-sankasi-maps.png – Maps, source – 4/5**
"""
MANIFEST = "sankasi-calendar\tsankasi-calendar\t-\t\nsankasi-clock\tsankasi-clock\t-\t\nsankasi-maps\tsankasi-maps\t-\t\nsankasi-maps-search\tsankasi-maps\tsearch\tctrl+f\n"


class ReviewHistory(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.hist = os.path.join(self.d, "history.tsv")
        for name, text in (("r1.md", RUN1), ("r2.md", RUN2), ("manifest.tsv", MANIFEST)):
            with open(os.path.join(self.d, name), "w", encoding="utf-8") as f:
                f.write(text)

    def run_cli(self, *argv):
        out = io.StringIO()
        with redirect_stdout(out):
            rh.main(list(argv))
        return out.getvalue()

    def test_the_screen_key_ignores_the_tour_index(self):
        self.assertEqual(rh.screen_key("04-sankasi-maps.png"), "sankasi-maps")
        self.assertEqual(rh.screen_key("16-sankasi-welcome-01-language.png"), "sankasi-welcome-01-language")
        self.assertEqual([s for s, _, _ in rh.parse_review(RUN2)], ["sankasi-calendar", "sankasi-clock", "sankasi-files", "sankasi-maps"])
        self.assertEqual(rh.parse_review(RUN2)[2][1], 2.5, "half points are kept")

    def test_merge_then_report_gives_per_screen_deltas_not_averages(self):
        self.run_cli("merge", os.path.join(self.d, "r1.md"), "--run", "run1", "--build", "gaaaa", "--history", self.hist)
        self.run_cli("merge", os.path.join(self.d, "r2.md"), "--run", "run2", "--build", "gbbbb", "--history", self.hist)
        # merging a run again replaces it
        self.run_cli("merge", os.path.join(self.d, "r2.md"), "--run", "run2", "--build", "gbbbb", "--history", self.hist)
        rows = rh.read_history(self.hist)
        self.assertEqual(len(rows), 3 + 4, "one row per screen per run")
        rep = self.run_cli("report", "--run", "run2", "--history", self.hist, "--manifest", os.path.join(self.d, "manifest.tsv"))
        self.assertIn("- sankasi-maps: 1 -> 4 (+3, since run1)", rep, rep)
        self.assertIn("- sankasi-clock: 3 -> 2 (-1, since run1)", rep)
        self.assertIn("## Unchanged (1)\n- sankasi-calendar: 3", rep)
        self.assertIn("- sankasi-files: 2.5 Files", rep, "a new screen has no delta")
        self.assertIn("## In the manifest, not scored this run (1)\n- sankasi-maps-search", rep)
        self.assertIn("- sankasi-maps: 1 up, 0 down, 0 same", rep)
        self.assertNotIn("average", rep.lower().replace("no set averages", ""), "no set average anywhere")

    def test_context_gives_astra_each_screens_previous_score(self):
        self.run_cli("merge", os.path.join(self.d, "r1.md"), "--run", "run1", "--history", self.hist)
        ctx = self.run_cli("context", "--history", self.hist, "--manifest", os.path.join(self.d, "manifest.tsv"))
        self.assertIn("- sankasi-maps: 1/5 in run1 (Maps)", ctx)
        self.assertIn("- sankasi-maps-search: no previous score", ctx)

    def test_the_shipped_manifest_lists_each_screen_once_with_its_app(self):
        rows = rh.read_manifest(os.path.join(HERE, "tour-manifest.tsv"))
        keys = [s for s, _, _ in rows]
        self.assertGreaterEqual(len(keys), 30)
        self.assertEqual(len(keys), len(set(keys)), "each screen once")
        for s, app, state in rows:
            self.assertTrue(s == app if state == "-" else s == "%s-%s" % (app, state), "%s is its app and state" % s)




class ContextForAFolder(unittest.TestCase):
    def test_a_capture_folder_lists_its_own_screens(self):
        with tempfile.TemporaryDirectory() as d:
            hist = os.path.join(d, "h.tsv")
            with open(hist, "w") as f:
                f.write("run\tbuild\tset\tscreen\tscore\ttitle\nr1\tg1\tcore\tdesktop\t4\tDesktop\n")
            shots = os.path.join(d, "shots")
            os.mkdir(shots)
            for n in ("01-desktop.png", "02-new-screen.png"):
                open(os.path.join(shots, n), "wb").close()
            buf = io.StringIO()
            with redirect_stdout(buf):
                rh.main(["context", "--history", hist, "--manifest", os.path.join(d, "none.tsv"), "--dir", shots])
            out = buf.getvalue()
            self.assertIn("- desktop: 4/5 in r1 (Desktop)", out)
            self.assertIn("- new-screen: no previous score", out)


if __name__ == "__main__":
    unittest.main()
