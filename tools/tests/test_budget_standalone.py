#!/usr/bin/env python3
"""BL84: run the standalone reporter against actual Linux process metrics."""
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "pc3-budget.sh"
WORKER = '''import ctypes, time
ctypes.CDLL(None).prctl(15, b"sankasi-bl84", 0, 0, 0)
memory = bytearray(24 * 1024 * 1024)
while True:
    sum(range(10000))
'''


class StandaloneBudget(unittest.TestCase):
    def test_term_during_long_settle_reaps_own_children(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            script = root / "budget.sh"
            shutil.copyfile(SCRIPT, script)
            pidfile = root / "browser.pid"
            browser = root / "firefox"
            browser.write_text(f"#!{sys.executable}\n" + f"""
import os, time
open({str(pidfile)!r}, "w").write(str(os.getpid()))
time.sleep(600)
""")
            browser.chmod(0o755)
            env = dict(os.environ, PATH=directory + os.pathsep + os.environ["PATH"], TMPDIR=directory)
            process = subprocess.Popen(
                ["bash", str(script), "--with-firefox", "--idle", "600"],
                env=env, cwd=root, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                text=True, start_new_session=True,
            )
            try:
                deadline = time.monotonic() + 5
                while not pidfile.exists() and time.monotonic() < deadline:
                    time.sleep(.01)
                self.assertTrue(pidfile.exists(), "browser failed to start")
                browser_pid = int(pidfile.read_text())
                children_file = Path(f"/proc/{process.pid}/task/{process.pid}/children")
                children = [int(pid) for pid in children_file.read_text().split()]
                self.assertIn(browser_pid, children)
                process.terminate()
                output, errors = process.communicate(timeout=2)
                self.assertEqual(process.returncode, 143, errors)
                self.assertNotIn("Total RSS", output)
                for pid in children:
                    with self.assertRaises(ProcessLookupError):
                        os.kill(pid, 0)
                self.assertEqual(list(root.glob("tmp.*")), [])
            finally:
                # This process group belongs exclusively to this test run.
                try:
                    os.killpg(process.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                process.communicate(timeout=5)

    def test_real_process_snapshot_and_browser_lifecycle(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            script = root / "budget.sh"
            shutil.copyfile(SCRIPT, script)
            # An isolated PATH proves the copied script never needs git/repo tools.
            binaries = root / "bin"
            binaries.mkdir()
            for command in ("bash", "ps", "awk", "sleep", "date", "mktemp", "rm", "cat", "python3"):
                (binaries / command).symlink_to(shutil.which(command))
            env = dict(os.environ, PATH=str(binaries))
            worker = subprocess.Popen([sys.executable, "-c", WORKER])
            try:
                time.sleep(0.3)
                def run(*args):
                    return subprocess.run(
                        [str(binaries / "bash"), str(script), *args],
                        cwd=root, env=env, text=True, capture_output=True, timeout=15,
                    )
                start = time.monotonic()
                report = run("--idle", "1")
                self.assertEqual(report.returncode, 0, report.stderr)
                self.assertGreaterEqual(time.monotonic() - start, 1)
                rows = [line.split("|")[1:-1] for line in report.stdout.splitlines()
                        if re.match(r"\| .+ \| \d+ \|", line)]
                own = next(row for row in rows if int(row[1]) == worker.pid)
                self.assertEqual(own[0].strip(), "sankasi-bl84")
                self.assertGreater(float(own[2]), 24)
                self.assertGreater(float(own[3]), 0)
                total = float(re.search(r"Total RSS\*\*: ([0-9.]+)", report.stdout)[1])
                self.assertAlmostEqual(total, sum(float(row[2]) for row in rows), delta=.02 * len(rows))
                for args in (("--idle",), ("--idle", "-1"), ("--idle", "x")):
                    self.assertEqual(run(*args).returncode, 2)
                missing = run("--with-firefox", "--idle", "0")
                self.assertNotEqual(missing.returncode, 0)
                self.assertIn("not installed", missing.stderr)
                # A real process named firefox-esr exercises launch, report and
                # cleanup without requiring a graphical browser/session in CI.
                browser = binaries / "firefox-esr"
                pidfile = root / "browser.pid"
                browser.write_text(f'''#!{sys.executable}
import ctypes, os, time
ctypes.CDLL(None).prctl(15, b"firefox-esr", 0, 0, 0)
open({str(pidfile)!r}, "w").write(str(os.getpid()))
print("browser stdout must not appear in report", flush=True)
time.sleep(30)
''')
                browser.chmod(0o755)
                start = time.monotonic()
                report = run("--with-firefox", "--idle", "1")
                self.assertEqual(report.returncode, 0, report.stderr)
                self.assertGreaterEqual(time.monotonic() - start, 1)
                self.assertIn("| firefox-esr |", report.stdout)
                self.assertNotIn("browser stdout", report.stdout)
                with self.assertRaises(ProcessLookupError):
                    os.kill(int(pidfile.read_text()), 0)
                browser.write_text(f"#!{sys.executable}\nraise SystemExit(7)\n")
                report = run("--with-firefox", "--idle", "1")
                self.assertNotEqual(report.returncode, 0)
                self.assertIn("did not remain running", report.stderr)
            finally:
                worker.terminate()
                worker.wait(timeout=5)


if __name__ == "__main__":
    unittest.main()
