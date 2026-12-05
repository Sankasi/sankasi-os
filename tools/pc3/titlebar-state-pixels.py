#!/usr/bin/env python3
"""Measure hover brightening and inactive muting of one real SSD across three captures."""
import importlib.util
import json
import math
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import time
import uuid

spec = importlib.util.spec_from_file_location('xwayland_probe', Path(__file__).with_name('xwayland-map-ssd.py'))
base = importlib.util.module_from_spec(spec)
spec.loader.exec_module(base)
ROW = 'BL666'


def median_rgb(image, points):
    pixels = image.convert('RGB')
    return [round(statistics.median(pixels.getpixel(point)[c] for point in points)) for c in range(3)]


def locate(image, window, output):
    sx, sy = image.width / output['logical_w'], image.height / output['logical_h']
    if abs(sx - sy) > .02:
        raise ValueError('screenshot aspect does not match the primary output')
    bounds = window['bounds']
    x = bounds['x'] - output.get('position_x', 0)
    y = bounds['y'] - output.get('position_y', 0)
    box = [round(x*sx), round((y-28)*sy), round((x+bounds['w'])*sx), round(y*sy)]
    if box[0] < 0 or box[1] < 0 or box[2] > image.width or box[3] > image.height:
        raise ValueError('owned window titlebar is outside the captured primary output')
    pixels = image.convert('RGB')
    caps, centers = [], []
    for color in base.CONTROLS:
        mask = [(px, py) for py in range(box[1], box[3]) for px in range(box[0], box[2])
                if all(abs(pixels.getpixel((px, py))[c]-color[c]) <= 16 for c in range(3))]
        if len(mask) < 8*sx*sy:
            raise ValueError(f'an actual active SSD control is missing: {color}')
        x0, x1 = min(p[0] for p in mask), max(p[0] for p in mask)
        y0, y1 = min(p[1] for p in mask), max(p[1] for p in mask)
        if not (6 <= (x1-x0+1)/sx <= 18 and 6 <= (y1-y0+1)/sy <= 18):
            raise ValueError('colored pixels do not form an individual SSD control')
        caps.append([p for p in mask if p[1] <= y0+(y1-y0)*.2])
        centers.append(((x0+x1)/2/sx, (y0+y1)/2/sy))
    # A plain strip at the same height as the caps; outside the accent ribbon.
    bgx, bgy = round((x+bounds['w']/2)*sx), round((y-18)*sy)
    background = [(px, py) for py in range(bgy-1, bgy+2) for px in range(bgx-2, bgx+3)]
    return {'caps': caps, 'centers': centers, 'background': background, 'size': image.size}


def measure(image, geometry):
    if image.size != geometry['size']:
        raise ValueError('the output changed size during the measurement')
    return {'controls': [median_rgb(image, points) for points in geometry['caps']],
            'background': median_rgb(image, geometry['background'])}


def luminance(rgb):
    return sum(a*b for a, b in zip(rgb, (.2126, .7152, .0722)))


def verify(active, hover, inactive):
    result = []
    for i, (normal, over, muted) in enumerate(zip(active['controls'], hover['controls'], inactive['controls'])):
        lift = luminance(over)-luminance(normal)
        normal_contrast = math.dist(normal, active['background'])
        muted_contrast = math.dist(muted, inactive['background'])
        if lift <= 5:
            raise ValueError(f'control {i} does not brighten on actual hover: delta={lift:.2f}')
        if math.dist(normal, muted) <= 12:
            raise ValueError(f'control {i} keeps the same pixels after losing focus')
        if muted_contrast < 8 or muted_contrast >= normal_contrast*.9:
            raise ValueError(f'control {i} is invisible or not muted: active contrast={normal_contrast:.2f}, inactive={muted_contrast:.2f}')
        result.append({'hover_lift': lift, 'active_contrast': normal_contrast, 'inactive_contrast': muted_contrast})
    if len(result) != 3:
        raise ValueError('all three controls must be measured')
    return result


def key(name):
    subprocess.run(['sudo', '-n', '/usr/local/bin/sk-press', '--settle', '.3', name],
                   check=True, timeout=15, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)


def pointer(action, x, y):
    tool = shutil.which('sk-click')
    if not tool:
        raise RuntimeError('the sk-click input helper is missing')
    subprocess.run(['sudo', '-n', tool, action, str(round(x)), str(round(y))],
                   check=True, timeout=15, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)


