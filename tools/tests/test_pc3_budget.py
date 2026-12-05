"""BL84: execute a standalone copy against a real allocated, busy Linux process."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


class StandaloneBudget(unittest.TestCase):
    def test_real_process_rss_and_interval_cpu_without_git(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            script = root / 'budget.sh'
            shutil.copyfile(Path(__file__).resolve().parents[1] / 'pc3-budget.sh', script)
            # The test process has a real Linux comm name and touches 24 MiB.
            child = subprocess.Popen([sys.executable, '-c', '''
import ctypes, time
ctypes.CDLL(None).prctl(15, b'sankasi-budget', 0, 0, 0)
data = bytearray(24 * 1024 * 1024)
print('ready', flush=True)
while True:
    sum(range(10000))
'''], stdout=subprocess.PIPE, text=True)
            try:
                self.assertEqual(child.stdout.readline().strip(), 'ready')
                # A PATH containing only the required tools proves no
                # implicit git/awk dependency; the cwd has no repository.
                bindir = root / 'bin'
                bindir.mkdir()
                for name in ('bash', 'python3', 'ps', 'awk', 'date', 'sleep', 'mktemp', 'rm', 'cat'):
                    (bindir / name).symlink_to(shutil.which(name))
                result = subprocess.run([str(bindir / 'bash'), str(script), '--idle', '0', '--sample', '0.5'],
                                        cwd=root, env={**os.environ, 'PATH': str(bindir)},
                                        capture_output=True, text=True, timeout=10, check=True)
                row = next(line for line in result.stdout.splitlines() if f'| {child.pid} |' in line)
                fields = [field.strip() for field in row.split('|')]
                self.assertEqual(fields[1], 'sankasi-budget')
                self.assertGreaterEqual(float(fields[3]), 24)
                self.assertGreater(float(fields[4]), 0)
                self.assertIn('Total RSS**:', result.stdout)
            finally:
                child.terminate()
                child.wait(timeout=5)
                child.stdout.close()

    def test_invalid_intervals_fail_before_waiting(self):
        script = Path(__file__).resolve().parents[1] / 'pc3-budget.sh'
        for args in (['--idle'], ['--idle', '-1'], ['--sample', '0'], ['--sample', 'nan']):
            with self.subTest(args=args):
                result = subprocess.run(['bash', str(script), *args], capture_output=True, timeout=5)
                self.assertNotEqual(result.returncode, 0)


if __name__ == '__main__':
    unittest.main()
