#!/usr/bin/env python3
"""BL639: controlled backdrop response in an inspect-located SSD title bar.

No PC3 connection is made by importing this module. The shell entry point owns
its input lock. Configuration and private wallpapers are restored on every exit.
"""
import json
import math
import os
from pathlib import Path
import signal
import socket
import subprocess
import time
import uuid

from PIL import Image, ImageChops, ImageStat

ROW = 'bl639-ssd-glass-decorations'


def inspect(path):
    deadline = time.monotonic() + 2
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
        sock.settimeout(2)
        sock.connect(str(path))  # Read only: inspect sends its report immediately.
        data = bytearray()
        while b'\n' not in data:
            sock.settimeout(max(.001, deadline - time.monotonic()))
            chunk = sock.recv(65536)
            if not chunk:
                break
            data.extend(chunk)
            if len(data) > 8 * 1024 * 1024 or time.monotonic() >= deadline:
                raise RuntimeError('inspect report exceeded limit')
    return json.loads(data.split(b'\n')[0])


def wait_for(fn, seconds, reason):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        value = fn()
        if value:
            return value
        time.sleep(.1)
    raise RuntimeError(reason)


def title_region(report, window, image_size):
    output = next(o for o in report['outputs'] if o['primary'])
    scale = float(output['scale'])
    if not math.isfinite(scale) or scale <= 0:
        raise RuntimeError('invalid output scale')
    if tuple(image_size) != (output['physical_w'], output['physical_h']):
        raise RuntimeError('screenshot is not the inspected primary output')
    b = window['bounds']
    x = b['x'] - output['position_x']
    y = b['y'] - output['position_y']
    # bounds describe client content. SSD occupies the preceding 28 logical px.
    # Left portion avoids centred text and the right-side window controls.
    if b['w'] < 240 or x < 0 or x + b['w'] > output['logical_w'] or y < 56:
        raise RuntimeError('focused window is not a normal primary-output SSD candidate')
    box = tuple(round(v * scale) for v in (x + 40, y - 25, x + 100, y - 20))
    if box[3] > image_size[1] or box[1] < 0:
        raise RuntimeError('title bar is outside screenshot')
    return box


def difference(a, b):
    if a.size != b.size:
        raise RuntimeError('decoration geometry changed')
    return sum(ImageStat.Stat(ImageChops.difference(a.convert('RGB'), b.convert('RGB'))).mean) / 3


def assess(crops):
    uniform = difference(crops['dark'], crops['bright'])
    stripes = difference(crops['stripe-a'], crops['stripe-b'])
    solid = difference(crops['solid-dark'], crops['solid-bright'])
    metrics = dict(uniform_response=uniform, stripe_phase_response=stripes, solid_response=solid)
    # Neutral luminance adaptation plus 88/90% chrome tint yields roughly
    # 6–8 levels of uniform response; require a visible multi-level signal.
    if uniform < 3:
        raise RuntimeError(f'no observed SSD backdrop transmission: {metrics}')
    if stripes > uniform * .6:
        raise RuntimeError(f'SSD transmits sharp stripe phase without sufficient blur: {metrics}')
    if solid > 1:
        raise RuntimeError(f'reduced transparency did not make SSD opaque: {metrics}')
    return metrics


def write_config(path, data):
    """Readers must see one complete desktop document during live polling."""
    temporary = path.with_name(f'.{path.name}.bl639-{uuid.uuid4().hex}')
    try:
        temporary.write_bytes(data)
        temporary.replace(path)
    finally:
        temporary.unlink(missing_ok=True)


