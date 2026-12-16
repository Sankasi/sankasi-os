import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

from PIL import Image

SPEC = importlib.util.spec_from_file_location("installer_network", Path(__file__).resolve().parents[1] / "pc3/installer-network.py")
CHECK = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CHECK)


class NetworkEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.report = dict(mode="preview-only", before_connected=False, after_connected=True,
                           blocked_during_activation=True, profiles=1, installed_profiles=1,
                           next_step="DiskSelect", offline_step="DiskSelect", offline=True)
        self.save_report()
        self.hits = dict(step="Network", hits=[dict(hit=hit, x=10, y=10, w=30, h=20) for hit in
             ["NetworkSelect(0)", "NetworkSelect(1)", "NetworkRefresh(false)",
              "NetworkConnect", "NetworkOffline", "Focus(0)", "Next", "Back"]])
        for name in ("network-before", "network-connected"):
            (self.root / f"{name}.hits.json").write_text(json.dumps(self.hits))
        before = Image.new("RGB", (320,240))
        before.putdata([(x % 256, y % 256, (x+y) % 256) for y in range(240) for x in range(320)])
        before.save(self.root / "network-before.png")
        before.paste((0,200,60), (20,20,70,50))
        before.save(self.root / "network-connected.png")

    def save_report(self):
        (self.root / "network-evidence.json").write_text(json.dumps(self.report))

    def test_accepts_observed_connection_repaint_and_handoff(self):
        self.assertGreater(CHECK.validate(self.root), 100)

    def test_rejects_no_connection_confirmation(self):
        self.report["after_connected"] = False
        self.save_report()
        with self.assertRaises(AssertionError): CHECK.validate(self.root)

    def test_rejects_missing_profile_handoff(self):
        self.report["installed_profiles"] = 0
        self.save_report()
        with self.assertRaises(AssertionError): CHECK.validate(self.root)

    def test_rejects_unchanged_frame(self):
        (self.root / "network-connected.png").write_bytes((self.root / "network-before.png").read_bytes())
        with self.assertRaises(AssertionError): CHECK.validate(self.root)

    def test_rejects_blank_renderer_even_with_status_difference(self):
        for name, color in [("network-before", "black"), ("network-connected", "green")]:
            Image.new("RGB",(320,240),color).save(self.root / f"{name}.png")
        with self.assertRaises(AssertionError): CHECK.validate(self.root)

    def test_rejects_missing_offline_control(self):
        self.hits["hits"] = [hit for hit in self.hits["hits"] if hit["hit"] != "NetworkOffline"]
        (self.root / "network-before.hits.json").write_text(json.dumps(self.hits))
        with self.assertRaises(AssertionError): CHECK.validate(self.root)


if __name__ == "__main__":
    unittest.main()
