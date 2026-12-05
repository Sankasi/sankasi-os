#!/usr/bin/env python3
"""Measure one window's actual button rings in resting, hover and inactive frames."""
import json
import math
import os
from pathlib import Path
import socket
import statistics
import subprocess
import time


def luma(rgb):
    return sum(a * b for a, b in zip(rgb, (.2126, .7152, .0722)))


def measure(image, buttons, logical_width):
    if logical_width <= 0 or len(buttons) != 3:
        raise ValueError("expected output geometry and exactly three title-bar buttons")
    scale = image.size[0] / logical_width
    values = []
    for button in buttons:
        if button['w'] <= 0 or button['h'] <= 0:
            raise ValueError("empty button rectangle")
        cx, cy = button['x'] + button['w'] / 2, button['y'] + button['h'] / 2
        pixels = []
        # Ring samples avoid centre glyphs; grim excludes the pointer image.
        for angle in range(0, 360, 45):
            radians = math.radians(angle)
            x = round((cx + 4.5 * math.cos(radians)) * scale)
            y = round((cy + 4.5 * math.sin(radians)) * scale)
            if not (0 <= x < image.size[0] and 0 <= y < image.size[1]):
                raise ValueError("button ring falls outside captured output")
            pixels.append(image.getpixel((x, y))[:3])
        values.append(tuple(statistics.median(p[i] for p in pixels) for i in range(3)))
    return values


def verify(rest, hover, inactive):
    if any(len(frame) != 3 for frame in (rest, hover, inactive)):
        raise ValueError("all three buttons must be measured in all three states")
    changes = []
    for index, (a, h, i) in enumerate(zip(rest, hover, inactive)):
        if not all(math.isfinite(v) and 0 <= v <= 255 for rgb in (a, h, i) for v in rgb):
            raise ValueError("invalid measured channel")
        if max(a) - min(a) < 30:
            raise ValueError(f"button {index}: resting circle is absent or not coloured")
        lift = luma(h) - luma(a)
        if lift < 3:
            raise ValueError(f"button {index}: hover did not brighten circle (lift={lift:.2f})")
        dim = luma(a) - luma(i)
        chroma = max(i) - min(i)
        if dim < 10 and chroma >= (max(a) - min(a)) * .8:
            raise ValueError(f"button {index}: inactive circle was not muted")
        if luma(i) < 5:
            raise ValueError(f"button {index}: inactive circle disappeared")
        changes.append({'hover_lift': lift, 'inactive_dim': dim})
    return changes


def inspect():
    runtime = Path(os.environ.get('XDG_RUNTIME_DIR', f'/run/user/{os.getuid()}'))
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as stream:
        stream.settimeout(2)
        stream.connect(str(runtime / 'sankasi/compositor.sock'))
        data = bytearray()
        while True:
            chunk = stream.recv(65536)
            if not chunk:
                break
            data.extend(chunk)
    return json.loads(data)


def wait_new_window(old_ids, app_id, process):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        window = next((w for w in inspect().get('windows', []) if w['id'] not in old_ids
                       and w.get('app_id') == app_id and w.get('focused') and not w.get('minimized')), None)
        if window:
            return window['id']
        if process.poll() is not None:
            raise RuntimeError(f'{app_id} exited before mapping')
        time.sleep(.1)
    raise RuntimeError(f'new focused {app_id} window not observed within 10 seconds')



def desk_report():
    runtime = runtime_dir()
    path = runtime / 'desk-state.json'
    before = json.loads(path.read_text()).get('seq') if path.exists() else None
    (runtime / 'desk-state.request').touch()
    deadline = time.monotonic() + 3
    while time.monotonic() < deadline:
        try:
            report = json.loads(path.read_text())
            if report.get('seq') != before:
                return report
        except (FileNotFoundError, json.JSONDecodeError):
            pass
        time.sleep(.05)
    raise RuntimeError('fresh button geometry was not published within three seconds')


