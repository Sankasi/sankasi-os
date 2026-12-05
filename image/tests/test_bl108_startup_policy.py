"""Package round-trip, offline policy safety and strict QEMU verdict regressions."""
import importlib.util
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

REPO = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("bl108", REPO / "tools/vm/check_bl108_startup.py")
vm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(vm)


class StartupPolicyTests(unittest.TestCase):
    def test_real_deb_round_trip_masks_only_the_measured_optional_unit(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / "package root"
            units = root / "etc/systemd/system"
            units.mkdir(parents=True)
            preserved = ["udisks2.service", "colord.service", "speech-dispatcher.service",
                         "NetworkManager.service", "NetworkManager-wait-online.service", "e2scrub_reap.service",
                         "ModemManager.service", "cups-browsed.service"]
            for name in preserved:
                (units / name).write_text("[Service]\nExecStart=/bin/true\n")
            for _ in range(2):
                subprocess.run(["sh", str(REPO / "image/install-startup-policy.sh"), str(root)], check=True)
            (root / "DEBIAN").mkdir()
            (root / "DEBIAN/control").write_text(
                "Package: sankasi-bl108-test\nVersion: 1\nArchitecture: all\nMaintainer: Test <test@example.invalid>\nDescription: actual startup policy package fixture\n")
            deb, extracted = Path(temp) / "sankasi-desktop_1_amd64.deb", Path(temp) / "extracted"
            subprocess.run(["dpkg-deb", "--build", str(root), str(deb)], check=True, stdout=subprocess.DEVNULL)
            subprocess.run(["dpkg-deb", "--extract", str(deb), str(extracted)], check=True)
            # Retain and execute the original package mask audit as well.
            subprocess.run(["bash", str(REPO / "image/tests/test-bl108-slow-units-masked.sh")],
                           env={**os.environ, "SANKASI_RELEASE_DIR": temp}, check=True, stdout=subprocess.DEVNULL)
            result = extracted / "etc/systemd/system"
            self.assertEqual(os.readlink(result / "systemd-binfmt.service"), "/dev/null")
            for name in preserved:
                self.assertFalse((result / name).is_symlink(), name)
                self.assertEqual((result / name).read_bytes(), (units / name).read_bytes())

    def test_rejects_host_root_and_relative_or_missing_roots(self):
        for root in ["/", "/tmp/..", "relative", "/nonexistent-bl108-image-root"]:
            with self.subTest(root=root):
                result = subprocess.run(["sh", str(REPO / "image/install-startup-policy.sh"), root], capture_output=True)
                self.assertNotEqual(result.returncode, 0)

    def test_all_image_entry_points_install_the_policy(self):
        for name, root in [("build-deb.sh", "$STG"), ("build-unified-deb.sh", "$STG"),
                           ("build-live.sh", "${BUILD_DIR}/rootfs")]:
            source = (REPO / "image" / name).read_text()
            self.assertIn(f'sh "$IMAGE_DIR/install-startup-policy.sh" "{root}"', source)


def report(variant="optimized", login=1000, frame=1200):
    state = "masked inactive" if variant == "optimized" else "loaded active"
    blame = "" if variant == "optimized" else "962ms systemd-binfmt.service\n"
    return (f"BL108_LOGIN_MS={login}\nSC4 first_frame_boottime_ms={frame} launch_to_first_frame_ms=120\n"
            "BL108_ANALYZE_BEGIN\nStartup finished in 2s (kernel) + 1s (userspace) = 3s\n"
            + blame + "BL108_ANALYZE_END\nBL108_UNIT systemd-binfmt.service " + state + "\n"
            + "".join(f"BL108_UNIT {unit} loaded active\n" for unit in
                      ["NetworkManager.service", "dbus.service", "systemd-logind.service", "greetd.service"])
            + "PASS BL66 boot-to-desktop 3s\nBL108_BL66_END\nBL108_REPORT_COMPLETE\n")


class QemuVerdictTests(unittest.TestCase):
    def test_accepts_distinct_real_clock_and_unit_evidence(self):
        for variant in ["baseline", "optimized"]:
            self.assertEqual(vm.judge(report(variant), variant)["login_to_desktop_ms"], 200)

    def test_rejects_early_ready_marker_without_an_actual_present(self):
        self.assertRaises(AssertionError, vm.judge, "SANKASI_BOOT: compositor ready", "optimized")

    def test_rejects_stale_or_over_budget_timestamps(self):
        for login, frame in [(2000, 1000), (1, 10001), (0, 1000), (1000, 10000)]:
            with self.subTest(login=login, frame=frame):
                self.assertRaises(AssertionError, vm.judge, report(login=login, frame=frame), "optimized")

    def test_rejects_missing_mask_or_essential_service(self):
        for text in [report("baseline"), report().replace("dbus.service loaded active", "dbus.service loaded failed"),
                     report().replace("Startup finished in", "not measured"),
                     report().replace("PASS BL66 ", "FAIL BL66 "),
                     report().replace("BL108_REPORT_COMPLETE", "")]:
            self.assertRaises(AssertionError, vm.judge, text, "optimized")

    def test_rejects_optimized_state_with_measured_work_still_present(self):
        self.assertRaises(AssertionError, vm.judge,
                          report().replace("BL108_ANALYZE_END", "20ms systemd-binfmt.service\nBL108_ANALYZE_END"), "optimized")


if __name__ == "__main__":
    unittest.main()
