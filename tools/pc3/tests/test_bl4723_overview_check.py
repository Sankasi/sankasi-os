"""BL4723 (loop7/core-shell-surfaces): the tour's overview capture must verify the
surface is actually open before grim.

Loop 7 on PC4 captured the overview with no Overview node: the overview step
pressed super+Tab and grabbed immediately (expect clean), so a chord that did
not open the overview — or one that closed it again — still passed the
self-check, unlike the launcher (cap_retry + tiles>=1), the switcher and the
window menu (wait_for_popup on their namespace).

Verified here against the shipped files:
  1. tour-state.py reports overview=1 for a report whose tree carries the
     Overview group and overview=0 without it;
  2. screen-tour.sh contains the wait_overview helper and the overview step
     rejects a capture whose state lost overview=1;
  3. the manifest notes the overview check.
"""
import json
import unittest
from pathlib import Path

PC3 = Path(__file__).parents[1]
TOUR_STATE = PC3 / "tour-state.py"
SCREEN_TOUR = PC3 / "screen-tour.sh"
MANIFEST = PC3 / "tour-manifest.json"


def line_for(rep):
    """Run the shipped tour-state.py's line() against a synthetic report by
    importing the module (it only reads the socket under __main__)."""
    import importlib.util
    spec = importlib.util.spec_from_file_location("tour_state_bl4723", TOUR_STATE)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod.line(rep)


OVERVIEW_TREE = {
    "role": "application",
    "name": "sankasi",
    "children": [
        {
            "role": "group",
            "name": "Overview",
            "children": [
                {
                    "role": "list",
                    "name": "Windows",
                    "children": [
                        {"role": "button", "name": "Files, workspace 1"}
                    ],
                }
            ],
        }
    ],
}


class OverviewProbe(unittest.TestCase):
    def test_overview_node_reports_overview_1(self):
        rep = {"capture": {"stage": "idle"}, "bands": [], "tree": OVERVIEW_TREE}
        self.assertIn("overview=1", line_for(rep))

    def test_no_overview_node_reports_overview_0(self):
        rep = {"capture": {"stage": "idle"}, "bands": [], "tree": {"role": "application", "name": "sankasi", "children": []}}
        self.assertIn("overview=0", line_for(rep))

    def test_line_still_reports_tiles_and_popups(self):
        rep = {"capture": {"stage": "idle"}, "bands": [], "tree": OVERVIEW_TREE}
        line = line_for(rep)
        self.assertIn("capture=idle", line)
        self.assertIn("tiles=0", line)
        self.assertIn("popups=-", line)


class TourGuardsOverview(unittest.TestCase):
    def test_screen_tour_has_wait_overview_and_rejects_closed_overview(self):
        sh = SCREEN_TOUR.read_text()
        self.assertIn("wait_overview", sh, "the overview step must verify the surface before the grab")
        self.assertIn("the window overview did not open", sh)
        self.assertIn("the overview closed before the capture landed", sh)

    def test_manifest_notes_the_overview_check(self):
        comment = json.load(open(MANIFEST))["_comment"]
        self.assertIn("BL4723", comment)


if __name__ == "__main__":
    unittest.main()
