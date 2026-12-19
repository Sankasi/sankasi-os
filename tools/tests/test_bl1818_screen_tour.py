"""BL1818: the screen tour captures only screens that exist, lists them in a dry run, and fails when two captures are identical.

The dry run lists the captures without touching the machine. The stubbed session runs the real tour script against stand-ins for the PC3
tools (grim, sk-press, sk-click, the apps): a capture is the sequence of effective actions taken so far, so a step whose action does
nothing (the removed hub's click found no hub on the bar) captures the same bytes as the step before it, which the tour catches.

BL10035: the session is a stand-in session and nothing else. The script takes its input tools from $TOUR_INPUT_DIR (the stand-ins'
directory) and starts no daemon (TOUR_NO_DAEMONS): no sudo, no uinput, no daemon socket of anyone else is reached, and a run whose
input directory holds no sk-press is refused before any key. The stand-in session is a stand-in SESSION, not only a stand-in input:
it answers the tour's self-checks through the shipped parser (tour-state.py reads the stand-in session's report through
TOUR_STATE_REPORT), so the bar popovers, the overview, the switcher, the window menu, the shortcut overlay and the lock screen's
user picker are all surfaces the stand-in session opens and closes like the real ones. Every run gets its own process group and is
killed by group when the test ends or times out, so a killed test leaves no tour running.
"""
import glob
import hashlib
import json
import os
import signal
import stat
import subprocess
import sys
import tempfile
import threading
import time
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


