"""BL9027 (infra/pc4-tour-steps-31-plus): why the PC4 tour stopped capturing from step 31, and the fixes, proved without touching PC4.

Loop 65's PC4 tour missed 31-switcher, 32-switcher-two-files, 34-lock-switch-user, 35-lock-user-picker, 36/37/38 (motion), 39-shortcut-overlay,
45-alt-tab and 04-bar-keyboard while 33 and 40-44 were captured. Three causes, none of them visible in the loop log because the PC4 tour's output was
cut to its last two lines (`| tail -2`):

 1. keyd_cmd exited 0 on an "ERR" reply, so a key daemon of an older sk-press (no HOLD/RELEASE) made 31, 32, 39 and 45 believe Alt/Super was held;
 2. tour-motion.py needs PIL for its wallpapers: no python3-pil on PC4, so `begin` failed and 36, 37 and 38 were never captured;
 3. steps whose prerequisite the host cannot have (a second account for the lock screen, two keyboard layouts) failed the tour with no way to say so.
"""
import importlib.util
import os
import re
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import unittest
import zlib
from pathlib import Path

PC3 = Path(__file__).parents[1]
TOUR = PC3 / "screen-tour.sh"


def function_text(name):
    """The shipped screen-tour.sh's definition of the shell function `name` (from `name() {` to its closing `}` line)."""
    src = TOUR.read_text()
    m = re.search(r"^%s\(\) \{\n.*?^\}\n" % re.escape(name), src, re.DOTALL | re.MULTILINE)
    assert m, "%s() is not defined in screen-tour.sh" % name
    return m.group(0)


def run_bash(script, env=None):
    e = dict(os.environ)
    e.update(env or {})
    return subprocess.run(["bash", "-c", script], capture_output=True, text=True, env=e, timeout=60)


class FakeKeyDaemon:
    """A unix-socket daemon answering every line with `reply` (an old sk-press answers HOLD as a chord of unknown keys: ERR)."""

    def __init__(self, path, reply):
        self.path, self.reply, self.seen = path, reply, []
        self.srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.srv.bind(path)
        self.srv.listen(5)
        self.srv.settimeout(0.2)
        self.stop = False
        self.t = threading.Thread(target=self.loop, daemon=True)
        self.t.start()

    def loop(self):
        while not self.stop:
            try:
                c, _ = self.srv.accept()
            except (TimeoutError, OSError):
                continue
            line = c.makefile().readline().strip()
            self.seen.append(line)
            c.sendall((self.reply + "\n").encode())
            c.close()

    def close(self):
        self.stop = True
        self.t.join(2)
        self.srv.close()


class KeydCmd(unittest.TestCase):
    def run_cmd(self, reply, verb="HOLD alt"):
        with tempfile.TemporaryDirectory() as d:
            sock = os.path.join(d, "k.sock")
            daemon = FakeKeyDaemon(sock, reply)
            try:
                r = run_bash("%s\nkeyd_cmd '%s'; echo rc=$?" % (function_text("keyd_cmd"), verb), {"SK_KEYD_SOCK": sock})
            finally:
                daemon.close()
            return r.stdout

    def test_an_old_daemons_err_reply_is_a_failure(self):
        out = self.run_cmd("ERR 'HOLD'")
        self.assertIn("rc=1", out, "an ERR reply must not count as the key being held: %r" % out)

    def test_ok_reply_is_success(self):
        out = self.run_cmd("OK 1234")
        self.assertIn("rc=0", out)
        self.assertIn("OK 1234", out)

    def test_no_socket_is_a_failure(self):
        r = run_bash("%s\nkeyd_cmd 'HOLD alt'; echo rc=$?" % function_text("keyd_cmd"), {"SK_KEYD_SOCK": "/nonexistent/k.sock"})
        self.assertIn("rc=1", r.stdout)

    def test_alt_down_tab_falls_back_when_the_daemon_cannot_hold(self):
        # alt_down_tab presses Tab only after a successful HOLD, and otherwise uses the injector fallback: with an old daemon it must take the fallback
        src = TOUR.read_text()
        m = re.search(r"^alt_down_tab\(\) \{ if keyd_cmd \"HOLD alt\" >/dev/null; then key Tab; else", src, re.MULTILINE)
        self.assertTrue(m, "alt_down_tab must branch on keyd_cmd's status")


class StaleDaemonReplaced(unittest.TestCase):
    def test_the_tour_replaces_a_dead_or_old_key_daemon_before_the_first_capture(self):
        src = TOUR.read_text()
        defined = src.index("keyd_cmd() {")
        used = src.index('keyd_cmd "RELEASE shift"')
        started = src.index('sudo -n "$HERE/sk-press" --serve')
        self.assertLess(defined, used, "keyd_cmd is defined before the freshness check uses it")
        self.assertLess(used, started, "the freshness check comes before a daemon is started")
        self.assertEqual(src.count("keyd_cmd() {"), 1, "one definition")
        self.assertIn("sudo -n \"$HERE/sk-press\" --stop", src, "a root-owned old daemon is stopped as root")


