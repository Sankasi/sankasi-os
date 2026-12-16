import importlib.util
import os
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("display_check", Path(__file__).resolve().parents[1] / "pc3/bl665-display-check.py")
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)


class DisplayCheckEntrypoints(unittest.TestCase):
    def test_ca3_entrypoint_uses_current_output_observer_and_one_input_lock(self):
        import os
        import shutil
        import subprocess
        import tempfile
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            script_dir = root / "checks"
            script_dir.mkdir()
            source = Path(__file__).resolve().parents[1] / "pc3"
            shutil.copyfile(source / "check-bl665-settings-display-pane.sh", script_dir / "check-bl665-settings-display-pane.sh")
            shutil.copyfile(source / "check-ca3-display.sh", script_dir / "check-ca3-display.sh")
            # The legacy entrypoint sources this helper relative to itself.
            # Keep its input/process paths inert even when testing the old script.
            (script_dir / "ca3-pane-lib.sh").write_text('ensure_settings_focused() { return 1; }\n')
            (script_dir / "pc3-input-lock.sh").write_text('printf "lock\\n" >> "$CHECK_TRACE"\n')
            (script_dir / "work-area.sh").write_text('export OUT_W=2560\n')
            binary_dir = root / "bin"
            binary_dir.mkdir()
            python = binary_dir / "python3"
            python.write_text('#!/bin/bash\nprintf "%s\\n" "$SANKASI_DISPLAY_CHECK_ROW" "$1" >> "$CHECK_TRACE"\n')
            python.chmod(0o755)
            trace = root / "trace"
            env = dict(os.environ, SCRIPT_DIR=str(script_dir), CHECK_TRACE=str(trace),
                       HOME=str(root), PATH=f"{binary_dir}:{os.environ['PATH']}")
            result = subprocess.run(["bash", str(script_dir / "check-ca3-display.sh")], env=env,
                                    text=True, capture_output=True, timeout=10)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertEqual(trace.read_text().splitlines(),
                             ["lock", "CA3-Display", str(script_dir / "bl665-display-check.py")])

    def test_observer_reports_ca3_verdict_for_actual_dynamic_values_and_blank_pane(self):
        import contextlib
        import io
        import os
        import tempfile
        from unittest import mock

        from PIL import Image
        output = {"name": "DP-7", "physical_w": 2560, "physical_h": 1440,
                  "refresh_hz": 144, "scale": 1.25, "active": True}
        window = {"id": 17, "app_id": "sankasi-settings", "focused": True,
                  "bounds": {"x": 0, "y": 0, "w": 2560, "h": 1440}}
        for text, status in [("Monitor Arrangement Resolution 2560 × 1440 Refresh Rate 144 Hz Scale 125% Night Light", 0), ("", 1)]:
            with self.subTest(text=text), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                state = root / "config/sankasi/desktop.json"
                state.parent.mkdir(parents=True)
                original = b'{"settings_last_panel":3,"future_key":"keep"}'
                state.write_bytes(original)
                window_state = root / "config/sankasi/settings-state.json"
                window_state.parent.mkdir(parents=True)
                original_window = b'{"active_panel":3,"window_width":1234,"window_height":777}'
                window_state.write_bytes(original_window)
                image = Image.new("RGB", (128, 72), (15, 17, 20))
                shot = root / "screenshot.png"
                image.save(shot)
                before = {"windows": [], "outputs": [output]}
                mapped = {"windows": [window], "outputs": [output], "output": {"logical_w": 2560}}
                process = mock.Mock()
                process.poll.return_value = None
                def start(*args, **kwargs):
                    state.write_bytes(b'{"settings_last_panel":0}')
                    window_state.write_bytes(b'{"active_panel":0}')
                    return process
                stdout = io.StringIO()
                tsv = "level\tleft\ttop\twidth\theight\ttext\n" + "\n".join(
                    "5\t0\t0\t1\t1\t" + word for word in text.split())
                with mock.patch.dict(os.environ, {"HOME": directory, "XDG_CONFIG_HOME": str(root / "config"),
                                                  "OUT_W": "2560", "SANKASI_DISPLAY_CHECK_ROW": "CA3-Display"}), \
                     mock.patch.object(check, "ROW", "CA3-Display"), \
                     mock.patch.object(check, "inspect_report", side_effect=[before, mapped] + [mapped] * 6), \
                     mock.patch.object(check, "screenshot", return_value=(shot, image)), \
                     mock.patch.object(check.shutil, "which", side_effect=lambda name: "/fixture/" + name), \
                     mock.patch.object(check.subprocess, "Popen", side_effect=start) as launch, \
                     mock.patch.object(check.subprocess, "run") as input_calls, \
                     mock.patch.object(check.subprocess, "check_output", return_value=tsv), \
                     mock.patch.object(check, "scale_indicator", return_value={"percent": 125, "samples": []}), \
                     mock.patch.object(check, "selected_scale_from_pixels", return_value=125) as selection, \
                     contextlib.redirect_stdout(stdout):
                    self.assertEqual(check.main(), status)
                self.assertTrue(stdout.getvalue().startswith(("PASS" if status == 0 else "FAIL") + " CA3-Display "), stdout.getvalue())
                self.assertEqual(launch.call_args.kwargs["env"]["SANKASI_SETTINGS_PANEL"], "Display")
                process.terminate.assert_called_once()
                self.assertEqual(selection.call_count, 1 if status == 0 else 6)
                # Compile only the pure resolver: importing the driver would drive uinput.
                import ast
                import types
                tree = ast.parse((Path(__file__).resolve().parents[1] / "pc3/sk-press").read_text())
                aliases = next(node for node in tree.body if isinstance(node, ast.Assign)
                               and any(isinstance(target, ast.Name) and target.id == "ALIAS" for target in node.targets))
                resolver = next(node for node in tree.body if isinstance(node, ast.FunctionDef) and node.name == "code")
                parser = next(node for node in tree.body if isinstance(node, ast.FunctionDef) and node.name == "parse_args")
                namespace = {"ALIAS": ast.literal_eval(aliases.value), "e": types.SimpleNamespace(KEY_PAGEDOWN=109),
                             "os": types.SimpleNamespace(environ={"SK_HOLD": "4", "SK_SETTLE": "3"})}
                exec(compile(ast.Module(body=[resolver, parser], type_ignores=[]), "isolated-sk-press-resolver", "exec"), namespace)
                self.assertEqual(input_calls.call_count, 0 if status == 0 else 5)
                for command in input_calls.call_args_list:
                    self.assertEqual(command.args[0][0], "/usr/local/bin/sk-press")
                    chords, _, hold, _ = namespace["parse_args"](command.args[0])
                    self.assertEqual(len(chords), 1)
                    self.assertEqual(namespace["code"](chords[0]), 109,
                                     "the pane-scroll command must resolve to the application's PageDown key")
                    self.assertGreater(hold, 0)
                    self.assertLessEqual(hold, .05, "one page step must not hold the key long enough to repeat")
                self.assertEqual(state.read_bytes(), original)
                self.assertEqual(window_state.read_bytes(), original_window)
                evidence = list((root / ".local/state/sankasi/evidence").iterdir())
                self.assertEqual(len(evidence), 1)
                self.assertTrue((evidence[0] / ("result.json" if status == 0 else "failure.txt")).is_file())


