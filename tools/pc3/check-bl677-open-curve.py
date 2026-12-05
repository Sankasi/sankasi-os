"""Observe compositor presentation samples; no commands are sent to inspect."""
import json
import os
from pathlib import Path
import socket
import subprocess
import time


def report():
    path = Path(os.environ['XDG_RUNTIME_DIR']) / 'sankasi/compositor.sock'
    with socket.socket(socket.AF_UNIX) as stream:
        stream.settimeout(3)
        stream.connect(str(path))
        data = bytearray()
        while part := stream.recv(65536):
            data.extend(part)
    return json.loads(data)


def standard(t):
    def at(s, a, b):
        return 3*(1-s)**2*s*a + 3*(1-s)*s*s*b + s**3
    lo, hi = 0., 1.
    for _ in range(45):
        s = (lo+hi)/2
        if at(s, .2, .2) < t:
            lo = s
        else:
            hi = s
    return at((lo+hi)/2, .8, 1.)


def verify(samples):
    assert len(samples) >= 4, 'need at least four presentation samples'
    middle = [e for e in samples if 0 < e['progress'] < 1]
    assert len(middle) >= 3, 'no observable entrance transition'
    assert any(e['progress'] == 1 for e in samples), 'missing final presentation sample'
    for e in samples:
        assert not e['reduced_motion'], 'motion preference did not apply'
        assert abs(e['opacity'] - standard(e['progress'])) < .002, 'opacity differs from standard easing'
    # Estimate duration from two separated intermediate presentation samples.
    a, b = middle[0], middle[-1]
    dp = b['progress'] - a['progress']
    assert dp > .3, 'insufficient sampled progress span'
    duration = (b['timestamp_ms'] - a['timestamp_ms']) / dp
    assert abs(duration - 220) <= 35, f'entrance duration {duration:.1f}ms, expected 220ms'
    return duration


def main():
    config = Path.home() / '.config/sankasi/desktop.json'
    original = config.read_bytes() if config.exists() else None
    proc = None
    evidence = Path.home() / '.local/state/sankasi/evidence'
    evidence.mkdir(parents=True, exist_ok=True)
    target = evidence / f'bl677-open-{time.time_ns()}.json'
    try:
        values = json.loads(original) if original else {}
        values['reduce_motion'] = False
        config.parent.mkdir(parents=True, exist_ok=True)
        config.write_text(json.dumps(values))
        deadline = time.monotonic() + 10
        while True:
            before = report()
            assert 'motion' in before, 'installed compositor lacks presentation trace reporting'
            if not before['motion']['reduced']:
                break
            assert time.monotonic() < deadline, 'Reduce Motion change was not applied'
            time.sleep(.05)
        old_ids = {w['id'] for w in before['windows']}
        proc = subprocess.Popen(['sankasi-terminal'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        deadline = time.monotonic() + 10
        window = None
        while time.monotonic() < deadline:
            current = report()
            matches = [w for w in current['windows'] if w['id'] not in old_ids and 'terminal' in w.get('app_id', '').lower()]
            if matches:
                window = matches[0]['id']
                break
            time.sleep(.025)
        assert window is not None, 'new terminal window did not map within 10 seconds'
        # Trace retains completed samples, so inspect polling need not race 220ms.
        time.sleep(.4)
        current = report()
        samples = [e for e in current['motion']['trace'] if e['window_id'] == window and e['kind'] == 'open']
        target.write_text(json.dumps({'window': window, 'samples': samples}, indent=2))
        duration = verify(samples)
        print(f'PASS BL677-open {target} duration={duration:.1f}ms standard opacity observed')
    except Exception as error:
        print(f'FAIL BL677-open {error}; evidence={target}')
        return 1
    finally:
        if proc is not None and proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                pass
        if original is None:
            config.unlink(missing_ok=True)
        else:
            config.write_bytes(original)
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