def capture(directory, destination):
    from PIL import Image
    before = {p: (p.stat().st_mtime_ns, p.stat().st_size) for p in directory.glob('Screenshot*.png')}
    key('Print')
    deadline = time.monotonic()+5
    while time.monotonic() < deadline:
        for path in directory.glob('Screenshot*.png'):
            if (path.stat().st_mtime_ns, path.stat().st_size) == before.get(path):
                continue
            try:
                with Image.open(path) as image:
                    image.load()
                    complete = image.convert('RGB')
                shutil.copy2(path, destination)
                return complete
            except OSError:
                pass
        time.sleep(.1)
    raise RuntimeError('Print produced no NEW complete screenshot within five seconds')


def primary(report):
    outputs = report.get('outputs') or [report['output']]
    return next((o for o in outputs if o.get('primary') and o.get('active', True)), outputs[0])


def focus(sock, title, process, window, output):
    bounds = window['bounds']
    pointer('click', bounds['x']-output.get('position_x', 0)+bounds['w']/2,
            bounds['y']-output.get('position_y', 0)+bounds['h']/2)
    return base.wait_window(sock, title, process)


def main():
    children, evidence = [], None
    try:
        if int(os.environ['OUT_W']) < 640 or int(os.environ['WORK_H']) < 240:
            raise RuntimeError('the work area cannot contain two minimum-size tiled windows')
        runtime = Path(os.environ.get('XDG_RUNTIME_DIR') or f'/run/user/{os.getuid()}')
        sock = runtime/'sankasi/compositor.sock'
        display = (runtime/'sankasi/xwayland-display').read_text().strip()
        xterm = shutil.which('xterm')
        if not xterm or not display.startswith(':'):
            raise RuntimeError('a real xterm and compositor XWayland DISPLAY are required')
        evidence = Path.home()/'.local/state/sankasi/evidence'/f'bl666-{uuid.uuid4().hex}'
        evidence.mkdir(parents=True)
        windows = []
        for i, snap in enumerate(('Super+Left', 'Super+Right')):
            title = f'BL666-{uuid.uuid4().hex}'
            with (evidence/f'xterm-{i}.log').open('wb') as log:
                process = subprocess.Popen([xterm, '-title', title, '-geometry', '48x12', '-e', '/bin/sleep', '120'],
                                           env=dict(os.environ, DISPLAY=display), stdout=subprocess.DEVNULL, stderr=log)
            children.append(process)
            base.wait_window(sock, title, process)
            key(snap)
            report, window = base.wait_window(sock, title, process)
            windows.append((title, window))
        output = primary(report)
        a, b = (w[1]['bounds'] for w in windows)
        if a['x']+a['w'] > b['x'] and b['x']+b['w'] > a['x']:
            raise RuntimeError('the two owned windows did not tile separately')
        report, window = focus(sock, windows[0][0], children[0], windows[0][1], output)
        bounds = window['bounds']
        shots = Path.home()/'Pictures/Screenshots'
        normal = capture(shots, evidence/'active.png')
        geometry = locate(normal, window, output)
        active = measure(normal, geometry)
        pointer('move', *geometry['centers'][0])
        base.wait_window(sock, windows[0][0], children[0])
        hovered = capture(shots, evidence/'hover.png')
        hovered_report = base.inspect(sock)
        hovered_window = next(w for w in hovered_report['windows'] if w['id'] == window['id'])
        if not hovered_window.get('focused') or hovered_window['bounds'] != bounds:
            raise RuntimeError('hover measurement lost the owned window or its geometry')
        focus(sock, windows[1][0], children[1], windows[1][1], output)
        dimmed = capture(shots, evidence/'inactive.png')
        inactive_report = base.inspect(sock)
        inactive_window = next(w for w in inactive_report['windows'] if w['id'] == window['id'])
        if inactive_window.get('focused') or inactive_window['bounds'] != bounds:
            raise RuntimeError('the measured window did not become inactive at the same geometry')
        hover, inactive = measure(hovered, geometry), measure(dimmed, geometry)
        result = verify(active, hover, inactive)
        for label, value in [('active-inspect', report), ('hover-inspect', hovered_report), ('inactive-inspect', inactive_report)]:
            (evidence/f'{label}.json').write_text(json.dumps(value, indent=2))
        (evidence/'result.json').write_text(json.dumps({'active': active, 'hover': hover, 'inactive': inactive, 'measurements': result}, indent=2))
        print(f'PASS {ROW} {evidence}')
        return 0
    except Exception as error:
        if evidence is not None:
            (evidence/'failure.txt').write_text(str(error))
        print(f'FAIL {ROW} {error}; evidence={evidence}')
        return 1
    finally:
        for process in children:
            base.stop(process)


if __name__ == '__main__':
    raise SystemExit(main())
