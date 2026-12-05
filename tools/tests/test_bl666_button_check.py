import importlib.util
import math
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location('button_check', Path(__file__).resolve().parents[1] / 'pc3/bl666-button-check.py')
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)

BUTTONS = [{'x': x, 'y': 40, 'w': 20, 'h': 20} for x in (20, 39, 58)]
REST = [(232, 180, 74), (90, 186, 168), (232, 100, 90)]
HOVER = [tuple(min(255, c + 20) for c in rgb) for rgb in REST]
INACTIVE = [tuple(round(c * .6) for c in rgb) for rgb in REST]


class RingImage:
    """Pixel fixture: coloured 12 px circles with a black hover glyph at centre."""
    def __init__(self, colours, scale=1, glyph=False):
        self.size = (round(120 * scale), round(100 * scale))
        self.colours, self.scale, self.glyph = colours, scale, glyph

    def getpixel(self, point):
        x, y = (p / self.scale for p in point)
        for button, colour in zip(BUTTONS, self.colours):
            dx, dy = x - button['x'] - 10, y - button['y'] - 10
            if math.hypot(dx, dy) <= 6:
                return (0, 0, 0) if self.glyph and math.hypot(dx, dy) < 2 else colour
        return (17, 24, 39)


class ButtonVerdicts(unittest.TestCase):
    def test_real_ring_samples_pass_at_integer_and_fractional_scales(self):
        for scale in (1, 1.25, 1.5, 2):
            with self.subTest(scale=scale):
                frames = [check.measure(RingImage(colours, scale, glyph), BUTTONS, 120)
                          for colours, glyph in ((REST, False), (HOVER, True), (INACTIVE, False))]
                self.assertEqual(frames[0], REST)
                self.assertEqual(len(check.verify(*frames)), 3)

    def test_identical_hover_never_passes(self):
        with self.assertRaisesRegex(ValueError, 'hover'):
            check.verify(REST, REST, INACTIVE)

    def test_identical_inactive_never_passes(self):
        with self.assertRaisesRegex(ValueError, 'inactive'):
            check.verify(REST, HOVER, REST)

    def test_each_button_requires_hover_and_muting(self):
        for index in range(3):
            hover, inactive = list(HOVER), list(INACTIVE)
            hover[index] = REST[index]
            with self.subTest(index=index, state='hover'), self.assertRaises(ValueError):
                check.verify(REST, hover, INACTIVE)
            inactive[index] = REST[index]
            with self.subTest(index=index, state='inactive'), self.assertRaises(ValueError):
                check.verify(REST, HOVER, inactive)

    def test_missing_or_blank_titlebar_never_passes(self):
        with self.assertRaises(ValueError):
            check.verify([(20, 20, 20)] * 3, [(50, 50, 50)] * 3, INACTIVE)
        for frame in ([], REST[:2]):
            with self.subTest(frame=frame), self.assertRaises(ValueError):
                check.verify(frame, HOVER, INACTIVE)

    def test_invisible_inactive_never_passes(self):
        with self.assertRaisesRegex(ValueError, 'disappeared'):
            check.verify(REST, HOVER, [(0, 0, 0)] * 3)

    def test_desaturation_counts_as_muted_even_at_same_luminance(self):
        grey = [tuple([round(check.luma(rgb))] * 3) for rgb in REST]
        self.assertEqual(len(check.verify(REST, HOVER, grey)), 3)

    def test_nonfinite_or_invalid_channels_fail(self):
        for value in (float('nan'), float('inf'), -1, 256):
            with self.subTest(value=value), self.assertRaises(ValueError):
                check.verify(REST, HOVER, [(value, 50, 50)] * 3)

    def test_out_of_bounds_is_not_clamped_to_a_plausible_pixel(self):
        for x in (-20, 125):
            buttons = [dict(button) for button in BUTTONS]
            buttons[0]['x'] = x
            with self.subTest(x=x), self.assertRaises(ValueError):
                check.measure(RingImage(REST), buttons, 120)

    def test_empty_rectangles_or_output_fail(self):
        for width in (0, -1):
            with self.subTest(width=width), self.assertRaises(ValueError):
                check.measure(RingImage(REST), BUTTONS, width)
        buttons = [dict(button) for button in BUTTONS]
        buttons[0]['w'] = 0
        with self.assertRaises(ValueError):
            check.measure(RingImage(REST), buttons, 120)


