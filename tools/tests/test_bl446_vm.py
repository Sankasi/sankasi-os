"""BL446's QEMU verdict must require the exact disk review, not a generic label."""
import importlib.util
from pathlib import Path
import sys
import unittest

VM_TOOLS = Path(__file__).resolve().parents[1] / "vm"
sys.path.insert(0, str(VM_TOOLS))
spec = importlib.util.spec_from_file_location("bl446_vm_check", VM_TOOLS / "check_bl446.py")
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)
sys.path.pop(0)


class DiskReviewVerdict(unittest.TestCase):
    def setUp(self):
        self.disk = {"model": "BL446-Review", "size": 16 << 30,
                     "partitions": ["/dev/sda1", "/dev/sda2"]}
        self.target = "Target: /dev/sda  BL446-Review  16 GB"
        self.parts = "Existing partitions: /dev/sda1, /dev/sda2"

    def report(self, target=None, parts=None):
        return {"step": "ConfirmErase", "labels": [
            self.target if target is None else target,
            self.parts if parts is None else parts]}

    def test_exact_real_disk_review_is_accepted(self):
        check.validate_review(self.report(), self.disk)

    def test_model_size_and_device_are_each_required(self):
        for value in ["BL446-Review", "16 GB", "/dev/sda"]:
            with self.subTest(missing=value), self.assertRaises(RuntimeError):
                check.validate_review(self.report(target=self.target.replace(value, "")), self.disk)

    def test_each_existing_partition_path_is_required(self):
        for value in self.disk["partitions"]:
            with self.subTest(missing=value), self.assertRaises(RuntimeError):
                check.validate_review(self.report(parts=self.parts.replace(value, "")), self.disk)

    def test_partition_count_never_substitutes_for_real_paths(self):
        with self.assertRaises(RuntimeError):
            check.validate_review(self.report(parts="2 partitions will be erased"), self.disk)

    def test_similarly_named_partitions_and_disk_details_cannot_pass(self):
        for target in [self.target.replace("/dev/sda", "/dev/sdaa"),
                       self.target.replace("16 GB", "116 GB"),
                       self.target.replace("BL446-Review", "BL446-Review-Other")]:
            with self.subTest(target=target), self.assertRaises(RuntimeError):
                check.validate_review(self.report(target=target), self.disk)
        with self.assertRaises(RuntimeError):
            check.validate_review(self.report(parts="Existing partitions: /dev/sda10, /dev/sda20"), self.disk)

    def test_missing_painter_evidence_cannot_pass(self):
        with self.assertRaises(RuntimeError):
            check.validate_review({"step": "ConfirmErase"}, self.disk)


if __name__ == "__main__":
    unittest.main()
