import importlib.util
import json
import unittest
from pathlib import Path

from PIL import Image, ImageDraw

spec = importlib.util.spec_from_file_location('bright_glass', Path(__file__).parents[1] / 'pc3/bright-glass-check.py')
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)


def frame(swapped=False, plateau=False, stripes=False, ink=True):
    image = Image.new('RGB', (800, 100))
    pixels = image.load()
    for y in range(100):
        for x in range(800):
            low = (x < 400) != swapped
            value = (50 if low else (51 if plateau else 65)) + (8 if stripes and x // 4 % 2 else 0)
            pixels[x, y] = (value, value, value)
    if ink:
        draw = ImageDraw.Draw(image)
        for x in range(120, 180, 4):
            draw.line((x, 5, x, 22), fill=(245, 245, 245))
    return image


class BrightGlass(unittest.TestCase):
    def test_transmission_blur_and_static_foreground_edges(self):
        measured = check.verify_frames(frame(), frame(True), (0, 0, 800, 28))
        self.assertEqual(measured['bright_transmission'], 15)
        self.assertGreater(measured['sharp_edges'], 20)

    def test_old_highlight_plateau_cannot_pass(self):
        with self.assertRaisesRegex(ValueError, 'reads solid'):
            check.verify_frames(frame(plateau=True), frame(True, plateau=True), (0, 0, 800, 28))

    def test_opaque_or_unchanged_bar_cannot_pass(self):
        with self.assertRaises(ValueError):
            check.verify_frames(frame(), frame(), (0, 0, 800, 28))

    def test_sharp_wallpaper_stripes_cannot_pass_as_blur(self):
        with self.assertRaisesRegex(ValueError, 'not blurred'):
            check.verify_frames(frame(stripes=True), frame(True, stripes=True), (0, 0, 800, 28))

    def test_missing_foreground_cannot_pass(self):
        with self.assertRaisesRegex(ValueError, 'foreground'):
            check.verify_frames(frame(ink=False), frame(True, ink=False), (0, 0, 800, 28))

    def test_unknown_or_changed_output_geometry_cannot_pass(self):
        for other, bounds in [(frame().resize((400, 100)), (0, 0, 800, 28)), (frame(True), (-1, 0, 800, 28)), (frame(True), (0, 90, 800, 28))]:
            with self.assertRaises(ValueError):
                check.verify_frames(frame(), other, bounds)

    def test_registered_ids_keep_every_other_setting(self):
        original = {'allow_user_screencopy': True, 'theme': {'reduce_transparency': True, 'mode': 'dark'},
                    'future_key': [1, 2], 'wallpaper_per_output': {'unused': 'keep'}}
        updated = check.wallpaper_config(json.dumps(original).encode(), 'bl1220-test-a', [{'name': 'DP-1'}])
        self.assertEqual(updated['wallpaper'], 'bl1220-test-a')
        self.assertEqual(updated['wallpaper_per_output'], {'unused': 'keep', 'DP-1': 'bl1220-test-a'})
        self.assertEqual(updated['future_key'], [1, 2])
        self.assertTrue(updated['allow_user_screencopy'])
        self.assertEqual(updated['theme'], {'reduce_transparency': False, 'mode': 'dark', 'reduce_motion': False})


class RestoreState(unittest.TestCase):
    def test_failed_live_observation_restores_exact_config_and_removes_only_own_images(self):
        import io
        import os
        import tempfile
        from contextlib import ExitStack, redirect_stdout
        from types import SimpleNamespace
        from unittest.mock import patch
        for original in [None, b'{ "wallpaper":"aurora", "allow_user_screencopy":true, "future_key":[1,2] }\n']:
            with self.subTest(original=original), tempfile.TemporaryDirectory() as directory, ExitStack() as stack:
                root = Path(directory)
                config = root / 'config/sankasi/desktop.json'
                if original is not None:
                    config.parent.mkdir(parents=True)
                    config.write_bytes(original)
                backgrounds = root / 'data/backgrounds'
                backgrounds.mkdir(parents=True)
                other = backgrounds / 'my-photo.png'
                other.write_bytes(b'untouched user image')
                report = {'wallpaper': {'path': '/usr/share/sankasi/wallpapers/aurora.png'},
                          'output': {'physical_w':160, 'physical_h':80}, 'outputs':[{'name':'DP-1'}]}
                calls = []
                def inspect():
                    calls.append(1)
                    if len(calls) == 2:
                        value = json.loads(config.read_bytes())
                        self.assertTrue(value['wallpaper'].startswith('bl1220-'))
                        if original is not None:
                            self.assertTrue(value['allow_user_screencopy'])
                            self.assertEqual(value['future_key'], [1,2])
                        raise RuntimeError('fixture observation failure')
                    return report
                spec = SimpleNamespace(loader=SimpleNamespace(exec_module=lambda module:None))
                stack.enter_context(patch.object(check.Path,'home',return_value=root))
                stack.enter_context(patch.dict(os.environ,{'XDG_CONFIG_HOME':str(root/'config'),'XDG_DATA_HOME':str(root/'data')}))
                stack.enter_context(patch.object(check,'inspect_report',side_effect=inspect))
                stack.enter_context(patch.object(check.importlib.util,'spec_from_file_location',return_value=spec))
                stack.enter_context(patch.object(check.importlib.util,'module_from_spec',return_value=SimpleNamespace()))
                output = stack.enter_context(redirect_stdout(io.StringIO()))
                self.assertEqual(check.main(),1)
                self.assertIn('FAIL BL1220',output.getvalue())
                if original is None:
                    self.assertFalse(config.exists())
                else:
                    self.assertEqual(config.read_bytes(),original)
                self.assertEqual(list(backgrounds.iterdir()),[other])
                self.assertEqual(other.read_bytes(),b'untouched user image')


class ActualNativeCaptures(unittest.TestCase):
    def test_classifier_accepts_real_dark_and_light_native_gpu_buffers(self):
        root = Path(__file__).resolve().parents[2] / 'evidence/bl1220-pc1-cx10'
        for mode in ['dark', 'light']:
            with self.subTest(mode=mode), Image.open(root / f'{mode}-top-bar.png') as first, Image.open(root / f'{mode}-top-bar-reversed.png') as second:
                measurements = check.verify_frames(first, second, (0, 0, 1280, 28))
                self.assertGreaterEqual(measurements['bright_transmission'], 12)
                self.assertGreater(measurements['sharp_edges'], 20)
