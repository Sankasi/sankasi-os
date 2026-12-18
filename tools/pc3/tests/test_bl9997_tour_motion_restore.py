#!/usr/bin/env python3
"""BL9997 (tools/tour-motion-restore-per-output): tour-motion.py must never
leave wallpaper_per_output {"HDMI-A-1": "bl4968-motion-…"} in desktop.json.

PC3's desktop.json carried such an entry from 10 Dec until the coordinator
cleared it by hand on 16 Dec, so every PC3 capture (and the release slides and
videos) showed the generated checkerboard instead of the real wallpaper.

Verified here, with a fake inspect socket serving a canned report that echoes
the wallpaper the config points at (no compositor needed):

  1. check-clean: exit 0 on a clean or missing desktop.json, exit 1 naming the
     offender when wallpaper_per_output points at a bl*-motion-* file;
  2. begin refuses a contaminated desktop.json and leaves it byte-identical, so
     a contaminated config can never be recorded as the "original";
  3. the happy path: begin → swap → end restores desktop.json byte-for-byte
     (wallpaper_per_output back to the owner's wallpaper), removes the
     generated wallpapers and the state file;
  4. the leak path: a SIGTERM (what screen-tour.sh's `timeout 30` sends) lands
     while begin waits for the wallpaper — the original desktop.json,
     wallpaper_per_output included, is restored and the generated files are
     removed;
  5. screen-tour.sh: the preflight fails the run on a contaminated
     desktop.json (check-clean), and the EXIT trap restores through
     tour-motion.py end.
"""
import json
import os
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path

PC3 = Path(__file__).resolve().parent.parent
TOUR_MOTION = PC3 / "tour-motion.py"
SCREEN_TOUR = PC3 / "screen-tour.sh"

OWNER_CONFIG = {
    "wallpaper": "owner-gradient",
    "wallpaper_per_output": {"HDMI-A-1": "owner-gradient-hdmi"},
    "idle_lock_timeout_secs": 300,
}


class FakeInspect:
    """A unix socket serving a canned inspect report whose wallpaper is read
    back from the config the client just wrote, so wait_wallpaper's stem check
    behaves like the compositor's."""

    def __init__(self, cfg_path, delay=0.0):
        self.cfg_path = str(cfg_path)
        self.delay = delay
        self.dir = Path(tempfile.mkdtemp(prefix="bl9997-rt-"))
        (self.dir / "sankasi").mkdir()
        self.sock_path = self.dir / "sankasi" / "compositor.sock"
        self._srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self._srv.bind(str(self.sock_path))
        self._srv.listen(4)
        self._stop = False
        self._th = threading.Thread(target=self._serve, daemon=True)
        self._th.start()

    def _serve(self):
        while not self._stop:
            try:
                conn, _ = self._srv.accept()
            except OSError:
                return
            try:
                if self.delay:
                    time.sleep(self.delay)
                ident = ""
                try:
                    cfg = json.loads(Path(self.cfg_path).read_bytes() or b"{}")
                    per = cfg.get("wallpaper_per_output") or {}
                    ident = per.get("HDMI-A-1") or cfg.get("wallpaper") or ""
                except Exception:
                    pass
                rep = {
                    "output": {"physical_w": 640, "physical_h": 360},
                    "outputs": [{"name": "HDMI-A-1"}],
                    "wallpaper": {"path": "/home/sankasi/.local/share/backgrounds/%s.png" % ident},
                }
                conn.sendall(json.dumps(rep).encode())
            except Exception:
                pass
            finally:
                try:
                    conn.close()
                except Exception:
                    pass

    def stop(self):
        self._stop = True
        try:
            self._srv.close()
        except OSError:
            pass


