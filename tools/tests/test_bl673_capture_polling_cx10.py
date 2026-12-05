import importlib.util
from contextlib import redirect_stdout
import io
import os
from unittest.mock import patch
import json
from pathlib import Path
import tempfile
import threading
import time
import unittest
from PIL import Image, ImageDraw

spec = importlib.util.spec_from_file_location("capture_check", Path(__file__).parents[1] / "pc3/bl673-switcher-capture.py")
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)


class SwitcherCapture(unittest.TestCase):
    def setUp(self):
        self.before = Image.new("RGB", (800, 600), (16, 18, 22))
        self.overlay = self.before.copy()
        ImageDraw.Draw(self.overlay).rectangle((200, 220, 600, 370), fill=(45, 50, 60))
        self.state = {"seq": 2, "switcher": {"order": ["files", "terminal"], "index": 1}}

    def test_both_observed_captures_show_the_changed_dark_panel(self):
        self.assertGreater(check.verify_images(self.before, self.overlay, self.overlay)["overlay_samples"], 200)

    def test_dark_or_bright_unchanged_screens_never_pass(self):
        for color in [(0, 0, 0), (255, 255, 255)]:
            image = Image.new("RGB", (800, 600), color)
            with self.assertRaises(ValueError):
                check.verify_images(image, image, image)

    def test_a_clock_tick_does_not_prove_an_overlay(self):
        clock = self.before.copy()
        ImageDraw.Draw(clock).rectangle((395, 10, 420, 24), fill="white")
        with self.assertRaises(ValueError):
            check.verify_images(self.before, clock, clock)

    def test_either_capture_missing_the_overlay_fails(self):
        for grim, printed in [(self.before, self.overlay), (self.overlay, self.before)]:
            with self.assertRaises(ValueError):
                check.verify_images(self.before, grim, printed)

    def test_a_window_crop_cannot_pass(self):
        with self.assertRaises(ValueError):
            check.verify_images(self.before, self.overlay, self.overlay.crop((0, 0, 400, 300)))

    def test_different_overlay_pixels_cannot_pass(self):
        altered = self.before.copy()
        ImageDraw.Draw(altered).rectangle((200, 220, 600, 370), fill=(170, 170, 170))
        with self.assertRaises(ValueError):
            check.verify_images(self.before, self.overlay, altered)

    def test_old_png_or_incomplete_png_never_passes(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "Screenshot old.png"
            self.overlay.save(path)
            versions = check.file_versions(Path(directory))
            with self.assertRaises(RuntimeError):
                check.fresh_print(Path(directory), versions, timeout=.05)
            (Path(directory) / "Screenshot partial.png").write_bytes(b"not a complete PNG")
            with self.assertRaises(RuntimeError):
                check.fresh_print(Path(directory), versions, timeout=.05)

    def test_poll_waits_for_a_complete_fresh_png(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            def publish():
                time.sleep(.02)
                self.overlay.save(root / "Screenshot fresh.png")
            worker = threading.Thread(target=publish)
            worker.start()
            path, image = check.fresh_print(root, {}, timeout=1)
            worker.join()
            self.assertEqual(path.name, "Screenshot fresh.png")
            self.assertEqual(image.tobytes(), self.overlay.tobytes())



class HeldKeyboard(unittest.TestCase):
    def run_keyboard(self, fail=False):
        from types import SimpleNamespace
        events = []
        class Keyboard:
            def __enter__(self):
                return self
            def __exit__(self, *args):
                events.append('closed')
            def write(self, kind, code, value):
                events.append((code, value))
            def syn(self):
                pass
        driver = SimpleNamespace(HAS_EVDEV=True, make_keyboard=Keyboard,
            e=SimpleNamespace(EV_KEY=1, KEY_LEFTALT=56, KEY_TAB=15, KEY_SYSRQ=99))
        spec = SimpleNamespace(loader=SimpleNamespace(exec_module=lambda module: None))
        with patch.object(check.importlib.util, 'spec_from_file_location', return_value=spec), patch.object(check.importlib.util, 'module_from_spec', return_value=driver), patch.object(check.time, 'sleep'):
            try:
                with check.held_switcher(Path('/fixture')) as press_print:
                    press_print()
                    if fail:
                        raise RuntimeError('fixture capture failure')
            except RuntimeError:
                if not fail:
                    raise
        return events

    def test_one_device_keeps_alt_down_through_tab_and_print(self):
        self.assertEqual(self.run_keyboard(), [(56, 1), (15, 1), (15, 0), (99, 1), (99, 0), (56, 0), 'closed'])

    def test_capture_failure_still_releases_alt_before_device_close(self):
        self.assertEqual(self.run_keyboard(fail=True)[-2:], [(56, 0), 'closed'])
