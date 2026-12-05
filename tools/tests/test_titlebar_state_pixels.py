"""BL666: reject unchanged states; measure actual circle caps in dark/light frames."""
import importlib.util
from pathlib import Path
import tempfile
import threading
import time
import unittest
from unittest import mock

from PIL import Image, ImageDraw

spec = importlib.util.spec_from_file_location(
    'titlebar_states', Path(__file__).resolve().parents[1]/'pc3/titlebar-state-pixels.py')
probe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)


def frames(dark=True, scale=1, right=False, origin=(0, 0), glyph=False):
    window = {'bounds': {'x': 80+origin[0], 'y': 100+origin[1], 'w': 320, 'h': 240}}
    output = {'logical_w': 640, 'logical_h': 400, 'position_x': origin[0], 'position_y': origin[1]}
    background = (24, 27, 32) if dark else (242, 243, 245)
    muted = ((129, 81, 78), (134, 115, 77), (79, 114, 108))
    result = []
    for phase in range(3):
        image = Image.new('RGB', (round(640*scale), round(400*scale)), (200, 200, 200))
        draw = ImageDraw.Draw(image)
        draw.rectangle((round(80*scale), round(72*scale), round(400*scale), round(100*scale)), fill=background)
        for i in range(3):
            color = probe.base.CONTROLS[i] if phase == 0 else probe.base.HOVER_CONTROLS[i]
            if phase == 2:
                color = tuple(round(.6*a+.4*b) for a, b in zip(muted[i], background))
            x = (400-14-i*19 if right else 94+i*19)*scale
            y, radius = 86*scale, 5.5*scale
            draw.ellipse((x-radius, y-radius, x+radius, y+radius), fill=color)
            if phase == 1 and glyph:
                draw.line((x-2*scale, y, x+2*scale, y), fill=(60, 20, 10), width=max(1, round(scale)))
                draw.line((x, y-2*scale, x, y+2*scale), fill=(60, 20, 10), width=max(1, round(scale)))
        result.append(image)
    return result, window, output


class TitlebarStatePixels(unittest.TestCase):
    def measures(self, images, window, output):
        geometry = probe.locate(images[0], window, output)
        return [probe.measure(image, geometry) for image in images]

    def test_both_themes_scales_sides_and_negative_origins_have_measurable_state_changes(self):
        for dark in (True, False):
            for scale in (1, 1.25, 1.5, 2):
                for right in (False, True):
                    for origin in ((0, 0), (-640, -80)):
                        with self.subTest(dark=dark, scale=scale, right=right, origin=origin):
                            images, window, output = frames(dark, scale, right, origin)
                            self.assertEqual(len(probe.verify(*self.measures(images, window, output))), 3)

    def test_unchanged_hover_is_a_failure(self):
        images, window, output = frames()
        images[1] = images[0].copy()
        with self.assertRaisesRegex(ValueError, 'brighten'):
            probe.verify(*self.measures(images, window, output))

    def test_unchanged_inactive_pixels_are_a_failure(self):
        images, window, output = frames()
        images[2] = images[0].copy()
        with self.assertRaisesRegex(ValueError, 'same pixels'):
            probe.verify(*self.measures(images, window, output))

    def test_invisible_inactive_controls_cannot_satisfy_muting(self):
        images, window, output = frames()
        images[2].paste((24, 27, 32), (80, 72, 400, 100))
        with self.assertRaisesRegex(ValueError, 'invisible'):
            probe.verify(*self.measures(images, window, output))

    def test_hover_glyphs_do_not_hide_the_measured_fill(self):
        images, window, output = frames(glyph=True)
        probe.verify(*self.measures(images, window, output))

    def test_gray_equal_brightness_and_plain_titlebars_do_not_prove_controls(self):
        images, window, output = frames()
        images[0].paste((142, 142, 142), (80, 72, 400, 100))
        with self.assertRaisesRegex(ValueError, 'missing'):
            probe.locate(images[0], window, output)

    def test_client_content_and_wide_color_stripes_are_not_controls(self):
        images, window, output = frames()
        images[0].paste((24, 27, 32), (80, 72, 400, 100))
        for i, color in enumerate(probe.base.CONTROLS):
            ImageDraw.Draw(images[0]).ellipse((90+i*19, 130, 100+i*19, 140), fill=color)
        with self.assertRaisesRegex(ValueError, 'missing'):
            probe.locate(images[0], window, output)
        images[0].paste(probe.base.CONTROLS[0], (80, 72, 400, 100))
        with self.assertRaisesRegex(ValueError, 'individual'):
            probe.locate(images[0], window, output)

    def test_all_three_controls_and_stable_capture_size_are_required(self):
        images, window, output = frames()
        geometry = probe.locate(images[0], window, output)
        with self.assertRaisesRegex(ValueError, 'changed size'):
            probe.measure(images[1].resize((800, 400)), geometry)
        images[0].paste((24, 27, 32), (125, 78, 140, 94))
        with self.assertRaisesRegex(ValueError, 'missing'):
            probe.locate(images[0], window, output)

    def test_capture_waits_for_a_new_complete_png(self):
        with tempfile.TemporaryDirectory() as root:
            directory = Path(root)
            Image.new('RGB', (20, 20)).save(directory/'Screenshot old.png')
            fresh = directory/'Screenshot new.png'
            workers = []
            def press(_):
                fresh.write_bytes(b'\x89PNG')
                def finish():
                    time.sleep(.02)
                    Image.new('RGB', (30, 30), (24, 27, 32)).save(fresh)
                worker = threading.Thread(target=finish)
                worker.start()
                workers.append(worker)
            with mock.patch.object(probe, 'key', side_effect=press):
                image = probe.capture(directory, directory/'evidence.png')
            for worker in workers:
                worker.join(timeout=2)
                self.assertFalse(worker.is_alive())
            self.assertEqual(image.size, (30, 30))
            with Image.open(directory/'evidence.png') as saved:
                saved.load()
                self.assertEqual(saved.size, image.size)

    def test_stale_screenshot_never_passes(self):
        with tempfile.TemporaryDirectory() as root:
            directory = Path(root)
            Image.new('RGB', (20, 20)).save(directory/'Screenshot old.png')
            with mock.patch.object(probe, 'key'), \
                 mock.patch.object(probe.time, 'monotonic', side_effect=[0, 0, 6]), \
                 mock.patch.object(probe.time, 'sleep'):
                with self.assertRaisesRegex(RuntimeError, 'no NEW complete screenshot'):
                    probe.capture(directory, directory/'evidence.png')


if __name__ == '__main__':
    unittest.main()
