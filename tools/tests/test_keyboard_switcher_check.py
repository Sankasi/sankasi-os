"""Run the real check against an isolated inspect server and mock input devices."""
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import threading
import unittest

CHECK = Path(__file__).resolve().parents[1] / 'pc3/check-bl297-keyboard-switcher.sh'


class KeyboardCheckTests(unittest.TestCase):
    def run_check(self, fault=''):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            runtime = root / 'runtime'
            (runtime / 'sankasi').mkdir(parents=True)
            config = root / 'config/sankasi/desktop.json'
            config.parent.mkdir(parents=True)
            original = '{"keyboard_layout":"fr","keyboard_layouts":["fr"],"allow_user_screencopy":true}'
            config.write_text(original)
            (root / 'active').write_text('us')
            (root / 'pc3-input-lock.sh').write_text('# No live seat in this fixture.\n')
            (root / 'bar-layout.sh').write_text('''BAR_CENTRE_Y=14
bx() { [ "$1" = keyboard ] && echo 200; }
bar_popup_ns() { cat "$MOCK_ROOT/popup" 2>/dev/null || true; }
''')
            def program(name, body):
                path = root / name
                path.write_text(body)
                path.chmod(0o700)
                return str(path)
            program('sudo', '#!/bin/sh\n[ "$1" = -n ] && shift\nexec "$@"\n')
            program('sleep', '#!/bin/sh\nexit 0\n')
            input_program = program('input', '''#!/usr/bin/env python3
import os, pathlib, sys
root = pathlib.Path(os.environ['MOCK_ROOT'])
fault = os.environ['MOCK_FAULT']
a = sys.argv[1:]
if a[0] == 'click' and fault != 'click':
    (root / 'active').write_text('de')
elif a[0] == 'right-click':
    if fault != 'chooser': (root / 'popup').write_text('sankasi-keyboard-switcher')
    if fault == 'secondary': (root / 'active').write_text('us')
elif a[0] == 'combo' and fault != 'shortcut':
    assert a[1] == 'super+space'
    (root / 'active').write_text('us')
elif a[0] == 'Escape':
    (root / 'popup').unlink(missing_ok=True)
''')
            server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            server.bind(str(runtime / 'sankasi/compositor.sock'))
            server.listen()
            server.settimeout(0.1)
            stopped = threading.Event()
            def serve():
                while not stopped.is_set():
                    try:
                        client, _ = server.accept()
                    except socket.timeout:
                        continue
                    with client:
                        client.sendall(json.dumps({'input': {'keyboard_layout': (root / 'active').read_text()}}).encode())
            worker = threading.Thread(target=serve)
            worker.start()
            env = dict(os.environ, PATH=str(root) + ':' + os.environ['PATH'],
                       SCRIPT_DIR=str(root), MOCK_ROOT=str(root), MOCK_FAULT=fault,
                       XDG_RUNTIME_DIR=str(runtime), XDG_CONFIG_HOME=str(root / 'config'),
                       WAYLAND_DISPLAY='fixture', SK_CLICK=input_program, SK_PRESS=input_program)
            try:
                result = subprocess.run(['bash', str(CHECK)], env=env, capture_output=True, text=True, timeout=30)
            finally:
                stopped.set()
                worker.join(timeout=2)
                server.close()
            self.assertEqual(config.read_text(), original, 'check must restore every original config byte on pass and fail')
            return result

    def test_observes_click_chooser_and_shortcut(self):
        result = self.run_check()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn('PASS bl297-keyboard-switcher', result.stdout)

    def test_each_missing_behavior_fails_and_restores_config(self):
        for fault, reason in [('click', 'primary click'), ('chooser', 'secondary click did not open'),
                              ('secondary', 'secondary click unexpectedly'), ('shortcut', 'Super+Space')]:
            with self.subTest(fault=fault):
                result = self.run_check(fault)
                self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertIn('FAIL bl297-keyboard-switcher', result.stdout)
                self.assertIn(reason, result.stdout)
                self.assertNotIn('PASS bl297', result.stdout)


if __name__ == '__main__':
    unittest.main()
