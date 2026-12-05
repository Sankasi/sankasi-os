"""Exercise BL639's real image analysis, geometry and read-only inspect reader."""
import importlib.util
from pathlib import Path
import socket
import tempfile
import threading
import unittest
from unittest import mock
import os
import json

from PIL import Image, ImageFilter

HELPER = Path(__file__).resolve().parents[1] / 'pc3/ssd-glass.py'
spec = importlib.util.spec_from_file_location('ssd_glass', HELPER)
glass = importlib.util.module_from_spec(spec)
spec.loader.exec_module(glass)


def crops(blur=True, opaque=False, solid=True, dark=True):
    result = {}
    for label in ('dark', 'bright', 'stripe-a', 'stripe-b', 'solid-dark', 'solid-bright'):
        bg = Image.new('RGB', (160, 40), (240,)*3 if label.endswith('bright') else (16,)*3)
        if label.startswith('stripe'):
            for x in range(160):
                v = 240 if (x // 4 + (label == 'stripe-b')) % 2 else 16
                for y in range(40):
                    bg.putpixel((x, y), (v,)*3)
            if blur:
                bg = bg.filter(ImageFilter.GaussianBlur(16))
        # Neutral bar material: 5% lift then 85% luma adaptation. Simulate
        # approved dark/light chrome rather than old unadapted transparency.
        def adapt(v):
            v = round(v + (255-v)*.05)
            if dark and v > 66:
                v = round(v + (66-v)*.85)
            if not dark and v < 178:
                v = round(v + (178-v)*.85)
            return v
        sharp_bg = bg.copy()
        bg = bg.point(adapt)
        alpha = 1 if opaque or (label.startswith('solid') and solid) else (.88 if dark else .90)
        under = Image.blend(sharp_bg, bg, alpha)
        result[label] = Image.blend(under, Image.new('RGB', bg.size, (28,)*3), alpha).crop((30, 10, 130, 30))
    return result


class SsdGlassCheckTests(unittest.TestCase):
    def test_frosted_decoration_passes_with_measured_transmission_and_blur(self):
        for dark in (True, False):
            metrics = glass.assess(crops(dark=dark))
            self.assertGreaterEqual(metrics['uniform_response'], 5)
            self.assertEqual(metrics['solid_response'], 0)

    def test_opaque_mid_luminance_titlebar_cannot_pass_as_glass(self):
        with self.assertRaisesRegex(RuntimeError, 'no observed SSD'):
            glass.assess(crops(opaque=True))

    def test_transparency_without_blur_fails(self):
        with self.assertRaisesRegex(RuntimeError, 'sharp stripe'):
            glass.assess(crops(blur=False))

    def test_nonopaque_accessibility_fallback_fails(self):
        with self.assertRaisesRegex(RuntimeError, 'did not make SSD opaque'):
            glass.assess(crops(solid=False))

    def test_inspect_geometry_targets_titlebar_above_client_at_two_scales(self):
        for scale in (1, 1.25, 2):
            output = dict(primary=True, scale=scale, physical_w=round(800*scale), physical_h=round(600*scale), logical_w=800, position_x=-800, position_y=0)
            box = glass.title_region({'outputs': [output]}, {'bounds': dict(x=-700, y=180, w=400, h=200)}, (output['physical_w'], output['physical_h']))
            self.assertEqual(box, tuple(round(v*scale) for v in (140, 155, 200, 160)))
            self.assertGreater(box[1], 40*scale)  # Old check sampled the screen top.

    def test_other_output_screenshot_and_fullscreen_preconditions_fail(self):
        output = dict(primary=True, scale=1, physical_w=800, physical_h=600, logical_w=800, position_x=0, position_y=0)
        report = {'outputs': [output]}
        window = {'bounds': dict(x=10, y=28, w=400, h=200)}
        with self.assertRaisesRegex(RuntimeError, 'not the inspected'):
            glass.title_region(report, window, (1600, 600))
        with self.assertRaisesRegex(RuntimeError, 'normal primary-output'):
            glass.title_region(report, window, (800, 600))

    def test_live_config_write_preserves_unrelated_keys_and_exact_restore_bytes(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / 'desktop.json'
            original = b'{ "allow_user_screencopy": true, "wallpaper": "original" }\n'
            path.write_bytes(original)
            import json
            cfg = json.loads(original)
            cfg.update(wallpaper='controlled', reduce_transparency=True)
            glass.write_config(path, json.dumps(cfg).encode())
            self.assertTrue(json.loads(path.read_bytes())['allow_user_screencopy'])
            glass.write_config(path, original)
            self.assertEqual(path.read_bytes(), original)
            self.assertEqual(list(Path(tmp).iterdir()), [path])

    def test_runtime_failure_restores_config_and_removes_only_private_wallpapers(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            config = home / 'config/sankasi/desktop.json'
            config.parent.mkdir(parents=True)
            original = b'{ "allow_user_screencopy": true, "wallpaper": "original" }\n'
            config.write_bytes(original)
            walls = home / 'data/backgrounds'
            walls.mkdir(parents=True)
            sentinel = walls / 'keep.png'
            sentinel.write_bytes(b'untouched')
            output = dict(primary=True, name='DP-1', scale=1, physical_w=800, physical_h=600, logical_w=800, logical_h=600, position_x=0, position_y=0)
            window = dict(id=639, app_id='sankasi-terminal', focused=True, bounds=dict(x=100, y=180, w=400, h=200))
            def report(_path):
                cfg = json.loads(config.read_bytes())
                return dict(outputs=[output], windows=[window], wallpaper=dict(resolved=cfg['wallpaper']))
            def wait(fn, _seconds, reason):
                if 'screenshot' in reason:
                    raise RuntimeError('injected screenshot failure')
                return fn()
            with mock.patch.dict(os.environ, XDG_CONFIG_HOME=str(home/'config'), XDG_DATA_HOME=str(home/'data')), mock.patch.object(glass.Path, 'home', return_value=home), mock.patch.object(glass, 'inspect', side_effect=report), mock.patch.object(glass, 'wait_for', side_effect=wait), mock.patch.object(glass.subprocess, 'run'), mock.patch.object(glass.time, 'sleep'), mock.patch.object(glass.signal, 'signal'), mock.patch('builtins.print') as printed:
                glass.main()
            self.assertEqual(config.read_bytes(), original)
            self.assertEqual(list(walls.iterdir()), [sentinel])
            self.assertEqual(sentinel.read_bytes(), b'untouched')
            printed.assert_called_once()
            self.assertIn('FAIL bl639', printed.call_args.args[0])
            evidence = list((home/'.local/state/sankasi/evidence').glob('*/evidence.json'))
            self.assertEqual(json.loads(evidence[0].read_bytes())['reason'], 'injected screenshot failure')

    def test_read_only_inspect_does_not_send_a_request(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / 'inspect.sock'
            server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            server.bind(str(path))
            server.listen()
            received = []
            def serve():
                conn, _ = server.accept()
                with conn:
                    conn.sendall(b'{"windows": []}\n')
                    received.append(conn.recv(1))
            thread = threading.Thread(target=serve)
            thread.start()
            try:
                self.assertEqual(glass.inspect(path), {'windows': []})
                thread.join(2)
                self.assertFalse(thread.is_alive())
                self.assertEqual(received, [b''])
            finally:
                server.close()


if __name__ == '__main__':
    unittest.main()