class LiveHarness(unittest.TestCase):
    def run_check(self, hover_colours):
        """Exercise live orchestration with all input/process boundaries replaced."""
        import contextlib
        import io
        import tempfile
        from types import SimpleNamespace
        from unittest.mock import Mock, patch
        state = {'focused': True, 'cursor': [0, 0], 'launches': 0}
        processes = []
        def popen(*args, **kwargs):
            state['launches'] += 1
            if state['launches'] == 2:
                state['focused'] = False
            process = Mock()
            process.poll.return_value = None
            processes.append(process)
            return process
        def run(args, **kwargs):
            if 'move' in args:
                i = args.index('move')
                state['cursor'] = [int(args[i + 1]) * 120 / 1920, int(args[i + 2]) * 100 / 1080]
        def desk():
            return {'output': {'w': 120, 'h': 100}, 'cursor': state['cursor'],
                    'windows': [{'id': 1, 'chrome': True, 'focused': state['focused'],
                                 'x': 20, 'y': 40, 'w': 80, 'h': 50, 'buttons': BUTTONS}]}
        def inspect():
            return {'windows': [{'id': 1, 'focused': state['focused']}]}
        def shot(name):
            colours = hover_colours if 'hover' in name else INACTIVE if 'inactive' in name else REST
            return RingImage(colours), name
        frames = SimpleNamespace(CLICK='fixture-click', shot=shot)
        with tempfile.TemporaryDirectory() as directory, contextlib.ExitStack() as stack:
            stack.enter_context(patch.dict('sys.modules', {'wn_frame_lib': frames}))
            stack.enter_context(patch.object(check.Path, 'home', return_value=Path(directory)))
            stack.enter_context(patch.object(check.Path, 'exists', return_value=True))
            stack.enter_context(patch.object(check, 'inspect', side_effect=inspect))
            stack.enter_context(patch.object(check, 'desk_report', side_effect=desk))
            stack.enter_context(patch.object(check, 'wait_new_window', side_effect=[1, 2]))
            stack.enter_context(patch.object(check.subprocess, 'Popen', side_effect=popen))
            stack.enter_context(patch.object(check.subprocess, 'run', side_effect=run))
            stack.enter_context(patch.object(check.time, 'sleep'))
            output = stack.enter_context(contextlib.redirect_stdout(io.StringIO()))
            result = check.main()
            for process in processes:
                process.terminate.assert_called_once()
                process.wait.assert_called_once_with(timeout=3)
            return result, output.getvalue()

    def test_complete_live_sequence_requires_measured_changes(self):
        result, output = self.run_check(HOVER)
        self.assertEqual(result, 0)
        self.assertIn('PASS BL666', output)

    def test_successful_input_commands_with_identical_pixels_fail(self):
        result, output = self.run_check(REST)
        self.assertEqual(result, 1)
        self.assertIn('FAIL BL666', output)
        self.assertNotIn('PASS BL666', output)

    def test_headless_request_exits_before_loading_input_lock(self):
        import subprocess
        script = Path(__file__).resolve().parents[1] / 'pc3/check-bl666-titlebar-button-states.sh'
        result = subprocess.run(['bash', str(script), '--headless'], capture_output=True, text=True, timeout=5)
        self.assertEqual(result.returncode, 2)
        self.assertIn('headless mode moved to WS1', result.stdout)
        self.assertNotIn('waiting for PC3', result.stdout + result.stderr)
