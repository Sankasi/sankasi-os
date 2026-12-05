#!/usr/bin/env python3
"""Exercise the complete check with real UNIX sockets, PNGs and Tesseract OCR."""
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import unittest

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent


class TitleCheckTest(unittest.TestCase):
    def run_check(self, wrong_bar=False, stale_screenshot=False):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            runtime = root / 'run'
            (runtime / 'sankasi').mkdir(parents=True)
            (runtime / 'sankasi').mkdir()
            scripts = root / 'scripts'
            scripts.mkdir()
            shutil.copyfile(ROOT / 'pc3/check-tb6-title.sh', scripts / 'check.sh')
            shutil.copyfile(ROOT / 'pc3/bar-layout.sh', scripts / 'bar-layout.sh')
            (scripts / 'pc3-input-lock.sh').write_text('echo acquired >> "$LOCK_COUNT"\n')
            (runtime / 'sankasi/top-bar-layout.json').write_text(json.dumps([
                {'kind': 'title', 'x': 250, 'w': 300}
            ]))
            screenshots = root / 'screenshots'
            screenshots.mkdir()
            phase = root / 'phase'
            phase.write_text('terminal')
            font = ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf', 13)
            for app in ['terminal', 'files']:
                image = Image.new('RGB', (800, 600), (26, 26, 30))
                draw = ImageDraw.Draw(image)
                label = ('Wrong' if wrong_bar else app.title()) + ' — Sankasi OS'
                draw.text((400, 14), label, font=font, fill='white', anchor='mm')
                # Correct text outside the bar must never make a wrong bar pass.
                draw.text((400, 200), app.title() + ' — Sankasi OS', font=font,
                          fill='white', anchor='mm')
                image.save(root / f'{app}.png')
            if stale_screenshot:
                shutil.copyfile(root / 'terminal.png', screenshots / 'old.png')
            press = root / 'press' 
            press.write_text(f'#!{sys.executable}\n' + '''
import os, pathlib, shutil, sys, time
root = pathlib.Path(os.environ['TITLE_FIXTURE'])
if sys.argv[1] == 'Super':
    (root / 'phase').write_text({'t': 'terminal', 'f': 'files', 'e': 'files'}[sys.argv[2]])
elif sys.argv[1] == 'Print':
    if os.environ.get('TITLE_STALE') == '1': raise SystemExit(0)
    app = (root / 'phase').read_text()
    shutil.copyfile(root / (app + '.png'), root / 'screenshots' / (str(time.time_ns()) + '.png'))
else:
    raise SystemExit(2)
''')
            press.chmod(0o755)
            listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            listener.bind(str(runtime / 'sankasi/compositor.sock'))
            listener.listen()
            listener.settimeout(0.1)
            wayland = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            wayland.bind(str(runtime / 'wayland-0'))
            stop = threading.Event()
            requests = []

            def serve():
                while not stop.is_set():
                    try:
                        conn, _ = listener.accept()
                    except socket.timeout:
                        continue
                    with conn:
                        conn.settimeout(0.05)
                        try:
                            requests.append(conn.recv(4096))
                        except socket.timeout:
                            pass
                        app = phase.read_text()
                        conn.sendall(json.dumps({
                            'windows': [{'app_id': f'org.sankasi.{app}', 'focused': True,
                                         'title': app.title() + ' — Sankasi OS'}],
                            'bands': [{'kind': 'TopBar', 'bounds': {'x': 0, 'y': 0, 'w': 800, 'h': 28}}],
                            'output': {'logical_w': 800, 'logical_h': 600}
                        }).encode())

            thread = threading.Thread(target=serve)
            thread.start()
            env = dict(os.environ, XDG_RUNTIME_DIR=str(runtime), WAYLAND_DISPLAY='wayland-0',
                       TITLE_FIXTURE=str(root), TITLE_STALE=str(int(stale_screenshot)), SK_PRESS_COMMAND=str(press),
                       SANKASI_SCREENSHOT_DIR=str(screenshots),
                       SANKASI_EVIDENCE_DIR=str(root / 'evidence'), LOCK_COUNT=str(root / 'locks'))
            try:
                result = subprocess.run(['bash', str(scripts / 'check.sh')], env=env,
                                        text=True, capture_output=True, timeout=30)
                self.assertFalse(any(requests), 'inspect client must never send a request')
                self.assertEqual((root / 'locks').read_text().splitlines(), ['acquired'])
                if wrong_bar or stale_screenshot:
                    self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                    self.assertIn('FAIL tb6-title', result.stdout)
                    self.assertNotIn('PASS', result.stdout)
                else:
                    self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                    self.assertTrue(result.stdout.startswith('PASS tb6-title '), result.stdout)
                    manifest = Path(result.stdout.strip().split(' ', 2)[2])
                    data = json.loads(manifest.read_text())
                    self.assertEqual([entry['app'] for entry in data], ['terminal', 'files'])
                    for app in ['terminal', 'files']:
                        self.assertIn(app.lower(), (manifest.parent / f'{app}-ocr.txt').read_text().lower())
            finally:
                stop.set()
                thread.join()
                listener.close()
                wayland.close()

    def test_real_bar_pixels_pass(self):
        self.run_check()

    def test_expected_client_title_cannot_hide_wrong_bar_pixels(self):
        self.run_check(wrong_bar=True)

    def test_old_screenshot_cannot_satisfy_a_new_capture(self):
        self.run_check(stale_screenshot=True)


if __name__ == '__main__':
    unittest.main()
