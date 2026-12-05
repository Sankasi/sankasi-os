#!/usr/bin/env python3
"""Real subprocess checks of the CI colour gate on isolated source trees."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

REPO = Path(__file__).resolve().parents[1]
GATE = REPO / "tools/ci/check-bl663-no-warm-hex.sh"
LEGACY = REPO / "tools/ci/check-banned-hex.sh"
KNOWN = 'let c = "#F05A38";\n'


class ColourGateTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="bl663 fixture ")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        for directory in ("apps/x/src", "shell", "compositor/src", "crates", "tools/ci"):
            (self.root / directory).mkdir(parents=True)
        self.source = self.root / "apps/x/src/a.rs"
        self.source.write_text(KNOWN)
        self.counts = self.root / "tools/banned-colours-baseline.txt"
        self.contexts = self.root / "tools/ci/bl663-warm-hex-baseline.txt"
        self.env = dict(os.environ, ROOT=str(self.root), BASELINE=str(self.counts), CI_BASELINE=str(self.contexts))
        self.check(True, "--update-baseline")

    def check(self, success, *arguments, entry=GATE):
        result = subprocess.run(["bash", str(entry), *arguments], env=self.env, text=True, capture_output=True)
        self.assertEqual(result.returncode == 0, success, result.stdout + result.stderr)
        return result.stdout + result.stderr

    def test_unchanged_exception_can_move_without_rewriting_baselines(self):
        before = (self.counts.read_bytes(), self.contexts.read_bytes())
        self.source.write_text("\n\n// documentation changed\n" + KNOWN)
        self.check(True)
        self.assertEqual((self.counts.read_bytes(), self.contexts.read_bytes()), before)

    def test_same_line_addition_is_rejected(self):
        self.source.write_text(KNOWN.rstrip() + ' let d = "#121110";\n')
        self.check(False)

    def test_replacing_exception_with_new_context_does_not_transfer_allowance(self):
        self.source.write_text('let replacement = "#F05A38";\n')
        self.assertIn("new banned warm hex code contexts", self.check(False))

    def test_duplicate_context_cannot_spend_another_removed_exception(self):
        self.source.write_text(KNOWN + 'let d = "#1A1918";\n')
        self.check(True, "--update-baseline")
        self.source.write_text(KNOWN + KNOWN)
        self.assertIn("new banned warm hex code contexts", self.check(False))

    def test_new_file_is_rejected(self):
        (self.source.parent / "new.rs").write_text('let c = "#3C231D";\n')
        self.check(False)

    def test_packed_hex_is_rejected_in_ci(self):
        (self.source.parent / "packed.rs").write_text('let c = 0xfff05a38;\n')
        self.check(False)

    def test_test_directory_cannot_bypass_occurrence_gate(self):
        path = self.root / "apps/x/tests/new.rs"
        path.parent.mkdir()
        path.write_text('let c = "#121110";\n')
        self.check(False)

    def test_documentation_mentions_do_not_become_runtime_exceptions(self):
        self.source.write_text('// #121110 and #1A1918 are banned\n' + KNOWN)
        self.check(True)

    def test_removed_violation_passes(self):
        self.source.write_text('let c = theme.token("accent");\n')
        self.check(True)

    def test_unreadable_source_encoding_fails_closed(self):
        self.source.write_bytes(b"\xff")
        self.assertIn("could not read source/baseline", self.check(False))

    def test_missing_context_baseline_fails_closed(self):
        self.contexts.unlink()
        self.check(False)

    def test_space_in_source_filename_is_scanned(self):
        (self.source.parent / "with space.rs").write_text('let c = "#1a1918";\n')
        self.check(False)

    def test_legacy_ci_entrypoint_enforces_the_same_gate(self):
        self.check(True, entry=LEGACY)
        self.source.write_text(KNOWN + 'let c = "#121110";\n')
        self.check(False, entry=LEGACY)


if __name__ == "__main__":
    unittest.main()
