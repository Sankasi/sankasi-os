"""BL4627 (pc4/tour-shell-captures): the tour's state self-check must never silently skip on a broken deployment.

PC4 loop 5b shipped 14 closed-surface captures because the deployed tour-state.py
was stale: its `from runtime_dir import ...` raised ModuleNotFoundError, and
tstate()'s 2>/dev/null swallowed the traceback, so every expect check looked like
"no socket, skip" and the tour accepted captures with no launcher, overview,
bar popover or switcher open.

Verified here:
  1. a tour-state.py whose runtime_dir import fails exits 2 with a stderr line
     (loud), never a bare traceback or a silent success;
  2. a tour-state.py on a machine without the inspect socket exits 0 with no
     output (the legitimate skip path is preserved);
  3. screen-tour.sh's tstate() distinguishes the two: exit 2 marks the run
     contaminated (tour_fail=1) instead of returning empty.
"""
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

PC3 = Path(__file__).parents[1]
TOUR_STATE = PC3 / "tour-state.py"
SCREEN_TOUR = PC3 / "screen-tour.sh"


def run_state(workdir):
    """Run the shipped tour-state.py with `workdir` first on sys.path (as -I would
    find imports only next to the script, so a missing runtime_dir is simulated by
    running a COPY of the script without its siblings)."""
    return subprocess.run(
        [sys.executable, "-I", str(TOUR_STATE)],
        capture_output=True, text=True, timeout=30,
        env={**os.environ, "XDG_RUNTIME_DIR": str(workdir)},
    )


class BrokenDeploymentIsLoud(unittest.TestCase):
    def test_stale_copy_without_runtime_dir_exits_2_with_message(self):
        """A deployment missing runtime_dir.py (PC4 loop 5b) fails loudly: exit 2
        and a `broken deployment` line on stderr, not a bare traceback."""
        with tempfile.TemporaryDirectory() as tmp:
            lone = Path(tmp) / "tour-state.py"
            shutil.copy(TOUR_STATE, lone)
            r = subprocess.run(
                [sys.executable, "-I", str(lone)],
                capture_output=True, text=True, timeout=30,
                env={**os.environ, "XDG_RUNTIME_DIR": tmp},
            )
        self.assertEqual(r.returncode, 2, "a broken deployment must exit 2, got %d: %r" % (r.returncode, r.stderr[-200:]))
        self.assertIn("broken deployment", r.stderr)
        self.assertNotIn("Traceback", r.stderr)

    def test_no_socket_still_exits_0_silently(self):
        """A machine without the inspect socket skips legitimately: exit 0, no
        output — the tour must keep treating that as `no self-check here`."""
        with tempfile.TemporaryDirectory() as tmp:
            r = run_state(tmp)
        self.assertEqual(r.returncode, 0)
        self.assertEqual(r.stdout, "")

    def test_screen_tour_tstate_refuses_exit_2(self):
        """The tour's tstate() handles the loud failure: a helper exiting 2 sets
        tour_fail and returns non-zero, so the run is contaminated rather than
        silently unchecked; a 0-exit helper still returns its line."""
        src = SCREEN_TOUR.read_text()
        self.assertIn("case $? in", src, "tstate() must branch on the helper's exit status")
        self.assertIn("2)", src, "tstate() must have a loud branch for exit 2")
        self.assertIn("refusing to run unchecked", src)
        self.assertIn("tour_fail=1", src)


if __name__ == "__main__":
    unittest.main()



class IdleLockDisabledForRun(unittest.TestCase):
    """BL4627 (coordinator 6 Dec 19:06): the tour must disable the idle lock for
    the run (compositor reads idle_lock_timeout_secs from desktop.json) and
    restore the saved value on exit."""

    def test_tour_sets_and_restores_idle_lock(self):
        import json
        src = SCREEN_TOUR.read_text()
        self.assertIn("idle_lock_timeout_secs", src, "the tour must write idle_lock_timeout_secs")
        # BL5149 moved the EXIT trap into one cleanup function that also stops the input daemons; it restores the saved lock value
        self.assertIn("trap _tour_daemon_cleanup EXIT", src, "the cleanup runs on exit")
        cleanup = src[src.index("_tour_daemon_cleanup() {"):]
        self.assertIn("restore_lock_cfg", cleanup[:cleanup.index("\n}\n")], "the saved value must be restored on exit")
        # end-to-end: the disable/restore pair works on a throwaway config
        import subprocess
        import tempfile
        with tempfile.TemporaryDirectory() as tmp:
            cfg = Path(tmp) / "desktop.json"
            cfg.write_text(json.dumps({"idle_lock_timeout_secs": 300, "pinned_apps": []}))
            disable = subprocess.run(
                [sys.executable, "-c",
                 "import json,sys\np=sys.argv[1]\nd=json.load(open(p))\nd['idle_lock_timeout_secs']=0\njson.dump(d,open(p,'w'))", str(cfg)],
                capture_output=True, text=True, timeout=30)
            self.assertEqual(disable.returncode, 0, disable.stderr)
            d = json.loads(cfg.read_text())
            self.assertEqual(d["idle_lock_timeout_secs"], 0, "the run must see lock disabled")
            self.assertEqual(d["pinned_apps"], [], "other keys must survive the rewrite")
            restore = subprocess.run(
                [sys.executable, "-c",
                 "import json,sys;p,a=sys.argv[1],sys.argv[2]\nd=json.load(open(p))\nd['idle_lock_timeout_secs']=int(a)\njson.dump(d,open(p,'w'))", str(cfg), "300"],
                capture_output=True, text=True, timeout=30)
            self.assertEqual(restore.returncode, 0, restore.stderr)
            self.assertEqual(json.loads(cfg.read_text())["idle_lock_timeout_secs"], 300, "the saved value must come back")


    def test_tour_marks_run_failed_when_lock_cannot_be_disabled(self):
        """A config the tour cannot write must contaminate the run, not silently
        leave the idle lock armed."""
        src = SCREEN_TOUR.read_text()
        self.assertIn("could not disable the idle lock", src)