def main():
    home = Path.home()
    runtime = Path(os.environ.get('XDG_RUNTIME_DIR', f'/run/user/{os.getuid()}'))
    sock = runtime / 'sankasi/compositor.sock'
    config = Path(os.environ.get('XDG_CONFIG_HOME', home / '.config')) / 'sankasi/desktop.json'
    wallpapers = Path(os.environ.get('XDG_DATA_HOME', home / '.local/share')) / 'backgrounds'
    shots = home / 'Pictures/Screenshots'
    evidence = home / '.local/state/sankasi/evidence' / f'bl639-{uuid.uuid4().hex}'
    evidence.mkdir(parents=True)
    original = config.read_bytes() if config.exists() else None
    base = json.loads(original) if original else {}
    made = []
    record = {}
    try:
        def interrupted(signum, _frame):
            raise RuntimeError(f'interrupted by signal {signum}')
        signal.signal(signal.SIGTERM, interrupted)
        signal.signal(signal.SIGINT, interrupted)
        first = inspect(sock)
        output = next(o for o in first['outputs'] if o['primary'])
        subprocess.run(['/usr/local/bin/sk-click', 'move', str(output['logical_w'] // 2), str(output['logical_h'] // 2)], check=True, timeout=3)
        subprocess.run(['/usr/local/bin/sk-press', 'Super+t'], check=True, timeout=3)
        window = wait_for(lambda: next((w for w in inspect(sock)['windows'] if w.get('focused') and 'terminal' in w.get('app_id', '').lower()), None), 10, 'no focused Terminal after launch')
        identity = (window['id'], window['bounds'])
        wallpapers.mkdir(parents=True, exist_ok=True)
        config.parent.mkdir(parents=True, exist_ok=True)
        shots.mkdir(parents=True, exist_ok=True)
        crops = {}
        for label in ('dark', 'bright', 'stripe-a', 'stripe-b', 'solid-dark', 'solid-bright'):
            name = f'bl639-{uuid.uuid4().hex}'
            path = wallpapers / f'{name}.png'
            made.append(path)
            size = (output['physical_w'], output['physical_h'])
            img = Image.new('RGB', size, (240,)*3 if label.endswith('bright') else (16,)*3)
            if label.startswith('stripe'):
                phase = label == 'stripe-b'
                px = img.load()
                for x in range(size[0]):
                    v = 240 if (int(x / output['scale']) // 4 + phase) % 2 else 16
                    for y in range(size[1]):
                        px[x, y] = (v,)*3
            img.save(path)
            cfg = dict(base)
            cfg.update(wallpaper=name, reduce_motion=True, reduce_transparency=label.startswith('solid'), increased_contrast=False)
            cfg['wallpaper_per_output'] = {**base.get('wallpaper_per_output', {}), output['name']: name}
            write_config(config, json.dumps(cfg).encode())
            wait_for(lambda: inspect(sock).get('wallpaper', {}).get('resolved') == name, 5, 'controlled wallpaper was not applied')
            # Live accessibility settings poll at 1 s. Wait past that boundary,
            # then require geometry and the controlled wallpaper in every frame.
            time.sleep(1.2)
            before = set(shots.glob('*.png'))
            subprocess.run(['/usr/local/bin/sk-press', 'Print'], check=True, timeout=3)
            shot = wait_for(lambda: next(iter(set(shots.glob('*.png')) - before), None), 5, 'no NEW screenshot after Print')
            report = inspect(sock)
            current = next(w for w in report['windows'] if w['id'] == window['id'])
            if not current.get('focused') or (current['id'], current['bounds']) != identity:
                raise RuntimeError('focused window changed during measurement')
            if report.get('wallpaper', {}).get('resolved') != name:
                raise RuntimeError('wallpaper changed during measurement')
            with Image.open(shot) as captured:
                box = title_region(report, current, captured.size)
                crops[label] = captured.convert('RGB').crop(box)
                captured.save(evidence / f'{label}.png')
                crops[label].save(evidence / f'{label}-ssd.png')
            record[label] = {'window': current, 'region': box, 'wallpaper': str(path)}
        record['metrics'] = assess(crops)
        record['result'] = 'PASS'
    except Exception as exc:
        record.update(result='FAIL', reason=str(exc))
    finally:
        if original is None:
            config.unlink(missing_ok=True)
        else:
            write_config(config, original)
        for path in made:
            path.unlink(missing_ok=True)
        (evidence / 'evidence.json').write_text(json.dumps(record, indent=2))
    if record['result'] == 'PASS':
        print(f'PASS {ROW} {evidence / "evidence.json"}')
    else:
        print(f'FAIL {ROW} {record["reason"]}; evidence={evidence / "evidence.json"}')


if __name__ == '__main__':
    main()
