"""BL9767 (pc5audit/desktop-audit-obscured): the desktop capture must run Show
Desktop and verify no application window covers the desktop before saving.

The pc5 audit's 00-desktop.png was almost entirely covered by an open Teams
window, so the desktop icons, spacing and the unobstructed shell could not be
reviewed. The tour's desktop step (01-desktop, action none) used to grab with
the `clean` want, which only checks that no launcher/popover is up — an open
application window passed it. The fix:

  1. tour-state.py reports apps=<n> (visible_apps): the non-minimized, non-popup
     application windows of the inspect report;
  2. screen-tour.sh's show_desktop setup presses Super+D (the compositor's
     show_desktop_toggle minimizes every app window) and polls until apps=0;
  3. the desktop step wants `desktop`: no launcher/popover AND apps=0, so a
     capture with an app window still covering the desktop is rejected.

Verified here against the shipped files (no running compositor needed):
  * the shipped tour-state.py counts visible app windows correctly;
  * the shipped screen-tour.sh problem() rejects a covered desktop for the
    `desktop` want, passes a bare one, leaves the shared `clean` want unchanged,
    and skips the check on an old report without `apps`;
  * the shipped show_desktop() presses Super+D only while an app is up (it is a
    toggle: over a bare desktop it would restore the hidden set), waits for the
    minimizations, and reports failure when they never land;
  * the desktop step is wired to that setup and want, and the manifest notes it.
"""
import importlib.util
import json
import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

PC3 = Path(__file__).parents[1]
TOUR_STATE = PC3 / "tour-state.py"
SCREEN_TOUR = PC3 / "screen-tour.sh"
MANIFEST = PC3 / "tour-manifest.json"


def load_tour_state():
    spec = importlib.util.spec_from_file_location("tour_state_bl9767", TOUR_STATE)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def line_for(rep):
    return load_tour_state().line(rep)


def extract_function(name):
    """The shipped function body verbatim, from `name() {` to its closing `}` at
    column 0 — so the test runs the real code, not a re-implementation."""
    sh = SCREEN_TOUR.read_text()
    m = re.search(r"^%s\(\) \{.*?^\}" % re.escape(name), sh, re.MULTILINE | re.DOTALL)
    if not m:
        raise AssertionError("screen-tour.sh has no %s() function" % name)
    return m.group(0)


def run_bash(body, env_extra=None, args=()):
    """Run a bash fragment with the shipped function(s) and stubbed helpers."""
    with tempfile.TemporaryDirectory() as t:
        script = Path(t) / "h.sh"
        script.write_text("#!/bin/bash\n" + body)
        script.chmod(0o755)
        env = dict(os.environ, HARNESS_DIR=t)
        if env_extra:
            env.update(env_extra)
        r = subprocess.run(["bash", str(script), *args], capture_output=True, text=True, env=env, timeout=60)
        return r, t


class VisibleApps(unittest.TestCase):
    def test_a_visible_app_window_counts(self):
        rep = {"windows": [{"id": 1, "app_id": "teams", "minimized": False}]}
        self.assertEqual(load_tour_state().visible_apps(rep), 1)
        self.assertIn("apps=1", line_for(rep))

    def test_a_minimized_app_window_does_not_count(self):
        rep = {"windows": [{"id": 1, "app_id": "teams", "minimized": True}]}
        self.assertEqual(load_tour_state().visible_apps(rep), 0)
        self.assertIn("apps=0", line_for(rep))

    def test_a_popup_is_not_an_app_window(self):
        rep = {"windows": [{"id": 1, "kind": "popup", "minimized": False}]}
        self.assertEqual(load_tour_state().visible_apps(rep), 0)

    def test_only_the_visible_non_popup_windows_count(self):
        rep = {"windows": [
            {"id": 1, "app_id": "teams", "minimized": False},
            {"id": 2, "app_id": "files", "minimized": False},
            {"id": 3, "app_id": "notes", "minimized": True},
            {"id": 4, "kind": "popup", "minimized": False},
        ]}
        self.assertEqual(load_tour_state().visible_apps(rep), 2)
        self.assertIn("apps=2", line_for(rep))

    def test_no_windows_is_a_bare_desktop(self):
        self.assertEqual(load_tour_state().visible_apps({}), 0)
        self.assertIn("apps=0", line_for({"capture": {"stage": "idle"}, "bands": []}))

    def test_popups_stay_last_so_the_shell_parsers_are_unaffected(self):
        line = line_for({"capture": {"stage": "idle"}, "bands": [], "windows": [{"id": 1, "minimized": False}]})
        self.assertTrue(line.endswith("popups=-"), line)
        self.assertIn("capture=idle", line)
        self.assertIn("tiles=0", line)


class DesktopWiring(unittest.TestCase):
    def test_desktop_step_runs_show_desktop_and_wants_desktop(self):
        sh = SCREEN_TOUR.read_text()
        self.assertIn('none) cap_reset_retry "$id" "$settle" desktop show_desktop ;;', sh,
                      "the desktop capture must run Show Desktop and want a bare desktop")
        self.assertIn("show_desktop()", sh)
        self.assertIn("key super+d", sh, "Show Desktop is Super+D")

    def test_problem_rejects_a_covered_desktop(self):
        sh = SCREEN_TOUR.read_text()
        self.assertIn("an application window covers the desktop", sh)
        self.assertRegex(sh, r"desktop\)", "problem() must have a desktop want")

    def test_manifest_notes_the_desktop_check(self):
        comment = json.load(open(MANIFEST))["_comment"]
        self.assertIn("BL9767", comment)
        self.assertIn("Show Desktop", comment)