class DisplayScalePixels(unittest.TestCase):
    def fixture(self, theme):
        from PIL import Image
        root = Path(__file__).parent / "fixtures/bl665-scale"
        with Image.open(root / f"{theme}.png") as source:
            image = source.convert("RGB")
        return image, check.ocr_words((root / f"{theme}.tsv").read_text())

    def test_native_renderer_highlight_wins_over_other_monitor_row(self):
        for theme in ("dark", "light"):
            with self.subTest(theme=theme):
                image, words = self.fixture(theme)
                self.assertEqual(check.selected_scale_from_pixels(image, words), 150)
                self.assertEqual(check.scale_indicator(image, words)["percent"], 150)

    def test_wrong_reported_scale_fails_even_when_all_four_labels_are_visible(self):
        text = "Monitor Arrangement Resolution 1920 × 1080 Refresh Rate 60 Hz Scale 100% 125% 150% 200% Night Light"
        output = {"name": "HDMI-2", "physical_w": 1920, "physical_h": 1080,
                  "refresh_hz": 60, "scale": 1.5, "active": True}
        for theme in ("dark", "light"):
            image, words = self.fixture(theme)
            selected = check.selected_scale_from_pixels(image, words)
            self.assertEqual(check.verify_text({"outputs": [output]}, text, selected), "HDMI-2")
            with self.assertRaises(ValueError):
                check.verify_text({"outputs": [dict(output, scale=1.25)]}, text, selected)

    def test_blank_first_row_never_borrows_other_monitors_highlight(self):
        from PIL import ImageDraw
        for theme in ("dark", "light"):
            image, words = self.fixture(theme)
            ImageDraw.Draw(image).rectangle((495, 0, image.width, 58), fill=image.getpixel((550, 20)))
            with self.assertRaises(ValueError):
                check.selected_scale_from_pixels(image, words)

    def test_absent_first_row_ocr_never_uses_the_other_monitors_choices(self):
        import re

        from PIL import ImageDraw
        for theme in ("dark", "light"):
            image, words = self.fixture(theme)
            ImageDraw.Draw(image).rectangle((495, 0, image.width, 58), fill=image.getpixel((550, 20)))
            words = [word for word in words if not (word["top"] < 58 * 3 and re.fullmatch(r"[0-9]+%", word["text"]))]
            with self.assertRaises(ValueError):
                check.selected_scale_from_pixels(image, words)

    def test_two_highlighted_choices_are_ambiguous(self):
        from PIL import ImageDraw
        for theme in ("dark", "light"):
            image, words = self.fixture(theme)
            target = next(w for w in words if w["text"] == "125%")
            x, y, w, h = (target[key] / 3 for key in ("left", "top", "width", "height"))
            ImageDraw.Draw(image).rectangle((round(x-h), round(y-h), round(x+w+h), round(y+2*h)),
                                           fill=image.getpixel((770, 21)))
            with self.assertRaises(ValueError):
                check.selected_scale_from_pixels(image, words)

    def test_native_ocr_can_split_percent_glyph_from_its_digits(self):
        for theme in ("dark", "light"):
            image, words = self.fixture(theme)
            split = []
            for word in words:
                if word["text"].endswith("%"):
                    width = word["width"]
                    split.extend([dict(word, text=word["text"][:-1], width=width * .75),
                                  dict(word, text="%", left=word["left"] + width * .75, width=width * .25)])
                else:
                    split.append(word)
            self.assertEqual(check.selected_scale_from_pixels(image, split), 150)

    def test_ocr_geometry_is_required_and_must_fit_the_crop(self):
        with self.assertRaises(ValueError):
            check.ocr_words("plain text without word boxes")
        image, words = self.fixture("dark")
        words[0]["left"] = -10000
        with self.assertRaises(ValueError):
            check.selected_scale_from_pixels(image, words)


