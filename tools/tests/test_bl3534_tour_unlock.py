"""BL3534: the screen tour is of the desktop. It unlocks a locked session before the first capture and again before any capture the idle lock
interrupted, rejects a capture taken under a lock screen, and fails loudly (exit 2, a message, nothing touched) when it cannot unlock."""
import os
import subprocess
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import test_bl1818_screen_tour as base  # noqa: E402

SCRIPT = base.SCRIPT

LOCK = Path(__file__).parents[2] / 'tools/pc3/tour-lock.py'


class Unlock(unittest.TestCase):
    # the stand-in session of BL1818, without its tests
    setUp = base.StubbedSession.setUp
    tearDown = base.StubbedSession.tearDown
    script = base.StubbedSession.script
    build_stubs = base.StubbedSession.build_stubs

    def run_tour(self, **extra):
        self.build_stubs(('notifications', 'wifi', 'volume', 'power', 'user', 'datetime'))
        # a stand-in session lock: the file `locked` in the stand-in compositor's state
        self.script(self.bin / 'tour-lock', '#!/bin/bash\n[ -e "$TOURUI/locked" ] && echo locked || echo unlocked\n')
        # unlocking: removes it (STUB_UNLOCK_FAILS: it does nothing, as when logind refuses); each call is logged
        self.script(self.bin / 'tour-unlock', '#!/bin/bash\necho unlock >> "$TOURLOG"\n[ -n "$STUB_UNLOCK_FAILS" ] || rm -f "$TOURUI/locked"\n')
        # the idle lock coming back after the Nth capture (STUB_RELOCK_AFTER)
        grim = (self.bin / 'grim').read_text()
        self.script(self.bin / 'grim', grim.replace('#!/bin/bash\n', '#!/bin/bash\nn=$(cat "$TOURUI/grims" 2>/dev/null || echo 0); echo $((n+1)) > "$TOURUI/grims"\n'
                    '[ -n "$STUB_RELOCK_AFTER" ] && [ "$n" = "$STUB_RELOCK_AFTER" ] && touch "$TOURUI/locked"\n', 1))
        env = dict(os.environ, HOME=str(self.home), PATH=f'{self.bin}:' + os.environ['PATH'], TOURLOG=str(self.log), TOURUI=str(self.ui),
                   TOUR_STATE=str(self.bin / 'tour-state'), TOUR_LOCK=str(self.bin / 'tour-lock'), TOUR_UNLOCK=str(self.bin / 'tour-unlock'), **extra)
        r = subprocess.run(['bash', str(SCRIPT)], capture_output=True, text=True, env=env, timeout=120)
        return r, self.home / 'tour'

    def test_a_locked_session_is_unlocked_before_the_first_capture(self):
        (self.ui / 'locked').touch()
        r, tour = self.run_tour()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertFalse((self.ui / 'locked').exists())
        self.assertIn('unlock', self.log.read_text())
        self.assertTrue((tour / '01-desktop.png').exists())

    def test_an_unlockable_session_fails_the_run_loudly_with_nothing_captured_and_the_old_tour_kept(self):
        (self.ui / 'locked').touch()
        old = self.home / 'tour'
        old.mkdir()
        (old / 'keep.png').write_bytes(b'old')
        r, tour = self.run_tour(STUB_UNLOCK_FAILS='1')
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn('locked and could not be unlocked', r.stderr)
        self.assertTrue((old / 'keep.png').exists(), 'the previous tour was not moved aside')
        self.assertFalse((self.home / 'tour-prev').exists())
        self.assertEqual(sorted(p.name for p in tour.glob('*.png')), ['keep.png'])

    def test_a_lock_screen_that_comes_back_mid_tour_is_unlocked_before_the_next_shot_and_the_capture_under_it_is_rejected(self):
        r, tour = self.run_tour(STUB_RELOCK_AFTER='3')
        # the third grab was taken as the lock came up: rejected, the run fails; the shots after it were taken unlocked
        self.assertNotEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn('the lock screen was up when the capture was taken', r.stderr)
        self.assertGreaterEqual(self.log.read_text().count('unlock'), 1)
        self.assertFalse((self.ui / 'locked').exists())
        names = sorted(p.stem for p in tour.glob('*.png'))
        self.assertGreaterEqual(len(names), 10, 'the tour went on after the lock was dismissed')

    def test_an_unlocked_session_is_never_asked_to_unlock(self):
        r, tour = self.run_tour()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        # (only the lock step, near the end, locks the session, and unlocks it again)
        self.assertNotIn('unlock', self.log.read_text().split('lock\n')[0])

    def test_the_tour_takes_the_screens_astra_asked_for_and_ends_unlocked_with_nothing_open(self):
        r, tour = self.run_tour()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        names = {p.stem for p in tour.glob('*.png')}
        for want in ('04-bar-notifications-list', '10-files-sidebar', '12-store-grid', '20-settings-focus-ring', '32-switcher-two-files',
                     '33-window-menu', '34-lock-switch-user', '35-lock-user-picker'):
            self.assertIn(want, names)
        log = self.log.read_text()
        self.assertEqual(log.count('notify:'), 3, 'three notifications for the popover')
        self.assertIn('key:alt+space', log)
        self.assertIn('click:seq,tap:tab', log)
        self.assertFalse((self.ui / 'locked').exists(), 'unlocked at the end')
        self.assertEqual([f.name for f in self.ui.iterdir() if f.name in ('launcher', 'popup', 'overview', 'toolbar', 'query')], [])
        # the lock step captured under the lock: the session was locked when it was taken (the log shows the lock before the Tab and Return)
        self.assertLess(log.index('lock\n'), log.index('key:Return'))

    def test_a_lock_step_with_one_account_fails_the_run_naming_it(self):
        r, tour = self.run_tour(STUB_ONE_ACCOUNT='1')
        self.assertNotEqual(r.returncode, 0)
        self.assertIn('34-lock-switch-user: fewer than two accounts', r.stderr)
        self.assertFalse((tour / '34-lock-switch-user.png').exists())


class LockReader(unittest.TestCase):
    def test_the_inspect_report_decides(self):
        import importlib.util
        spec = importlib.util.spec_from_file_location('tour_lock', LOCK)
        m = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(m)
        self.assertEqual(m.word({'session_lock': {'locked': True}}), 'locked')
        self.assertEqual(m.word({'session_lock': {'locked': False}}), 'unlocked')
        self.assertEqual(m.word({}), 'unlocked')

    def test_an_unreadable_report_prints_nothing(self):
        r = subprocess.run(['python3', '-I', str(LOCK)], capture_output=True, text=True, env=dict(os.environ, XDG_RUNTIME_DIR='/nonexistent'))
        self.assertEqual((r.returncode, r.stdout), (0, ''))


if __name__ == '__main__':
    unittest.main()
