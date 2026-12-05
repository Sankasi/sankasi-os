"""The second-boot judge must reject a relaunch even if Welcome immediately self-exits."""
import importlib.util
from pathlib import Path
import unittest

PATH = Path(__file__).resolve().parents[1] / 'vm/check_bl579_first_boot.py'
spec = importlib.util.spec_from_file_location('bl579_vm', PATH)
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)


class SecondBoot(unittest.TestCase):
    def rows(self):
        return [dict(welcome=0, pending=False, completed='done\n', user_done=True,
                     log='first login: wizard completed\n') for _ in range(25)]

    def test_accepts_persisted_completion_and_no_process_launch(self):
        check.verify_second_boot(self.rows(), self.rows()[0]['log'])

    def test_rejects_any_transient_window(self):
        rows = self.rows()
        rows[3]['welcome'] = 1
        with self.assertRaises(AssertionError):
            check.verify_second_boot(rows, rows[0]['log'])

    def test_rejects_relaunch_that_self_exits(self):
        rows = self.rows()
        rows[-1]['log'] += 'already completed, exiting\n'
        with self.assertRaises(AssertionError):
            check.verify_second_boot(rows, rows[0]['log'])

    def test_rejects_missing_or_pending_state(self):
        for key, value in [('pending', True), ('completed', ''), ('user_done', False)]:
            rows = self.rows()
            rows[-1][key] = value
            with self.subTest(key=key), self.assertRaises(AssertionError):
                check.verify_second_boot(rows, rows[0]['log'])

    def test_rejects_early_observation(self):
        rows = self.rows()
        with self.assertRaises(AssertionError):
            check.verify_second_boot(rows[:1], rows[0]['log'])


if __name__ == '__main__':
    unittest.main()