class DisplayPixels(unittest.TestCase):
    def setUp(self):
        self.report = {"outputs": [{"name": "DP-7", "physical_w": 2560, "physical_h": 1440,
                                   "refresh_hz": 144, "scale": 1.25, "active": True}]}
        self.text = "Monitor Arrangement\nResolution\nRefresh Rate\n2560 × 1440\n144 Hz\nScale\n125%\nNight Light"

    def test_actual_dynamic_mode_and_labels(self):
        self.assertEqual(check.verify_text(self.report, self.text), "DP-7")

    def test_ascii_multiplication_and_spacing(self):
        self.assertEqual(check.verify_text(self.report, self.text.replace(" × ", "x")), "DP-7")

    def test_blank_or_other_pane_never_passes(self):
        for text in ("", "About Settings Sankasi OS", "Monitor Arrangement"):
            with self.subTest(text=text), self.assertRaises(ValueError):
                check.verify_text(self.report, text)

    def test_stale_resolution_never_passes(self):
        with self.assertRaises(ValueError):
            check.verify_text(self.report, self.text.replace("2560 × 1440", "1280 × 720"))

    def test_wrong_refresh_or_scale_never_passes(self):
        for text in (self.text.replace("144 Hz", "60 Hz"), self.text.replace("125%", "100%")):
            with self.subTest(text=text), self.assertRaises(ValueError):
                check.verify_text(self.report, text)

    def test_night_light_is_required(self):
        with self.assertRaises(ValueError):
            check.verify_text(self.report, self.text.replace("Night Light", ""))

    def test_inactive_or_absent_outputs_never_pass(self):
        self.report["outputs"][0]["active"] = False
        for report in (self.report, {"outputs": []}):
            with self.subTest(report=report), self.assertRaises(ValueError):
                check.verify_text(report, self.text)

    def test_mixed_values_from_two_outputs_never_pass(self):
        self.report["outputs"].append({"name": "HDMI-2", "physical_w": 1920, "physical_h": 1080,
                                       "refresh_hz": 60, "scale": 1, "active": True})
        with self.assertRaises(ValueError):
            check.verify_text(self.report, self.text.replace("144 Hz", "60 Hz").replace("125%", "100%"))

    def test_refresh_label_is_required_even_when_a_rate_is_elsewhere(self):
        with self.assertRaises(ValueError):
            check.verify_text(self.report, self.text.replace("Refresh Rate", ""))

    def test_legacy_ca3_entry_preserves_measured_verdict_status_and_one_lock(self):
        import os
        import subprocess
        import tempfile
        legacy = Path(__file__).resolve().parents[1] / "pc3/check-ca3-display.sh"
        for status, verdict in [(0, "PASS"), (1, "FAIL")]:
            with self.subTest(status=status), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                (root / "check-ca3-display.sh").write_text(legacy.read_text())
                (root / "pc3-input-lock.sh").write_text('echo lock >> "$TRACE"\n')
                # A local stub verifies delegation and exit status, never the test machine.
                (root / "check-bl665-settings-display-pane.sh").write_text(
                    '#!/bin/bash\nset -euo pipefail\n'
                    '. "$(dirname "$0")/pc3-input-lock.sh"\n'
                    f'echo "{verdict} $SANKASI_DISPLAY_CHECK_ROW measured-evidence"\nexit {status}\n')
                output = subprocess.run(["bash", str(root / "check-ca3-display.sh")],
                    env={**os.environ, "TRACE": str(root / "trace")},
                    capture_output=True, text=True, timeout=5)
                self.assertEqual(output.returncode, status, output.stderr)
                self.assertEqual(output.stdout.strip(), f"{verdict} CA3-Display measured-evidence")
                self.assertEqual((root / "trace").read_text().splitlines(), ["lock"])

    def test_shell_wrapper_releases_only_its_owned_lock_and_preserves_exit_status(self):
        wrapper = (Path(__file__).resolve().parents[1] / "pc3/check-bl665-settings-display-pane.sh").read_text()
        for owns in [True, False]:
            for status in [0, 7]:
                with self.subTest(owns=owns, status=status), tempfile.TemporaryDirectory() as temporary:
                    root = Path(temporary)
                    (root / "check.sh").write_text(wrapper)
                    (root / "pc3-input-lock.sh").write_text(
                        'echo acquired >> "$EVENTS"\n_pc3_lock_parent=' + ('$$' if owns else '0') +
                        '\n_pc3_cleanup_lock() { echo released >> "$EVENTS"; }\n')
                    (root / "work-area.sh").write_text('export WORK_Y=56 WORK_H=1024 OUT_W=1920\n')
                    (root / "bl665-display-check.py").write_text(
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
            (root / "check.sh").write_text((Path(__file__).resolve().parents[1] / "pc3/check-bl665-settings-display-pane.sh").read_text())
            (root / "pc3-input-lock.sh").write_text(
                'echo acquired >> "$EVENTS"\n_pc3_lock_parent=$$\n'
                '_pc3_cleanup_lock() { echo released >> "$EVENTS"; }\n')
            (root / "work-area.sh").write_text('export WORK_Y=56 WORK_H=1024 OUT_W=1920\n')
            (root / "bl665-display-check.py").write_text(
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
    def test_short_window_must_observe_lower_rows_after_scrolling(self):
        calls, advances = [], []
        def capture(page):
            calls.append(page)
            return self.report, self.text.replace("Night Light", "") if page == 0 else "Night Light"
        report, text, output = check.collect_display_text(capture, lambda: advances.append(True))
        self.assertEqual(output, "DP-7")
        self.assertEqual(report, self.report)
        self.assertIn("Night Light", text)
        self.assertEqual(calls, [0, 1])
        self.assertEqual(len(advances), 1)

    def test_complete_pane_needs_no_window_toggle_or_scroll(self):
        def advance():
            self.fail("a complete observed pane must not need input")
        self.assertEqual(check.collect_display_text(lambda page: (self.report, self.text), advance)[2], "DP-7")

    def test_sending_scroll_commands_never_proves_a_blank_pane(self):
        advances = []
        with self.assertRaises(ValueError):
            check.collect_display_text(lambda page: (self.report, ""), lambda: advances.append(True), max_pages=3)
        self.assertEqual(len(advances), 2)

    def test_topology_change_never_combines_stale_pixels_with_new_values(self):
        changed = {"outputs": [dict(self.report["outputs"][0], scale=2)]}
        def capture(page):
            return (self.report, self.text.replace("Night Light", "")) if page == 0 else (changed, self.text.replace("125%", "200%"))
        with self.assertRaisesRegex(RuntimeError, "topology changed"):
            check.collect_display_text(capture, lambda: None)

    def test_legacy_ca3_entrypoint_delegates_with_its_row_name(self):
        # Run a copied entrypoint against an owned dummy helper, never the test machine.
        original = Path(__file__).resolve().parents[1] / "pc3/check-ca3-display.sh"
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            entrypoint = directory / original.name
            entrypoint.write_text(original.read_text())
            (directory / "check-bl665-settings-display-pane.sh").write_text(
                '#!/usr/bin/env bash\nprintf "observed-helper:%s\\n" "$SANKASI_DISPLAY_CHECK_ROW"\n')
            result = subprocess.run(["bash", str(entrypoint)], text=True, capture_output=True, timeout=3)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout.strip(), "observed-helper:CA3-Display")

    def scale_pixels(self, selected=125, light=False, custom=False, caption=False):
        from PIL import Image, ImageDraw
        background, thumb = ((225, 226, 230), (180, 190, 205)) if light else ((30, 34, 40), (65, 76, 90))
        image = Image.new('RGB', (650, 90), background)
        choices = [100, 125, 150, 175, 200] if custom else [100, 125, 150, 200]
        words = [{'text': 'Scale', 'left': 10, 'top': 30, 'width': 35, 'height': 12}]
        if caption:
            words.append({'text': 'HDMI-2', 'left': 55, 'top': 30, 'width': 50, 'height': 12})
        for index, percent in enumerate(choices):
            x = 180 + index * 80
            if percent == selected:
                ImageDraw.Draw(image).rectangle((x-15, 22, x+64, 51), fill=thumb)
            words.append({'text': f'{percent}%', 'left': x, 'top': 30, 'width': 32, 'height': 12})
        return image, words

    def test_scale_thumb_pixels_work_in_both_themes_and_custom_scale(self):
        for light in (False, True):
            for percent in (125, 175):
                image, words = self.scale_pixels(percent, light, custom=percent == 175)
                observation = check.scale_indicator(image, words, factor=1)
                self.assertEqual(observation['percent'], percent)
                report = {'outputs': [dict(self.report['outputs'][0], scale=percent/100)]}
                check.verify_scale_choice(report, 'DP-7', [observation])

    def test_inactive_correct_label_cannot_hide_wrong_selected_scale(self):
        image, words = self.scale_pixels(100)
        observation = check.scale_indicator(image, words, factor=1)
        self.assertEqual(observation['percent'], 100)
        with self.assertRaisesRegex(ValueError, 'live output is 125'):
            check.verify_scale_choice(self.report, 'DP-7', [observation])

    def test_invisible_thumb_never_passes(self):
        image, words = self.scale_pixels(None)
        with self.assertRaisesRegex(ValueError, 'not uniquely visible'):
            check.scale_indicator(image, words, factor=1)
        with self.assertRaisesRegex(ValueError, 'was not observed'):
            check.verify_scale_choice(self.report, 'DP-7', [])

    def test_other_monitors_named_row_is_not_selected_monitor_evidence(self):
        image, words = self.scale_pixels(125, caption=True)
        self.assertIsNone(check.scale_indicator(image, words, factor=1))

    def test_ocr_upscale_coordinates_sample_original_pixels(self):
        image, words = self.scale_pixels(150)
        for word in words:
            for key in ('left', 'top', 'width', 'height'):
                word[key] *= 3
        self.assertEqual(check.scale_indicator(image, words)['percent'], 150)
