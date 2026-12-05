#!/usr/bin/env python3
"""Exercise a standalone copy against real Linux RSS and CPU counters. No PC3 access."""
import os
import json
import signal
import time
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / 'pc3-budget.sh'


class StandaloneBudgetTest(unittest.TestCase):
    def test_real_process_measurement_without_repository_or_git(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            script = root / 'budget.sh'
            shutil.copyfile(SCRIPT, script)
            # All runtime tools are explicitly supplied; git is absent from PATH.
            bindir = root / 'bin'
            bindir.mkdir()
            for tool in ('bash', 'mktemp', 'rm', 'sleep', 'ps', 'date', 'awk', 'cat', 'getconf'):
                (bindir / tool).symlink_to(shutil.which(tool))
            env = {**os.environ, 'PATH': str(bindir)}
            child = subprocess.Popen([sys.executable, '-u', '-c', '''
import ctypes
import time
ctypes.CDLL(None).prctl(15, b"sankasi-budget", 0, 0, 0)
memory = bytearray(32 * 1024 * 1024)
print("ready", flush=True)
while True:
    sum(range(10000))
'''], stdout=subprocess.PIPE, text=True)
            try:
                self.assertEqual(child.stdout.readline().strip(), 'ready')
                result = subprocess.run(
                    [str(bindir / 'bash'), str(script), '--idle', '0', '--sample', '3'],
                    cwd=root, env=env, capture_output=True, text=True, timeout=15,
                )
                self.assertEqual(result.returncode, 0, result.stderr)
                row = next(line for line in result.stdout.splitlines()
                           if line.startswith(f'| sankasi-budget | {child.pid} |'))
                cells = [cell.strip() for cell in row.split('|')]
                self.assertGreater(float(cells[3]), 32)
                self.assertGreater(float(cells[4]), 0)
                self.assertIn('Total RSS', result.stdout)
            finally:
                child.terminate()
                child.wait(timeout=5)
                child.stdout.close()

    def test_browser_uses_and_removes_separate_profile(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            capture = root / 'args.json'
            browser = root / 'firefox'
            browser.write_text(f"#!{sys.executable}\n" + """
import ctypes, json, os, pathlib, sys, time
ctypes.CDLL(None).prctl(15, b"firefox-cx15", 0, 0, 0)
profile = sys.argv[sys.argv.index('--profile') + 1]
pathlib.Path(os.environ['ARGS_FILE']).write_text(json.dumps({
    'args': sys.argv[1:], 'profile_exists': pathlib.Path(profile).is_dir(),
    'pid': os.getpid(), 'profile': profile,
}))
time.sleep(60)
""")
            browser.chmod(0o755)
            result = subprocess.run(
                ['bash', str(SCRIPT), '--with-firefox', '--idle', '1', '--sample', '0.2'],
                env=dict(os.environ, PATH=directory + os.pathsep + os.environ['PATH'],
                         ARGS_FILE=str(capture)), capture_output=True, text=True, timeout=10,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            data = json.loads(capture.read_text())
            self.assertIn('--no-remote', data['args'])
            self.assertTrue(data['profile_exists'])
            self.assertFalse(Path(data['profile']).exists())
            with self.assertRaises(ProcessLookupError):
                os.kill(data['pid'], 0)
            self.assertIn('| firefox-cx15 |', result.stdout)

    def test_term_during_cpu_sample_reaps_sampler_and_browser(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            capture = root / 'browser.json'
            browser = root / 'firefox'
            browser.write_text(f"#!{sys.executable}\n" + """
import ctypes, json, os, pathlib, sys, time
ctypes.CDLL(None).prctl(15, b"firefox-cx15", 0, 0, 0)
pathlib.Path(os.environ['ARGS_FILE']).write_text(json.dumps({
    'pid': os.getpid(), 'profile': sys.argv[sys.argv.index('--profile') + 1],
}))
time.sleep(60)
""")
            browser.chmod(0o755)
            temp = root / 'temp'
            temp.mkdir()
            proc = subprocess.Popen(
                ['bash', str(SCRIPT), '--with-firefox', '--idle', '1', '--sample', '600'],
                env=dict(os.environ, PATH=directory + os.pathsep + os.environ['PATH'],
                         ARGS_FILE=str(capture), TMPDIR=str(temp)),
                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            )
            sampler = None
            data = None
            try:
                deadline = time.monotonic() + 5
                while time.monotonic() < deadline and sampler is None:
                    for cmdline in Path('/proc').glob('[0-9]*/cmdline'):
                        try:
                            args = cmdline.read_bytes().split(b'\0')
                            if args[-4:-1] == [b'-', b'600', b'true']:
                                sampler = int(cmdline.parent.name)
                                break
                        except OSError:
                            pass
                    time.sleep(.02)
                self.assertIsNotNone(sampler, 'CPU sampler never started')
                data = json.loads(capture.read_text())
                proc.send_signal(signal.SIGTERM)
                stdout, stderr = proc.communicate(timeout=2)
                self.assertEqual(proc.returncode, 143, stderr)
                self.assertNotIn('## Summary', stdout)
                for pid in (sampler, data['pid']):
                    with self.assertRaises(ProcessLookupError):
                        os.kill(pid, 0)
                self.assertEqual(list(temp.iterdir()), [])
            finally:
                # Only reap the exact children launched by this test on failure.
                for pid in (sampler, data['pid'] if data else None):
                    if pid:
                        try:
                            os.kill(pid, signal.SIGTERM)
                        except ProcessLookupError:
                            pass
                if proc.poll() is None:
                    proc.kill()
                proc.communicate(timeout=5)

    def test_invalid_intervals_fail_before_measurement(self):
        for args in (['--idle'], ['--sample', '0'], ['--idle', '-1'], ['--sample', 'oops']):
            with self.subTest(args=args):
                result = subprocess.run(['bash', str(SCRIPT), *args], capture_output=True,
                                        text=True, timeout=2)
                self.assertEqual(result.returncode, 2)
                self.assertNotIn('unbound variable', result.stderr)


if __name__ == '__main__':
    unittest.main()
