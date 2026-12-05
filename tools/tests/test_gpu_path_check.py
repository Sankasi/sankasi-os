#!/usr/bin/env python3
"""BL506 log and shell integration tests. All input helpers are local stubs."""
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
HELPER = ROOT / "tools/pc3/gpu-path-evidence.py"
SPEC = importlib.util.spec_from_file_location("gpu_path_evidence", HELPER)
GPU = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(GPU)
CG2 = "CG2: the first GPU frame matches the CPU's (0 of 100 sample points differ, after 0 earlier tries)\n"
GOOD = "row919: fps_log fps=60 gpu frames=60 desktop_on_cpu=0 loops=60 composed=60 motion=2 any=1\n"
ZERO = "row919: fps_log fps=0 gpu frames=0 desktop_on_cpu=0 loops=99 composed=0 motion=2 any=1\n"


class GPUPathCheck(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.directory = Path(self.tmp.name)
        self.log = self.directory / "session with spaces.log"

    def assess(self, text, **kwargs):
        self.log.write_text(text)
        return GPU.assess(self.log, **kwargs)

    def test_later_motion_sample_after_initial_zero_is_accepted(self):
        result = self.assess(CG2 + ZERO + GOOD)
        self.assertTrue(result["passed"])
        self.assertEqual(result["fps"], GOOD.strip())

    def test_zero_gpu_frames_cannot_borrow_positive_loop_or_motion_digits(self):
        result = self.assess(CG2 + ZERO)
        self.assertFalse(result["passed"])
        self.assertIn("zero GPU frames", result["reason"])
        self.assertIn(ZERO.strip(), result["diagnostics"])

    def test_cpu_is_numeric_not_a_zero_prefix(self):
        self.assertFalse(self.assess(CG2 + GOOD.replace("desktop_on_cpu=0", "desktop_on_cpu=01"))["passed"])

    def test_missing_motion_or_malformed_gpu_counts_fail(self):
        for sample in [GOOD.replace("motion=2", "motion=0"), GOOD.replace("motion=2", "motionless=2"), GOOD.replace("frames=60", "frames=6oops")]:
            with self.subTest(sample=sample):
                self.assertFalse(self.assess(CG2 + sample)["passed"])

    def test_missing_match_preserves_mismatch_numbers_for_diagnosis(self):
        line = "CG2: the GPU frame differs from the CPU's at 37 of 900 sample points\n"
        result = self.assess(line + GOOD)
        self.assertFalse(result["passed"])
        self.assertIn("37 of 900", result["diagnostics"][0])

    def test_new_session_cannot_reuse_old_success(self):
        self.assertFalse(self.assess(CG2 + GOOD + "SANKASI_BOOT: compositor ready\n" + GOOD)["passed"])

    def test_sample_must_follow_latest_first_frame_check(self):
        self.assertFalse(self.assess(CG2 + GOOD + CG2)["passed"])
        self.assertFalse(self.assess(GOOD + CG2)["passed"])

    def test_later_cpu_fallback_invalidates_gpu_sample(self):
        for failure in [GOOD.replace("desktop_on_cpu=0", "desktop_on_cpu=4"), "CG2: GPU composition failed; the CPU draws from now on\n"]:
            with self.subTest(failure=failure):
                self.assertFalse(self.assess(CG2 + GOOD + failure)["passed"])

    def test_idle_after_valid_motion_does_not_require_continuous_gpu_work(self):
        idle = ZERO.replace("motion=2", "motion=0")
        self.assertTrue(self.assess(CG2 + GOOD + idle)["passed"])

    def test_bounded_tail_excludes_historical_success(self):
        self.assertFalse(self.assess(CG2 + GOOD + "x" * (GPU.LIMIT + 1) + "\n")["passed"])
        self.assertTrue(self.assess("x" * (GPU.LIMIT + 1) + "\n" + CG2 + GOOD)["passed"])

    def test_live_offset_and_log_truncation_cannot_reuse_old_counters(self):
        text = CG2 + GOOD
        self.assertFalse(self.assess(text, after_offset=len(text.encode()))["passed"])
        with self.assertRaisesRegex(ValueError, "rotated or truncated"):
            self.assess(text, after_offset=len(text.encode()) + 1)

    def run_check(self, arguments, script_dir=None, **overrides):
        env = dict(os.environ, SANKASI_EVIDENCE_DIR=str(self.directory / "evidence"), SANKASI_SESSION_LOG=str(self.log))
        if script_dir is not None:
            env["SCRIPT_DIR"] = str(script_dir)
        env.update(overrides)
        return subprocess.run(["bash", str(ROOT / "tools/pc3/check-gpu-path.sh"), *arguments], env=env,
                              text=True, capture_output=True, timeout=15)

    def test_offline_shell_writes_evidence_and_has_one_verdict(self):
        self.log.write_text(CG2 + ZERO + GOOD)
        result = self.run_check(["--log", str(self.log)], script_dir=ROOT / "tools/pc3")
        self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
        self.assertEqual(len(result.stdout.splitlines()), 1)
        self.assertTrue(result.stdout.startswith("PASS BL506 "))
        evidence = Path(result.stdout.strip().split(" ", 2)[2])
        self.assertEqual(json.loads(evidence.read_text())["fps"], GOOD.strip())
        self.log.write_text(CG2 + ZERO)
        result = self.run_check(["--log", str(self.log)])
        self.assertEqual(result.returncode, 1)
        self.assertIn("gpu frames=0", result.stdout)
        self.assertIn("FAIL BL506", result.stdout)

    def test_missing_file_and_unknown_option_report_failure(self):
        for arguments in [["--log", str(self.log)], ["--typo"]]:
            result = self.run_check(arguments)
            self.assertEqual(result.returncode, 1)
            self.assertTrue(result.stdout.startswith("FAIL BL506 "))

    def test_live_requires_new_observed_motion_and_takes_one_lock(self):
        helpers = self.directory / "helpers"
        helpers.mkdir()
        shutil.copy(HELPER, helpers / HELPER.name)
        lock_calls = self.directory / "lock-calls"
        (helpers / "pc3-input-lock.sh").write_text('echo lock >> "$FAKE_LOCK_CALLS"\nsleep() { :; }\n')
        (helpers / "work-area.sh").write_text("WORK_Y=56\nWORK_H=1024\nOUT_W=1920\n")
        (helpers / "sk-click.py").write_text('import os\nfrom pathlib import Path\nif os.environ.get("FAKE_APPEND") == "1":\n    with Path(os.environ["SANKASI_SESSION_LOG"]).open("a") as stream:\n        stream.write(' + repr(GOOD) + ')\n')
        for append, expected in [("0", 1), ("1", 0)]:
            self.log.write_text(CG2 + GOOD)  # Historical success must not satisfy --live.
            lock_calls.write_text("")
            result = self.run_check(["--live"], script_dir=helpers, FAKE_APPEND=append, FAKE_LOCK_CALLS=str(lock_calls))
            self.assertEqual(result.returncode, expected, result.stderr + result.stdout)
            self.assertEqual(lock_calls.read_text(), "lock\n")
            self.assertEqual(len(result.stdout.splitlines()), 1)
            self.assertTrue(result.stdout.startswith("PASS BL506" if expected == 0 else "FAIL BL506"))


if __name__ == "__main__":
    unittest.main()
