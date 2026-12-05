#!/usr/bin/env python3
"""BL404: observe real shortcut effects and the current app-grid workspace chooser."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import socket
import subprocess
import time


NEW_WORKSPACE_KEY = 'Super_L+Control_L+='


def workspace_key(index, move=False, remove=False):
    if not 0 <= index < 9 or (move and remove):
        raise ValueError('workspace shortcut requires exactly one target from 1 through 9')
    modifier = 'Shift_L+' if move else ('Control_L+' if remove else '')
    return f'Super_L+{modifier}{index + 1}'


def inspect_report(runtime):
    with socket.socket(socket.AF_UNIX) as stream:
        stream.settimeout(2)
        stream.connect(str(runtime / 'sankasi/compositor.sock'))
        data = bytearray()
        while True:
            chunk = stream.recv(65536)
            if not chunk:
                break
            data.extend(chunk)
    return json.loads(data)


def active(report):
    rows = report.get('workspaces', [])
    if [w.get('index') for w in rows] != list(range(len(rows))):
        raise ValueError('workspace indices must be complete and unique')
    selected = [w['index'] for w in rows if w.get('active')]
    if len(selected) != 1 or selected[0] != report.get('active_workspace'):
        raise ValueError('inspect report does not identify exactly one active workspace')
    return selected[0]


def window(report, identifier):
    return next(w for w in report.get('windows', []) if w.get('id') == identifier)


def verify_move(before, after, identifier, target):
    if not window(before, identifier).get('focused'):
        raise ValueError('the test window must be focused before moving')
    if active(before) != active(after):
        raise ValueError('move shortcut switched the active workspace')
    if window(after, identifier).get('workspace') != target:
        raise ValueError(f'focused window did not move to workspace {target + 1}')
    for other in before.get('windows', []):
        if other.get('kind') != 'popup' and other.get('id') != identifier:
            if window(after, other['id']).get('workspace') != other.get('workspace'):
                raise ValueError('move shortcut changed another window')


def poll(read, predicate, reason, timeout=10):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        report = read()
        if predicate(report):
            return report
        time.sleep(.1)
    raise RuntimeError(reason)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--appgrid-x', type=int, required=True)
    parser.add_argument('--bar-y', type=int, required=True)
    args = parser.parse_args()
    here = Path(__file__).resolve().parent
    runtime = Path(os.environ.get('XDG_RUNTIME_DIR', f'/run/user/{os.getuid()}'))
    evidence = Path.home() / '.local/state/sankasi/evidence' / f'BL404-{time.time_ns()}'
    evidence.mkdir(parents=True)
    read = lambda: inspect_report(runtime)
    press = lambda chord: subprocess.run(['/usr/local/bin/sk-press', chord], check=True, timeout=15, stdout=subprocess.DEVNULL)
    original = None
    initial_count = None
    process = None
    identifier = None
    failure = None
    observations = []
    popup_open = False
    try:
        from PIL import Image, ImageChops
        before = read()
        original = active(before)
        initial_count = len(before['workspaces'])
        while len(read()['workspaces']) < 9:
            count = len(read()['workspaces'])
            press(NEW_WORKSPACE_KEY)
            poll(read, lambda r: len(r['workspaces']) == count + 1, 'workspace creation was not observed')
        # Launch our own window on workspace 1; never move a pre-existing window.
        press(workspace_key(0))
        poll(read, lambda r: active(r) == 0, 'Super_L+1 did not select workspace 1')
        old_ids = {w['id'] for w in read().get('windows', [])}
        process = subprocess.Popen(['sankasi-terminal'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        mapped = poll(read, lambda r: any(w.get('id') not in old_ids and w.get('app_id') == 'sankasi-terminal' and w.get('focused') for w in r.get('windows', [])), 'new focused Terminal did not map within ten seconds')
        identifier = next(w['id'] for w in mapped['windows'] if w['id'] not in old_ids and w.get('focused'))
        for target in range(9):
            before = read()
            if not window(before, identifier).get('focused'):
                raise RuntimeError('test Terminal lost focus before a move shortcut')
            press(workspace_key(target, move=True))
            moved = poll(read, lambda r: window(r, identifier).get('workspace') == target, 'window move was not observed')
            verify_move(before, moved, identifier, target)
            press(workspace_key(target))
            shown = poll(read, lambda r: active(r) == target and window(r, identifier).get('focused'), 'workspace switch did not show/focus the moved Terminal')
            observations.append({'target': target, 'moved': moved, 'shown': shown})
            # Bring only this window back, so the next chord has the same precondition.
            press(workspace_key(0, move=True))
            poll(read, lambda r: window(r, identifier).get('workspace') == 0, 'return move did not take effect')
            press(workspace_key(0))
            poll(read, lambda r: active(r) == 0 and window(r, identifier).get('focused'), 'return workspace did not focus the test Terminal')
        # Reuse bounded fresh-PNG polling; importing it performs no live actions.
        spec = importlib.util.spec_from_file_location('capture_observer', here / 'bl673-switcher-capture.py')
        capture = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(capture)
        directory = Path.home() / 'Pictures/Screenshots'
        def shot():
            versions = capture.file_versions(directory)
            press('Print')
            return capture.fresh_print(directory, versions)[1]
        baseline = shot()
        subprocess.run(['/usr/local/bin/sk-click', 'right-click', str(args.appgrid_x), str(args.bar_y)], check=True, timeout=15, stdout=subprocess.DEVNULL)
        popup_open = True
        # bar_popup_ns identifies the current bar popups; never target a removed hub button.
        def chooser(report):
            names = subprocess.check_output(['bash', '-c', '. "$1"; bar_popup_ns', 'BL404', str(here / 'bar-layout.sh')], text=True, timeout=5).splitlines()
            return next((b for b in report.get('bands', []) if b.get('namespace') in names and 'hub' in b.get('namespace', '')), None)
        report = poll(read, lambda r: chooser(r) is not None, 'workspace chooser did not map')
        bounds = chooser(report)['bounds']
        captured = shot()
        logical_w = report['output']['logical_w']
        scale = captured.width / logical_w
        x, y, w, h = (bounds[k] for k in ('x', 'y', 'w', 'h'))
        crop = tuple(round(v * scale) for v in (x, y, x + w, y + h))
        if baseline.size != captured.size or ImageChops.difference(baseline.convert('RGB'), captured.convert('RGB')).crop(crop).getbbox() is None:
            raise RuntimeError('workspace chooser pixels did not change')
        captured.save(evidence / 'screen.png')
        cropped = captured.crop(crop).resize((round(w * scale * 3), round(h * scale * 3)))
        cropped.save(evidence / 'chooser.png')
        text = subprocess.check_output(['tesseract', str(evidence / 'chooser.png'), 'stdout', '--psm', '11', '-l', 'eng'], text=True, stderr=subprocess.PIPE, timeout=20)
        if 'WORKSPACES' not in text.upper():
            raise RuntimeError('workspace chooser heading is not visible in the captured pixels')
        (evidence / 'chooser.txt').write_text(text)
        (evidence / 'observations.json').write_text(json.dumps(observations, indent=2))
    except Exception as error:
        failure = str(error)
    finally:
        try:
            if popup_open:
                press('Escape')
            if process is not None and process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=3)
            if identifier is not None:
                poll(read, lambda r: all(w.get('id') != identifier for w in r.get('windows', [])), 'test window did not close during cleanup', timeout=5)
            if initial_count is not None:
                while len(read()['workspaces']) > initial_count:
                    rows = read()['workspaces']
                    last = rows[-1]
                    if len(rows) > 9 or last['windows'] != 0:
                        raise RuntimeError('cleanup refuses to remove a nonempty or unexpected workspace')
                    press(workspace_key(len(rows) - 1, remove=True))
                    poll(read, lambda r: len(r['workspaces']) == len(rows) - 1, 'temporary workspace removal did not take effect')
        except Exception as error:
            failure = f'{failure + "; " if failure else ""}cleanup: {error}'
        # Restore selection even if temporary-workspace cleanup failed closed.
        if original is not None:
            try:
                with socket.socket(socket.AF_UNIX) as stream:
                    stream.settimeout(2)
                    stream.connect(str(runtime / 'sankasi/launch.sock'))
                    stream.sendall(f'switch-workspace {original}\n'.encode())
                    while stream.recv(65536):
                        pass
                poll(read, lambda r: active(r) == original, 'original workspace was not restored')
            except Exception as error:
                failure = f'{failure + "; " if failure else ""}restore workspace: {error}'
    if failure:
        (evidence / 'failure.txt').write_text(failure)
        print(f'FAIL BL404 {failure}; evidence={evidence}')
        return 1
    print(f'PASS BL404 {evidence}')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
