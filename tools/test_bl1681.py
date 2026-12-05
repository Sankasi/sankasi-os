#!/usr/bin/env python3
"""BL1681: the host size budget check passes 4 MB and fails 6 MB, and reads sizes out of nm output."""
from pathlib import Path
import subprocess
import sys
import unittest

REPO = Path(__file__).resolve().parents[1]
CHECK = REPO / "tools/ci/settings_host_budget.py"
MB = 1024 * 1024


def run(size):
    return subprocess.run([sys.executable, str(CHECK), "--size-bytes", str(size)], text=True, capture_output=True)


class HostBudget(unittest.TestCase):
    def test_four_megabytes_passes(self):
        r = run(4 * MB)
        self.assertEqual(r.returncode, 0, r.stdout)
        self.assertIn("PASS", r.stdout)

    def test_six_megabytes_fails(self):
        r = run(6 * MB)
        self.assertEqual(r.returncode, 1, r.stdout)
        self.assertIn("FAIL", r.stdout)

    def test_exactly_the_budget_passes_and_one_byte_over_fails(self):
        self.assertEqual(run(5 * MB).returncode, 0)
        self.assertEqual(run(5 * MB + 1).returncode, 1)

    def test_only_host_module_symbols_count(self):
        sys.path.insert(0, str(CHECK.parent))
        import settings_host_budget as b
        nm = "\n".join([
            "0000000000001000 0000000000000100 T sankasi_settings::host::loader::begin",
            "0000000000002000 0000000000000200 T sankasi_settings::host::failure::draw_failure",
            "0000000000003000 0000000000100000 T sankasi_settings::panels::draw_sound",
            "0000000000004000 0000000000000010 t core::fmt::write",
        ])
        self.assertEqual(b.host_size_from_nm(nm), 0x300)


class StrippedArtefact(unittest.TestCase):
    """BL1730: the check measures the size of a (stripped) file, not a sum of nm symbol sizes."""

    def fixture(self, size):
        import tempfile
        f = tempfile.NamedTemporaryFile(delete=False, suffix=".bin")
        f.write(b"\0" * size)
        f.close()
        self.addCleanup(lambda: Path(f.name).unlink())
        return f.name

    def run_file(self, size):
        return subprocess.run([sys.executable, str(CHECK), "--stripped-file", self.fixture(size)], text=True, capture_output=True)

    def test_a_four_mib_stripped_file_passes_and_a_six_mib_one_fails(self):
        ok = self.run_file(4 * MB)
        self.assertEqual(ok.returncode, 0, ok.stdout)
        self.assertIn(f"measured {4 * MB} bytes", ok.stdout)
        bad = self.run_file(6 * MB)
        self.assertEqual(bad.returncode, 1, bad.stdout)
        self.assertIn(f"measured {6 * MB} bytes", bad.stdout)

    def test_a_real_elf_is_stripped_before_it_is_measured(self):
        import shutil
        if not shutil.which("strip") or not shutil.which("cc"):
            self.skipTest("no strip/cc")
        import tempfile
        with tempfile.TemporaryDirectory() as d:
            src = Path(d) / "a.c"
            src.write_text("int main(void){return 0;}\n")
            exe = Path(d) / "a.out"
            subprocess.run(["cc", "-g", "-o", str(exe), str(src)], check=True)
            unstripped = exe.stat().st_size
            sys.path.insert(0, str(CHECK.parent))
            import settings_host_budget as b
            self.assertLess(b.strip_and_measure(str(exe)), unstripped)
            self.assertEqual(exe.stat().st_size, unstripped, "the original is left alone")


class BuiltHost(unittest.TestCase):
    """BL1799: the budget is measured on the real host-only binary: built, stripped, and sized as a file."""

    def setUp(self):
        import shutil
        if not shutil.which("cargo") or not shutil.which("strip"):
            self.skipTest("no cargo/strip here (CI has both)")

    def test_the_measured_size_is_the_stat_size_of_the_stripped_binary_and_a_lower_budget_fails(self):
        import os
        import re
        import shutil
        import tempfile
        r = subprocess.run([sys.executable, str(CHECK), "--build-host", "sankasi-settings-host"], text=True, capture_output=True, cwd=REPO)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        measured = int(re.search(r"measured (\d+) bytes", r.stdout).group(1))
        print("host-only stripped size:", measured, "bytes")
        # the same file, stripped here and stat'ed: the check measured exactly that
        built = Path(os.environ.get("CARGO_TARGET_DIR", REPO / "target")) / "release" / "sankasi-settings-host"
        with tempfile.TemporaryDirectory() as d:
            copy = Path(d) / "host"
            shutil.copy2(built, copy)
            subprocess.run(["strip", str(copy)], check=True)
            self.assertEqual(measured, copy.stat().st_size)
        low = subprocess.run([sys.executable, str(CHECK), "--stripped-file", str(built), "--budget-bytes", str(measured - 1)], text=True, capture_output=True)
        # (the unstripped file is larger than the stripped size, so it is over any budget below the stripped size too)
        self.assertEqual(low.returncode, 1, low.stdout)
        self.assertIn("FAIL", low.stdout)


if __name__ == "__main__":
    unittest.main()
