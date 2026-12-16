#!/usr/bin/env python3
"""Record deployed shell motion, normal and reduced, using the product recorder.

Requires a coordinator-provided SHA-256 manifest and the WS2-built
bl1236_motion_scene example. Never installs/deploys, edits existing apps, or
performs package transactions. The movie is review evidence; deterministic WS2
regressions judge easing and continuity, not a claim inferred from sent input.
"""
import argparse
import hashlib
import json
import os
import re
import shutil
import socket
import stat
import subprocess
import tempfile
import time
from pathlib import Path


def require(ok, reason):
    if not ok:
        raise AssertionError(reason)


def digest(path):
    value = hashlib.sha256()
    with Path(path).open('rb') as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b''):
            value.update(chunk)
    return value.hexdigest()


def running_images():
    rows = subprocess.check_output(['ps', '-u', str(os.getuid()), '-o', 'pid=,comm='], text=True)
    names = {'compositor': 'sankasi-compositor'[:15], 'bar': 'sankasi-top-bar'[:15]}
    return {role: [Path('/proc') / pid / 'exe' for pid, comm in
                   (line.split(None, 1) for line in rows.splitlines() if line.strip()) if comm == name]
            for role, name in names.items()}


def verify_build(manifest, scene, running=None):
    paths = {'compositor': Path('/usr/bin/sankasi-compositor'),
             'bar': Path('/usr/bin/sankasi-top-bar'), 'scene': scene}
    require(isinstance(manifest.get('commit'), str) and re.fullmatch('[0-9a-f]{7,40}', manifest['commit']),
            'manifest must identify the finished implementation commit')
    require(set(manifest.get('sha256', {})) == set(paths), 'manifest must hash compositor, bar and scene')
    for name, path in paths.items():
        require(digest(path) == manifest['sha256'][name], f'{name} differs from the coordinator deployment manifest')
    running = running_images() if running is None else running
    for role in ['compositor', 'bar']:
        require(bool(running.get(role)), 'no running session ' + role)
        require(all(digest(path) == manifest['sha256'][role] for path in running[role]),
                role + ' is still running an older executable; coordinator restart is required')
    return paths


class Config:
    def __init__(self, path):
        self.path = path
        require(not path.is_symlink(), 'desktop config is a symlink; prepare a regular test config before recording')
        self.original = path.read_bytes() if path.exists() else None
        self.mode = stat.S_IMODE(path.stat().st_mode) if path.exists() else 0o600

    def write(self, content):
        self.path.parent.mkdir(parents=True, exist_ok=True)
        fd, name = tempfile.mkstemp(prefix='.bl1236-', dir=self.path.parent)
        try:
            with os.fdopen(fd, 'wb') as stream:
                os.fchmod(stream.fileno(), self.mode)
                stream.write(content)
            os.replace(name, self.path)
        finally:
            Path(name).unlink(missing_ok=True)

    def reduced(self, on):
        data = json.loads(self.path.read_bytes()) if self.path.exists() else {}
        require(isinstance(data, dict), 'desktop config must be a JSON object')
        theme = data.setdefault('theme', {})
        require(isinstance(theme, dict), 'desktop theme must be a JSON object')
        data['reduce_motion'] = on
        theme['reduce_motion'] = on
        self.write(json.dumps(data).encode())

    def restore(self):
        if self.original is None:
            self.path.unlink(missing_ok=True)
        else:
            self.write(self.original)


def inspect(runtime):
    with socket.socket(socket.AF_UNIX) as stream:
        stream.settimeout(3)
        stream.connect(str(runtime / 'sankasi/compositor.sock'))
        data = bytearray()
        while True:
            chunk = stream.recv(65536)
            if not chunk:
                break
            data.extend(chunk)
    return json.loads(data)


def poll(read, predicate, reason, timeout=10):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        result = read()
        if predicate(result):
            return result
        time.sleep(.025)
    raise AssertionError('timed out: ' + reason)


