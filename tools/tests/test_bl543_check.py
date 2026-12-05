"""Offline tests: never import a GUI, emit input, or connect to PC3."""
import importlib.util
import json
import os
import subprocess
import time
from pathlib import Path
import socket
import tempfile
import threading
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "pc3/check-bl543-gestures.py"
spec = importlib.util.spec_from_file_location("bl543_check", SCRIPT)
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)


class Measurements(unittest.TestCase):
    def test_only_actual_zoom_pixels_scroll_and_both_workspace_moves_pass(self):
        valid = [1.0, 1.5, 3600, 8100, 12.0, 0, 1, 0]
        check.validate(*valid)
        check.validate(1.0, 1.5, 3600, 8100, -12.0, 2, 1, 2)
        for index, value in [(1, 1.0), (1, float("nan")), (2, 0), (3, 3600), (4, 0),
                             (3, float("nan")), (6, 0), (7, 1)]:
            broken = valid.copy()
            broken[index] = value
            with self.subTest(index=index, value=value), self.assertRaises(ValueError):
                check.validate(*broken)

    def test_inspect_socket_is_read_only_and_consumes_the_complete_report(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "inspect.sock"
            received = []
            with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as server:
                server.bind(str(path))
                server.listen()
                def publish():
                    connection, _ = server.accept()
                    with connection:
                        connection.sendall(json.dumps({"windows": [{"title": "probe"}]}).encode())
                        connection.shutdown(socket.SHUT_WR)
                        received.append(connection.recv(1))
                worker = threading.Thread(target=publish)
                worker.start()
                self.assertEqual(check.report(path)["windows"][0]["title"], "probe")
                worker.join(timeout=2)
                self.assertFalse(worker.is_alive())
                self.assertEqual(received, [b""])

    def test_cleanup_restores_exact_config_even_when_other_cleanup_fails(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "desktop.json"
            original = b'{"allow_user_screencopy":false,"unrelated":[1,2]}\n'
            path.write_bytes(b'{"changed":true}')
            path.chmod(0o640)
            calls = []
            def failed_input_restore():
                calls.append("input")
                raise RuntimeError("inspect unavailable")
            def failed_workspace_restore():
                calls.append("workspace")
                raise RuntimeError("workspace unavailable")
            error = check.cleanup(path, original, failed_workspace_restore, failed_input_restore, None)
            self.assertEqual(path.read_bytes(), original)
            self.assertEqual(path.stat().st_mode & 0o777, 0o640)
            self.assertEqual(calls, ["input", "workspace"])
            self.assertIn("inspect unavailable", error)
            self.assertIn("workspace unavailable", error)

    def test_atomic_preconditions_preserve_unrelated_preferences_and_temp_files(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "desktop.json"
            foreign = path.with_suffix(".tmp")
            foreign.write_bytes(b"another writer")
            value = {"allow_user_screencopy": False, "other": [1, 2], "two_finger_scroll": False}
            path.write_text(json.dumps(value))
            value["two_finger_scroll"] = True
            check.atomic_json(path, value)
            self.assertEqual(json.loads(path.read_text())["other"], [1, 2])
            self.assertFalse(json.loads(path.read_text())["allow_user_screencopy"])
            self.assertEqual(foreign.read_bytes(), b"another writer")

    def test_zoom_crop_projects_logical_bounds_into_scaled_screenshot(self):
        from PIL import Image, ImageDraw
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "screen.png"
            image = Image.new("RGB", (400, 200), (10, 10, 10))
            ImageDraw.Draw(image).rectangle((200, 40, 219, 59), fill=(25, 76, 230))
            image.save(path)
            self.assertEqual(check.blue_pixels(path, {"x": 90, "y": 10, "w": 30, "h": 30}, (200, 100)), 400)
            self.assertEqual(check.blue_pixels(path, {"x": 0, "y": 0, "w": 30, "h": 30}, (200, 100)), 0)

    def test_shell_wrapper_releases_only_its_owned_lock_and_preserves_exit_status(self):
        wrapper = SCRIPT.with_suffix(".sh").read_text()
        for owns in [True, False]:
            for status in [0, 7]:
                with self.subTest(owns=owns, status=status), tempfile.TemporaryDirectory() as temporary:
                    root = Path(temporary)
                    (root / "check.sh").write_text(wrapper)
                    (root / "pc3-input-lock.sh").write_text(
                        'echo acquired >> "$EVENTS"\n_pc3_lock_parent=' + ('$$' if owns else '0') +
                        '\n_pc3_cleanup_lock() { echo released >> "$EVENTS"; }\n')
                    (root / "work-area.sh").write_text('export WORK_Y=56 WORK_H=1024 OUT_W=1920\n')
                    (root / "check-bl543-gestures.py").write_text(
                        'import os,sys\nwith open(os.environ["EVENTS"],"a") as f: f.write("child\\n")\n'
                        + 'sys.exit(' + str(status) + ')\n')
                    output = subprocess.run(["bash", str(root / "check.sh")],
                        env={**os.environ, "EVENTS": str(root / "events")},
                        capture_output=True, text=True, timeout=5)
                    self.assertEqual(output.returncode, status, output.stderr)
                    expected = ["acquired", "child"] + (["released"] if owns else [])
                    self.assertEqual((root / "events").read_text().splitlines(), expected)

    def test_shell_exit_waits_for_child_restoration_before_releasing_the_lock(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "check.sh").write_text(SCRIPT.with_suffix(".sh").read_text())
            (root / "pc3-input-lock.sh").write_text(
                'echo acquired >> "$EVENTS"\n_pc3_lock_parent=$$\n'
                '_pc3_cleanup_lock() { echo released >> "$EVENTS"; }\n')
            (root / "work-area.sh").write_text('export WORK_Y=56 WORK_H=1024 OUT_W=1920\n')
            (root / "check-bl543-gestures.py").write_text(
                'import os,signal,sys,time\n'
                'def record(value):\n'
                '    with open(os.environ["EVENTS"],"a") as f: f.write(value+"\\n")\n'
                'def cleanup(number,frame):\n'
                '    record("child-cleanup")\n'
                '    sys.exit(0)\n'
                'signal.signal(signal.SIGTERM,cleanup)\n'
                'record("child")\n'
                'while True: time.sleep(0.1)\n')
            process = subprocess.Popen(["bash", str(root / "check.sh")],
                env={**os.environ, "EVENTS": str(root / "events")},
                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            try:
                deadline = time.monotonic() + 3
                while time.monotonic() < deadline:
                    if (root / "events").exists() and "child" in (root / "events").read_text():
                        break
                    time.sleep(0.02)
                else:
                    self.fail("stub child never became ready")
                process.terminate()
                _, errors = process.communicate(timeout=5)
                self.assertEqual(process.returncode, 143, errors)
                self.assertEqual((root / "events").read_text().splitlines(),
                                 ["acquired", "child", "child-cleanup", "released"])
            finally:
                if process.poll() is None:
                    process.terminate()
                    process.communicate(timeout=5)
                if process.stdout is not None:
                    process.stdout.close()
                if process.stderr is not None:
                    process.stderr.close()


if __name__ == "__main__":
    unittest.main()
