#!/usr/bin/env python3
"""Collect observed native surfaces over the verified bright wallpaper."""
import importlib.util
from contextlib import contextmanager
import os
import uuid
import json
from pathlib import Path
import subprocess
import sys
import time


def collect(evidence, report, capture):
    here = Path(__file__).resolve().parent
    spec = importlib.util.spec_from_file_location('bright_observer', here / 'bright-glass-check.py')
    observer = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(observer)
    versions = subprocess.run(['dpkg-query', '-W', 'sankasi-desktop'], capture_output=True, text=True, check=True).stdout.strip()
    (evidence / 'build.txt').write_text(versions + '\n')
    def wait(predicate, label):
        until = time.monotonic() + 10
        while True:
            current = observer.inspect_report()
            if predicate(current):
                return current
            if time.monotonic() >= until:
                raise RuntimeError(f'{label} not observed in inspect')
            time.sleep(.1)
    def shot(label):
        subprocess.run(['grim',str(evidence/f'{label}.png')],check=True,timeout=10,stdout=subprocess.DEVNULL)
    with showcase(observer, evidence, report, capture):
        scenes = {}
        for kind, namespace in [('volume', 'sankasi-volume-menu'), ('datetime', 'sankasi-calendar'),
                                ('wifi', 'sankasi-wifi-menu'), ('notifications', 'sankasi-notifications'), ('appgrid', 'sankasi-launcher')]:
            # Use the repository's live-layout library, never a guessed coordinate.
            x = subprocess.check_output(['bash', '-c', '. "$1/bar-layout.sh"; bx "$2"', 'bar-layout', str(here), kind], text=True).strip()
            subprocess.run([sys.executable, str(here/'pc3-click.py'), 'click', x, '14'], check=True, timeout=15, stdout=subprocess.DEVNULL)
            scene = wait(lambda r: any(b.get('namespace') == namespace for b in r.get('bands', [])), namespace)
            scenes[kind] = scene
            time.sleep(.25)  # let the production open transition reach its final frame
            shot(kind)
            subprocess.run(['/usr/local/bin/sk-press', 'Escape'], check=True, timeout=15, stdout=subprocess.DEVNULL)
        # Only this check's child processes are closed; existing session windows survive.
        children = []
        try:
            for binary in ('sankasi-terminal', 'sankasi-files'):
                before = {w['id'] for w in observer.inspect_report().get('windows', [])}
                children.append(subprocess.Popen([binary], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
                scene = wait(lambda r: any(w['id'] not in before and binary.rsplit('-',1)[-1] in w.get('app_id', '').lower() for w in r.get('windows', [])), binary)
                scenes[binary] = scene
                shot(binary)
            with capture.held_switcher(here) as print_key:
                time.sleep(.25)
                subprocess.run(['grim',str(evidence/'switcher.png')],check=True,timeout=10,stdout=subprocess.DEVNULL)
        finally:
            for child in children:
                if child.poll() is None:
                    child.terminate()
                    try:
                        child.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        child.kill()
                        child.wait()
        (evidence / 'scenes.json').write_text(json.dumps(scenes, indent=2))


def showcase_wallpaper(size):
    from PIL import Image
    image = Image.new('RGB', size)
    colors = [(232,238,244), (80,160,228), (238,176,128)]
    pixels = image.load()
    for y in range(size[1]):
        for x in range(size[0]):
            base = colors[(x//160 + y//180) % len(colors)]
            detail = 8 if (x//4 + y//4) % 2 else 0
            pixels[x,y] = tuple(c+detail for c in base)
    return image


@contextmanager
def showcase(observer, evidence, report, capture):
    # Repeating broad, bright shapes sit under *every* panel, not just one
    # half-screen boundary outside the launcher's bounds. Fine detail is 4 px.
    config = Path(os.environ.get('XDG_CONFIG_HOME', Path.home()/'.config')) / 'sankasi/desktop.json'
    original = config.read_bytes()
    identifier = f'bl1227-showcase-{uuid.uuid4().hex}'
    path = Path(os.environ.get('XDG_DATA_HOME', Path.home()/'.local/share')) / 'backgrounds' / f'{identifier}.png'
    image = showcase_wallpaper((report['output']['physical_w'], report['output']['physical_h']))
    image.save(evidence/'test-wallpaper.png')
    try:
        with path.open('xb') as file:
            image.save(file, format='PNG')
        observer.write_config(config, json.dumps(observer.wallpaper_config(original, identifier, report['outputs'])).encode())
        until = time.monotonic()+20
        while True:
            current = observer.inspect_report()
            if Path(current.get('wallpaper',{}).get('path','')).stem == identifier:
                from PIL import Image
                subprocess.run(['grim',str(evidence/'bright-desktop.png')],check=True,timeout=10,stdout=subprocess.DEVNULL)
                with Image.open(evidence/'bright-desktop.png') as captured:
                    captured.load()
                    actual = captured.convert('RGB')
                points = [(image.width//4,image.height//2),(image.width*3//4,image.height*3//4)]
                if actual.size == image.size and all(max(abs(a-b) for a,b in zip(actual.getpixel(point)[:3],image.getpixel(point)))<=2 for point in points):
                    actual.save(evidence/'bright-desktop.png')
                    break
            if time.monotonic()>=until:
                raise RuntimeError('structured bright wallpaper was not observed in captured desktop pixels')
            time.sleep(.1)
        yield
    finally:
        observer.write_config(config, original)
        until = time.monotonic()+10
        while Path(observer.inspect_report().get('wallpaper',{}).get('path','')).stem == identifier:
            if time.monotonic()>=until:
                raise RuntimeError('showcase wallpaper restoration was not observed')
            time.sleep(.1)
        path.unlink(missing_ok=True)
