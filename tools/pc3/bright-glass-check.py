#!/usr/bin/env python3
"""BL1220: bright-to-bright transmission, blur and sharp ink in the live bar."""
import importlib.util
import json
import signal
import hashlib
import tempfile
import os
from pathlib import Path
import socket
import statistics
import subprocess
import time


def inspect_report():
    runtime = Path(os.environ.get('XDG_RUNTIME_DIR', f'/run/user/{os.getuid()}'))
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


def write_config(path, data):
    """Replace preferences durably; a reboot cannot expose a truncated file."""
    path = Path(path)
    if path.is_symlink():
        raise RuntimeError(f'refusing to replace symlink {path}')
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = None
    try:
        if data is None:
            path.unlink(missing_ok=True)
        else:
            mode = path.stat().st_mode & 0o777 if path.exists() else 0o600
            with tempfile.NamedTemporaryFile(dir=path.parent, prefix=f'.{path.name}-glass-', delete=False) as file:
                temporary = Path(file.name)
                os.fchmod(file.fileno(), mode)
                file.write(data)
                file.flush()
                os.fsync(file.fileno())
            os.replace(temporary, path)
            temporary = None
        descriptor = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
        try:
            os.fsync(descriptor)
        finally:
            os.close(descriptor)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def wallpaper_config(original, identifier, outputs):
    value = json.loads(original or b'{}')
    value['wallpaper'] = identifier  # resolver accepts a registered ID, not a path
    value['wallpaper_slideshow_minutes'] = 0
    per_output = value.setdefault('wallpaper_per_output', {})
    for output in outputs:
        per_output[output['name']] = identifier
    value['reduce_transparency'] = False
    value['reduce_motion'] = False
    if isinstance(value.get('theme'), dict):
        value['theme']['reduce_transparency'] = False
        value['theme']['reduce_motion'] = False
    return value


def power_is_awake(report):
    power = report.get('power', {})
    return power.get('outputs_off') == 0 and power.get('dim_level', 0) >= .99


