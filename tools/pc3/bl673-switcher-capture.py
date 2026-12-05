#!/usr/bin/env python3
"""Coordinator-only: both grim and Print must capture an open Alt+Tab overlay."""
import importlib.util
from contextlib import contextmanager, ExitStack
import json
import os
from pathlib import Path
import subprocess
import time


def verify_images(before, grim, printed):
    if before.size != grim.size or grim.size != printed.size:
        raise ValueError('Print/ grim must capture the full output, not a focused-window crop')
    width, height = grim.size
    changed = matching = 0
    # Only the central overlay area: a clock tick or a cursor elsewhere cannot pass.
    for y in range(height // 4, height * 3 // 4, 2):
        for x in range(width // 8, width * 7 // 8, 2):
            b, g, p = (image.getpixel((x, y))[:3] for image in (before, grim, printed))
            if max(abs(a - c) for a, c in zip(b, g)) > 20:
                changed += 1
                matching += max(abs(a - c) for a, c in zip(g, p)) <= 12
    if changed < 200:
        raise ValueError('no visible overlay change in the captured central region')
    if matching < changed * .9:
        raise ValueError(f'Print omitted or changed the switcher: {matching}/{changed} overlay samples match grim')
    return {'overlay_samples': changed, 'matching_samples': matching}


@contextmanager
def held_switcher(here):
    """One device owns Alt, Tab and Print; always release Alt before closing it."""
    spec = importlib.util.spec_from_file_location('switcher_keyboard', here / 'sk-click.py')
    driver = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(driver)
    if not driver.HAS_EVDEV:
        raise RuntimeError('python3-evdev and uinput access are required')
    with driver.make_keyboard() as keyboard:
        def key(code, pressed):
            keyboard.write(driver.e.EV_KEY, code, int(pressed))
            keyboard.syn()
            time.sleep(.06)

        def tap(code):
            key(code, True)
            key(code, False)

        try:
            key(driver.e.KEY_LEFTALT, True)
            tap(driver.e.KEY_TAB)
            yield lambda: tap(driver.e.KEY_SYSRQ)
        finally:
            key(driver.e.KEY_LEFTALT, False)


def file_versions(directory):
    return {p: (p.stat().st_mtime_ns, p.stat().st_size)
            for p in directory.glob('Screenshot*.png')}


def fresh_print(directory, previous, timeout=5):
    from PIL import Image
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        for path, version in file_versions(directory).items():
            if version != previous.get(path) and version[1]:
                try:
                    with Image.open(path) as image:
                        image.load()
                        return path, image.convert('RGB')
                except OSError:
                    pass
        time.sleep(.03)
    raise RuntimeError('Print did not produce a new complete screenshot within five seconds')


def main():
    here = Path(__file__).resolve().parent
    # Reuse the bounded, read-only inspect and fresh geometry observers, without
    # executing that check or acquiring another input lock.
    spec = importlib.util.spec_from_file_location('session_observers', here / 'bl666-button-check.py')
    observers = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(observers)
    evidence = Path.home() / '.local/state/sankasi/evidence' / f'BL673-{time.time_ns()}'
    evidence.mkdir(parents=True)
    config = Path(os.environ.get('XDG_CONFIG_HOME', Path.home() / '.config')) / 'sankasi/desktop.json'
    saved = config.read_bytes() if config.exists() else None
    processes = []
    inputs = ExitStack()
    try:
        from PIL import Image
        if not Path('/etc/sankasi/test-input').exists():
            raise RuntimeError('test-input is needed to observe held-Alt switcher state')
        value = json.loads(saved) if saved is not None else {}
        value['allow_user_screencopy'] = True
        config.parent.mkdir(parents=True, exist_ok=True)
        config.write_text(json.dumps(value))
        for binary in ('sankasi-files', 'sankasi-terminal'):
            old = {w['id'] for w in observers.inspect().get('windows', [])}
            process = subprocess.Popen([binary], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            processes.append(process)
            observers.wait_new_window(old, binary, process)
        before_path = evidence / 'before.png'
        deadline = time.monotonic() + 5
        while True:
            result = subprocess.run(['grim', str(before_path)], timeout=10, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
            if result.returncode == 0:
                break
            if time.monotonic() >= deadline:
                raise RuntimeError('grim did not capture after temporary consent opt-in')
            time.sleep(.2)
        press_print = inputs.enter_context(held_switcher(here))
        deadline = time.monotonic() + 10
        switcher = None
        while time.monotonic() < deadline:
            switcher = observers.desk_report().get('switcher')
            if switcher:
                break
            time.sleep(.1)
        if not switcher:
            raise RuntimeError('Alt+Tab switcher was not observed within ten seconds')
        grim_path = evidence / 'grim-switcher.png'
        subprocess.run(['grim', str(grim_path)], check=True, timeout=10, stderr=subprocess.PIPE)
        directory = Path.home() / 'Pictures/Screenshots'
        previous = file_versions(directory)
        press_print()
        print_path, printed = fresh_print(directory, previous)
        still_open = observers.desk_report().get('switcher')
        if still_open != switcher:
            raise RuntimeError('capture dismissed or changed the held-Alt switcher')
        printed.save(evidence / 'print-switcher.png')
        with Image.open(before_path) as before, Image.open(grim_path) as grim:
            measurements = verify_images(before.convert('RGB'), grim.convert('RGB'), printed)
        (evidence / 'observations.json').write_text(json.dumps(dict(switcher=switcher,
            still_open=still_open, measurements=measurements, print_source=str(print_path), inspect=observers.inspect()), indent=2))
        inputs.close()  # release Alt before reporting success
        print(f'PASS BL673 {evidence}')
        return 0
    except Exception as error:
        (evidence / 'failure.txt').write_text(str(error))
        print(f'FAIL BL673 {error}; evidence={evidence}')
        return 1
    finally:
        try:
            inputs.close()
        finally:
            for process in reversed(processes):
                if process.poll() is None:
                    process.terminate()
                    try:
                        process.wait(timeout=3)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.wait(timeout=3)
            if saved is None:
                config.unlink(missing_ok=True)
            else:
                config.write_bytes(saved)


if __name__ == '__main__':
    raise SystemExit(main())