class Input:
    """One owned keyboard and absolute pointer; no per-key device setup latency."""
    def __init__(self, width, height):
        from evdev import AbsInfo, UInput
        from evdev import ecodes as e
        self.e, self.width, self.height = e, width, height
        keys = [e.KEY_LEFTMETA, e.KEY_LEFTALT, e.KEY_LEFTSHIFT, e.KEY_TAB,
                e.KEY_ESC, e.KEY_LEFT, e.KEY_RIGHT, e.KEY_S]
        self.keyboard = UInput({e.EV_KEY: keys}, name='BL1236 review keyboard')
        self.pointer = UInput({e.EV_KEY: [e.BTN_LEFT], e.EV_ABS: [
            (e.ABS_X, AbsInfo(0, 0, 32767, 0, 0, 0)),
            (e.ABS_Y, AbsInfo(0, 0, 32767, 0, 0, 0))]}, name='BL1236 review pointer')
        time.sleep(1)  # libinput learns these two devices once

    def tap(self, *keys):
        for key in keys:
            self.keyboard.write(self.e.EV_KEY, key, 1)
        self.keyboard.syn()
        time.sleep(.008)
        for key in reversed(keys):
            self.keyboard.write(self.e.EV_KEY, key, 0)
        self.keyboard.syn()
        time.sleep(.010)

    def click(self, x, y):
        self.pointer.write(self.e.EV_ABS, self.e.ABS_X, round(x * 32767 / self.width))
        self.pointer.write(self.e.EV_ABS, self.e.ABS_Y, round(y * 32767 / self.height))
        self.pointer.syn()
        time.sleep(.008)
        self.pointer.write(self.e.EV_KEY, self.e.BTN_LEFT, 1)
        self.pointer.syn()
        time.sleep(.008)
        self.pointer.write(self.e.EV_KEY, self.e.BTN_LEFT, 0)
        self.pointer.syn()
        time.sleep(.010)

    def close(self):
        self.keyboard.close()
        self.pointer.close()


def judge_probe(probe):
    stream, = probe['streams']
    num, den = map(int, stream['avg_frame_rate'].split('/'))
    require(den > 0 and num / den >= 20, 'video must encode at least 20 frames/s for motion review')
    require(float(probe['format']['duration']) >= 4, 'video is too short to review the motion phases')
    require(int(stream['width']) >= 640 and int(stream['height']) >= 360, 'recorded frame is too small')


def validate_movie(path):
    result = subprocess.run(['ffprobe', '-v', 'error', '-select_streams', 'v:0',
                             '-show_entries', 'stream=width,height,avg_frame_rate:format=duration',
                             '-of', 'json', str(path)], capture_output=True, text=True, check=True)
    probe = json.loads(result.stdout)
    judge_probe(probe)
    # Reject a frozen recorder, independently of the input/inspect action log.
    pixels = subprocess.run(['ffmpeg', '-v', 'error', '-i', str(path), '-vf', 'fps=6,scale=160:90',
                             '-pix_fmt', 'rgb24', '-f', 'rawvideo', '-'], capture_output=True, check=True).stdout
    size = 160 * 90 * 3
    frames = {hashlib.sha256(pixels[i:i + size]).digest() for i in range(0, len(pixels) - size + 1, size)}
    require(len(frames) >= 4, 'video did not capture changing screen content')
    return dict(probe=probe, distinct_sampled_frames=len(frames))


