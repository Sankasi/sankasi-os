"""BL2039: each review capture records the build of the session it came from, and the harness fails when a capture is from another
build than the one under review or was taken before that build existed."""
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).parents[2]
BUILDS = ROOT / 'tools/pc3/tour-builds.py'
SCRIPT = ROOT / 'tools/pc3/screen-tour.sh'

NEW = '1:0.1.0+202611281200.gaaaaaaaaa'
OLD = '1:0.1.0+202611270900.gbbbbbbbbb'
# a build committed long before the stubbed tour runs, so its captures are newer than it
PAST = '1:0.1.0+202001010000.gccccccccc'
# 2026-11-28 12:00 UTC, the NEW build's commit time
NEW_TIME = 1795867200


def put(d, name, build, captured_at):
    (Path(d) / (name + '.png')).write_bytes(b'\x89PNG\r\n\x1a\n' + name.encode())
    (Path(d) / (name + '.build.json')).write_text(json.dumps({'capture': name + '.png', 'build': build, 'captured_at': captured_at}))


def run(d, build):
    return subprocess.run(['python3', '-I', str(BUILDS), str(d), '--build', build], capture_output=True, text=True)


class StaleCaptures(unittest.TestCase):
    def test_a_set_from_one_build_passes(self):
        with tempfile.TemporaryDirectory() as d:
            for n in ['01-desktop', '02-overview', '03-launcher-grid']:
                put(d, n, NEW, NEW_TIME + 600)
            r = run(d, NEW)
            self.assertEqual((r.returncode, r.stdout), (0, ''), r.stdout + r.stderr)

    def test_a_capture_from_another_build_fails_and_is_named(self):
        with tempfile.TemporaryDirectory() as d:
            put(d, '01-desktop', NEW, NEW_TIME + 60)
            put(d, '02-overview', OLD, NEW_TIME + 120)
            put(d, '03-launcher-grid', NEW, NEW_TIME + 180)
            r = run(d, NEW)
            self.assertEqual(r.returncode, 1)
            self.assertIn('02-overview.png', r.stdout)
            self.assertIn(OLD, r.stdout)
            self.assertNotIn('01-desktop', r.stdout)
            self.assertNotIn('03-launcher-grid', r.stdout)

    def test_a_capture_older_than_the_build_fails_even_when_it_claims_the_build(self):
        with tempfile.TemporaryDirectory() as d:
            put(d, '01-desktop', NEW, NEW_TIME + 60)
            put(d, '04-bar-wifi', NEW, NEW_TIME - 3600)   # taken an hour before the build was committed
            r = run(d, NEW)
            self.assertEqual(r.returncode, 1)
            self.assertIn('04-bar-wifi.png', r.stdout)
            self.assertIn('before the build existed', r.stdout)

    def test_a_capture_without_a_record_fails(self):
        with tempfile.TemporaryDirectory() as d:
            put(d, '01-desktop', NEW, NEW_TIME + 60)
            (Path(d) / '09-extra.png').write_bytes(b'\x89PNG\r\n\x1a\nx')
            r = run(d, NEW)
            self.assertEqual(r.returncode, 1)
            self.assertIn('09-extra.png', r.stdout)
            self.assertIn('no build record', r.stdout)


class TourRecords(unittest.TestCase):
    """The tour script writes the record next to every capture (the stubbed session of the BL1818 tests)."""

    def test_the_tour_records_its_sessions_build_for_every_capture_and_checks_them_against_the_build_under_review(self):
        import sys
        sys.path.insert(0, str(ROOT / 'tools/tests'))
        from test_bl1818_screen_tour import StubbedSession
        t = StubbedSession('test_a_fresh_session_tour_captures_every_listed_screen_and_no_two_are_identical')
        t.setUp()
        try:
            r, tour = t.run_tour(TOUR_BUILD=PAST, TOUR_EXPECT_BUILD=PAST)
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
            pngs = sorted(p.stem for p in tour.glob('*.png'))
            records = sorted(p.name[:-len('.build.json')] for p in tour.glob('*.build.json'))
            self.assertEqual(pngs, records, 'a record for every capture')
            self.assertEqual({json.loads(p.read_text())['build'] for p in tour.glob('*.build.json')}, {PAST})
        finally:
            t.tearDown()
        # reviewing another build than the session ran: every capture is stale and the tour fails
        t = StubbedSession('test_a_fresh_session_tour_captures_every_listed_screen_and_no_two_are_identical')
        t.setUp()
        try:
            r, tour = t.run_tour(TOUR_BUILD=OLD, TOUR_EXPECT_BUILD=PAST)
            self.assertNotEqual(r.returncode, 0)
            self.assertIn('STALE CAPTURES', r.stderr)
            self.assertIn('01-desktop.png', r.stdout + r.stderr)
        finally:
            t.tearDown()


if __name__ == '__main__':
    unittest.main()