class SkippedSteps(unittest.TestCase):
    def run_contam(self, allow):
        with tempfile.TemporaryDirectory() as d:
            script = "T=%s; tour_fail=0\n%s\ncontam 34-lock-switch-user 'fewer than two accounts'; echo fail1=$tour_fail\ncontam 31-switcher 'did not open'; echo fail2=$tour_fail\ncat \"$T/tour-skipped.txt\"" % (d, function_text("contam"))
            return run_bash(script, {"TOUR_ALLOW_ABSENT": allow})

    def test_an_allowed_step_is_skipped_and_every_other_step_still_fails(self):
        r = self.run_contam("04-bar-keyboard 34-lock-switch-user 35-lock-user-picker")
        self.assertIn("fail1=0", r.stdout, "the allowed lock step does not fail the tour")
        self.assertIn("SKIPPED 34-lock-switch-user: fewer than two accounts", r.stderr)
        self.assertIn("fail2=1", r.stdout, "a step not on the list still fails it")
        self.assertIn("CONTAMINATION at 31-switcher", r.stderr)
        self.assertIn("34-lock-switch-user", r.stdout.split("fail2=1")[-1], "the skipped step is recorded for the missing-capture report")

    def test_nothing_is_allowed_by_default(self):
        r = self.run_contam("")
        self.assertIn("fail1=1", r.stdout)


class MotionWithoutPil(unittest.TestCase):
    def load_without_pil(self):
        sys.modules["PIL"] = None  # `import PIL` / `from PIL import Image` now raise ImportError, as on the test laptop
        try:
            spec = importlib.util.spec_from_file_location("tour_motion_bl9027", PC3 / "tour-motion.py")
            mod = importlib.util.module_from_spec(spec)
            sys.path.insert(0, str(PC3))
            spec.loader.exec_module(mod)
            return mod
        finally:
            sys.path.pop(0)

    def tearDown(self):
        sys.modules.pop("PIL", None)

    def test_the_wallpapers_are_written_as_valid_pngs_without_pil(self):
        mod = self.load_without_pil()
        for seed in (0, 1):
            with tempfile.TemporaryDirectory() as d:
                p = Path(d) / "w.png"
                with p.open("xb") as f:
                    mod.detailed_wallpaper((1920, 1080), seed).save(f, format="PNG")
                data = p.read_bytes()
                self.assertEqual(data[:8], b"\x89PNG\r\n\x1a\n")
                w, h, depth, colour = struct.unpack(">IIBB", data[16:26])
                self.assertEqual((w, h, depth, colour), (1920, 1080, 8, 2))
                # the IDAT stream inflates to exactly h rows of (filter byte + 3 bytes per pixel)
                idat_len = struct.unpack(">I", data[33:37])[0]
                self.assertEqual(data[37:41], b"IDAT")
                raw = zlib.decompress(data[41:41 + idat_len])
                self.assertEqual(len(raw), 1080 * (1 + 1920 * 3))
                # the first pixel: palette[0] of the seed; the 4 px detail tile toggles by 8 levels
                first = (232, 238, 244) if seed == 0 else (228, 120, 96)
                self.assertEqual(tuple(raw[1:4]), first)
                self.assertEqual(tuple(raw[1 + 12:1 + 15]), tuple(c + 8 for c in first))

    def test_the_two_wallpapers_differ_so_a_mid_fade_frame_exists(self):
        mod = self.load_without_pil()
        import io
        a, b = io.BytesIO(), io.BytesIO()
        mod.detailed_wallpaper((320, 200), 0).save(a)
        mod.detailed_wallpaper((320, 200), 1).save(b)
        self.assertNotEqual(a.getvalue(), b.getvalue())


class Pc4ReviewScript(unittest.TestCase):
    def test_the_pc4_review_keeps_the_whole_tour_log_and_reads_the_host_first(self):
        text = (PC3 / "pc4-codex-review.sh").read_text()
        self.assertNotIn("screen-tour.sh 2>&1 | tail -2", text, "the tour's log must not be cut to its last two lines")
        self.assertIn("tour-run.log", text)
        self.assertIn('"$D/tour.log"', text)
        self.assertIn("preflight.txt", text)
        for what in ("python3-pil", "sudo -n", "login accounts", "key daemon socket"):
            self.assertIn(what, text, "the preflight reports %s" % what)
        self.assertIn('TOUR_ALLOW_ABSENT="04-bar-keyboard 34-lock-switch-user 35-lock-user-picker"', text)
        self.assertIn("TOUR_UID=$(id -u)", text, "the tour reads TOUR_UID/TOUR_USER/TOUR_HOME (PC_USER/PC_UID/PC_HOME are not read any more)")
        # nothing on the test laptop is installed or changed by the preflight
        pre = text[text.index("<<'PREFLIGHT'\n") : text.index("\nPREFLIGHT\n")]
        for bad in ("apt", "install", "rm ", "chmod", "kill"):
            self.assertNotIn(bad, pre.replace("python3-pil", ""), "the preflight is read-only: %s" % bad)


if __name__ == "__main__":
    unittest.main()