def main():
    import wn_frame_lib as frames
    evidence = Path.home() / '.local/state/sankasi/evidence' / f'BL666-{time.time_ns()}'
    evidence.mkdir(parents=True)
    processes = []
    try:
        if not Path('/etc/sankasi/test-input').exists():
            raise RuntimeError('test-input must publish actual title-bar button rectangles')
        def keys(key):
            subprocess.run(['/usr/local/bin/sk-press', key], check=True, timeout=15, stdout=subprocess.DEVNULL)
        def launch(binary):
            old = {w['id'] for w in inspect().get('windows', [])}
            process = subprocess.Popen([binary], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            processes.append(process)
            return wait_new_window(old, binary, process)
        def target():
            desk = desk_report()
            window = next(w for w in desk['windows'] if w['id'] == first)
            report = inspect()
            actual = next(w for w in report['windows'] if w['id'] == first)
            if not window.get('chrome') or window.get('minimized') or window.get('occluded'):
                raise RuntimeError('target title bar is not visible')
            if window.get('focused') != actual.get('focused'):
                raise RuntimeError('desk snapshot and inspect focus disagree')
            (evidence / f'inspect-{len(list(evidence.glob("inspect-*.json")))}.json').write_text(json.dumps(report, indent=2))
            return desk, window
        def move(desk, x, y):
            subprocess.run(['python3', frames.CLICK, 'move', str(round(x * 1920 / desk['output']['w'])),
                            str(round(y * 1080 / desk['output']['h']))], check=True, timeout=15, stdout=subprocess.DEVNULL)
            time.sleep(.3)  # settle the full 140 ms hover/focus transitions
            observed = desk_report()['cursor']
            if abs(observed[0] - x) > 3 or abs(observed[1] - y) > 3:
                raise RuntimeError('pointer did not reach measured location')
        def capture(name, want_focus):
            desk, window = target()
            if bool(window.get('focused')) != want_focus:
                raise RuntimeError(f'{name}: required focus state was not observed')
            geometry = window['buttons']
            image, path = frames.shot(str(evidence / name))
            if abs(image.size[0] / desk['output']['w'] - image.size[1] / desk['output']['h']) > .01:
                raise RuntimeError('capture is not a single output matching the measured geometry')
            after, current = target()
            if current['buttons'] != geometry or bool(current.get('focused')) != want_focus:
                raise RuntimeError('window geometry or focus changed during capture')
            return measure(image, geometry, desk['output']['w'])
        first = launch('sankasi-terminal')
        keys('Super+Left')
        keys('Escape')  # dismiss optional Snap Assist before sampling
        time.sleep(.3)
        desk, window = target()
        # Park inside the target's content so pointer-over-bar never affects the baseline.
        move(desk, window['x'] + window['w'] / 2, window['y'] + window['h'] / 2)
        rest = capture('rest.png', True)
        desk, window = target()
        close = window['buttons'][2]
        move(desk, close['x'] + close['w'] / 2, close['y'] + close['h'] / 2)
        hover = capture('hover.png', True)
        desk, window = target()
        move(desk, window['x'] + window['w'] / 2, window['y'] + window['h'] / 2)
        second = launch('sankasi-files')
        keys('Super+Right')
        keys('Escape')
        time.sleep(.3)
        inactive = capture('inactive.png', False)
        changes = verify(rest, hover, inactive)
        (evidence / 'measurements.json').write_text(json.dumps(dict(window=first, peer=second,
            rest=rest, hover=hover, inactive=inactive, changes=changes), indent=2))
        print(f'PASS BL666 {evidence}')
        return 0
    except Exception as error:
        (evidence / 'failure.txt').write_text(str(error))
        print(f'FAIL BL666 {error}; evidence={evidence}')
        return 1
    finally:
        for process in reversed(processes):
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=3)


if __name__ == '__main__':
    raise SystemExit(main())