class Review:
    def __init__(self, runtime, out, device):
        self.runtime, self.out, self.device = runtime, out, device
        self.events, self.started = [], time.monotonic()
        self.recording = False
        self.capture_ui_owned = False

    def read(self):
        return inspect(self.runtime)

    def note(self, name):
        report = self.read()
        self.events.append(dict(phase=name, at_seconds=time.monotonic() - self.started, inspect=report))
        return report

    def cap(self):
        return self.read()['capture']

    def rect_click(self, rect):
        output = self.read()['output']
        scale = output['physical_w'] / output['logical_w']
        self.device.click((rect['x'] + rect['w'] / 2) / scale,
                          (rect['y'] + rect['h'] / 2) / scale)

    def start(self):
        require(self.cap()['stage'] == 'idle', 'another capture UI or recording is active')
        e = self.device.e
        self.device.tap(e.KEY_LEFTMETA, e.KEY_LEFTSHIFT, e.KEY_S)
        self.capture_ui_owned = True
        poll(self.cap, lambda c: c['stage'] == 'toolbar', 'capture toolbar')
        for name in ['record', 'screen', 'capture']:
            self.rect_click(self.cap()['buttons'][name])
            time.sleep(.2)
        poll(self.cap, lambda c: c['stage'] == 'recording', 'screen recording started')
        self.recording = True

    def stop(self, label):
        require(self.recording, 'this check owns no recording')
        self.rect_click(self.cap()['recording']['stop'])
        capture = poll(self.cap, lambda c: bool((c.get('thumb') or {}).get('path')), 'saved video', 25)
        self.recording = False
        source = Path(capture['thumb']['path'])
        require(source.suffix in ['.mp4', '.mkv', '.webm'] and source.is_file(), 'saved movie is missing')
        dest = self.out / (label + source.suffix)
        shutil.copy2(source, dest)
        result = validate_movie(dest)
        self.device.tap(self.device.e.KEY_ESC)
        poll(self.cap, lambda c: c['stage'] == 'idle', 'capture thumbnail dismissed')
        return dict(path=str(dest), **result)

    def popup(self):
        return next((b for b in self.read()['bands'] if b.get('namespace') == 'sankasi-notifications'), None)

    def actions(self, label):
        e = self.device.e
        x = float(os.environ['BL1236_NOTIFICATION_X'])
        self.device.click(x, float(os.environ['BL1236_BAR_Y']))
        popup = poll(self.popup, bool, 'notification popover mapped')
        self.note(label + ': popover open')
        # today.rs defines a 28 px tab strip at popup-local y=16. Its origin
        # and width come from the actual inspected popup, never monitor coordinates.
        bounds = popup['bounds']
        self.device.click(bounds['x'] + bounds['w'] * .75, bounds['y'] + 30)
        time.sleep(.025)
        self.device.click(bounds['x'] + bounds['w'] * .25, bounds['y'] + 30)
        time.sleep(.025)
        self.device.click(bounds['x'] + bounds['w'] * .75, bounds['y'] + 30)
        self.note(label + ': selection reversal')
        self.device.click(x, float(os.environ['BL1236_BAR_Y']))
        time.sleep(.025)
        self.device.click(x, float(os.environ['BL1236_BAR_Y']))
        # Surviving past the 80 ms close proves a real reopening, even if an
        # owned layer was reused rather than destroyed/reconfigured.
        time.sleep(.2)
        poll(self.popup, bool, 'popover still mapped after the close deadline')
        self.note(label + ': popover close/open reversal')
        self.device.tap(e.KEY_ESC)
        poll(self.popup, lambda p: p is None, 'popover closed')
        for _ in range(3):
            self.device.tap(e.KEY_LEFTALT, e.KEY_TAB)
            time.sleep(.025)
        self.note(label + ': focus reversals')
        focused = next(w for w in self.read()['windows'] if w.get('focused'))
        require(str(focused.get('app_id', '')).startswith('sankasi-motion-scene-'), 'test scene lost focus')
        identifier = focused['id']
        positions = []
        for key, right in [(e.KEY_LEFT, False), (e.KEY_RIGHT, True), (e.KEY_LEFT, False)]:
            self.device.tap(e.KEY_LEFTMETA, key)
            time.sleep(.025)
            def landed(report):
                row = next(w for w in report['windows'] if w['id'] == identifier)
                return (row['bounds']['x'] > self.device.width / 3) == right
            report = poll(self.read, landed, 'logical snap destination applied')
            positions.append(next(w['bounds'] for w in report['windows'] if w['id'] == identifier))
        require(positions[0] != positions[1] and positions[1] != positions[2], 'snap commands did not change geometry')
        require(report['motion']['reduced'] == (label == 'reduced'), 'motion setting changed unexpectedly')
        self.note(label + ': snap reversal and real progress/selection scene')
        time.sleep(4)  # fixture performs repeated 65 ms progress and selection reversals


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--manifest', type=Path, required=True)
    parser.add_argument('--scene', type=Path, required=True)
    parser.add_argument('--out', type=Path, default=Path.home() / '.local/state/sankasi/evidence' / ('bl1236-' + time.strftime('%Y%m%d-%H%M%S')))
    args = parser.parse_args()
    require(os.environ.get('_PC3_INPUT_LOCK_FD'), 'run check-bl1236-motion-video.sh, which takes the input lock once')
    args.scene = args.scene.resolve()
    manifest = json.loads(args.manifest.read_text())
    verify_build(manifest, args.scene)
    for command in ['ffmpeg', 'ffprobe']:
        require(shutil.which(command), command + ' must already be installed by the coordinator')
    runtime = Path(os.environ.get('XDG_RUNTIME_DIR', f'/run/user/{os.getuid()}'))
    report = inspect(runtime)
    output = report['output']
    require(not report['windows'], 'start on an empty desktop so no existing app layout or focus is altered')
    require(not any(b.get('namespace') == 'sankasi-notifications' for b in report['bands']),
            'close the existing notification popover before recording')
    args.out.mkdir(parents=True, exist_ok=False)
    config = Config(Path.home() / '.config/sankasi/desktop.json')
    children, review, device = [], None, None
    videos = []
    try:
        device = Input(output['logical_w'], output['logical_h'])
        review = Review(runtime, args.out, device)
        require(report['capture']['stage'] == 'idle', 'capture is already active')
        for suffix in ['a', 'b']:
            app_id = 'sankasi-motion-scene-' + suffix
            log = (args.out / (app_id + '.log')).open('w')
            child = subprocess.Popen([str(args.scene), app_id], stdout=log, stderr=log)
            log.close()
            children.append(child)
            require(digest(Path('/proc') / str(child.pid) / 'exe') == manifest['sha256']['scene'],
                    'running scene does not match the build manifest')
            poll(review.read, lambda r: any(w.get('app_id') == app_id for w in r['windows']), 'scene window mapped')
        for reduced in [False, True]:
            label = 'reduced' if reduced else 'normal'
            config.reduced(reduced)
            poll(review.read, lambda r: r['motion']['reduced'] == reduced, 'live Reduce motion applied')
            time.sleep(1.3)  # the native bar reads the live platform settings once a second
            review.start()
            review.actions(label)
            videos.append(review.stop(label))
        (args.out / 'result.json').write_text(json.dumps(dict(build=manifest, videos=videos,
            events=review.events, scope='Recorded PC3 evidence; timing/continuity judged by WS2 regressions; manual video review required'), indent=2))
    finally:
        if review:
            (args.out / 'events.json').write_text(json.dumps(review.events, indent=2))
            if review.recording:
                try:
                    review.stop('interrupted')
                except Exception:
                    pass
            if review.capture_ui_owned:
                try:
                    if review.cap()['stage'] in ['toolbar', 'picking']:
                        device.tap(device.e.KEY_ESC)
                except Exception:
                    pass
        try:
            config.restore()
        finally:
            for child in children:
                if child.poll() is None:
                    child.terminate()
                    try:
                        child.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        child.kill()
                        child.wait()
            if device:
                device.close()
    print('PASS BL1236 recorded normal and reduced PC3 movies: ' + str(args.out / 'result.json'))



if __name__ == '__main__':
    try:
        main()
    except Exception as error:
        print('FAIL BL1236 ' + str(error))
        raise SystemExit(1)
