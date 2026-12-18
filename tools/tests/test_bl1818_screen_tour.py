"""BL1818: the screen tour captures only screens that exist, lists them in a dry run, and fails when two captures are identical.

The dry run lists the captures without touching the machine. The stubbed session runs the real tour script against stand-ins for the PC3
tools (grim, sk-press, sk-click, the apps): a capture is the sequence of effective actions taken so far, so a step whose action does
nothing (the removed hub's click found no hub on the bar) captures the same bytes as the step before it, which tour-unique.py catches.

BL10035: the stand-ins are the tour's input tools — TOUR_INPUT_DIR points the script at them, so it never reaches for the host's
sk-press — and the run starts no daemon (TOUR_NO_DAEMONS). Every run in a stubbed session is a new session of its own and is killed as
a process group, so a test that ends badly leaves no tour pressing keys.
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


def dry_run(manifest=None):
    env = dict(os.environ)
    if manifest:
        env['TOUR_MANIFEST'] = str(manifest)
    out = subprocess.run(['bash', str(SCRIPT), '--dry-run'], capture_output=True, text=True, env=env, check=True).stdout
    return [line.split('\t') for line in out.splitlines()]


class DryRun(unittest.TestCase):
    def test_the_dry_run_lists_the_capture_names(self):
        rows = dry_run()
        names = [r[0] for r in rows]
        self.assertGreaterEqual(len(names), 20)
        self.assertEqual(len(names), len(set(names)), 'a capture name is repeated')
        self.assertIn('01-desktop', names)

    def test_the_hub_capture_is_replaced_by_captures_that_exist(self):
        rows = dry_run()
        names = [r[0] for r in rows]
        self.assertNotIn('02-hub', names)
        self.assertFalse([r for r in rows if 'hub' in ' '.join(r).lower()], 'nothing refers to the removed hub')
        by = {r[0]: r for r in rows}
        self.assertEqual(by['02-launcher-search'][1:], ['search', 'term'], 'the launcher with a query typed: its search results')
        self.assertEqual(by['02-overview'][1], 'overview')
        # the DND panel is the bell popover, which the tour already captures
        self.assertEqual(by['04-bar-notifications'][1:], ['bar', 'notifications'])

    def test_no_two_captures_do_the_same_thing(self):
        rows = dry_run()
        acts = [(r[1], r[2]) for r in rows if r[1] != 'none']
        self.assertEqual(len(acts), len(set(acts)))


class Unique(unittest.TestCase):
    def png(self, d, name, payload):
        (Path(d) / name).write_bytes(b'\x89PNG\r\n\x1a\n' + payload)

    def test_identical_pngs_are_reported_and_distinct_ones_pass(self):
        with tempfile.TemporaryDirectory() as d:
            self.png(d, '01-desktop.png', b'desktop')
            self.png(d, '02-hub.png', b'desktop')
            self.png(d, '03-launcher.png', b'launcher')
            r = subprocess.run(['python3', str(UNIQUE), d], capture_output=True, text=True)
            self.assertEqual(r.returncode, 1)
            self.assertIn('01-desktop.png', r.stdout)
            self.assertIn('02-hub.png', r.stdout)
            self.assertNotIn('03-launcher', r.stdout)
            (Path(d) / '02-hub.png').unlink()
            self.assertEqual(subprocess.run(['python3', str(UNIQUE), d]).returncode, 0)


class StubbedSession(unittest.TestCase):
    """The real tour script in a fresh session made of stand-ins."""

    def setUp(self):
        self.t = tempfile.TemporaryDirectory()
        t = Path(self.t.name)
        self.home = t / 'home'
        (self.home / 'sk-checks').mkdir(parents=True)
        self.bin = t / 'bin'
        self.bin.mkdir()
        self.log = t / 'actions.log'
        self.log.write_text('')
        # BL10035: which input tool ran, and the two daemon sockets the tour may not create
        self.tool_log = t / 'tools.log'
        self.tool_log.write_text('')
        self.keyd_sock = t / 'sk-keyd.sock'
        self.clickd_sock = t / 'sk-clickd.sock'
        self.ui = t / 'ui'   # the stand-in compositor's state: files `launcher`, `query`, `toolbar`, `popup`
        self.ui.mkdir()

    def tearDown(self):
        self.t.cleanup()

    def script(self, path, text):
        path.write_text(text)
        path.chmod(path.stat().st_mode | stat.S_IEXEC)

    def build_stubs(self, bar_kinds):
        sk = self.home / 'sk-checks'
        # sk-press: a key press is an action, except the wake-up Shift tap before each capture
        # it also drives the stand-in compositor: Super toggles the launcher, letters type into it, Escape closes the capture toolbar,
        # then a popover, then the overview, then clears the query, then closes the launcher; Super+Tab opens the overview, which
        # closes the launcher unless STUB_KEEP_LAUNCHER is set
        # BL10035: the stand-ins say which tool ran (a run that reached the host's sk-press is a failed test, not a tour)
        self.script(sk / 'sk-press', '#!/bin/bash\necho "$0" >> "${TOOLLOG:-/dev/null}"\nargs=(); for a in "$@"; do case "$a" in --*) ;; [0-9.]*) ;; *) args+=("$a");; esac; done\n'
                    'k="${args[*]}"; U="$TOURUI"\n'
                    # STUB_TOOLBAR_ON_WAKE: the capture toolbar pops up on the first wake-up tap, after the tour's own clean-up (BL1956)
                    '[ "$k" = "shift" ] && { [ -n "$STUB_TOOLBAR_ON_WAKE" ] && [ ! -e "$U/woken" ] && touch "$U/woken" "$U/toolbar"; exit 0; }\n'
                    'echo "key:$k" >> "$TOURLOG"\n'
                    'case "$k" in\n'
                    # STUB_SUPER_IGNORE=n: the first n Super presses open nothing (BL1955: the grid that never opened)
                    ' super) n=$(cat "$U/supers" 2>/dev/null || echo 0); echo $((n+1)) > "$U/supers"\n'
                    '   if [ "$n" -lt "${STUB_SUPER_IGNORE:-0}" ]; then :; elif [ -e "$U/launcher" ]; then rm -f "$U/launcher" "$U/query"; else touch "$U/launcher"; fi ;;\n'
                    ' super+Tab) touch "$U/overview"; [ -n "$STUB_KEEP_LAUNCHER" ] || rm -f "$U/launcher" "$U/query" ;;\n'
                    ' Escape) if [ -e "$U/toolbar" ]; then rm -f "$U/toolbar"; elif [ -e "$U/popup" ]; then rm -f "$U/popup";\n'
                    '   elif [ -e "$U/overview" ]; then rm -f "$U/overview"; elif [ -e "$U/query" ]; then rm -f "$U/query";\n'
                    '   elif [ -e "$U/launcher" ] && [ -z "$STUB_STUCK_LAUNCHER" ]; then rm -f "$U/launcher"; fi ;;\n'
                    ' [a-z]) [ -e "$U/launcher" ] && touch "$U/query" ;;\n'
                    'esac\n')
        self.script(self.bin / 'tour-state', '#!/bin/bash\nU="$TOURUI"; st=idle; [ -e "$U/toolbar" ] && st=toolbar\n'
                    'p=-; [ -e "$U/popup" ] && p=sankasi-calendar; [ -e "$U/launcher" ] && p=sankasi-launcher\n'
                    'tl=0; [ -e "$U/launcher" ] && [ -z "$STUB_NO_TILES" ] && tl=12\n'
                    'echo "capture=$st tiles=$tl popups=$p"\n')
        # a click at x = 999 lands on nothing (where the removed hub used to be): no action, the screen does not change
        # BL10035: the stand-ins say which input tool ran (a run that reached the host's sk-press is a failed test)
        self.script(sk / 'sk-click.py', '#!/usr/bin/env python3\nimport os, sys\nopen(os.environ.get("TOOLLOG", "/dev/null"), "a").write(os.path.abspath(__file__) + "\\n")\nif sys.argv[2:3] != ["999"]:\n    open(os.environ["TOURLOG"], "a").write("click:" + ",".join(sys.argv[1:]) + "\\n")\n    if sys.argv[1:2] == ["click"]:\n        open(os.environ["TOURUI"] + "/popup", "w").close()\n')
        kinds = ' '.join(bar_kinds)
        # the bar's layout dump still lists a hub, at a spot that now holds nothing (the old 02-hub situation)
        (sk / 'bar-layout.sh').write_text(f'bx() {{ [ "$1" = hub ] && echo "999 14" && return; for k in {kinds}; do [ "$k" = "$1" ] && echo "100 14" && return; done; }}\n')
        # grim: the capture is the actions taken so far (a PNG header and their hash)
        self.script(self.bin / 'grim', '#!/bin/bash\n{ printf "\\x89PNG\\r\\n\\x1a\\n"; sha256sum "$TOURLOG" | cut -d" " -f1; [ -n "$STUB_TOOLBAR_DURING" ] && touch "$TOURUI/toolbar"; [ -e "$TOURUI/toolbar" ] && printf TOOLBAR; } > "$1"\n')
        for app in ['sankasi-files', 'sankasi-terminal', 'sankasi-store', 'xterm']:
            self.script(self.bin / app, f'#!/bin/bash\necho "app:{app}" >> "$TOURLOG"\n')
        self.script(self.bin / 'sankasi-settings', '#!/bin/bash\necho "app:settings:$SANKASI_SETTINGS_PANEL" >> "$TOURLOG"\n')
        # a settle is 0.1 s here (the switcher step starts its key presses in the background, so the capture must not race them)
        self.script(self.bin / 'sleep', '#!/bin/bash\nexec /bin/sleep 0.1\n')
        self.script(self.bin / 'pkill', '#!/bin/bash\nexit 0\n')
        # BL3534: the lock steps: logind locks and unlocks the stand-in session (the file `locked`), two accounts can log in, notify-send logs
        self.script(self.bin / 'loginctl', '#!/bin/bash\nU="$TOURUI"\ncase "$1" in lock-session) touch "$U/locked"; echo "lock" >> "$TOURLOG" ;; unlock-sessions) rm -f "$U/locked" ;;\n'
                    ' show-session) [ -e "$U/locked" ] && echo yes || echo no ;; esac\n')
        self.script(self.bin / 'getent', '#!/bin/bash\necho "ann:x:1000:1000::/home/ann:/bin/bash"; [ -n "$STUB_ONE_ACCOUNT" ] || echo "bob:x:1001:1001::/home/bob:/bin/bash"\n')
        self.script(self.bin / 'notify-send', '#!/bin/bash\necho "notify:$*" >> "$TOURLOG"\n')
        # BL10035: a sudo on the test's PATH is a failure — it is recorded and refuses
        self.script(self.bin / 'sudo', '#!/bin/bash\necho "sudo:$*" >> "$TOOLLOG"\nexit 127\n')

    def tour_env(self, **extra):
        """The environment of a stubbed run: the stand-ins are the tour's input tools, no daemon is started,
        the daemon sockets are the test's own (and must stay uncreated), and a sudo is recorded and refused."""
        env = dict(os.environ, HOME=str(self.home), PATH=f'{self.bin}:' + os.environ['PATH'],
                   TOURLOG=str(self.log), TOURUI=str(self.ui), TOOLLOG=str(self.tool_log),
                   TOUR_STATE=str(self.bin / 'tour-state'),
                   # BL10035: one directory of input tools — the stand-ins — and no daemons at all
                   TOUR_INPUT_DIR=str(self.home / 'sk-checks'), TOUR_NO_DAEMONS='1',
                   SK_KEYD_SOCK=str(self.keyd_sock), SK_CLICKD_SOCK=str(self.clickd_sock))
        env.update(extra)
        return env

    def run_tour(self, manifest=None, bar_kinds=('notifications', 'wifi', 'volume', 'power', 'user', 'datetime'), toolbar=False, **extra):
        self.build_stubs(bar_kinds)
        if toolbar:
            (self.ui / 'toolbar').touch()   # a capture toolbar left open by an earlier check
        env = self.tour_env(**extra)
        if manifest:
            env['TOUR_MANIFEST'] = str(manifest)
        r = self.run_script(env)
        return r, self.home / 'tour'

    def run_script(self, env, timeout=300):
        """The tour in a session of its own: whatever it leaves behind (a background capture, a daemon) is in
        that group and dies with it, so a test that times out or fails leaves no tour running."""
        p = subprocess.Popen(['bash', str(SCRIPT)], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                             env=env, start_new_session=True)
        try:
            out, err = p.communicate(timeout=timeout)
        except subprocess.TimeoutExpired:
            os.killpg(os.getpgid(p.pid), subprocess.signal.SIGKILL)
            out, err = p.communicate()
            raise self.failureException(f'the tour did not finish in {timeout} s; its process group was killed')
        return subprocess.CompletedProcess(p.args, p.returncode, out, err)

    def assert_standins_used(self, r):
        """BL10035: the run used the stand-ins and nothing else — no sudo, no daemon socket, no /dev/uinput
        (the only thing that opens one here is a key or pointer daemon, and none was started)."""
        tools = [line for line in self.tool_log.read_text().splitlines() if line]
        self.assertTrue(tools, f'no input tool ran at all\n' + r.stdout + r.stderr)
        sk = self.home / 'sk-checks'
        allowed = {str(sk / 'sk-press'), str(sk / 'sk-click.py')}
        self.assertEqual(set(tools), allowed & set(tools) or allowed,
                         f'the tour used an input tool that is not a stand-in: {sorted(set(tools) - allowed)}')
        self.assertNotIn('sudo:', self.tool_log.read_text(), 'the tour ran sudo')
        self.assertFalse(self.keyd_sock.exists(), 'the tour created the key daemon socket')
        self.assertFalse(self.clickd_sock.exists(), 'the tour created the pointer daemon socket')

    def test_a_fresh_session_tour_captures_every_listed_screen_and_no_two_are_identical(self):
        r, tour = self.run_tour()
        names = sorted(p.stem for p in tour.glob('*.png'))
        listed = sorted(row[0] for row in dry_run())
        self.assertEqual(names, listed, 'every listed capture was taken\n' + r.stdout + r.stderr)
        hashes = {}
        for p in tour.glob('*.png'):
            hashes.setdefault(hashlib.sha256(p.read_bytes()).hexdigest(), []).append(p.stem)
        dups = [v for v in hashes.values() if len(v) > 1]
        self.assertEqual(dups, [], f'identical captures: {dups}')
        self.assertNotIn('DUPLICATE', r.stderr)
        self.assertEqual(subprocess.run(['python3', str(UNIQUE), str(tour)]).returncode, 0)

    def test_bl10035_a_tour_under_the_stand_ins_opens_neither_sudo_nor_a_uinput_device(self):
        r, tour = self.run_tour()
        # the run's own verdict is not what this test is about (the manifest has steps the stand-ins do not
        # cover); what matters is that every key and click went through a stand-in and nothing else
        self.assertTrue(list(tour.glob('*.png')), 'the stand-in tour captured something')
        self.assert_standins_used(r)
        keys = [line for line in self.log.read_text().splitlines() if line.startswith('key:')]
        self.assertGreater(len(keys), 10, f'the stand-in took the keys the tour pressed ({len(keys)})')

    def test_bl10035_the_tour_refuses_to_press_the_hosts_keys_when_no_stand_in_is_there(self):
        empty = Path(self.t.name) / 'no-tools'
        empty.mkdir()
        self.build_stubs(('notifications',))
        r = self.run_script(self.tour_env(TOUR_INPUT_DIR=str(empty)))
        self.assertNotEqual(r.returncode, 0, 'the tour ran with the host\'s own sk-press')
        self.assertIn('REFUSED', r.stderr)
        self.assertEqual(self.log.read_text(), '', 'no key was pressed')
        self.assertFalse((self.home / 'tour').exists(), 'no capture was made')

    def test_bl10035_a_killed_tour_leaves_no_tour_running(self):
        self.build_stubs(('notifications',))
        env = self.tour_env()
        p = subprocess.Popen(['bash', str(SCRIPT)], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                             env=env, start_new_session=True)
        # let it get past its start-up, then kill the whole group as a Ctrl-C or a timeout would
        import time
        for _ in range(100):
            if self.log.read_text():
                break
            time.sleep(0.1)
        os.killpg(os.getpgid(p.pid), subprocess.signal.SIGKILL)
        p.wait(timeout=30)
        time.sleep(0.5)
        left = subprocess.run(['pgrep', '-f', str(SCRIPT)], capture_output=True, text=True).stdout.split()
        self.assertEqual(left, [], f'a tour is still running after its group was killed: {left}')

    def test_a_step_that_opens_nothing_makes_the_tour_fail_as_the_hub_did(self):
        # the old 02-hub step: a bar click on an element the bar no longer has
        manifest = json.loads((PC3 / 'tour-manifest.json').read_text())
        manifest['steps'].insert(1, {'id': '02-hub', 'action': 'bar', 'arg': 'hub', 'settle': 1})
        mf = Path(self.t.name) / 'manifest.json'
        mf.write_text(json.dumps(manifest))
        r, tour = self.run_tour(manifest=mf)
        self.assertIn('DUPLICATE', r.stderr, 'the duplicate desktop is caught\n' + r.stdout + r.stderr)
        self.assertEqual(subprocess.run(['python3', str(UNIQUE), str(tour)], capture_output=True, text=True).returncode, 1)


    def test_a_capture_toolbar_left_open_is_closed_before_the_desktop_is_captured(self):
        r, tour = self.run_tour(toolbar=True)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertNotIn('CONTAMINATION', r.stderr)
        self.assertFalse((self.ui / 'toolbar').exists())
        # nothing in the tour pressed Print (BL1820: Print opens the toolbar)
        self.assertNotIn('key:Print', self.log.read_text())

    def test_the_launcher_is_closed_before_the_overview_and_the_grid_is_open_when_captured(self):
        r, tour = self.run_tour()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        log = self.log.read_text().splitlines()
        # the search capture ends with the launcher closed (two Escapes: the query, then the launcher) before the overview opens
        i = log.index('key:super+Tab')
        before = log[:i]
        between = before[before.index('key:super'):]
        self.assertGreaterEqual(between.count('key:Escape'), 2, 'Escape twice (the query, then the launcher) before the overview opens')
        # the grid capture is after its own Super, which opened (not toggled shut) the launcher
        self.assertTrue((tour / '03-launcher-grid.png').exists())

    def test_a_launcher_left_open_over_the_overview_fails_the_tour(self):
        # the product bug the review saw: the overview does not close the launcher (and here Escape cannot either)
        r, tour = self.run_tour(STUB_KEEP_LAUNCHER='1', STUB_STUCK_LAUNCHER='1')
        self.assertNotEqual(r.returncode, 0)
        self.assertIn('CONTAMINATION', r.stderr)
        self.assertIn('a launcher or popover is open', r.stderr)

    def test_a_toolbar_that_cannot_be_closed_fails_the_tour(self):
        # a toolbar the tour cannot close: Escape does nothing to it
        self.build_stubs(('notifications',))
        sk = self.home / 'sk-checks'
        text = (sk / 'sk-press').read_text().replace('rm -f "$U/toolbar"; elif', 'true; elif')
        (sk / 'sk-press').write_text(text)
        (self.ui / 'toolbar').touch()
        r = self.run_script(self.tour_env())
        self.assertNotEqual(r.returncode, 0)
        self.assertIn('the capture toolbar or picker is up', r.stderr)

    def grid_only(self):
        mf = Path(self.t.name) / 'grid.json'
        mf.write_text(json.dumps({'steps': [{'id': '03-launcher-grid', 'action': 'key', 'arg': 'super', 'settle': 1, 'expect': 'launcher'}]}))
        return mf

    def test_bl1955_a_grid_that_opens_on_the_second_attempt_is_captured_with_its_tiles(self):
        r, tour = self.run_tour(manifest=self.grid_only(), STUB_SUPER_IGNORE='2')
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn('03-launcher-grid attempt 1 of 3 rejected', r.stderr)
        self.assertTrue((tour / '03-launcher-grid.png').exists())
        self.assertEqual(self.log.read_text().count('key:super'), 3, 'two Supers that opened nothing, then the one of the second attempt')

    def test_bl1955_a_grid_that_never_opens_fails_the_run_naming_it_and_saves_no_image(self):
        r, tour = self.run_tour(manifest=self.grid_only(), STUB_SUPER_IGNORE='99')
        self.assertNotEqual(r.returncode, 0)
        self.assertIn('03-launcher-grid attempt 3 of 3 rejected', r.stderr)
        self.assertIn('CONTAMINATION at 03-launcher-grid: gave up after 3 attempts', r.stderr)
        self.assertFalse((tour / '03-launcher-grid.png').exists(), 'a desktop image is never saved under the grid name')

    def test_bl1955_a_launcher_with_no_app_tile_is_not_a_grid(self):
        r, tour = self.run_tour(manifest=self.grid_only(), STUB_NO_TILES='1')
        self.assertNotEqual(r.returncode, 0)
        self.assertIn('the launcher grid shows no app tile', r.stderr)
        self.assertFalse((tour / '03-launcher-grid.png').exists())

    def test_bl1956_a_toolbar_that_appears_after_the_clean_up_is_dismissed_before_the_grab(self):
        r, tour = self.run_tour(STUB_TOOLBAR_ON_WAKE='1')
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertFalse((self.ui / 'toolbar').exists())
        for p in tour.glob('*.png'):
            self.assertNotIn(b'TOOLBAR', p.read_bytes(), f'{p.name} shows the toolbar')

    def test_bl1956_a_capture_made_with_the_toolbar_up_is_rejected_and_fails_the_run(self):
        r, tour = self.run_tour(STUB_TOOLBAR_DURING='1')
        self.assertNotEqual(r.returncode, 0)
        self.assertIn('the capture is rejected', r.stderr)
        self.assertEqual([p.name for p in tour.glob('*.png') if b'TOOLBAR' in p.read_bytes()], [], 'no saved image shows the toolbar')


class TourState(unittest.TestCase):
    def load(self):
        import importlib.util
        spec = importlib.util.spec_from_file_location('tour_state', PC3 / 'tour-state.py')
        m = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(m)
        return m

    def test_the_state_line_counts_the_launchers_app_tiles(self):
        m = self.load()
        tile = lambda n: {'role': 'list item', 'name': n}
        rep = {'capture': {'stage': 'idle'}, 'bands': [
            {'namespace': 'sankasi-top-bar'},
            {'namespace': 'sankasi-launcher', 'a11y': {'tree': {'role': 'window', 'children': [tile('Files'), tile('Terminal')]}}}]}
        self.assertEqual(m.line(rep), 'capture=idle tiles=2 overview=0 switcher=0 soverlay=0 picker=0 apps=0 popups=sankasi-launcher')
        rep['bands'][1]['a11y'] = {'undeclared': True}
        self.assertEqual(m.line(rep), 'capture=idle tiles=0 overview=0 switcher=0 soverlay=0 picker=0 apps=0 popups=sankasi-launcher')
        self.assertEqual(m.line({'bands': []}), 'capture=idle tiles=0 overview=0 switcher=0 soverlay=0 picker=0 apps=0 popups=-')


if __name__ == '__main__':
    unittest.main()