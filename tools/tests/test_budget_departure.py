"""BL84: a process exiting during the real CPU interval invalidates totals."""
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / 'pc3-budget.sh'


class BudgetDeparture(unittest.TestCase):
    def test_exited_process_cannot_silently_lower_the_total(self):
        self.check_departure(reap=True)

    def test_unreaped_exit_cannot_silently_lower_the_total(self):
        self.check_departure(reap=False)

    def check_departure(self, reap):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            script = root / 'budget.sh'
            shutil.copyfile(SCRIPT, script)
            workers = []
            reporter = None
            try:
                for name in ('sankasi-stay', 'sankasi-exit'):
                    binary = root / name
                    shutil.copyfile('/bin/sleep', binary)
                    binary.chmod(0o755)
                    workers.append(subprocess.Popen([str(binary), '60']))
                reporter = subprocess.Popen(
                    ['bash', str(script), '--idle', '0', '--sample', '2'],
                    cwd=root, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
                # Observe our reporter's actual sampler sleeping: both /proc
                # inventories bracket this wait, so exit the worker between them.
                deadline = time.monotonic() + 5
                sampling = False
                while reporter.poll() is None and time.monotonic() < deadline:
                    children = Path(f'/proc/{reporter.pid}/task/{reporter.pid}/children')
                    try:
                        for pid in children.read_text().split():
                            command = Path(f'/proc/{pid}/cmdline').read_bytes().split(b'\0', 1)[0]
                            wait = Path(f'/proc/{pid}/wchan').read_text().strip()
                            if b'python' in command and 'nanosleep' in wait:
                                sampling = True
                                break
                    except FileNotFoundError:
                        pass
                    if sampling:
                        break
                    time.sleep(.01)
                self.assertTrue(sampling, 'reporter did not enter its measured CPU interval')
                workers[1].terminate()
                if reap:
                    workers[1].wait(timeout=5)
                else:
                    deadline = time.monotonic() + 2
                    stat = Path(f'/proc/{workers[1].pid}/stat')
                    while time.monotonic() < deadline:
                        if stat.read_text().rsplit(')', 1)[1].split()[0] == 'Z':
                            break
                        time.sleep(.01)
                    else:
                        self.fail('exited worker did not become an unreaped zombie')
                output, errors = reporter.communicate(timeout=8)
                self.assertNotEqual(reporter.returncode, 0, output)
                self.assertIn('Process set changed during CPU sample', errors)
                self.assertNotIn('**Total RSS**:', output)
                self.assertNotIn('**Total CPU**:', output)
            finally:
                if reporter is not None and reporter.poll() is None:
                    reporter.terminate()
                    reporter.communicate(timeout=5)
                for worker in workers:
                    if worker.poll() is None:
                        worker.terminate()
                    worker.wait(timeout=5)


if __name__ == '__main__':
    unittest.main()
