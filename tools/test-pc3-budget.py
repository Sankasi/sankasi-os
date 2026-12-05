#!/usr/bin/env python3
"""Run the standalone budget script against a real resident Linux process."""
import os
import sys
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().with_name('pc3-budget.sh')


def fixture_inventory(directory, pids):
    """Enumerate real fixture PIDs, excluding other builders' browser fixtures.

    The sampler still reads the real /proc RSS, tick and start-time fields.
    Only discovery is scoped; no measurement values are fabricated.
    """
    directory = Path(directory)
    executable = shutil.which('ps')
    wrapper = directory / 'ps'
    wrapper.write_text(f'#!{sys.executable}\n' +
        'import subprocess, sys\n' +
        f'pids = {set(pids)!r}\n' +
        f'result = subprocess.run([{executable!r}, *sys.argv[1:]], capture_output=True, text=True)\n' +
        'sys.stderr.write(result.stderr)\n' +
        'for line in result.stdout.splitlines():\n' +
        '    if line.split() and int(line.split()[0]) in pids: print(line)\n' +
        'sys.exit(result.returncode)\n')
    wrapper.chmod(0o755)
    return dict(os.environ, PATH=str(directory) + os.pathsep + os.environ['PATH'])


class BudgetTest(unittest.TestCase):
    def test_standalone_report_measures_real_process(self):
        with tempfile.TemporaryDirectory() as directory:
            script = Path(directory) / 'budget.sh'
            shutil.copyfile(SCRIPT, script)
            # No checkout or .git accompanies the copied script.
            child = subprocess.Popen(['python3', '-u', '-c', '''
import ctypes, time
ctypes.CDLL(None).prctl(15, b"sankasi-budget", 0, 0, 0)
resident = bytearray(32 * 1024 * 1024)
print("ready", flush=True)
time.sleep(60)
'''], stdout=subprocess.PIPE, text=True)
            try:
                self.assertEqual(child.stdout.readline().strip(), 'ready')
                # Sample the real resident child without unrelated browser sessions.
                report = subprocess.run(['bash', str(script), '--idle', '0', '--sample', '0.1'],
                                        cwd=directory, env=fixture_inventory(directory, [child.pid]),
                                        capture_output=True, text=True, check=True).stdout
                row = next(line for line in report.splitlines()
                           if f'| {child.pid} |' in line)
                cells = [cell.strip() for cell in row.split('|')]
                self.assertEqual(cells[1], 'sankasi-budget')
                self.assertGreaterEqual(float(cells[3]), 32)
                self.assertGreaterEqual(float(cells[4]), 0)
                self.assertIn('Baseline (no Firefox)', report)
            finally:
                child.terminate()
                child.wait()
                child.stdout.close()

    def test_full_executable_name_survives_kernel_comm_truncation(self):
        with tempfile.TemporaryDirectory() as directory:
            # exec -a sets a genuine process argv without needing an installed
            # desktop binary. The kernel comm remains a short worker name.
            code = """
import ctypes, time
ctypes.CDLL(None).prctl(15, b"sankasi-worker", 0, 0, 0)
resident = bytearray(8 * 1024 * 1024)
print("ready", flush=True)
time.sleep(60)
"""
            child = subprocess.Popen(
                ['bash', '-c', 'exec -a /usr/bin/sankasi-budget-long-executable "$1" -u -c "$2"',
                 'budget-fixture', sys.executable, code],
                stdout=subprocess.PIPE, text=True)
            try:
                self.assertEqual(child.stdout.readline().strip(), 'ready')
                report = subprocess.run(
                    ['bash', str(SCRIPT), '--idle', '0'], cwd=directory,
                    capture_output=True, text=True, check=True).stdout
                row = next(line for line in report.splitlines() if f'| {child.pid} |' in line)
                cells = [cell.strip() for cell in row.split('|')]
                self.assertEqual(cells[1], 'sankasi-budget-long-executable')
                self.assertGreaterEqual(float(cells[3]), 8)
            finally:
                child.terminate()
                child.wait()
                child.stdout.close()

    def test_firefox_mode_waits_and_cleans_up_launched_process(self):
        with tempfile.TemporaryDirectory() as directory:
            browser = Path(directory) / 'firefox'
            browser.write_text(f"#!{sys.executable}\n" + """
import ctypes, os, time
ctypes.CDLL(None).prctl(15, b"firefox-fixture", 0, 0, 0)
resident = bytearray(16 * 1024 * 1024)
with open(os.environ['BROWSER_PID_FILE'], 'w') as output:
    output.write(str(os.getpid()))
time.sleep(60)
""")
            browser.chmod(0o755)
            pid_file = Path(directory) / 'browser.pid'
            env = dict(os.environ, PATH=directory + os.pathsep + os.environ['PATH'],
                       BROWSER_PID_FILE=str(pid_file))
            result = subprocess.run(['bash', str(SCRIPT), '--with-firefox', '--idle', '1', '--sample', '0.1'],
                                    env=env, capture_output=True, text=True, check=True)
            pid = int(pid_file.read_text())
            self.assertIn(f'| firefox-fixture | {pid} |', result.stdout)
            self.assertIn('Waiting 1s', result.stderr)
            with self.assertRaises(ProcessLookupError):
                os.kill(pid, 0)

    def test_browser_helpers_with_other_names_are_measured(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            script = root / 'budget.sh'
            shutil.copyfile(SCRIPT, script)
            browser = root / 'firefox'
            browser.write_text(f"#!{sys.executable}\n" + """
import ctypes, subprocess, sys, signal, time
ctypes.CDLL(None).prctl(15, b"firefox-test", 0, 0, 0)
helper = subprocess.Popen([sys.executable, '-u', '-c', '''
import ctypes, time
ctypes.CDLL(None).prctl(15, b"Web Content", 0, 0, 0)
resident = bytearray(24 * 1024 * 1024)
print("ready", flush=True)
time.sleep(60)
'''], stdout=subprocess.PIPE, text=True)
helper.stdout.readline()
signal.signal(signal.SIGTERM, lambda *args: sys.exit(0))
try:
    time.sleep(60)
finally:
    helper.terminate()
    helper.wait()
""")
            browser.chmod(0o755)
            # Own the process tree so the test can always reap it, even on failure.
            parent = subprocess.Popen([str(browser)], stdin=subprocess.PIPE)
            try:
                import time
                time.sleep(.5)
                result = subprocess.run(
                    ['bash', str(script), '--with-firefox', '--idle', '1'],
                    cwd=root, env=dict(os.environ, PATH=str(root) + os.pathsep + os.environ['PATH']),
                    text=True, capture_output=True, timeout=10)
                self.assertEqual(result.returncode, 0, result.stderr)
                rows = [line for line in result.stdout.splitlines() if '| Web Content |' in line]
                self.assertTrue(rows, result.stdout)
                for row in rows:
                    cells = [cell.strip() for cell in row.split('|')]
                    self.assertGreaterEqual(float(cells[3]), 24)
                    self.assertEqual(cells[5], 'browser')
            finally:
                parent.stdin.close()
                parent.terminate()
                parent.wait(timeout=5)

    def test_empty_process_namespace_does_not_emit_budget_summary(self):
        result = subprocess.run(
            ['unshare', '--user', '--map-root-user', '--pid', '--fork', '--mount-proc',
             'bash', str(SCRIPT), '--idle', '0', '--sample', '0.1'],
            capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 1)
        self.assertIn('No Sankasi/Sankasi processes found', result.stderr)
        self.assertNotIn('## Summary', result.stdout)

    def test_failed_ps_does_not_emit_budget_summary(self):
        with tempfile.TemporaryDirectory() as directory:
            ps = Path(directory) / 'ps'
            ps.write_text('#!/bin/sh\nexit 1\n')
            ps.chmod(0o755)
            env = dict(os.environ, PATH=directory + os.pathsep + os.environ['PATH'])
            result = subprocess.run(['bash', str(SCRIPT), '--idle', '0'],
                                    env=env, capture_output=True, text=True)
            self.assertEqual(result.returncode, 1)
            self.assertIn('ps failed', result.stderr)
            self.assertNotIn('## Summary', result.stdout)

    def test_invalid_idle_is_rejected(self):
        for args in (['--idle'], ['--idle', '-1'], ['--idle', 'abc']):
            result = subprocess.run(['bash', str(SCRIPT), *args], capture_output=True, text=True)
            self.assertEqual(result.returncode, 2)
            self.assertIn('--idle requires', result.stderr)




class BudgetIntegrationTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.pids = []
        self.script = self.root / 'budget.sh'
        shutil.copyfile(SCRIPT, self.script)

    def run_budget(self, *args):
        return subprocess.run(['bash', str(self.script), *args], cwd=self.root,
                              text=True, capture_output=True, timeout=15,
                              env=fixture_inventory(self.root, self.pids))

    def process(self, name):
        executable = self.root / name
        executable.symlink_to(sys.executable)
        child = subprocess.Popen([str(executable), '-c',
            'import sys; data=bytearray(24*1024*1024); print("ready", flush=True); '
            'exec("while True: sum(range(10000))")'], stdout=subprocess.PIPE, text=True)
        def cleanup():
            child.terminate()
            child.wait(timeout=5)
            child.stdout.close()
        self.addCleanup(cleanup)
        self.pids.append(child.pid)
        self.assertEqual(child.stdout.readline().strip(), 'ready')
        return child

    def test_real_rss_interval_cpu_full_name_and_baseline_refusal(self):
        child = self.process('sankasi-budget-test')
        firefox = self.process('firefox-esr')
        rejected = self.run_budget('--idle', '0', '--sample', '0.1')
        self.assertEqual(rejected.returncode, 1)
        self.assertIn('Baseline requires Firefox to be closed', rejected.stderr)
        self.assertNotIn('Total RSS', rejected.stdout)
        firefox.terminate()
        firefox.wait(timeout=5)
        result = self.run_budget('--idle', '0', '--sample', '1')
        self.assertEqual(result.returncode, 0, result.stderr)
        row = next(line for line in result.stdout.splitlines() if f'| {child.pid} |' in line)
        cells = [cell.strip() for cell in row.split('|')]
        self.assertEqual(cells[1], 'sankasi-budget-test')
        self.assertGreater(float(cells[3]), 24)
        self.assertGreater(float(cells[4]), 1)
        self.assertNotIn(f'| {firefox.pid} |', result.stdout)

    def test_isolated_browser_is_sampled_and_cleaned_up(self):
        firefox = self.root / 'firefox'
        firefox.write_text('#!/bin/bash\necho "$$" > "${BUDGET_TEST_PID}"\nexec -a firefox sleep 30\n')
        firefox.chmod(0o755)
        pid_file = self.root / 'browser.pid'
        env = dict(os.environ, PATH=f'{self.root}:' + os.environ['PATH'], BUDGET_TEST_PID=str(pid_file))
        result = subprocess.run(['bash', str(self.script), '--with-firefox', '--idle', '1', '--sample', '0.1'],
                                cwd=self.root, env=env, capture_output=True, text=True, timeout=15)
        self.assertEqual(result.returncode, 0, result.stderr)
        pid = int(pid_file.read_text())
        self.assertIn(f'| firefox | {pid} |', result.stdout)
        self.assertFalse(Path(f'/proc/{pid}').exists(), 'isolated browser leaked')

    def test_bad_durations_fail_without_waiting(self):
        for args in [('--idle',), ('--idle', '-1'), ('--idle', 'nan'),
                     ('--sample', 'inf'), ('--sample', '0')]:
            with self.subTest(args=args):
                result = self.run_budget(*args)
                self.assertNotEqual(result.returncode, 0)
                self.assertNotIn('Total RSS', result.stdout)


if __name__ == '__main__':
    unittest.main()