# BL10035: the stand-in key injector (sk-press), called as the real one is (`sk-press --settle ... <chord>`). A key is an
# action in the log, so no two captures are alike; the wake-up Shift tap before each capture is not. It drives the
# stand-in session (files under $TOURUI):
#   super          toggles the launcher (the first STUB_SUPER_IGNORE presses open nothing, BL1955), closing an overview
#   super+Tab      opens the overview and closes the launcher (unless STUB_KEEP_LAUNCHER)
#   super+slash    the shortcut overlay; super+d Show Desktop (the stand-in's windows are minimized)
#   a letter       types into the open launcher
#   alt+space      the window menu over an open app window; alt / alt+tab / tab (after alt) the switcher's Alt and Tab
#   Return         the user picker on the lock screen
#   Escape         picker, then toolbar, then popover, then window menu, then switcher, then overlay, then overview,
#                  then query, then launcher (never the launcher while STUB_STUCK_LAUNCHER is set)
SK_PRESS = (
    '#!/bin/bash\n'
    'echo "$0" >> "${TOOLLOG:-/dev/null}"\n'
    'args=(); for a in "$@"; do case "$a" in --*) ;; [0-9.]*) ;; *) args+=("$a");; esac; done\n'
    'k="${args[*]}"; U="$TOURUI"\n'
    'del() { rm -f "$U/$1"; }\n'
    '[ "$k" = shift ] && { [ -n "$STUB_TOOLBAR_ON_WAKE" ] && [ ! -e "$U/woken" ] && touch "$U/woken" "$U/toolbar"; exit 0; }\n'
    'echo "key:$k" >> "$TOURLOG"\n'
    'case "$k" in\n'
    ' super) n=$(cat "$U/supers" 2>/dev/null || echo 0); echo $((n+1)) > "$U/supers"\n'
    '   if [ "$n" -lt "${STUB_SUPER_IGNORE:-0}" ]; then :; elif [ -e "$U/launcher" ]; then del launcher; del query; del overview;\n'
    '   else touch "$U/launcher"; fi ;;\n'
    ' super+Tab) touch "$U/overview"; [ -n "$STUB_KEEP_LAUNCHER" ] || { del launcher; del query; } ;;\n'
    ' super+slash) touch "$U/soverlay" ;;\n'
    ' super+d) touch "$U/desk" ;;\n'
    ' alt+space) [ -e "$U/app" ] && touch "$U/wmenu" ;;\n'
    ' alt+tab) touch "$U/switcher"; del alt ;;\n'
    ' alt) touch "$U/alt"; del switcher ;;\n'
    ' tab) [ -e "$U/alt" ] && touch "$U/switcher" ;;\n'
    ' Return) [ -e "$U/locked" ] && touch "$U/picker" ;;\n'
    ' [a-z]) [ -e "$U/launcher" ] && touch "$U/query" ;;\n'
    ' Escape) if [ -e "$U/picker" ]; then del picker; elif [ -e "$U/toolbar" ]; then del toolbar; elif [ -e "$U/popup" ]; then del popup;\n'
    '   elif [ -e "$U/wmenu" ]; then del wmenu; elif [ -e "$U/switcher" ]; then del switcher; elif [ -e "$U/soverlay" ]; then del soverlay;\n'
    '   elif [ -e "$U/overview" ]; then del overview; elif [ -e "$U/query" ]; then del query;\n'
    '   elif [ -e "$U/launcher" ] && [ -z "$STUB_STUCK_LAUNCHER" ]; then del launcher; fi ;;\n'
    'esac\n'
)
# BL10035: the stand-in pointer tool (sk-click.py), called as the real one is (`python3 -I <dir>/sk-click.py click x y`,
# the command in argv[1], as the shipped one dispatches). A click or right click opens the popover of the bar item
# clicked (`$TOURUI/popup:<x>`, the item's own mark for the report; a click at x = 999 lands on nothing, where the
# removed hub used to be: no action, the screen does not change). The popup file holds the clicked item's x, the
# report's mark for which popover opened. A seq with a held Alt is the switcher's Tab. Every call that is an action
# is an entry in the log, so no two captures are alike.
SK_CLICK_PY = (
    '#!/usr/bin/env python3\n'
    'import os, sys\n'
    'open(os.environ.get("TOOLLOG", "/dev/null"), "a").write(os.path.abspath(__file__) + "\\n")\n'
    'U = os.environ["TOURUI"]\n'
    'a = sys.argv[1:]\n'
    'if a[1:2] != ["999"]:\n'
    '    open(os.environ["TOURLOG"], "a").write("click:" + ",".join(a) + "\\n")\n'
    'if a[:1] in (["click"], ["rclick"]) and a[1:2] != ["999"]:\n'
    '    # the popover of the bar item clicked: the popup file holds the item\'s x (a[1]); the report reads it\n'
    '    open(U + "/popup", "w").write(a[1])\n'
    'elif a[:1] == ["seq"]:\n'
    '    if "down:alt" in a:\n'
    '        open(U + "/alt", "w").close()\n'
    '    if "tap:tab" in a and "down:alt" in a:\n'
    '        open(U + "/switcher", "w").close()\n'
    '    if "up:alt" in a:\n'
    '        try:\n'
    '            os.unlink(U + "/switcher")\n'
    '        except OSError:\n'
    '            pass\n'
)
# BL10035: the stand-in app. A launch is an action; the app's window is `$TOURUI/app` (the window-menu step needs it
# up, and Show Desktop is undone by any new window) and the app handles the chords that reach its window: Alt+Space
# its window menu, Alt+Tab the switcher.
STUB_APP = (
    '#!/bin/bash\n'
    'echo "app:${0##*/}" >> "$TOURLOG"\n'
    'touch "$TOURUI/app"; rm -f "$TOURUI/desk"\n'
    'args=(); for a in "$@"; do case "$a" in --*) ;; [0-9.]*) ;; *) args+=("$a");; esac; done\n'
    'k="${args[*]}"\n'
    'case "$k" in\n'
    '  alt+space) touch "$TOURUI/wmenu" ;;\n'
    '  alt+tab) touch "$TOURUI/switcher" ;;\n'
    'esac\n'
)
# BL10035: the stand-in session's inspect report, in the format the compositor's inspect report has: the shipped
# tour-state.py reads it through TOUR_STATE_REPORT, so the tour's self-checks are the shipped ones. Every field is
# derived from the stand-in session's state files ($TOURUI). The bar items' x coordinates (the stand-in bar-layout's)
# mark which popover was clicked: STUB_BAR_KINDS names the items in the same order, so the report names the popover's
# own namespace and wait_for_popup finds the one the step clicked.
STUB_REPORT = (
    '#!/usr/bin/env python3\n'
    'import json, os\n'
    'U = os.environ["TOURUI"]\n'
    'out = os.environ["STUB_REPORT"]\n'
    'def has(*n):\n'
    '    return all(os.path.exists(os.path.join(U, x)) for x in n)\n'
    'BAR_NS = {"notifications": "sankasi-notifications", "wifi": "sankasi-wifi-menu", "volume": "sankasi-volume-menu",\n'
    '          "power": "sankasi-battery-menu", "user": "sankasi-user-menu", "datetime": "sankasi-calendar",\n'
    '          "controlcenter": "sankasi-control-centre", "keyboard": "sankasi-keyboard-switcher"}\n'
    'kinds = os.environ.get("STUB_BAR_KINDS", "").split()\n'
    'rep = {\n'
    '    "capture": {"stage": "toolbar" if has("toolbar") else "idle"},\n'
    '    "bands": [{"namespace": "sankasi-top-bar"}],\n'
    '    # Show Desktop (super+d) minimizes the stand-in session\'s windows; any new window restores them\n'
    '    "windows": [] if has("desk") else [{"kind": "app", "id": "w1", "app_id": "sankasi-stand-in", "title": "Stand-in"}],\n'
    '    "switcher": {"order": ["sankasi-stand-in"]} if has("switcher") else None,\n'
    '    "shortcut_overlay": {"role": "group"} if has("soverlay") else None,\n'
    '    "session_lock": {"picker_open": True} if has("picker") else {"picker_open": False},\n'
    '}\n'
    'if has("overview"):\n'
    '    rep["tree"] = {"role": "group", "name": "Overview"}\n'
    'if has("wmenu"):\n'
    '    rep["bands"].append({"namespace": "sankasi-window-menu"})\n'
    'if has("launcher"):\n'
    '    # the launcher is a popover of the top bar; its tiles are the popup- entries of the bar\'s tree (tour-state.py)\n'
    '    rep["bands"].append({"namespace": "sankasi-launcher", "a11y": {"tree": None}})\n'
    '    if not os.environ.get("STUB_NO_TILES"):\n'
    '        rep["bands"].append({"namespace": "sankasi-top-bar", "a11y": {"tree": {"id": "popup-0", "role": "list item"}}})\n'
    'if has("popup"):\n'
    '    # the popover the stand-in click opened: the popup file holds the bar item\'s x (100 + its position\n'
    '    # in STUB_BAR_KINDS), so the report names the popover the click actually opened\n'
    '    try:\n'
    '        i = int(open(os.path.join(U, "popup")).read()) - 100\n'
    '    except ValueError:\n'
    '        i = -1\n'
    '    if 0 <= i < len(kinds):\n'
    '        rep["bands"].append({"namespace": BAR_NS.get(kinds[i], "sankasi-calendar")})\n'
    'tmp = out + ".tmp"\n'
    'with open(tmp, "w") as f:\n'
    '    json.dump(rep, f)\n'
    'os.replace(tmp, out)\n'
)