class MotionEnv:
    """tour-motion.py in a sandbox: config, data dir and state file all under a
    temp dir, inspect socket faked."""

    def __init__(self, tmp, config=OWNER_CONFIG, delay=0.0):
        self.tmp = Path(tmp)
        self.cfg_path = self.tmp / "sankasi" / "desktop.json"
        self.cfg_path.parent.mkdir(parents=True, exist_ok=True)
        if config is not None:
            self.cfg_path.write_text(json.dumps(config))
        self.data = self.tmp / "data"
        self.state = self.tmp / "state.json"
        self.fake = FakeInspect(self.cfg_path, delay=delay)
        self.rt = self.fake.dir

    def env(self):
        return {
            **os.environ,
            "TOUR_MOTION_CONFIG": str(self.tmp),
            "XDG_DATA_HOME": str(self.data),
            "TOUR_MOTION_STATE": str(self.state),
            "XDG_RUNTIME_DIR": str(self.rt),
        }

    def run(self, *args, timeout=30):
        return subprocess.run(
            [sys.executable, "-I", str(TOUR_MOTION), *args],
            capture_output=True, text=True, timeout=timeout, env=self.env(),
        )

    def config_bytes(self):
        return self.cfg_path.read_bytes()


class CheckClean(unittest.TestCase):
    def test_clean_config_exits_0(self):
        with tempfile.TemporaryDirectory() as tmp:
            e = MotionEnv(tmp)
            try:
                r = e.run("check-clean")
                self.assertEqual(r.returncode, 0, r.stderr)
            finally:
                e.fake.stop()

    def test_missing_config_is_clean(self):
        with tempfile.TemporaryDirectory() as tmp:
            e = MotionEnv(tmp, config=None)
            try:
                r = e.run("check-clean")
                self.assertEqual(r.returncode, 0, r.stderr)
            finally:
                e.fake.stop()

    def test_contaminated_config_fails_loudly_naming_the_offender(self):
        with tempfile.TemporaryDirectory() as tmp:
            bad = dict(OWNER_CONFIG)
            bad["wallpaper_per_output"] = {"HDMI-A-1": "bl4968-motion-deadbeef-0"}
            e = MotionEnv(tmp, config=bad)
            try:
                r = e.run("check-clean")
                self.assertEqual(r.returncode, 1)
                self.assertIn("bl4968-motion-deadbeef-0", r.stderr)
                self.assertIn("wallpaper_per_output", r.stderr)
            finally:
                e.fake.stop()

    def test_generic_bl_motion_id_is_also_contamination(self):
        with tempfile.TemporaryDirectory() as tmp:
            bad = dict(OWNER_CONFIG)
            bad["wallpaper_per_output"] = {"DP-1": "bl1236-motion-x-1"}
            e = MotionEnv(tmp, config=bad)
            try:
                self.assertEqual(e.run("check-clean").returncode, 1)
            finally:
                e.fake.stop()


class BeginRefusesContaminated(unittest.TestCase):
    def test_begin_leaves_contaminated_config_byte_identical(self):
        with tempfile.TemporaryDirectory() as tmp:
            bad = dict(OWNER_CONFIG)
            bad["wallpaper_per_output"] = {"HDMI-A-1": "bl4968-motion-stale-0"}
            e = MotionEnv(tmp, config=bad)
            try:
                before = e.config_bytes()
                r = e.run("begin")
                self.assertNotEqual(r.returncode, 0, "begin must refuse a contaminated desktop.json")
                self.assertIn("motion wallpaper", r.stderr)
                self.assertEqual(e.config_bytes(), before, "the refused begin must not touch desktop.json")
                self.assertFalse(e.state.exists())
            finally:
                e.fake.stop()


