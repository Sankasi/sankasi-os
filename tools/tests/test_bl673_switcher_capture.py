import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location('switcher_capture', Path(__file__).resolve().parents[1] / 'pc3/bl673-switcher-capture.py')
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)


class Frame:
    size = (160, 120)
    def __init__(self, overlay=False, clock=False, altered=False):
        self.overlay, self.clock, self.altered = overlay, clock, altered
    def getpixel(self, point):
        x, y = point
        if self.clock and y < 10:
            return (240, 240, 240)
        if self.overlay and 30 <= x < 130 and 40 <= y < 80:
            return (70, 90, 110) if not self.altered else (150, 150, 150)
        return (17, 24, 39)


class SwitcherPixels(unittest.TestCase):
    def test_both_captures_include_the_same_visible_overlay(self):
        measured = check.verify_images(Frame(), Frame(overlay=True), Frame(overlay=True))
        self.assertGreaterEqual(measured['overlay_samples'], 200)
        self.assertEqual(measured['overlay_samples'], measured['matching_samples'])

    def test_focused_window_crop_cannot_pass(self):
        crop = Frame(overlay=True)
        crop.size = (80, 60)
        with self.assertRaisesRegex(ValueError, 'full output'):
            check.verify_images(Frame(), Frame(overlay=True), crop)

    def test_no_overlay_cannot_pass_even_if_both_captures_match(self):
        with self.assertRaisesRegex(ValueError, 'no visible overlay'):
            check.verify_images(Frame(), Frame(), Frame())

    def test_print_without_switcher_cannot_pass(self):
        with self.assertRaisesRegex(ValueError, 'Print omitted'):
            check.verify_images(Frame(), Frame(overlay=True), Frame())

    def test_different_overlay_cannot_pass(self):
        with self.assertRaises(ValueError):
            check.verify_images(Frame(), Frame(overlay=True), Frame(overlay=True, altered=True))

    def test_clock_tick_cannot_stand_in_for_switcher(self):
        with self.assertRaisesRegex(ValueError, 'no visible overlay'):
            check.verify_images(Frame(), Frame(clock=True), Frame(clock=True))

    def test_clock_outside_overlay_does_not_reject_valid_capture(self):
        self.assertGreater(check.verify_images(Frame(), Frame(overlay=True),
                                              Frame(overlay=True, clock=True))['matching_samples'], 200)


class ConsentRestoration(unittest.TestCase):
    def test_failed_launch_restores_complete_config_or_removes_temporary_file(self):
        import contextlib
        import io
        import tempfile
        from types import SimpleNamespace
        from unittest.mock import patch
        for original in (None, b'{"allow_user_screencopy":false,"display_scale":1.25,"custom":{"keep":true}}\n'):
            with self.subTest(original=original), tempfile.TemporaryDirectory() as directory, contextlib.ExitStack() as stack:
                root = Path(directory)
                config = root / 'config/sankasi/desktop.json'
                if original is not None:
                    config.parent.mkdir(parents=True)
                    config.write_bytes(original)
                real_exists = Path.exists
                stack.enter_context(patch.object(Path, 'exists', lambda path: True if str(path) == '/etc/sankasi/test-input' else real_exists(path)))
                stack.enter_context(patch.object(Path, 'home', return_value=root))
                stack.enter_context(patch.dict(check.os.environ, {'XDG_CONFIG_HOME': str(root / 'config')}))
                stack.enter_context(patch.dict('sys.modules', {'PIL': SimpleNamespace(Image=object())}))
                observers = SimpleNamespace(inspect=lambda: {'windows': []})
                spec = SimpleNamespace(loader=SimpleNamespace(exec_module=lambda module: None))
                stack.enter_context(patch.object(check.importlib.util, 'spec_from_file_location', return_value=spec))
                stack.enter_context(patch.object(check.importlib.util, 'module_from_spec', return_value=observers))
                def failed_launch(*args, **kwargs):
                    import json
                    temporary = json.loads(config.read_text())
                    self.assertTrue(temporary['allow_user_screencopy'])
                    if original is not None:
                        self.assertEqual(temporary['custom'], {'keep': True})
                        self.assertEqual(temporary['display_scale'], 1.25)
                    raise OSError('fixture launch failure')
                stack.enter_context(patch.object(check.subprocess, 'Popen', side_effect=failed_launch))
                output = stack.enter_context(contextlib.redirect_stdout(io.StringIO()))
                self.assertEqual(check.main(), 1)
                self.assertIn('FAIL BL673', output.getvalue())
                if original is None:
                    self.assertFalse(config.exists())
                else:
                    self.assertEqual(config.read_bytes(), original)
