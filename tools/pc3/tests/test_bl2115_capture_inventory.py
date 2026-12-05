"""BL2115: the capture inventory walks the live sidebar entries and fails when any entry has no capture.

A harness test with a fake Settings sidebar of ten entries and captures for nine fails naming the
missing pane; a complete set passes. A new pane added to the ordering file is captured with no
script change (the script reads the order from the log, not a hardcoded list).
"""
import importlib.util
import sys
import unittest
from pathlib import Path

# Import the module under test without executing main().
_script = Path(__file__).parents[1] / "check-settings-panes.py"
spec = importlib.util.spec_from_file_location("check_settings_panes", _script)
mod = importlib.util.module_from_spec(spec)
# Prevent main() from running on import: replace sys.argv so the module-level code
# (there is none beyond function defs and constants) stays inert, then exec.
_saved_argv = sys.argv
sys.argv = ["check-settings-panes.py"]
try:
    spec.loader.exec_module(mod)
finally:
    sys.argv = _saved_argv


class CaptureInventoryTests(unittest.TestCase):
    """The inventory check must walk every sidebar entry and fail on any gap."""

    # Ten fake sidebar entries as they would appear in the controls log's order= field
    # (spaces replaced by underscores, matching how Settings formats them).
    TEN_ENTRIES = [
        "Display", "Network", "Bluetooth", "Sound", "Power",
        "Users", "Wallpaper", "Keyboard", "Appearance", "Mouse_&_Touchpad",
    ]

    def _fake_controls_line(self, labels):
        """Build a controls log line carrying the given sidebar order."""
        return "controls pane=Display sidebar_top=60 row_h=36 order={} Hour24=100,200".format(
            ",".join(labels)
        )

    def test_parse_sidebar_order_extracts_labels_from_controls_line(self):
        line = self._fake_controls_line(self.TEN_ENTRIES)
        got = mod.parse_sidebar_order(line)
        # Labels come back with underscores restored to spaces for PANES lookup.
        self.assertEqual(got, [l.replace("_", " ") for l in self.TEN_ENTRIES])

    def test_parse_sidebar_order_returns_empty_when_no_order_field(self):
        self.assertEqual(mod.parse_sidebar_order("controls pane=X sidebar_top=0"), [])
        self.assertEqual(mod.parse_sidebar_order("some unrelated log line"), [])

    def test_missing_capture_fails_naming_the_pane(self):
        """Nine captures for ten entries must fail and name the missing pane."""
        sidebar = [l.replace("_", " ") for l in self.TEN_ENTRIES]
        # Captures exist for all but "Bluetooth".
        captured = {l for l in sidebar if l != "Bluetooth"}
        missing = mod.missing_captures(sidebar, captured)
        self.assertEqual(missing, ["Bluetooth"])

    def test_complete_set_passes(self):
        """Every entry captured means nothing is missing."""
        sidebar = [l.replace("_", " ") for l in self.TEN_ENTRIES]
        captured = set(sidebar)
        self.assertEqual(mod.missing_captures(sidebar, captured), [])

    def test_new_pane_in_order_is_detected_without_script_change(self):
        """Adding a pane to the sidebar order (e.g. Region & Language) surfaces as missing
        until a capture exists for it — no script edit needed."""
        extended = self.TEN_ENTRIES + ["Region_&_Language"]
        sidebar = [l.replace("_", " ") for l in extended]
        # Only the original ten are captured.
        captured = {l.replace("_", " ") for l in self.TEN_ENTRIES}
        missing = mod.missing_captures(sidebar, captured)
        self.assertEqual(missing, ["Region & Language"])


if __name__ == "__main__":
    unittest.main()