#!/usr/bin/env python3
"""BL646 live evidence: selection moves between two real Files rows.

The caller owns the input lock. Start a separate Files window, navigate to a
private two-file fixture, and restore persisted app state after closing it.
"""
import importlib.util
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import tempfile
import time
import uuid

from PIL import Image

_spec = importlib.util.spec_from_file_location('ssd_glass_check', Path(__file__).with_name('ssd-glass.py'))
common = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(common)
ROW = 'bl646-files-selection-shape'


def rows(window):
    nodes = window.get('a11y', {}).get('tree', {}).get('children', [])
    headers = {n.get('name'): n for n in nodes}
    name = headers.get('Sort by Name')
    last = headers.get('Sort by Date')
    if not name or not last or name['y'] != last['y']:
        raise RuntimeError('Files list header accessibility geometry is unavailable')
    # list_columns reserves a 48 px icon gutter and a 16 px trailing margin;
    # its sort hit boxes begin 4 px before the label. Rows start below it.
    x = window['bounds']['x'] + name['x'] - 36
    right = window['bounds']['x'] + last['x'] + last['w'] + 12
    y = window['bounds']['y'] + name['y'] + 26
    if right - x < 240:
        raise RuntimeError('Files list is too narrow for an unambiguous selection sample')
    return [(x, y + i*40, right-x, 36) for i in range(2)]


def assess(first, second, rectangles, output):
    expected = (output['physical_w'], output['physical_h'])
    if first.size != expected or second.size != expected:
        raise RuntimeError('screenshots do not match inspected primary output')
    scale = output['scale']
    first, second = first.convert('RGB'), second.convert('RGB')
    result = []
    for i, (x, y, width, height) in enumerate(rectangles):
        def pixel(img, dx, dy):
            px = round((x-output['position_x']+dx)*scale)
            py = round((y-output['position_y']+dy)*scale)
            if not (0 <= px < img.width and 0 <= py < img.height):
                raise RuntimeError('selection crop is outside screenshot')
            return img.getpixel((px, py))
        selected, plain = (first, second) if i == 0 else (second, first)
        a, b = pixel(selected, width/2, 4), pixel(plain, width/2, 4)
        delta = tuple(v-u for v, u in zip(a, b))
        blue_bias = delta[2]-delta[0]
        if max(abs(d) for d in delta) < 3 or blue_bias < 2:
            raise RuntimeError(f'row {i} has no observed blue selection transition: {delta}')
        corner_deltas = []
        for dx, dy in ((1, 1), (width-2, 1), (1, height-2), (width-2, height-2)):
            a, b = pixel(selected, dx, dy), pixel(plain, dx, dy)
            diff = max(abs(v-u) for v, u in zip(a, b))
            corner_deltas.append(diff)
            if diff > 1:
                raise RuntimeError(f'row {i} selection has a square or misplaced corner: {corner_deltas}')
        result.append(dict(row=i, interior_delta=delta, blue_bias=blue_bias, corner_deltas=corner_deltas))
    return result