class StubbedSession(unittest.TestCase):
    """The real tour script in a fresh session made of stand-ins."""

    # BL10035: steps whose prerequisite a stand-in session cannot have at all (a real browser receiving the typed
    # address): the tour reports them SKIPPED through its own TOUR_ALLOW_ABSENT mechanism instead of failing the run.
    ABSSENT = ('50-browse', '51-typing')

    # BL10035: steps that need the live compositor (a window registry with open animations, the motion helper's
    # wallpapers): recorded through the script's TOUR_STUB_SKIP list instead of failing the run.
    STUB_SKIP = ('36-motion-wallpaper-window', '37-motion-mid-transition', '38-motion-reduced',
                 '40-motion-window-open', '41-motion-window-interrupted', '42-motion-window-reduced',
                 '43-motion-popover-open', '44-snap-preview', '__preflight')

    def setUp(self):
        self.t = tempfile.TemporaryDirectory(prefix='bl1818-')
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
        self.ui = t / 'ui'   # the stand-in session's state: files `launcher`, `query`, `toolbar`, `popup`, ...
        self.ui.mkdir()
        self._procs = []     # BL10035: process groups of every tour this test started

    def tearDown(self):
        # BL10035: nothing of the tour outlives the test: every run got its own session
        # (start_new_session), and any survivor is killed by group.
        for pid in self._procs:
            try:
                os.killpg(pid, signal.SIGKILL)
            except (ProcessLookupError, PermissionError):
                pass
        self.t.cleanup()

    def script(self, path, text):
        path.write_text(text)
        path.chmod(path.stat().st_mode | stat.S_IEXEC)

    def build_stubs(self, bar_kinds):
        sk = self.home / 'sk-checks'
        # BL10035: the stand-in sk-press and the stand-in pointer tool are the input tools; the stand-in session's
        # report writer (stand-in-report) is too: the tour runs it before every self-check, so the checks read the
        # session's state through the shipped parser (tour-state.py, TOUR_STATE_REPORT).
        self.script(sk / 'sk-press', SK_PRESS)
        self.script(sk / 'sk-click.py', SK_CLICK_PY)
        self.script(sk / 'stand-in-report', STUB_REPORT)
        kinds = ' '.join(bar_kinds)
        # the bar's layout dump still lists a hub, at a spot that now holds nothing (the old 02-hub situation);
        # each bar item has its own x (100 + its position), the popover's mark in the report
        (sk / 'bar-layout.sh').write_text(
            f'bx() {{ local n=100; for k in {kinds}; do [ "$1" = "$k" ] && {{ echo "$n 14"; return 0; }}; n=$((n+1)); done; '
            f'[ "$1" = hub ] && {{ echo "999 14"; return 0; }}; return 1; }}\n')
        # BL10035: the stand-in session's runtime dir, as a stand-in compositor: windows.json is the stand-in
        # session's (the alt-tab step counts the stand-in's windows), never the live desktop's
        # the session config the tour disables the idle lock in (a missing file fails the run): the stand-in
        # session's own, inside the test's temp dir
        cfg = self.home / '.config' / 'sankasi'
        cfg.mkdir(parents=True, exist_ok=True)
        (cfg / 'desktop.json').write_text(json.dumps({'idle_lock_timeout_secs': 300}))
        rt = self.home / '.run' / 'sankasi'
        rt.mkdir(parents=True, exist_ok=True)
        self.rt = rt
        (rt / 'windows.json').write_text(json.dumps(
            {'windows': [{'app_id': f'sankasi-{n}', 'title': n.title()} for n in ('files', 'terminal', 'store')]}))
        # BL10035: a sudo on the test's PATH is a failure — it is recorded and refuses
        self.script(self.bin / 'sudo', '#!/bin/bash\necho "sudo:$*" >> "${TOOLLOG:-/dev/null}"\nexit 127\n')
        # the tools the bar steps probe: a running bar, a session bus that answers nothing, a pointer that never moves
        self.script(self.bin / 'pgrep', '#!/bin/bash\nexit 0\n')
        self.script(self.bin / 'gdbus', '#!/bin/bash\nexit 0\n')
        self.script(self.bin / 'wlrctl', '#!/bin/bash\nexit 0\n')
        # the lock state lives in the stand-in session only
        self.script(self.bin / 'tlock', '#!/bin/bash\n[ -e "$TOURUI/locked" ] && echo locked || echo unlocked\n')
        self.script(self.bin / 'tunlock', '#!/bin/bash\nrm -f "$TOURUI/locked"\n')
        # grim: the capture is the actions taken so far (a PNG header and their hash); it always succeeds (the
        # last test of the brace group must not decide the exit status)
        self.script(self.bin / 'grim', '#!/bin/bash\n{ printf "\\x89PNG\\r\\n\\x1a\\n"; sha256sum "$TOURLOG" | cut -d" " -f1; '
                                       '[ -n "$STUB_TOOLBAR_DURING" ] && touch "$TOURUI/toolbar"; '
                                       '[ -e "$TOURUI/toolbar" ] && printf TOOLBAR; } > "$1"\nexit 0\n')
        for app in ['sankasi-files', 'sankasi-terminal', 'sankasi-store', 'xterm']:
            self.script(self.bin / app, STUB_APP)
        self.script(self.bin / 'sankasi-settings', STUB_APP)
        # a settle is 0.1 s here (the switcher step starts its key presses in the background, so the capture must not race them)
        self.script(self.bin / 'sleep', '#!/bin/bash\nexec /bin/sleep 0.1\n')
        self.script(self.bin / 'pkill', '#!/bin/bash\nexit 0\n')
        # BL3534: the lock steps: logind locks and unlocks the stand-in session (the file `locked`), two accounts
        # can log in, notify-send logs
        self.script(self.bin / 'loginctl', '#!/bin/bash\nU="$TOURUI"\ncase "$1" in lock-session) touch "$U/locked"; echo "lock" >> "$TOURLOG" ;; unlock-sessions) rm -f "$U/locked" "$U/switcher" "$U/alt" ;;\n'
                    ' show-session) [ -e "$U/locked" ] && echo yes || echo no ;; esac\n')
        self.script(self.bin / 'getent', '#!/bin/bash\necho "ann:x:1000:1000::/home/ann:/bin/bash"; [ -n "$STUB_ONE_ACCOUNT" ] || echo "bob:x:1001:1001::/home/bob:/bin/bash"\n')
        self.script(self.bin / 'notify-send', '#!/bin/bash\necho "notify:$*" >> "$TOURLOG"\n')

    def tour_env(self, **extra):
        """The environment of a stubbed run: the stand-ins are the tour's input tools, no daemon is started, the
        session is the stand-in session's (its own runtime dir, its own session bus address that names a socket
        that does not exist), and the self-checks are the shipped ones reading the stand-in session's report."""
        rt = self.home / '.run'
        env = dict(os.environ,
                   HOME=str(self.home),
                   PATH=f'{self.bin}:' + os.environ['PATH'],
                   XDG_CONFIG_HOME=str(self.home / '.config'),
                   XDG_DATA_HOME=str(self.home / '.local/share'),
                   TOOLLOG=str(self.tool_log),
                   # BL10035: one directory of input tools — the stand-ins — and no daemons at all
                   TOUR_INPUT_DIR=str(self.home / 'sk-checks'), TOUR_NO_DAEMONS='1',
                   # BL10035: the stand-in session's runtime dir is the session's: the live desktop's /run/user is
                   # never this run's XDG_RUNTIME_DIR (the live compositor's socket and windows.json are not this
                   # machine's business), and the session bus is the stand-in's own (a socket that does not exist)
                   XDG_RUNTIME_DIR=str(rt), TOUR_RUNTIME_DIR=str(rt),
                   DBUS_SESSION_BUS_ADDRESS='unix:path=' + str(rt / 'no-stand-in-bus'),
                   # the stand-in session's report: stand-in-report (in the input directory) writes it from the
                   # session's state files, the shipped tour-state.py reads it through TOUR_STATE_REPORT
                   TOUR_STATE_REPORT=str(rt / 'sankasi' / 'stand-in.json'),
                   STUB_REPORT=str(rt / 'sankasi' / 'stand-in.json'),
                   TOURLOG=str(self.log), TOURUI=str(self.ui),
                   TOUR_LOCK=str(self.bin / 'tlock'), TOUR_UNLOCK=str(self.bin / 'tunlock'),
                   SK_KEYD_SOCK=str(self.keyd_sock), SK_CLICKD_SOCK=str(self.clickd_sock),
                   TOUR_BUILD='stub-build',
                   # BL10035: the run's skips are the test's lists; the stand-in captures have no pixels to prove
                   # a shell surface open (tour_shell_proof.py --allow-unreadable; a real tour never sets it)
                   TOUR_ALLOW_ABSENT=' '.join(self.ABSSENT),
                   TOUR_STUB_SKIP=' '.join(self.STUB_SKIP),
                   TOUR_SKIP_SHELL_PROOF='1')
        env.update(extra)
        return env

    def run_script(self, env, timeout=300):
        """The tour in a session of its own: whatever it leaves behind (a background capture, a daemon) is in
        that group and dies with it, so a test that times out or fails leaves no tour running."""
        p = subprocess.Popen(['bash', str(SCRIPT)], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                             env=env, start_new_session=True)
        self._procs.append(p.pid)
        try:
            out, err = p.communicate(timeout=timeout)
        except subprocess.TimeoutExpired:
            try:
                os.killpg(os.getpgid(p.pid), signal.SIGKILL)
            except (ProcessLookupError, PermissionError):
                pass
            out, err = p.communicate()
            raise self.failureException(f'the tour did not finish in {timeout} s; its process group was killed\n{out}\n{err}')
        finally:
            try:
                self._procs.remove(p.pid)
            except ValueError:
                pass
        return subprocess.CompletedProcess(p.args, p.returncode, out, err)

    def assert_standins_used(self, r):
        """BL10035: the run used the stand-ins and nothing else — no sudo, no daemon socket, no /dev/uinput
        (the only thing that opens one here is a key or pointer daemon, and none was started)."""
        tools = [line for line in self.tool_log.read_text().splitlines() if line]
        self.assertTrue(tools, 'no input tool ran at all\n' + r.stdout + r.stderr)
        sk = self.home / 'sk-checks'
        allowed = {str(sk / 'sk-press'), str(sk / 'sk-click.py')}
        self.assertEqual(set(tools), allowed & set(tools) or allowed,
                         f'the tour used an input tool that is not a stand-in: {sorted(set(tools) - allowed)}')
        self.assertNotIn('sudo:', self.tool_log.read_text(), 'the tour ran sudo')
        self.assertFalse(self.keyd_sock.exists(), 'the tour created the key daemon socket')
        self.assertFalse(self.clickd_sock.exists(), 'the tour created the pointer daemon socket')

    def run_tour(self, manifest=None, bar_kinds=('notifications', 'wifi', 'volume', 'power', 'user', 'datetime',
                                                 'controlcenter', 'keyboard'), toolbar=False, **extra):
        self.bar_kinds = bar_kinds
        self.build_stubs(bar_kinds)
        if toolbar:
            (self.ui / 'toolbar').touch()   # a capture toolbar left open by an earlier check
        env = self.tour_env(STUB_BAR_KINDS=' '.join(bar_kinds or ()), **extra)
        if manifest:
            env['TOUR_MANIFEST'] = str(manifest)
        r = self.run_script(env)
        # BL10035: a run is only trusted when every key and click went through a stand-in
        self.assert_standins_used(r)
        return r, self.home / 'tour'

    def grid_only(self):
        mf = Path(self.t.name) / 'grid.json'
        mf.write_text(json.dumps({'steps': [{'id': '03-launcher-grid', 'action': 'key', 'arg': 'super', 'settle': 1, 'expect': 'launcher'}]}))
        return mf

    def test_a_fresh_session_tour_captures_every_listed_screen_and_no_two_are_identical(self):
        r, tour = self.run_tour()
        names = sorted(p.stem for p in tour.glob('*.png'))
        listed = sorted(row[0] for row in dry_run())
        # BL10035: a step a stand-in session cannot have is SKIPPED (its own record in tour-skipped.txt),
        # not captured; everything else must be there
        skipped = set((tour / 'tour-skipped.txt').read_text().split()) if (tour / 'tour-skipped.txt').exists() else set()
        self.assertTrue(skipped <= set(self.ABSSENT) | set(self.STUB_SKIP), f'an unexpected step was skipped: {sorted(skipped)}')
        self.assertEqual(names, sorted(set(listed) - skipped), 'every listed capture was taken\n' + r.stdout + r.stderr)
        hashes = {}
        for p in tour.glob('*.png'):
            hashes.setdefault(hashlib.sha256(p.read_bytes()).hexdigest(), []).append(p.stem)
        dups = [v for v in hashes.values() if len(v) > 1]
        self.assertEqual(dups, [], f'identical captures: {dups}')
        self.assertNotIn('DUPLICATE', r.stderr)
        self.assertEqual(subprocess.run(['python3', str(UNIQUE), str(tour)]).returncode, 0)

    def test_bl10035_a_tour_under_the_stand_ins_opens_neither_sudo_nor_a_uinput_device(self):
        # BL10035: on a machine with a live desktop this test used to press real keys (the script
        # called "$HERE/sk-press" and started the daemons with sudo). Under the stand-ins the tour
        # opens no uinput device and runs no sudo: every key and click reaches a stand-in.
        before = set(glob.glob('/dev/input/event*'))
        seen = set()
        stop = threading.Event()

        def poll():
            while not stop.is_set():
                seen.update(glob.glob('/dev/input/event*'))
                time.sleep(0.02)

        t = threading.Thread(target=poll, daemon=True)
        t.start()
        try:
            r, tour = self.run_tour()
        finally:
            stop.set()
            t.join(timeout=1)
        # the run's own verdict is not what this test is about (the manifest has steps the stand-ins do not
        # cover); what matters is that every key and click went through a stand-in and nothing else
        self.assertTrue(list(tour.glob('*.png')), 'the stand-in tour captured something')
        self.assert_standins_used(r)
        self.assertEqual(seen - before, set(), 'a uinput device appeared during the tour')
        keys = [line for line in self.log.read_text().splitlines() if line.startswith('key:')]
        self.assertGreater(len(keys), 10, f'the stand-in took the keys the tour pressed ({len(keys)})')
        clicks = [line for line in self.log.read_text().splitlines() if line.startswith('click:')]
        self.assertGreater(len(clicks), 0, 'no click reached the stand-in pointer tool')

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
        for _ in range(100):
            if self.log.read_text():
                break
            time.sleep(0.1)
        os.killpg(os.getpgid(p.pid), signal.SIGKILL)
        p.wait(timeout=30)
        time.sleep(0.5)
        left = subprocess.run(['pgrep', '-f', str(SCRIPT)], capture_output=True, text=True).stdout.split()
        self.assertEqual(left, [], f'a tour is still running after its group was killed: {left}')

    def test_a_step_that_opens_nothing_makes_the_tour_fail_as_the_hub_did(self):
        # the old 02-hub step: a bar click on an element the bar no longer has. A click at x = 999 lands on
        # nothing (the stand-in's pointer tool does not log it: no action), so the hub capture is the desktop
        # capture again, byte for byte — the tour fails naming the step.
        manifest = json.loads((PC3 / 'tour-manifest.json').read_text())
        manifest['steps'].insert(1, {'id': '02-hub', 'action': 'bar', 'arg': 'hub', 'settle': 1})
        mf = Path(self.t.name) / 'manifest.json'
        mf.write_text(json.dumps(manifest))
        r, tour = self.run_tour(manifest=mf)
        self.assertNotEqual(r.returncode, 0, 'the tour did not fail on the step that opened nothing\n' + r.stdout + r.stderr)
        self.assertIn('02-hub', r.stderr, 'the failure names the step\n' + r.stdout + r.stderr)
        self.assertIn('byte-identical', r.stderr, 'the duplicate desktop is caught\n' + r.stdout + r.stderr)
        self.assertFalse((tour / '02-hub.png').exists(), 'a duplicate is never saved under the hub name')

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
        text = (sk / 'sk-press').read_text().replace('del toolbar; elif', 'true; elif')
        self.assertNotEqual(text, (sk / 'sk-press').read_text(), 'the stand-in\'s Escape chain no longer closes the toolbar the way this test pins it')
        (sk / 'sk-press').write_text(text)
        (self.ui / 'toolbar').touch()
        r = self.run_script(self.tour_env(TOUR_MANIFEST=str(self.grid_only())))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn('the capture toolbar or picker is up', r.stderr)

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

    def test_bl10035_the_shipped_parser_reads_the_stand_in_session_s_report(self):
        # BL10035: the tour's self-checks in a stand-in run are the shipped parser's: TOUR_STATE_REPORT names
        # the stand-in session's report and tour-state.py reads it (the live desktop's socket is never opened)
        m = self.load()
        rep = {'capture': {'stage': 'toolbar'}, 'bands': [{'namespace': 'sankasi-top-bar'},
                                                          {'namespace': 'sankasi-wifi-menu'}],
               'windows': [{'kind': 'app', 'app_id': 'sankasi-stand-in'}],
               'switcher': {'order': ['sankasi-stand-in']}, 'shortcut_overlay': {'role': 'group'},
               'session_lock': {'picker_open': True}, 'tree': {'role': 'group', 'name': 'Overview'}}
        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / 'report.json'
            f.write_text(json.dumps(rep))
            r = subprocess.run([sys.executable, '-I', str(PC3 / 'tour-state.py')],
                               env=dict(os.environ, TOUR_STATE_REPORT=str(f)), capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertEqual(r.stdout.strip(),
                             'capture=toolbar tiles=0 overview=1 switcher=1 soverlay=1 picker=1 apps=1 popups=sankasi-wifi-menu')
            # a report that cannot be read says nothing, as a machine without the socket does
            self.assertEqual(subprocess.run([sys.executable, '-I', str(PC3 / 'tour-state.py')],
                                            env=dict(os.environ, TOUR_STATE_REPORT=str(Path(d) / 'gone.json')),
                                            capture_output=True, text=True).stdout, '')


if __name__ == '__main__':
    unittest.main(verbosity=2)