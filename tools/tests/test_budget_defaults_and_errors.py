"""Exercise a copied budget script outside the repository, including real ps data."""
from decimal import Decimal
import os
import re
import sys
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

SOURCE = Path(__file__).resolve().parents[1] / 'pc3-budget.sh'


class StandaloneBudgetTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.script = self.root / 'budget.sh'
        shutil.copyfile(SOURCE, self.script)
        self.bin = self.root / 'bin'
        self.bin.mkdir()
        self.env = dict(os.environ, PATH=f'{self.bin}:/usr/bin:/bin')
        self.command('git', 'echo git-was-invoked >&2; exit 99')
        # The reporter correctly rejects empty desktop measurements. Keep a real
        # matching process alive for timing-only runs as well.
        fixture = self.bin / 'sankasi-idle'
        fixture.symlink_to('/bin/sleep')
        worker = subprocess.Popen([str(fixture), '30'])
        def stop_worker():
            worker.terminate()
            worker.wait(timeout=5)
        self.addCleanup(stop_worker)

    def command(self, name, body):
        path = self.bin / name
        path.write_text('#!/bin/bash\n' + body + '\n')
        path.chmod(0o755)
        return path

    def run_script(self, *args):
        return subprocess.run(
            ['/bin/bash', str(self.script), *args], cwd=self.root,
            env=self.env, text=True, capture_output=True, timeout=10)

    def test_real_process_is_named_and_measured_without_checkout_or_git(self):
        sleeper = self.bin / 'sankasi-fixture'
        sleeper.symlink_to('/bin/sleep')
        proc = subprocess.Popen([str(sleeper), '30'])
        try:
            result = self.run_script('--idle', '0')
            self.assertEqual(result.returncode, 0, result.stderr)
            rows = [r.split('|') for r in result.stdout.splitlines()
                    if r.startswith('| sankasi-fixture |')]
            row = next(r for r in rows if int(r[2].strip()) == proc.pid)
            self.assertGreater(float(row[3]), 0)
            self.assertGreaterEqual(float(row[4]), 0)
            self.assertIn('**Total RSS**', result.stdout)
            self.assertNotIn('git-was-invoked', result.stderr)
        finally:
            proc.terminate()
            proc.wait(timeout=5)

    def test_default_idle_is_ten_minutes_in_both_modes_and_browser_is_reaped(self):
        log = self.root / 'waits'
        pidfile = self.root / 'browser-pid'
        self.env.update(WAIT_LOG=str(log), BROWSER_PID=str(pidfile))
        self.command('sleep', 'echo "$1" >> "$WAIT_LOG"; /bin/sleep 0.1')
        self.command('firefox', 'echo "$$" > "$BROWSER_PID"; exec /bin/sleep 30')
        for args in [(), ('--with-firefox',)]:
            result = self.run_script(*args)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn('Idle settle: 600s', result.stdout)
        self.assertEqual(log.read_text().splitlines(), ['600', '600'])
        with self.assertRaises(ProcessLookupError):
            os.kill(int(pidfile.read_text()), 0)

    def test_total_cpu_retains_the_precision_of_real_process_rows(self):
        workers = []
        code = """data = bytearray(8 * 1024 * 1024)
print('ready', flush=True)
while True:
    sum(range(5000))
"""
        try:
            for index in range(3):
                executable = self.bin / f'sankasi-total-{index}'
                executable.symlink_to(sys.executable)
                child = subprocess.Popen([str(executable), '-c', code],
                                         stdout=subprocess.PIPE, text=True)
                workers.append(child)
                self.assertEqual(child.stdout.readline().strip(), 'ready')
            result = self.run_script('--idle', '0', '--sample', '0.37')
            self.assertEqual(result.returncode, 0, result.stderr)
            rows = [line.split('|') for line in result.stdout.splitlines()
                    if re.match(r'\| .+ \| [0-9]+ \|', line)]
            for child in workers:
                row = next(row for row in rows if int(row[2]) == child.pid)
                self.assertGreater(Decimal(row[3]), 8)
                self.assertGreater(Decimal(row[4]), 0)
            total = re.search(r'Total CPU\*\*: ([0-9]+\.[0-9]{2})%', result.stdout)
            self.assertIsNotNone(total, 'CPU total must retain the precision of its rows')
            self.assertEqual(Decimal(total[1]), sum(Decimal(row[4]) for row in rows))
        finally:
            for child in workers:
                child.terminate()
                child.wait(timeout=5)
                child.stdout.close()

    def test_ps_failure_is_reported_as_failure(self):
        self.command('ps', 'echo snapshot-failed >&2; exit 42')
        result = self.run_script('--idle', '0')
        self.assertEqual(result.returncode, 42)
        self.assertIn('snapshot-failed', result.stderr)
        self.assertNotIn('**Total RSS**', result.stdout)

    def test_invalid_idle_values_fail_before_waiting(self):
        for args in [('--idle',), ('--idle', '-1'), ('--idle', 'abc')]:
            result = self.run_script(*args)
            self.assertEqual(result.returncode, 2, result.stderr)
            self.assertIn('Usage:', result.stderr)


if __name__ == '__main__':
    unittest.main()
