"""Private fixtures only: never connect to PC3 or emit real input."""
import importlib.util
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import tempfile
import threading
import unittest
import PIL
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[2]
HELPER = ROOT / "tools/pc3/bl660-trigger-check.py"
spec = importlib.util.spec_from_file_location("bl660", HELPER)
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)


def report(scale=1):
    return {"outputs": [{"primary": True, "active": True, "scale": scale,
                         "physical_w": round(320*scale), "physical_h": round(100*scale)}],
            "bands": [{"kind": "TopBar", "namespace": "sankasi-top-bar", "bounds": {"x": 0, "y": 0, "w": 320, "h": 28}}]}


class PixelEvidence(unittest.TestCase):
    def test_shifted_trigger_scaled_pixels_and_negative_controls(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name)
            for scale in [1, 1.25, 2]:
                paths = [root / f"{phase}.png" for phase in ["before", "open", "closed"]]
                for i, path in enumerate(paths):
                    img = Image.new("RGB", (round(320*scale), round(100*scale)), (10, 20, 30))
                    if i == 1:
                        ImageDraw.Draw(img).rectangle(tuple(round(v*scale) for v in (159, 0, 187, 27)), fill=(39, 58, 86))
                    img.save(path)
                result = check.measure(*paths, 173, report(scale))
                self.assertGreater(result["selected"][1], result["total"]*.9)
                # An old hard-coded top-left region must fail at this shifted x.
                with self.assertRaises(ValueError):
                    check.measure(*paths, 22, report(scale))
                # A large screenshot or unchanged selected fill is insufficient.
                with self.assertRaises(ValueError):
                    check.measure(paths[1], paths[1], paths[1], 173, report(scale))
                with self.assertRaises(ValueError):
                    check.measure(paths[0], paths[0], paths[0], 173, report(scale))
                with self.assertRaises(ValueError):
                    check.measure(paths[0], paths[1], paths[1], 173, report(scale))

    def test_live_shell_uses_one_lock_layout_and_read_only_inspection(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name)
            runtime = root / "runtime"
            (runtime / "sankasi").mkdir(parents=True)
            (root / "Pictures/Screenshots").mkdir(parents=True)
            scripts = root / "scripts"
            scripts.mkdir()
            shutil.copy(HELPER, scripts / HELPER.name)
            wrapper = ROOT / "tools/pc3/check-bl660-launcher-open-state.sh"
            shutil.copy(wrapper, scripts / wrapper.name)
            # Test libraries replace only host input/lock acquisition. The real
            # wrapper and Python checker still perform all observations.
            (scripts / "pc3-input-lock.sh").write_text('echo lock >> "$HOME/locks"\n')
            (scripts / "bar-layout.sh").write_text('bx() { test "$1" = appgrid || return 1; echo layout >> "$HOME/positions"; echo 173; }\n')
            binaries = root / "bin"
            binaries.mkdir()
            sudo = binaries / "sudo"
            sudo.write_text('#!/bin/sh\nshift\nexec "$@"\n')
            sudo.chmod(0o700)
            press = root / "press"
            press.write_text('''#!/usr/bin/env python3
import sys, json, os
from pathlib import Path
from PIL import Image, ImageDraw
root = Path(__file__).parent
key = sys.argv[1]
flag = root / 'open'
with (root / 'keys').open('a') as f: f.write(key+'\\n')
if key == 'Super_L': flag.write_text('open')
elif key == 'Escape': flag.unlink(missing_ok=True)
elif key == 'Print':
    image = Image.new('RGB', (320, 100), (10, 20, 30))
    if flag.exists() and not os.environ.get('BL660_FIXTURE_NO_FILL'): ImageDraw.Draw(image).rectangle((159, 0, 187, 27), fill=(39, 58, 86))
    images = root / 'Pictures/Screenshots'
    image.save(images / ('Screenshot '+str(len(list(images.iterdir())))+'.png'))
else: raise SystemExit(2)
''')
            press.chmod(0o700)
            # Keep the production default sk-press path in the wrapper while
            # routing only sudo's executable argument to the private fixture.
            sudo.write_text(f'#!/bin/sh\nshift\nshift\nexec "{press}" "$@"\n')
            listener = socket.socket(socket.AF_UNIX)
            listener.bind(str(runtime / "sankasi/compositor.sock"))
            listener.listen()
            listener.settimeout(.1)
            stop = threading.Event()
            errors = []
            reads = []

            def serve():
                while not stop.is_set():
                    try:
                        connection, _ = listener.accept()
                    except socket.timeout:
                        continue
                    with connection:
                        connection.settimeout(.01)
                        try:
                            data = connection.recv(64)
                            if data: errors.append(data)
                        except socket.timeout:
                            pass
                        value = report()
                        if (root / "open").exists():
                            value["bands"].append({"namespace": "sankasi-launcher"})
                        reads.append(value)
                        connection.sendall(json.dumps(value).encode())
            thread = threading.Thread(target=serve)
            thread.start()
            try:
                result = subprocess.run(["bash", str(scripts / wrapper.name), "--live"], env={**os.environ, "HOME": str(root), "PYTHONPATH": str(Path(PIL.__file__).parent.parent), "XDG_RUNTIME_DIR": str(runtime), "SCRIPT_DIR": str(scripts), "PATH": f"{binaries}:{os.environ['PATH']}"}, text=True, capture_output=True, timeout=20)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertIn("PASS BL660 ", result.stdout)
                self.assertEqual((root / "locks").read_text(), "lock\n")
                self.assertEqual((root / "positions").read_text(), "layout\n")
                self.assertFalse(errors, errors)
                self.assertGreaterEqual(len(reads), 3)
                self.assertEqual((root / "keys").read_text().splitlines().count("Print"), 3)
                evidence = next((root / ".local/state/sankasi/evidence").iterdir())
                self.assertTrue((evidence / "pixels.json").exists())
                negative = subprocess.run(["bash", str(scripts / wrapper.name), "--live"], env={**os.environ, "HOME": str(root), "PYTHONPATH": str(Path(PIL.__file__).parent.parent), "XDG_RUNTIME_DIR": str(runtime), "SCRIPT_DIR": str(scripts), "PATH": f"{binaries}:{os.environ['PATH']}", "BL660_FIXTURE_NO_FILL": "1"}, text=True, capture_output=True, timeout=20)
                self.assertNotEqual(negative.returncode, 0)
                self.assertIn("FAIL BL660", negative.stdout)
                self.assertNotIn("PASS BL660", negative.stdout)
                self.assertEqual((root / "locks").read_text(), "lock\nlock\n")
            finally:
                stop.set()
                thread.join(timeout=2)
                listener.close()


if __name__ == "__main__":
    unittest.main()