def wallpaper_is_visible(frame, phase):
    """Observe the rendered precondition, rather than only its inspect path.

    Four-pixel stripes below the bar must match the registered image. This
    rejects a pending decode, an unfinished fade and a screenshot of a window.
    """
    image = frame.convert('RGB')
    for x in (image.width // 4, image.width * 3 // 4):
        expected = (155 if (x < image.width // 2) != bool(phase) else 235)
        expected += 16 if (x // 4) % 2 else 0
        for y in (image.height // 2, image.height * 3 // 4):
            if any(abs(c - expected) > 2 for c in image.getpixel((x, y))):
                return False
    return True


def material_is_stable(first, second, bounds):
    """Ignore a few clock/ink pixels, but never an updating glass backdrop."""
    if first.size != second.size:
        return False
    x, y, w, h = bounds
    if min(x, y) < 0 or w < 100 or h < 8 or x+w > first.width or y+h > first.height:
        return False
    a, b = first.convert('RGB').load(), second.convert('RGB').load()
    samples = [(px, py) for py in range(y+3, y+h-3, 2)
               for px in range(x+w//8, x+7*w//8, 4)]
    return sum(max(abs(a[px,py][c]-b[px,py][c]) for c in range(3)) <= 2
               for px,py in samples) >= len(samples)*.99


def verify_frames(first, second, bounds):
    if first.size != second.size:
        raise ValueError('output size changed during the capture')
    x, y, w, h = bounds
    if w < 100 or h < 8 or min(x, y) < 0 or x + w > first.width or y + h > first.height:
        raise ValueError('inspected top-bar bounds are outside the screenshot')
    first, second = first.convert('RGB'), second.convert('RGB')
    a, b = first.load(), second.load()
    luma = lambda p: .2126 * p[0] + .7152 * p[1] + .0722 * p[2]
    left, right, detail = [], [], []
    dark = statistics.median(luma(a[px, y + h // 2]) for px in range(x, x + w)) < 128
    sharp = stable = 0
    for py in range(y + 2, y + h - 2):
        for px in range(x + w // 8, x + 7 * w // 8 - 1):
            delta = luma(b[px, py]) - luma(a[px, py])
            if px < x + 3 * w // 8:
                left.append(delta)
            elif px > x + 5 * w // 8:
                right.append(-delta)
            # Stable high-contrast foreground edges distinguish sharp text/icons
            # from the smooth glass. Wallpaper pixels cannot make these edges.
            if max(abs(a[px, py][c] - a[px + 1, py][c]) for c in range(3)) > 50:
                # Measure glyph/monochrome-icon ink, not the changing backdrop
                # beside its edge or partly covered antialiasing fringe.
                ink = [(ix, py) for ix in (px, px + 1)
                       if (min(a[ix, py]) >= 220 if dark else max(a[ix, py]) <= 70)]
                if ink:
                    sharp += 1
                    stable += (max(abs(b[px, py][c] - b[px + 1, py][c]) for c in range(3)) > 50
                               and any(max(abs(a[ix, iy][c] - b[ix, iy][c]) for c in range(3)) <= 2 for ix, iy in ink))
            next_delta = luma(b[px + 1, py]) - luma(a[px + 1, py])
            if abs(px - (x + w // 2)) > w // 10 and abs(delta) >= 10 and abs(next_delta) >= 10:
                detail.append(abs(luma(b[px, py]) - luma(b[px + 1, py])))
    transmission = min(statistics.median(left), statistics.median(right))
    if transmission < 12:
        raise ValueError(f'bright wallpaper reads solid: {transmission:.2f}/255 transmission (need 12)')
    if len(detail) < 100 or sum(v <= 2 for v in detail) < len(detail) * .95:
        raise ValueError('bright wallpaper fine stripes were not blurred below the foreground')
    if sharp < 20 or stable < sharp * .90:
        raise ValueError(f'foreground edges must remain sharp and stable ({stable}/{sharp})')
    return {'bright_transmission': transmission, 'blur_samples': len(detail), 'sharp_edges': sharp, 'stable_edges': stable}


def main(row="BL1220", observe=None, screencopy=False):
    from PIL import Image
    here = Path(__file__).resolve().parent
    config = Path(os.environ.get('XDG_CONFIG_HOME', Path.home() / '.config')) / 'sankasi/desktop.json'
    original = config.read_bytes() if config.exists() else None
    original_report = None
    evidence = Path.home() / '.local/state/sankasi/evidence' / f'{row}-{time.time_ns()}'
    evidence.mkdir(parents=True, mode=0o700)
    # Persistent recovery copy for a host reboot/SSH disconnect. Hidden so
    # collecting public evidence does not export the user's preferences.
    write_config(evidence / '.config-before-existed', str(original is not None).encode())
    if original is not None:
        write_config(evidence / '.config-before.json', original)
    backgrounds = Path(os.environ.get('XDG_DATA_HOME', Path.home() / '.local/share')) / 'backgrounds'
    backgrounds.mkdir(parents=True, exist_ok=True)
    files = []
    changed = False
    failure = None
    signals = {sig: signal.getsignal(sig) for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP)}
    def interrupted(signum, _frame):
        raise RuntimeError(f'check interrupted by signal {signum}')
    for sig in signals:
        signal.signal(sig, interrupted)
    try:
        if original is not None:
            json.loads(original)  # refuse an empty/truncated original instead of replacing unknown preferences
        original_report = inspect_report()
        (evidence / 'initial-inspect.json').write_text(json.dumps(original_report, indent=2))
        if screencopy:
            # A screencopy request is observational: it does not wake a blanked
            # output. Escape wakes the seat without activating screenshot UI.
            subprocess.run(['/usr/local/bin/sk-press', 'Escape'], check=True, timeout=15, stdout=subprocess.DEVNULL)
            awake_deadline = time.monotonic()+10
            while not power_is_awake(inspect_report()):
                if time.monotonic() >= awake_deadline:
                    raise RuntimeError('outputs did not wake at full brightness before the glass measurement')
                time.sleep(.1)
        spec = importlib.util.spec_from_file_location('fresh_capture', here / 'bl673-switcher-capture.py')
        capture = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(capture)
        images = []
        for phase in range(2):
            identifier = f'{row.lower()}-{os.getpid()}-{time.time_ns()}-{phase}'
            path = backgrounds / f'{identifier}.png'
            # Match the physical output; four-pixel detail must disappear while
            # the broad left/right BRIGHT shapes stay visibly different.
            output = original_report['output']
            width, height = output['physical_w'], output['physical_h']
            image = Image.new('RGB', (width, height))
            pixels = image.load()
            for y in range(height):
                for x in range(width):
                    low = (x < width // 2) != bool(phase)
                    value = (155 if low else 235) + (16 if (x // 4) % 2 else 0)
                    pixels[x, y] = (value, value, value)
            with path.open('xb') as file:
                image.save(file, format='PNG')
            files.append(path)
            config.parent.mkdir(parents=True, exist_ok=True)
            updated = wallpaper_config(original, identifier, original_report['outputs'])
            changed = True  # restore even if a write fails after truncating the file
            write_config(config, json.dumps(updated).encode())
            deadline = time.monotonic() + 10
            while True:
                report = inspect_report()
                if Path(report.get('wallpaper', {}).get('path', '')).stem == identifier:
                    break
                if time.monotonic() >= deadline:
                    raise RuntimeError('registered bright wallpaper was not observed in inspect within ten seconds')
                time.sleep(.1)
            directory = Path.home() / 'Pictures/Screenshots'
            deadline = time.monotonic() + 15
            previous = None
            stable_since = None
            bar = next(b for b in report['bands'] if b.get('kind') == 'TopBar')
            while True:
                if screencopy:
                    # Print activates the compositor's screenshot HUD and can
                    # change its render path. Observe glass without that side effect.
                    destination = evidence / f'bright-{phase}.png'
                    subprocess.run(['grim', str(destination)], check=True, timeout=10, stdout=subprocess.DEVNULL)
                    with Image.open(destination) as image:
                        image.load()
                        frame = image.convert('RGB')
                else:
                    versions = capture.file_versions(directory)
                    subprocess.run(['/usr/local/bin/sk-press', 'Print'], check=True, timeout=15, stdout=subprocess.DEVNULL)
                    _, frame = capture.fresh_print(directory, versions)
                    frame.save(evidence / f'bright-{phase}.png')
                scale = frame.width / report['output']['logical_w']
                bounds = tuple(round(bar['bounds'][key] * scale) for key in ('x','y','w','h'))
                ready = wallpaper_is_visible(frame, phase)
                quiet = previous is not None and material_is_stable(previous, frame, bounds)
                diagnostics = {'phase': phase, 'image_size': frame.size, 'bounds': bounds,
                               'wallpaper_pixels_match': ready, 'material_stable': quiet,
                               'stable_seconds': time.monotonic() - stable_since if stable_since else 0,
                               'samples': [(x, y, frame.getpixel((x, y))) for x in (frame.width//4,frame.width*3//4)
                                           for y in (frame.height//2,frame.height*3//4)]}
                (evidence / 'readiness.json').write_text(json.dumps(diagnostics, indent=2))
                if ready and quiet:
                    stable_since = stable_since or time.monotonic()
                    # Cover the renderer's once-a-second full-frame refresh too:
                    # seeing the new desktop alone does not prove its frost updated.
                    if time.monotonic() - stable_since >= 1.2:
                        break
                else:
                    stable_since = None
                previous = frame
                if time.monotonic() >= deadline:
                    raise RuntimeError(f'bright wallpaper/material did not settle: {diagnostics}')
                time.sleep(.1)
            images.append(frame)
        report = inspect_report()
        bar = next(b for b in report['bands'] if b.get('kind') == 'TopBar')
        scale = images[0].width / report['output']['logical_w']
        bounds = tuple(round(bar['bounds'][key] * scale) for key in ('x', 'y', 'w', 'h'))
        (evidence / 'inspect.json').write_text(json.dumps(report, indent=2))
        measurements = verify_frames(images[0], images[1], bounds)
        (evidence / 'measurements.json').write_text(json.dumps(measurements, indent=2))
        if observe is not None:
            observe(evidence, report, capture)
        (evidence / 'inspect.json').write_text(json.dumps(report, indent=2))
    except Exception as error:
        failure = str(error)
    finally:
        for sig in signals:
            signal.signal(sig, signal.SIG_IGN)
        if changed:
            write_config(config, original)
            try:
                deadline = time.monotonic() + 10
                expected = original_report.get('wallpaper', {}).get('path')
                while inspect_report().get('wallpaper', {}).get('path') != expected:
                    if time.monotonic() >= deadline:
                        raise RuntimeError('original wallpaper did not restore')
                    time.sleep(.1)
            except Exception as error:
                failure = f'{failure + "; " if failure else ""}cleanup: {error}'
        for path in files:
            path.unlink(missing_ok=True)
        restored = config.read_bytes() if config.exists() else None
        cleanup = {'config_restored_exactly': restored == original,
                   'original_sha256': hashlib.sha256(original or b'').hexdigest(),
                   'restored_sha256': hashlib.sha256(restored or b'').hexdigest(),
                   'temporary_wallpapers_removed': all(not path.exists() for path in files)}
        (evidence / 'cleanup.json').write_text(json.dumps(cleanup, indent=2))
        if not cleanup['config_restored_exactly'] or not cleanup['temporary_wallpapers_removed']:
            failure = f'{failure + "; " if failure else ""}cleanup did not restore the original state'
        for sig, handler in signals.items():
            signal.signal(sig, handler)
    if failure:
        (evidence / 'failure.txt').write_text(failure)
        print(f'FAIL {row} {failure}; evidence={evidence}')
        return 1
    print(f'PASS {row} bright bar transmission + blur + sharp ink; {evidence}')
    return 0


if __name__ == '__main__':
    try:
        result = main()
    except Exception as error:
        print(f'FAIL BL1220 {error}')
        result = 1
    raise SystemExit(result)
