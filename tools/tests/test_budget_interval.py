"""Exercise the copied standalone script against a real Linux process."""
from pathlib import Path
import shutil
import subprocess
import tempfile
import sys
import os
import time
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "pc3-budget.sh"


class BudgetTests(unittest.TestCase):
    def test_standalone_real_process_rss_and_interval_cpu(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            script = root / "budget.sh"
            shutil.copyfile(SCRIPT, script)
            # Linux comm truncates this name; the report must retain it.
            executable = root / "sankasi-budget-test-process"
            shutil.copyfile("/bin/sleep", executable)
            executable.chmod(0o755)
            child = subprocess.Popen([str(executable), "30"])
            try:
                report = subprocess.run(["bash", str(script), "--idle", "0", "--sample", "0.2"],
                                        cwd=root, capture_output=True, text=True, timeout=10, check=True)
                row = next(line for line in report.stdout.splitlines() if f"| {child.pid} |" in line)
                cells = [cell.strip() for cell in row.split("|")]
                self.assertEqual(cells[1], executable.name)
                self.assertGreater(float(cells[3]), 0)
                self.assertEqual(float(cells[4]), 0)
                self.assertIn("**Total RSS**:", report.stdout)
                self.assertNotIn("git", report.stderr.lower())
            finally:
                child.terminate()
                child.wait(timeout=5)

    def test_busy_process_reports_measured_cpu(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = Path(directory) / "sankasi-budget-busy-process"
            shutil.copyfile(sys.executable, executable)
            executable.chmod(0o755)
            child = subprocess.Popen([str(executable), "-c", "while True: pass"])
            try:
                result = subprocess.run(["bash", str(SCRIPT), "--idle", "0.1", "--sample", "0.5"],
                                        capture_output=True, text=True, timeout=10, check=True)
                row = next(line for line in result.stdout.splitlines() if f"| {child.pid} |" in line)
                cells = [cell.strip() for cell in row.split("|")]
                self.assertGreater(float(cells[4]), 0)
            finally:
                child.terminate()
                child.wait(timeout=5)

    def test_equals_sample_option_with_real_process(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = Path(directory) / "sankasi-budget-equals"
            shutil.copyfile("/bin/sleep", executable)
            executable.chmod(0o755)
            child = subprocess.Popen([str(executable), "30"])
            try:
                result = subprocess.run(["bash", str(SCRIPT), "--idle=0", "--sample=0.1"],
                                        capture_output=True, text=True, timeout=10, check=True)
                self.assertIn(f"| {executable.name} | {child.pid} |", result.stdout)
            finally:
                child.terminate()
                child.wait(timeout=5)

    def test_interrupt_interval_idle_reaps_browser_and_profile(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            browser = root / "firefox"
            record = root / "started"
            browser.write_text(f"#!{sys.executable}\n" + r"""
import os, sys, time
from pathlib import Path
profile = sys.argv[sys.argv.index('--profile') + 1]
Path(os.environ['BUDGET_BROWSER_RECORD']).write_text(str(os.getpid()) + '\n' + profile)
time.sleep(60)
""")
            browser.chmod(0o755)
            env = dict(os.environ, PATH=str(root) + os.pathsep + os.environ['PATH'],
                       BUDGET_BROWSER_RECORD=str(record))
            reporter = subprocess.Popen(["bash", str(SCRIPT), "--with-firefox", "--sample=1"],
                                        env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            browser_pid = None
            try:
                deadline = time.monotonic() + 5
                while not record.exists() and time.monotonic() < deadline and reporter.poll() is None:
                    time.sleep(.02)
                self.assertTrue(record.exists(), 'browser did not start')
                browser_pid, profile = record.read_text().splitlines()
                self.assertTrue(Path(profile).is_dir())
                reporter.terminate()
                reporter.communicate(timeout=5)
                self.assertEqual(reporter.returncode, 143)
                with self.assertRaises(ProcessLookupError):
                    os.kill(int(browser_pid), 0)
                self.assertFalse(Path(profile).exists())
            finally:
                if reporter.poll() is None:
                    reporter.terminate()
                    reporter.communicate(timeout=5)
                if browser_pid is not None:
                    try:
                        os.kill(int(browser_pid), 15)
                    except ProcessLookupError:
                        pass

    def test_invalid_durations_fail_before_waiting(self):
        for arguments in (("--idle", "-1"), ("--sample", "0"), ("--idle", "nan"), ("--idle",)):
            with self.subTest(arguments=arguments):
                result = subprocess.run(["bash", str(SCRIPT), *arguments], capture_output=True,
                                        text=True, timeout=5)
                self.assertNotEqual(result.returncode, 0)
                self.assertNotIn("**Total RSS**:", result.stdout)


if __name__ == "__main__":
    unittest.main()
