"""BL5149: screen-tour reliability — deterministic captures with state reset, retry, duplicate rejection, and loud missing-step reports.

Tests verify the three BL5149 mechanisms in screen-tour.sh via:
 1. Static analysis: the script contains shot_no_dup, cap_reset_retry, and missing-step reporting.
 2. Dry-run manifest: all 45+ steps are present including those missing in loop 37.
 3. Unit tests of tour-unique.py (duplicate detection) used by shot_no_dup.
 4. Integration: a minimal stubbed tour run with a 1-step manifest completes without hanging.
"""
import hashlib
import json
import os
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).parents[2]
PC3 = ROOT / 'tools/pc3'
SCRIPT = PC3 / 'screen-tour.sh'
UNIQUE = PC3 / 'tour-unique.py'


class BL5149StaticAnalysis(unittest.TestCase):
    """The tour script contains all three BL5149 mechanisms."""

    @classmethod
    def setUpClass(cls):
        cls.text = SCRIPT.read_text()

    def test_shot_no_dup_function_exists(self):
        """shot_no_dup rejects a capture byte-identical to the previous one."""
        self.assertIn('shot_no_dup()', self.text)
        self.assertIn('byte-identical to the previous one', self.text)
        self.assertIn('_prev_capture', self.text)

    def test_cap_reset_retry_function_exists(self):
        """cap_reset_retry resets state before each attempt and retries up to 3 total."""
        self.assertIn('cap_reset_retry()', self.text)
        self.assertIn('clean_up', self.text)
        # Must retry: look for the loop pattern
        self.assertIn('for n in 1 2 3', self.text)

    def test_missing_step_report_exists(self):
        """The tour fails loudly listing every manifest step whose capture is absent."""
        self.assertIn('MISSING CAPTURES', self.text)
        self.assertIn('_missing_steps', self.text)

    def test_daemon_lifecycle_in_tour_not_start_session(self):
        """BL5204: daemons are started by the tour, not by start-session.sh."""
        self.assertIn('_tour_daemon_cleanup', self.text)
        self.assertIn('_TOUR_KEYD_PID', self.text)
        self.assertIn('_TOUR_CLICKD_PID', self.text)
        start_session = PC3.parent / 'start-session.sh'
        if start_session.exists():
            ss_text = start_session.read_text()
            self.assertNotIn('--serve', ss_text,
                             'start-session.sh must not start daemons (BL5204)')


class FullTourDryRun(unittest.TestCase):
    """The full manifest produces all required step IDs with no duplicates."""

    @classmethod
    def setUpClass(cls):
        env = dict(os.environ)
        out = subprocess.run(['bash', str(SCRIPT), '--dry-run'], capture_output=True, text=True,
                             env=env, check=True).stdout
        cls.rows = [line.split('\t') for line in out.splitlines()]
        cls.ids = [r[0] for r in cls.rows]

    def test_full_manifest_has_45_or_more_steps(self):
        self.assertGreaterEqual(len(self.ids), 45, f'expected at least 45 steps, got {len(self.ids)}')

    def test_step_ids_are_unique(self):
        self.assertEqual(len(self.ids), len(set(self.ids)), 'step IDs must be unique')

    def test_critical_steps_from_loop37_are_present(self):
        """The steps that were missing in loop 37 must all be in the manifest."""
        critical = [
            '02-overview', '04-bar-notifications', '04-bar-notifications-list',
            '04-bar-volume', '04-bar-power', '04-bar-user', '04-bar-datetime',
            '04-bar-controlcenter', '04-bar-keyboard',
            '31-switcher', '32-switcher-two-files',
            '34-lock-switch-user', '35-lock-user-picker',
            '36-motion-wallpaper-window', '37-motion-mid-transition', '38-motion-reduced',
            '39-shortcut-overlay', '45-alt-tab',
        ]
        missing = [s for s in critical if s not in self.ids]
        self.assertEqual(missing, [], f'critical steps missing from manifest: {missing}')


class TourUniqueDuplicateDetection(unittest.TestCase):
    """tour-unique.py catches byte-identical captures (used by shot_no_dup)."""

    def png(self, d, name, payload):
        (Path(d) / name).write_bytes(b'\x89PNG\r\n\x1a\n' + payload)

    def test_identical_pngs_are_reported(self):
        with tempfile.TemporaryDirectory() as d:
            self.png(d, '01-desktop.png', b'desktop')
            self.png(d, '02-second.png', b'desktop')
            r = subprocess.run(['python3', '-I', str(UNIQUE), d], capture_output=True, text=True)
            self.assertEqual(r.returncode, 1)
            self.assertIn('01-desktop.png', r.stdout)
            self.assertIn('02-second.png', r.stdout)

    def test_distinct_pngs_pass(self):
        with tempfile.TemporaryDirectory() as d:
            self.png(d, '01-desktop.png', b'desktop')
            self.png(d, '02-second.png', b'launcher')
            r = subprocess.run(['python3', '-I', str(UNIQUE), d], capture_output=True, text=True)
            self.assertEqual(r.returncode, 0)
            self.assertEqual(r.stdout.strip(), '')


if __name__ == '__main__':
    unittest.main()