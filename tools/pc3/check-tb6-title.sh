#!/usr/bin/env bash
# BL191: prefer the native bar inspection tree; older bars use measured OCR.
# OCR requires python3-pil and tesseract-ocr-eng; both paths use sk-press.
# The coordinator runs this on the test machine; builders test it with local socket/image fixtures.
set -euo pipefail
ROW=tb6-title
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=$XDG_RUNTIME_DIR/bus}"
for library in pc3-input-lock.sh bar-layout.sh; do
    if ! test -f "$SCRIPT_DIR/$library"; then
        echo "FAIL $ROW missing library $SCRIPT_DIR/$library"; exit 1
    fi
done
. "$SCRIPT_DIR/pc3-input-lock.sh"
. "$SCRIPT_DIR/bar-layout.sh"
export -f bx
export BAR_LAYOUT_FILE
export TB6_SCRIPT_DIR="$SCRIPT_DIR"
python3 - <<'PY'
import datetime
import json
import os
from pathlib import Path
import re
import runpy
import shlex
import shutil
import socket
import subprocess
import sys
import time

ROW = 'tb6-title'
run = Path(os.environ['XDG_RUNTIME_DIR'])
screenshots = Path(os.environ.get('SANKASI_SCREENSHOT_DIR', str(Path.home() / 'Pictures/Screenshots')))
evidence_root = Path(os.environ.get('SANKASI_EVIDENCE_DIR', str(Path.home() / '.local/state/sankasi/evidence')))
press = shlex.split(os.environ.get('SK_PRESS_COMMAND', 'sudo -n /usr/local/bin/sk-press'))
ocr = os.environ.get('TESSERACT', 'tesseract')
observer_path = Path(os.environ['TB6_SCRIPT_DIR']) / 'tb6-title-observe.py'
observer = runpy.run_path(str(observer_path)) if observer_path.is_file() else None


def report():
    # The inspect endpoint sends one JSON report then closes. Never send requests.
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
        sock.settimeout(2)
        sock.connect(str(run / 'sankasi/compositor.sock'))
        chunks = []
        while True:
            chunk = sock.recv(65536)
            if not chunk:
                break
            chunks.append(chunk)
            if sum(map(len, chunks)) > 8 * 1024 * 1024:
                raise RuntimeError('inspect report exceeds 8 MiB')
    return json.loads(b''.join(chunks))


def key(*keys):
    # BL4238: timeout raised from 5 s to 10 s — standalone sk-press can take
    # up to ~7.5 s when the daemon is not running (settle + hold + sudo overhead);
    # the daemon path is sub-second but we cannot assume it is always active.
    subprocess.run([*press, *keys], check=True, timeout=10, stdout=subprocess.DEVNULL)


def focused(app):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        data = report()
        if any(w.get('focused') and app in (w.get('app_id') or '').lower()
               for w in data.get('windows', [])):
            return data
        time.sleep(0.1)
    raise RuntimeError(f'{app} window did not become focused within 10 seconds')


def screenshot():
    before = set(screenshots.glob('*.png'))
    key('Print')
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        for path in sorted(set(screenshots.glob('*.png')) - before):
            try:
                with Image.open(path) as source:
                    source.load()
                    return path, source.convert('RGB')
            except OSError:
                pass  # The screenshot may still be being written.
        time.sleep(0.1)
    raise RuntimeError('Print produced no NEW readable screenshot within 5 seconds')


try:
    if not press or not shutil.which(press[0]):
        raise RuntimeError('sk-press command is unavailable')
    if not (run / os.environ['WAYLAND_DISPLAY']).is_socket():
        raise RuntimeError('Wayland session socket is missing')
    evidence = evidence_root / (ROW + '-' + datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%dT%H%M%S') + f'-{time.time_ns()}')
    evidence.mkdir(parents=True)
    results = []
    for app, shortcut in [('terminal', 't'), ('files', 'e')]:
        key('Super', shortcut)
        data = focused(app)
        if observer is not None:
            deadline = time.monotonic() + 10
            declared = False
            observation = None
            last_error = 'native title tree unavailable'
            while time.monotonic() < deadline:
                declared = declared or any(b.get('kind') == 'TopBar' and b.get('a11y', {}).get('tree')
                                           for b in data.get('bands', []))
                try:
                    observation = observer['observed_title'](data, app.title())
                    break
                except (ValueError, TypeError, KeyError) as error:
                    last_error = str(error)
                time.sleep(.1)
                data = observer['inspect'](run / 'sankasi/compositor.sock', 2)
            if observation is not None:
                (evidence / f'{app}-inspect.json').write_text(json.dumps(data, indent=2))
                (evidence / f'{app}-title.json').write_text(json.dumps(observation, ensure_ascii=False, indent=2))
                results.append({'app': app, 'title': observation['title'], 'source': 'inspect'})
                continue
            if declared:
                raise RuntimeError(f'{app} declared bar title failed: {last_error}; evidence: {evidence}')
        # Retain the measured OCR path for older bars that declare no tree.
        from PIL import Image, ImageOps, ImageStat
        if not shutil.which(ocr):
            raise RuntimeError('old bar has no inspection tree; tesseract-ocr and tesseract-ocr-eng are required for OCR')
        bars = [b for b in data.get('bands', []) if b.get('kind') == 'TopBar']
        if not bars:
            raise RuntimeError('inspect report contains no TopBar band')
        # Take positions from the shared layout library, never fixed screen x.
        centre = int(subprocess.check_output(['bash', '-c', 'bx title'], text=True))
        layout = json.loads(Path(os.environ['BAR_LAYOUT_FILE']).read_text())
        title = next(e for e in layout if e.get('kind') == 'title')
        path, image = screenshot()
        shutil.copyfile(path, evidence / f'{app}-screen.png')
        bounds = bars[0]['bounds']
        output = data.get('output', {})
        logical_width = output.get('logical_w', output.get('w'))
        if not logical_width:
            raise RuntimeError('inspect report has no logical output width')
        scale = image.width / logical_width
        half_width = title['w'] / 2 + 8
        crop = image.crop((max(0, round((centre - half_width) * scale)),
                           max(0, round(bounds['y'] * scale)),
                           min(image.width, round((centre + half_width) * scale)),
                           min(image.height, round((bounds['y'] + bounds['h']) * scale))))
        crop = crop.resize((crop.width * 4, crop.height * 4), Image.Resampling.LANCZOS)
        gray = ImageOps.autocontrast(crop.convert('L'))
        if ImageStat.Stat(gray).mean[0] < 128:
            gray = ImageOps.invert(gray)
        crop_path = evidence / f'{app}-title.png'
        gray.save(crop_path)
        text = subprocess.check_output([ocr, str(crop_path), 'stdout', '--psm', '7', '-l', 'eng'],
                                       text=True, timeout=15, stderr=subprocess.PIPE).strip()
        (evidence / f'{app}-inspect.json').write_text(json.dumps(data, indent=2))
        (evidence / f'{app}-ocr.txt').write_text(text + '\n')
        if not re.search(rf'\b{app}\b\s*[-–—]\s*Sankasi\s+OS\b', text, re.IGNORECASE):
            raise RuntimeError(f'{app} centre title OCR was {text!r}; evidence: {evidence}')
        results.append({'app': app, 'title': text, 'screenshot': str(path)})
    manifest = evidence / 'result.json'
    manifest.write_text(json.dumps(results, indent=2))
    print(f'PASS {ROW} {manifest}')
except Exception as error:
    print(f'FAIL {ROW} {error}')
    sys.exit(1)
PY
