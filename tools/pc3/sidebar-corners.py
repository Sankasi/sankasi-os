#!/usr/bin/env python3
"""BL636: native-grid Places/Storage arcs from real Files accessibility geometry."""
import importlib.util
import json
import math
import os
import signal
import uuid

from PIL import Image
from pathlib import Path

_spec = importlib.util.spec_from_file_location('files_selection', Path(__file__).with_name('files-selection.py'))
files = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(files)
ROW = 'bl636-sidebar-concentric-corners'


def assess(first, second, window, output):
    expected = (output['physical_w'], output['physical_h'])
    if first.size != expected or second.size != expected:
        raise RuntimeError('sidebar screenshots do not match inspected primary output')
    first, second = first.convert('RGB'), second.convert('RGB')
    nodes = window.get('a11y', {}).get('tree', {}).get('children', [])
    places = [n for n in nodes if n.get('key', '').startswith('Place(')]
    home = next((n for n in places if n.get('name') == 'Home'), None)
    system = next((n for n in places if n.get('name') == 'System'), None)
    if not home or not system or home['x'] != system['x'] or home['w'] != system['w']:
        raise RuntimeError('complete Places and Storage accessibility geometry is unavailable')
    scale = float(output['scale'])
    if not math.isfinite(scale) or scale <= 0:
        raise RuntimeError('invalid output scale')
    bx, by = window['bounds']['x'], window['bounds']['y']
    def pixel(img, x, y):
        px = round((x-output['position_x'])*scale)
        py = round((y-output['position_y'])*scale)
        if not (0 <= px < img.width and 0 <= py < img.height):
            raise RuntimeError('sidebar corner is outside primary screenshot')
        return img.getpixel((px, py))
    x, width = bx+home['x']+4, home['w']-8
    top = by+home['y']-8
    places_height = system['y']-home['y']-38
    if width < 100 or places_height < 52:
        raise RuntimeError('sidebar container geometry is not usable')
    storage_top = by+system['y']-8
    face = pixel(first, x+width/2, storage_top+2)
    background = pixel(first, x-2, storage_top+2)
    if max(abs(a-b) for a,b in zip(face, background)) < 4:
        raise RuntimeError('Storage face cannot be distinguished from backdrop')
    # The column 8 px from the right is beyond labels/bars, inside the flat
    # portion of the card. Discover its bottom without guessing drive count:
    # unmounted rows need not publish an activation control.
    scan_x = round((x+width-8-output['position_x'])*scale)
    start = round((storage_top+8-output['position_y'])*scale)
    limit = min(first.height, round((by+window['bounds']['h']-28-output['position_y'])*scale))
    bottom = next((y for y in range(start, limit) if max(abs(a-b) for a,b in zip(first.getpixel((scan_x,y)),face)) > 1), None)
    if bottom is None:
        raise RuntimeError('complete Storage container bottom is not visible')
    estimate = bottom/scale+output['position_y']-storage_top
    count = round((estimate-16)/36)
    storage_height = 16+36*count
    if count < 1 or abs(storage_height-estimate) > 2/scale:
        raise RuntimeError('Storage bottom does not match observed 36 px rows')
    measurements = []
    for name, y, height in [('Places', top, places_height), ('Storage', storage_top, storage_height)]:
        radius = 6.0  # 10 px sidebar item minus its 4 px inset.
        face = pixel(first, x+width/2, y+2)
        intermediate = 0
        error = 0
        sampled = 0
        for left, upper in [(x,y),(x+width-radius,y),(x,y+height-radius),(x+width-radius,y+height-radius)]:
            for py in range(math.floor((upper-output['position_y'])*scale), math.ceil((upper+radius-output['position_y'])*scale)):
                for px in range(math.floor((left-output['position_x'])*scale), math.ceil((left+radius-output['position_x'])*scale)):
                    if not (0 <= px < first.width and 0 <= py < first.height):
                        raise RuntimeError(f'{name} corner is outside screenshot')
                    point = ((px+.5)/scale+output['position_x'], (py+.5)/scale+output['position_y'])
                    nearest = (min(max(point[0], x+radius), x+width-radius), min(max(point[1], y+radius), y+height-radius))
                    distance = math.hypot(point[0]-nearest[0],point[1]-nearest[1])-radius
                    coverage = min(1,max(0,.5-distance*scale))
                    background = first.getpixel((round((x-2-output['position_x'])*scale),py))
                    expected_pixel = tuple(round(b+(f-b)*coverage) for f,b in zip(face,background))
                    actual = first.getpixel((px,py))
                    error = max(error, max(abs(a-b) for a,b in zip(actual,expected_pixel)))
                    if max(abs(a-b) for a,b in zip(actual,second.getpixel((px,py)))) > 1:
                        raise RuntimeError(f'{name} corner changed during list selection')
                    if actual != face and actual != background:
                        intermediate += 1
                    sampled += 1
        if error > 2 or intermediate < 4:
            raise RuntimeError(f'{name} has stepped or misplaced arcs: error={error}, intermediate={intermediate}')
        measurements.append(dict(container=name, rect=[x,y,width,height], max_error=error, intermediate=intermediate, sampled=sampled))
    return measurements