def main(check_row=ROW, analyze=None, maximize=False):
    home = Path.home()
    sock = Path(os.environ.get('XDG_RUNTIME_DIR', f'/run/user/{os.getuid()}')) / 'sankasi/compositor.sock'
    evidence = home / '.local/state/sankasi/evidence' / f'{check_row}-{uuid.uuid4().hex}'
    evidence.mkdir(parents=True)
    shots = home / 'Pictures/Screenshots'
    shots.mkdir(parents=True, exist_ok=True)
    state = home / '.config/sankasi/files/state.json'
    original = state.read_bytes() if state.exists() else None
    process = None
    window = None
    record = {}
    try:
        def interrupted(signum, _frame):
            raise RuntimeError(f'interrupted by signal {signum}')
        signal.signal(signal.SIGTERM, interrupted)
        signal.signal(signal.SIGINT, interrupted)
        binary = shutil.which('sankasi-files') or shutil.which('sankasi-files')
        if not binary:
            raise RuntimeError('installed Files binary unavailable')
        report = common.inspect(sock)
        existing = {w['id'] for w in report['windows']}
        output = next(o for o in report['outputs'] if o['primary'])
        subprocess.run(['/usr/local/bin/sk-click', 'move', str(output['position_x']+output['logical_w']//2), str(output['position_y']+output['logical_h']//2)], check=True, timeout=3)
        process = subprocess.Popen([binary], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        window = common.wait_for(lambda: next((w for w in common.inspect(sock)['windows'] if w['id'] not in existing and w.get('focused') and 'files' in w.get('app_id', '').lower()), None), 10, 'new focused Files window did not map')
        if maximize:
            def maximized():
                current = next((w for w in common.inspect(sock)['windows'] if w['id'] == window['id']), None)
                if current and current.get('focused') and current['bounds']['w'] >= output['logical_w']-64 and current['bounds']['h'] >= output['logical_h']-84:
                    return current
                return None
            expanded = maximized()
            if not expanded:
                subprocess.run(['/usr/local/bin/sk-press', 'Super+Up'], check=True, timeout=3)
                expanded = common.wait_for(maximized, 10, 'own Files window did not maximize for complete sidebar evidence')
            window = expanded
        identity = (window['id'], window['bounds'])
        def press(key):
            current = next(w for w in common.inspect(sock)['windows'] if w['id'] == window['id'])
            if not current.get('focused') or (current['id'], current['bounds']) != identity:
                raise RuntimeError('Files focus or geometry changed during check')
            subprocess.run(['/usr/local/bin/sk-press', key], check=True, timeout=3)
        with tempfile.TemporaryDirectory(prefix='sankasi-bl646-') as tmp:
            fixture = Path(tmp)
            for name in ('a.txt', 'b.txt'):
                (fixture/name).write_text(name)
            press('Ctrl+1')
            press('Ctrl+l')
            subprocess.run(['/usr/local/bin/sk-type', str(fixture)], check=True, timeout=5)
            press('Enter')
            def ready():
                current = next(w for w in common.inspect(sock)['windows'] if w['id'] == window['id'])
                nodes = current.get('a11y', {}).get('tree', {}).get('children', [])
                return current if any(n.get('name') == f'Go to {fixture.name}' for n in nodes) and any(n.get('name') == 'Sort by Name' for n in nodes) else None
            current = common.wait_for(ready, 10, 'Files did not show the private list fixture')
            rectangles = rows(current)
            images = []
            for i, (x, y, width, height) in enumerate(rectangles):
                # Pointer selection avoids adding the keyboard focus ring.
                subprocess.run(['/usr/local/bin/sk-click', 'click', str(round(x+width/2)), str(round(y+height/2))], check=True, timeout=3)
                subprocess.run(['/usr/local/bin/sk-click', 'move', str(round(x+width/2)), str(round(y-30))], check=True, timeout=3)
                time.sleep(.25)  # Wait past the 140 ms hover/selection ease.
                before = set(shots.glob('*.png'))
                press('Print')
                shot = common.wait_for(lambda: next(iter(set(shots.glob('*.png'))-before), None), 5, 'no NEW screenshot after Print')
                if not ready():
                    raise RuntimeError('Files fixture changed before screenshot evidence')
                with Image.open(shot) as captured:
                    image = captured.convert('RGB')
                    image.save(evidence/f'row-{i}-selected.png')
                    images.append(image)
            record.update(window=current, rectangles=rectangles, output=output)
            record['measurements'] = assess(*images, rectangles, output)
            if analyze is not None:
                record['sidebar'] = analyze(*images, current, output)
            record['result'] = 'PASS'
    except Exception as exc:
        record.update(result='FAIL', reason=str(exc))
    finally:
        # Close only this check's own child, never other Files instances.
        if process is not None and process.poll() is None:
            try:
                process.terminate()
                process.wait(timeout=3)
            except (ProcessLookupError, subprocess.TimeoutExpired):
                record.update(result='FAIL', reason='own Files child did not exit during cleanup')
        if original is not None:
            state.parent.mkdir(parents=True, exist_ok=True)
            common.write_config(state, original)
        else:
            state.unlink(missing_ok=True)
        (evidence/'evidence.json').write_text(json.dumps(record, indent=2))
    if record['result'] == 'PASS':
        print(f'PASS {check_row} {evidence / "evidence.json"}')
    else:
        print(f'FAIL {check_row} {record["reason"]}; evidence={evidence / "evidence.json"}')


if __name__ == '__main__':
    main()