class DesktopProblem(unittest.TestCase):
    """Run the shipped problem() verbatim with a stubbed tstate."""

    def problem(self, state_line, want):
        body = (
            'tstate() { cat "$STATE_FILE"; }\n'
            + extract_function("problem")
            + '\nproblem "$1" "$2"\n'
        )
        with tempfile.TemporaryDirectory() as t:
            sf = Path(t) / "state"
            sf.write_text(state_line)
            script = Path(t) / "h.sh"
            script.write_text("#!/bin/bash\n" + body)
            script.chmod(0o755)
            r = subprocess.run(["bash", str(script), "01-desktop", want],
                               capture_output=True, text=True,
                               env=dict(os.environ, STATE_FILE=str(sf)), timeout=60)
            return r.stdout.strip()

    def test_bare_desktop_passes(self):
        line = "capture=idle tiles=0 overview=0 switcher=0 soverlay=0 picker=0 apps=0 popups=-"
        self.assertEqual(self.problem(line, "desktop"), "")

    def test_an_app_window_covering_the_desktop_is_rejected(self):
        line = "capture=idle tiles=0 overview=0 switcher=0 soverlay=0 picker=0 apps=1 popups=-"
        self.assertIn("an application window covers the desktop", self.problem(line, "desktop"))

    def test_a_launcher_over_the_desktop_is_rejected(self):
        line = "capture=idle tiles=2 overview=0 switcher=0 soverlay=0 picker=0 apps=0 popups=sankasi-launcher"
        self.assertIn("a launcher or popover is open", self.problem(line, "desktop"))

    def test_the_shared_clean_want_does_not_require_apps_zero(self):
        # other steps (overview, switcher, browse) legitimately have app windows open:
        # the desktop-only verification must not leak into `clean`.
        line = "capture=idle tiles=0 overview=0 switcher=0 soverlay=0 picker=0 apps=3 popups=-"
        self.assertEqual(self.problem(line, "clean"), "")

    def test_an_old_report_without_apps_skips_the_check(self):
        line = "capture=idle tiles=0 overview=0 switcher=0 soverlay=0 picker=0 popups=-"
        self.assertEqual(self.problem(line, "desktop"), "")

    def test_no_report_skips_the_check(self):
        self.assertEqual(self.problem("", "desktop"), "")


class ShowDesktopHelper(unittest.TestCase):
    """Run the shipped show_desktop() verbatim with stubbed tstate/key/sleep."""

    def show_desktop(self, initial, after_press):
        body = (
            'tstate() { cat "$STATE_FILE"; }\n'
            'key() { echo "$*" >> "$KEYLOG"; [ "$1" = super+d ] && printf "%s\\n" "$APPS_AFTER" > "$STATE_FILE"; }\n'
            'sleep() { :; }\n'
            + extract_function("show_desktop")
            + '\nshow_desktop; echo "rc=$?"\n'
        )
        with tempfile.TemporaryDirectory() as t:
            sf = Path(t) / "state"
            sf.write_text(initial)
            kl = Path(t) / "keys"
            kl.write_text("")
            script = Path(t) / "h.sh"
            script.write_text("#!/bin/bash\n" + body)
            script.chmod(0o755)
            r = subprocess.run(["bash", str(script)], capture_output=True, text=True,
                               env=dict(os.environ, STATE_FILE=str(sf), KEYLOG=str(kl), APPS_AFTER=after_press),
                               timeout=60)
            rc = [l for l in r.stdout.splitlines() if l.startswith("rc=")]
            presses = kl.read_text().splitlines()
            return (rc[0] if rc else "rc=?"), presses

    def test_presses_super_d_and_waits_until_the_apps_are_hidden(self):
        covered = "capture=idle tiles=0 overview=0 switcher=0 soverlay=0 picker=0 apps=1 popups=-"
        bare = "capture=idle tiles=0 overview=0 switcher=0 soverlay=0 picker=0 apps=0 popups=-"
        rc, presses = self.show_desktop(covered, bare)
        self.assertEqual(rc, "rc=0")
        self.assertEqual(presses, ["super+d"])

    def test_does_not_press_over_an_already_bare_desktop(self):
        # Super+D is a toggle: pressing it here would RESTORE the hidden windows.
        bare = "capture=idle tiles=0 overview=0 switcher=0 soverlay=0 picker=0 apps=0 popups=-"
        rc, presses = self.show_desktop(bare, bare)
        self.assertEqual(rc, "rc=0")
        self.assertEqual(presses, [], "Show Desktop must not be pressed over a bare desktop")

    def test_no_report_skips_without_pressing(self):
        rc, presses = self.show_desktop("", "")
        self.assertEqual(rc, "rc=0")
        self.assertEqual(presses, [])

    def test_reports_failure_when_the_minimizations_never_land(self):
        covered = "capture=idle tiles=0 overview=0 switcher=0 soverlay=0 picker=0 apps=1 popups=-"
        rc, presses = self.show_desktop(covered, covered)
        self.assertEqual(rc, "rc=1")
        self.assertEqual(presses, ["super+d"])


if __name__ == "__main__":
    unittest.main()