def main():
    # Establish a contrasting, uniform backdrop for measurable arc coverage.
    # Preserve every unrelated setting (including screencopy) and exact bytes.
    config = Path.home()/'.config/sankasi/desktop.json'
    original = config.read_bytes() if config.exists() else None
    handlers = {sig: signal.getsignal(sig) for sig in (signal.SIGTERM, signal.SIGINT)}
    wallpaper = None
    try:
        def interrupted(signum, _frame):
            raise RuntimeError(f'interrupted by signal {signum}')
        for sig in handlers:
            signal.signal(sig, interrupted)
        cfg = json.loads(original) if original else {}
        runtime = Path(os.environ.get('XDG_RUNTIME_DIR', f'/run/user/{os.getuid()}'))
        sock = runtime/'sankasi/compositor.sock'
        output = next(o for o in files.common.inspect(sock)['outputs'] if o['primary'])
        name = 'bl636-'+uuid.uuid4().hex
        directory = Path(os.environ.get('XDG_DATA_HOME', Path.home()/'.local/share'))/'backgrounds'
        directory.mkdir(parents=True, exist_ok=True)
        wallpaper = directory/(name+'.png')
        Image.new('RGB', (output['physical_w'],output['physical_h']), (240,240,240)).save(wallpaper)
        # Uniform bright wallpaper makes the dark sidebar's existing vibrancy
        # differ from its opaque card, so arc coverage is measurable.
        cfg.update(theme_mode='dark', reduce_motion=True, reduce_transparency=False,
                   increased_contrast=False, wallpaper=name, wallpaper_fit_mode='fill')
        cfg['wallpaper_per_output'] = {**cfg.get('wallpaper_per_output', {}), output['name']: name}
        cfg['fit_mode_per_output'] = {**cfg.get('fit_mode_per_output', {}), output['name']: 'fill'}
        cfg['window_opacity_per_app'] = {**cfg.get('window_opacity_per_app', {}), 'sankasi-files': 1.0}
        config.parent.mkdir(parents=True, exist_ok=True)
        files.common.write_config(config,json.dumps(cfg).encode())
        files.common.wait_for(lambda: files.common.inspect(sock).get('wallpaper', {}).get('resolved') == name,
                              5, 'controlled sidebar backdrop was not applied')
        files.main(check_row=ROW, analyze=assess, maximize=True)
    finally:
        if original is None:
            config.unlink(missing_ok=True)
        else:
            files.common.write_config(config,original)
        if wallpaper is not None:
            wallpaper.unlink(missing_ok=True)
        for sig, handler in handlers.items():
            signal.signal(sig, handler)


if __name__ == '__main__':
    main()
