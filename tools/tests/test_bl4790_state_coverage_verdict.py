"""BL4790: the apps tour fails loudly when a named state capture never established.

Loop 8 shipped state captures identical to the default screen (astra: "unchanged
pictures are not treated as proof"). The tour already kept an unchanged capture;
BL4790 makes keeping it also fail the run, listing every state that must be
recaptured for real. The verdict function is defined before the --dry-run exit so
it can be sourced and driven directly against real-shaped evidence lines.
"""
import re
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).parents[2]
LIB = ROOT / 'tools/pc3/bl4790-state-coverage-lib.sh'
TOUR = ROOT / 'tools/pc3/tour-apps.sh'


def run_state_fail(entries):
    """Source the shipped verdict library and drive bl4790_state_fail with the
    given unchanged-state entries."""
    quoted = ' '.join(f'"{e}"' for e in entries)
    r = subprocess.run(
        ['bash', '-c',
         f'source "$1"; bl4790_state_fail {quoted}', 'sh', str(LIB)],
        capture_output=True, text=True)
    return r.returncode, r.stderr


class TestBL4790StateCoverageVerdict(unittest.TestCase):
    def test_clean_states_pass(self):
        rc, err = run_state_fail([])
        self.assertEqual(rc, 0)
        self.assertEqual(err, '')

    def test_unchanged_state_fails_and_is_listed(self):
        rc, err = run_state_fail(['sankasi-files dialog'])
        self.assertEqual(rc, 1)
        self.assertIn('FAIL state coverage', err)
        self.assertIn('sankasi-files dialog', err)
        self.assertIn('identical to the default screen', err)

    def test_every_failing_state_is_listed(self):
        entries = ['sankasi-calendar next', 'sankasi-terminal tabs (no capture)']
        rc, err = run_state_fail(entries)
        self.assertEqual(rc, 1)
        self.assertIn('2 state capture(s)', err)
        for e in entries:
            self.assertIn(e, err)

    def test_the_shipped_loop_uses_the_verdict(self):
        src = TOUR.read_text()
        self.assertIn('bl4790-state-coverage-lib.sh', src)
        self.assertGreaterEqual(len(re.findall(r'unchanged\+=', src)), 2,
            'the tour must collect unchanged states and missing captures')
        self.assertIn('if ! bl4790_state_fail', src)
        self.assertIn('bl4790_state_fail', LIB.read_text())


if __name__ == '__main__':
    unittest.main()
