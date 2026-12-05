"""Exercise the standalone script against real local processes, never PC3."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / 'pc3-budget.sh'


class BudgetTest(unittest.TestCase):
    def test_standalone_snapshot_and_firefox_cleanup(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            script = root / 'budget.sh'
            shutil.copyfile(SCRIPT, script)
            # A real resident allocation under a Linux process name that ps sees.
            helper = root / 'resident.py'
            helper.write_text('''import ctypes, os, sys, time
ctypes.CDLL(None).prctl(15, sys.argv[1].encode(), 0, 0, 0)
memory = bytearray(12 * 1024 * 1024)
if len(sys.argv) > 2:
    open(sys.argv[2], 'w').write(str(os.getpid()))
time.sleep(60)
''')
            git = root / 'git'
            git.write_text('#!/bin/sh\ntouch "$GIT_CALLED"\nexit 99\n')
            git.chmod(0o755)
            firefox = root / 'firefox'
            firefox.write_text(f'#!/bin/sh\nexec python3 "{helper}" firefox-budget "{root / "browser.pid"}"\n')
            firefox.chmod(0o755)
            env = dict(os.environ, PATH=f'{root}:{os.environ["PATH"]}',
                       GIT_CALLED=str(root / 'git-called'))
            process = subprocess.Popen(['python3', str(helper), 'sankasi-budget'])
            try:
                for _ in range(100):
                    if Path(f'/proc/{process.pid}/comm').read_text().strip() == 'sankasi-budget':
                        break
                    time.sleep(.02)
                else:
                    self.fail('real resident process did not start')
                for browser in (False, True):
                    result = subprocess.run(
                        ['bash', str(script), '--idle', '1', '--sample', '0.2']
                        + (['--with-firefox'] if browser else []), cwd=root,
                        env=env, text=True, capture_output=True, timeout=10)
                    self.assertEqual(result.returncode, 0, result.stderr)
                    rows = [line.split('|') for line in result.stdout.splitlines()
                            if line.startswith('| sankasi-budget |')]
                    row = next(row for row in rows if int(row[2]) == process.pid)
                    self.assertGreater(float(row[3]), 12)
                    self.assertGreaterEqual(float(row[4]), 0)
                    if browser:
                        pid = int((root / 'browser.pid').read_text())
                        self.assertIn(f'| firefox-budget | {pid} |', result.stdout)
                        self.assertFalse(Path(f'/proc/{pid}').exists(), 'launched browser leaked')
                    self.assertFalse((root / 'git-called').exists())
                for args in (['--idle'], ['--idle', '-1'], ['--sample', 'oops']):
                    result = subprocess.run(['bash', str(script), *args], cwd=root,
                                            env=env, capture_output=True, timeout=5)
                    self.assertEqual(result.returncode, 2)
            finally:
                process.terminate()
                process.wait(timeout=5)


if __name__ == '__main__':
    unittest.main()