class HappyPathRestoresPerOutput(unittest.TestCase):
    def test_begin_swap_end_restores_the_owner_config_byte_for_byte(self):
        with tempfile.TemporaryDirectory() as tmp:
            e = MotionEnv(tmp)
            try:
                before = e.config_bytes()
                r = e.run("begin")
                self.assertEqual(r.returncode, 0, r.stderr)
                cfg = json.loads(e.config_bytes())
                self.assertTrue(cfg["wallpaper_per_output"]["HDMI-A-1"].startswith("bl4968-motion-"))
                self.assertTrue(e.state.exists())
                pngs = list((e.data / "backgrounds").glob("bl4968-motion-*.png"))
                self.assertEqual(len(pngs), 2)

                r = e.run("swap")
                self.assertEqual(r.returncode, 0, r.stderr)

                r = e.run("end")
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(e.config_bytes(), before,
                                 "end must restore desktop.json byte-for-byte, wallpaper_per_output included")
                self.assertFalse(e.state.exists())
                self.assertEqual(list((e.data / "backgrounds").glob("bl4968-motion-*.png")), [])
            finally:
                e.fake.stop()


class SigtermRestoresOriginal(unittest.TestCase):
    def test_sigterm_during_begin_restores_original_and_removes_pngs(self):
        """screen-tour.sh wraps every tour-motion call in `timeout 30`; SIGTERM
        is how a slow begin used to die, leaving the generated wallpaper in
        desktop.json forever. The restore guard must put the original back."""
        with tempfile.TemporaryDirectory() as tmp:
            # the fake inspect socket sleeps before answering, so begin sits in
            # its wait loop long enough to be killed
            e = MotionEnv(tmp, delay=0.3)
            try:
                before = e.config_bytes()
                proc = subprocess.Popen(
                    [sys.executable, "-I", str(TOUR_MOTION), "begin"],
                    stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=e.env(),
                )
                # wait until begin has written the contaminated config (i.e. it
                # is past the write and inside the wait loop)
                deadline = time.monotonic() + 15
                while time.monotonic() < deadline:
                    try:
                        cfg = json.loads(e.config_bytes())
                        if str(cfg.get("wallpaper", "")).startswith("bl4968-motion-"):
                            break
                    except Exception:
                        pass
                    time.sleep(0.05)
                else:
                    proc.kill()
                    out, err = proc.communicate(timeout=10)
                    self.fail("begin never wrote the motion wallpaper (rc=%s, stderr=%s)" % (proc.returncode, err[-400:]))
                proc.send_signal(signal.SIGTERM)
                out, err = proc.communicate(timeout=15)
                self.assertNotEqual(proc.returncode, 0, "a killed begin must not exit 0")
                self.assertEqual(e.config_bytes(), before,
                                 "SIGTERM during begin must restore the original desktop.json "
                                 "(wallpaper_per_output included); got %r" % e.config_bytes()[:200])
                self.assertEqual(list((e.data / "backgrounds").glob("bl4968-motion-*.png")), [],
                                 "SIGTERM during begin must remove the generated wallpapers")
            finally:
                proc_kill = locals().get("proc")
                try:
                    if proc_kill and proc_kill.poll() is None:
                        proc_kill.kill()
                except Exception:
                    pass
                e.fake.stop()


class ScreenTourWiring(unittest.TestCase):
    def test_preflight_runs_check_clean_and_fails_the_run(self):
        text = SCREEN_TOUR.read_text()
        self.assertIn("BL9997", text)
        # the preflight invokes check-clean and fails the tour on a dirty desktop
        pre = text[text.index("BL9997: preflight"):text.index("# BL2051")]
        self.assertIn("tour-motion.py\" check-clean", pre)
        self.assertIn("exit 2", pre)

    def test_exit_trap_restores_through_tour_motion_end(self):
        text = SCREEN_TOUR.read_text()
        trap = text[text.index("_tour_daemon_cleanup() {"):text.index("trap _tour_daemon_cleanup EXIT")]
        self.assertIn("tour-motion-state.json", trap)
        self.assertIn("tour-motion.py\" end", trap)

    def test_dry_run_still_lists_the_motion_steps(self):
        r = subprocess.run(["bash", str(SCREEN_TOUR), "--dry-run"],
                           capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr[-300:])
        self.assertIn("36-motion-wallpaper-window", r.stdout)


if __name__ == "__main__":
    unittest.main(verbosity=2)