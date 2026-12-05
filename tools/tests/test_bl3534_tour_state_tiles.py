"""BL3547 follow-up (tour): tour-state.py counts the launcher's app tiles from the bar's own tree, where the launcher popover declares them
(the launcher band itself is `undeclared` on the shipped build, which made 02-launcher-search and 03-launcher-grid fail their check)."""
import importlib.util
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location("tour_state", Path(__file__).parents[2] / "tools/pc3/tour-state.py")
ts = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ts)


def bar_tree(n):
    return {"role": 75, "children": [{"role": 43, "name": "Files", "id": "bar-1"}, {"role": 11, "id": "launcher-search"}]
            + [{"role": 32, "name": f"App {i}", "id": f"popup-{i}"} for i in range(n)]}


def report(launcher_band, tiles, own=None):
    bands = [{"namespace": "sankasi-top-bar", "a11y": {"tree": bar_tree(tiles)}}]
    if launcher_band:
        bands.append({"namespace": "sankasi-launcher", "a11y": own or {"undeclared": True}})
    return {"capture": {"stage": "idle"}, "bands": bands}


class Tiles(unittest.TestCase):
    def test_the_bars_popup_entries_are_the_launchers_tiles_when_the_launcher_is_open(self):
        self.assertEqual(ts.tiles(report(True, 11)), 11)
        self.assertIn("tiles=11", ts.line(report(True, 11)))
        self.assertIn("popups=sankasi-launcher", ts.line(report(True, 11)))

    def test_no_launcher_band_means_no_tiles_whatever_the_bars_popover_holds(self):
        self.assertEqual(ts.tiles(report(False, 5)), 0)

    def test_an_open_launcher_with_no_entries_has_no_tile(self):
        self.assertEqual(ts.tiles(report(True, 0)), 0)

    def test_a_launcher_band_that_carries_its_own_tree_is_counted_too(self):
        own = {"tree": {"role": "list", "children": [{"role": "ListItem"}, {"role": "list item"}]}}
        self.assertEqual(ts.tiles(report(True, 0, own)), 2)


if __name__ == "__main__":
    unittest.main()
