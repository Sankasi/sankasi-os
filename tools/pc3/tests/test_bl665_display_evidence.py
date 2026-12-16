import importlib.util
import unittest
from pathlib import Path

from PIL import Image, ImageDraw

spec = importlib.util.spec_from_file_location("evidence", Path(__file__).parents[1] / "bl665-display-evidence.py")
evidence = importlib.util.module_from_spec(spec)
spec.loader.exec_module(evidence)


class DisplayEvidenceTests(unittest.TestCase):
    report = {"outputs": [{"name": "DSI-1", "physical_w": 480, "physical_h": 800, "refresh_hz": 75}]}
    text = "Monitor Arrangement 480×800 Selected Monitor DSI-1 Resolution 480 × 800 Refresh Rate 75 Hz Scale 125%"

    def test_matches_current_mode_in_selected_monitor_section(self):
        self.assertEqual(evidence.verify_text(self.report, self.text)["name"], "DSI-1")

    def test_rejects_wrong_mode_refresh_missing_labels_and_diagram_only_values(self):
        for text in [self.text.replace("75 Hz", "60 Hz"),
                     self.text.replace("Resolution 480 × 800", "Resolution 1920 × 1080"),
                     self.text.replace("Scale", ""),
                     self.text.replace("Resolution 480 × 800", "Resolution Unknown"), ""]:
            with self.subTest(text=text), self.assertRaises(ValueError):
                evidence.verify_text(self.report, text)

    def test_inactive_or_absent_outputs_never_pass(self):
        inactive = {"outputs": [dict(self.report["outputs"][0], active=False)]}
        for report in (inactive, {"outputs": []}):
            with self.subTest(report=report), self.assertRaises(ValueError):
                evidence.verify_text(report, self.text)

    def test_dark_pane_change_passes_but_blank_or_sidebar_change_fails(self):
        baseline = Image.new("RGB", (800, 600), (9, 11, 15))
        frame = baseline.copy()
        ImageDraw.Draw(frame).rectangle((300, 90, 500, 120), fill=(24, 27, 33))
        self.assertGreater(evidence.changed_content(baseline, frame), 100)
        with self.assertRaises(ValueError):
            evidence.changed_content(baseline, baseline)
        sidebar = baseline.copy()
        ImageDraw.Draw(sidebar).rectangle((0, 50, 100, 500), fill="white")
        with self.assertRaises(ValueError):
            evidence.changed_content(baseline, sidebar)
        with self.assertRaises(ValueError):
            evidence.changed_content(baseline, Image.new("RGB", (700, 600)))


if __name__ == "__main__":
    unittest.main()
