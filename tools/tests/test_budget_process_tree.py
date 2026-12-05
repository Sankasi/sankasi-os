"""Exercise the copied standalone script against real Linux processes, no PC3."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import unittest


class BudgetTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.script = self.root / 'budget.sh'
        shutil.copyfile(Path(__file__).resolve().parents[1] / 'pc3-budget.sh', self.script)
        self.children = []
        # A sleeping desktop component with a known nonzero RSS.
        self.component = self.spawn('sankasi-bl84', busy=False)

    def tearDown(self):
        for child in self.children:
            child.terminate()
            child.wait(timeout=5)
            child.stdout.close()
        self.temp.cleanup()

    def spawn(self, name, busy):
        code = '''import ctypes, sys, time
ctypes.CDLL(None).prctl(15, sys.argv[1].encode(), 0, 0, 0)
data = bytearray(16 * 1024 * 1024)
print('ready', flush=True)
if sys.argv[2] == 'busy':
    while True: pass
else:
    time.sleep(60)
'''
        child = subprocess.Popen(['python3', '-c', code, name, 'busy' if busy else 'idle'], stdout=subprocess.PIPE, text=True)
        self.children.append(child)
        self.assertEqual(child.stdout.readline().strip(), 'ready')
        return child

    def run_budget(self, *args, env=None):
        return subprocess.run(['bash', str(self.script), '--idle', '0', '--sample', '0.4', *args],
                              cwd=self.root, capture_output=True, text=True, timeout=10, env=env)

    def process_row(self, output, pid):
        return next(line.split('|')[1:-1] for line in output.splitlines() if f'| {pid} |' in line)

    def test_standalone_real_rss_and_interval_cpu(self):
        busy = self.spawn('sankasi-bl84', busy=True)
        result = self.run_budget()
        self.assertEqual(result.returncode, 0, result.stderr)
        sleeper = self.process_row(result.stdout, self.component.pid)
        worker = self.process_row(result.stdout, busy.pid)
        self.assertEqual(sleeper[0].strip(), 'sankasi-bl84')
        self.assertGreater(float(sleeper[2]), 16)
        self.assertLess(float(sleeper[3]), 10)
        self.assertGreater(float(worker[3]), 10)
        self.assertIn('Total RSS**:', result.stdout)
        self.assertIn('Baseline (no Firefox)', result.stdout)

    def test_browser_wait_tree_and_cleanup(self):
        # Real executable browser stand-in, with a helper whose name doesn't
        # match firefox: both must be measured and the launched parent reaped.
        browser = self.root / 'firefox'
        browser.write_text('''#!/usr/bin/python3
import ctypes, os, subprocess, time
from pathlib import Path
ctypes.CDLL(None).prctl(15, b'firefox', 0, 0, 0)
Path('browser.pid').write_text(str(os.getpid()))
helper = subprocess.Popen(['/bin/sleep', '60'])
Path('helper.pid').write_text(str(helper.pid))
import signal
def stop(*args):
    helper.terminate()
    helper.wait()
    raise SystemExit(0)
signal.signal(signal.SIGTERM, stop)
time.sleep(60)
''')
        browser.chmod(0o755)
        env = dict(os.environ, PATH=f'{self.root}:/usr/bin:/bin')
        started = time.monotonic()
        result = self.run_budget('--with-firefox', '--idle', '1', env=env)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertGreaterEqual(time.monotonic() - started, 1.4)
        parent = int((self.root / 'browser.pid').read_text())
        helper = int((self.root / 'helper.pid').read_text())
        self.assertEqual(self.process_row(result.stdout, parent)[0].strip(), 'firefox')
        self.assertEqual(self.process_row(result.stdout, helper)[0].strip(), 'sleep')
        self.assertFalse(Path(f'/proc/{parent}').exists())
        self.assertFalse(Path(f'/proc/{helper}').exists())

    def test_browser_exit_during_sample_refuses_a_budget_summary(self):
        browser = self.root / 'firefox'
        browser.write_text("#!/usr/bin/python3\nimport ctypes, time\nctypes.CDLL(None).prctl(15, b'firefox', 0, 0, 0)\ntime.sleep(0.25)\n")
        browser.chmod(0o755)
        env = dict(os.environ, PATH=f'{self.root}:/usr/bin:/bin')
        result = self.run_budget('--with-firefox', '--sample', '0.6', env=env)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('Firefox exited during sampling', result.stderr)
        self.assertNotIn('## Summary', result.stdout)

    def test_invalid_intervals_fail_without_waiting(self):
        for args in [('--idle', '-1'), ('--sample', '0'), ('--idle', 'nan'), ('--sample', 'inf'), ('--idle',)]:
            result = self.run_budget(*args)
            self.assertNotEqual(result.returncode, 0)
            self.assertNotIn('Total RSS**:', result.stdout)


if __name__ == '__main__':
    unittest.main()
