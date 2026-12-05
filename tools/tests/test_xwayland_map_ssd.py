"""BL664's verdict measures real inspect messages, SSD pixels and NEW screenshots."""
import importlib.util
import json
from pathlib import Path
import socket
import tempfile
import threading
import unittest
from unittest import mock

from PIL import Image, ImageDraw

spec = importlib.util.spec_from_file_location(
    'xwayland_map_ssd', Path(__file__).resolve().parents[1] / 'pc3/xwayland-map-ssd.py')
probe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)


class XwaylandCheckTests(unittest.TestCase):
    def window(self):
        return {'id': 99, 'title': 'BL664-unique', 'app_id': 'XTerm', 'focused': True,
                'bounds': {'x': 80, 'y': 100, 'w': 320, 'h': 240}}

    def image(self, scale=1, missing=None, client_only=False, origin=(0, 0)):
        window = self.window()
        window['bounds']['x'] += origin[0]
        window['bounds']['y'] += origin[1]
        image = Image.new('RGB', (round(640 * scale), round(480 * scale)), (16, 19, 24))
        draw = ImageDraw.Draw(image)
        for i, color in enumerate(probe.CONTROLS):
            if missing == i:
                continue
            x = (80 + 14 + i * 19) * scale
            y = (100 - 14 if not client_only else 140) * scale
            r = 5 * scale
            draw.ellipse((x-r, y-r, x+r, y+r), fill=color)
        output = {'logical_w': 640, 'logical_h': 480,
                  'position_x': origin[0], 'position_y': origin[1]}
        return image, window, output

    def test_real_control_colors_pass_on_a_dark_desktop_at_fractional_and_integer_scales(self):
        for scale in (1, 1.25, 1.5, 2):
            for origin in ((0, 0), (-640, -100)):
                with self.subTest(scale=scale, origin=origin):
                    image, window, output = self.image(scale, origin=origin)
                    self.assertTrue(all(n >= 8 for n in probe.control_counts(image, window, output)))

    def test_approved_hover_control_colors_still_prove_decorations(self):
        image, window, output = self.image()
        for i, (normal, hover) in enumerate(zip(probe.CONTROLS, probe.HOVER_CONTROLS)):
            pixels = image.load()
            for x in range(image.width):
                for y in range(72, 100):
                    if pixels[x, y] == normal:
                        pixels[x, y] = hover
        self.assertTrue(all(n >= 8 for n in probe.control_counts(image, window, output)))

    def test_right_hand_controls_are_measured_from_the_actual_window_bounds(self):
        scale = 1.25
        image, window, output = self.image(scale)
        image.paste((16, 19, 24), (0, 0, image.width, image.height))
        draw = ImageDraw.Draw(image)
        for i, color in enumerate(probe.CONTROLS):
            x = (window['bounds']['x'] + window['bounds']['w'] - 14 - i * 19) * scale
            y = (window['bounds']['y'] - 14) * scale
            r = 5 * scale
            draw.ellipse((x-r, y-r, x+r, y+r), fill=color)
        self.assertTrue(all(n >= 8 for n in probe.control_counts(image, window, output)))

    def test_a_mapped_plain_client_with_no_decorations_cannot_pass(self):
        image, window, output = self.image()
        image.paste((16, 19, 24), (0, 0, image.width, image.height))
        with self.assertRaisesRegex(RuntimeError, 'SSD controls missing'):
            probe.control_counts(image, window, output)

    def test_each_of_the_three_controls_is_required(self):
        for missing in range(3):
            with self.subTest(missing=missing):
                with self.assertRaisesRegex(RuntimeError, 'SSD controls missing'):
                    probe.control_counts(*self.image(missing=missing))

    def test_client_content_colors_never_substitute_for_titlebar_controls(self):
        with self.assertRaisesRegex(RuntimeError, 'SSD controls missing'):
            probe.control_counts(*self.image(client_only=True))

    def test_invalid_or_uncaptured_geometry_cannot_pass(self):
        image, window, output = self.image()
        with self.assertRaisesRegex(RuntimeError, 'aspect'):
            probe.control_counts(image.resize((800, 480)), window, output)
        window['bounds']['y'] = 5
        with self.assertRaisesRegex(RuntimeError, 'outside'):
            probe.control_counts(image, window, output)

    def test_a_preexisting_or_unfocused_xterm_never_satisfies_the_new_launch(self):
        window = self.window()
        self.assertEqual(probe.mapped_window({'windows': [window]}, window['title']), window)
        self.assertIsNone(probe.mapped_window({'windows': [window]}, 'another-title'))
        for field, value in [('focused', False), ('minimized', True), ('app_id', 'native-app')]:
            with self.subTest(field=field):
                changed = dict(window, **{field: value})
                self.assertIsNone(probe.mapped_window({'windows': [changed]}, window['title']))

    def test_inspect_reader_sends_nothing_and_reads_the_entire_report(self):
        with tempfile.TemporaryDirectory() as root:
            path = str(Path(root) / 'inspect.sock')
            report = {'windows': [self.window()], 'large': 'x' * 100000}
            errors = []
            with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as server:
                server.bind(path)
                server.listen()

                def send():
                    try:
                        with server.accept()[0] as client:
                            client.settimeout(.03)
                            try:
                                errors.append(f'unexpected request: {client.recv(1)!r}')
                            except socket.timeout:
                                pass
                            client.sendall(json.dumps(report).encode())
                    except Exception as error:
                        errors.append(str(error))

                thread = threading.Thread(target=send)
                thread.start()
                try:
                    self.assertEqual(probe.inspect(path), report)
                finally:
                    thread.join(timeout=2)
                self.assertFalse(thread.is_alive())
                self.assertEqual(errors, [])

    def test_screenshot_requires_a_new_file_after_print(self):
        with tempfile.TemporaryDirectory() as root:
            directory = Path(root)
            old = directory / 'Screenshot old.png'
            old.write_bytes(b'old')
            new = directory / 'Screenshot new.png'
            with mock.patch.object(probe.subprocess, 'run', side_effect=lambda *a, **kw: new.write_bytes(b'new')) as press:
                self.assertEqual(probe.screenshot(directory), new)
                self.assertEqual(press.call_args.args[0][-1], 'Print')
            with mock.patch.object(probe.subprocess, 'run'), \
                 mock.patch.object(probe.time, 'monotonic', side_effect=[0, 0, 6]), \
                 mock.patch.object(probe.time, 'sleep'):
                with self.assertRaisesRegex(RuntimeError, 'no NEW screenshot'):
                    probe.screenshot(directory)


if __name__ == '__main__':
    unittest.main()
