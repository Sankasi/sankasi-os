import copy
import importlib.util
import json
import socket
import tempfile
import threading
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location('workspaces_check', Path(__file__).parents[1] / 'pc3/workspaces-check.py')
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)


def report(active=0, moved=0):
    return {'active_workspace': active, 'workspaces': [{'index': i, 'active': i == active} for i in range(9)],
            'windows': [{'id': 41, 'focused': True, 'workspace': moved}, {'id': 42, 'workspace': 0}]}


class WorkspaceObservations(unittest.TestCase):
    def test_actual_focused_window_move_to_each_of_nine_workspaces(self):
        for target in range(9):
            check.verify_move(report(), report(moved=target), 41, target)

    def test_a_switch_alone_does_not_prove_a_move(self):
        with self.assertRaises(ValueError):
            check.verify_move(report(), report(active=1), 41, 1)

    def test_unmoved_or_wrong_window_never_passes(self):
        for after in [report(), report(moved=2)]:
            with self.assertRaises(ValueError):
                check.verify_move(report(), after, 41, 1)
        after = report(moved=1)
        after['windows'][1]['workspace'] = 1
        with self.assertRaises(ValueError):
            check.verify_move(report(), after, 41, 1)

    def test_unfocused_window_cannot_be_a_valid_precondition(self):
        before = report()
        before['windows'][0]['focused'] = False
        with self.assertRaises(ValueError):
            check.verify_move(before, report(moved=1), 41, 1)

    def test_missing_multiple_or_inconsistent_active_workspace_fails(self):
        for value in [{}, dict(report(), active_workspace=2), dict(report(), workspaces=[])]:
            with self.assertRaises(ValueError):
                check.active(value)
        value = report()
        value['workspaces'][1]['active'] = True
        with self.assertRaises(ValueError):
            check.active(value)

    def test_poll_does_not_pass_on_a_command_without_state_change(self):
        with self.assertRaises(RuntimeError):
            check.poll(report, lambda r: check.active(r) == 8, 'no switch observed', timeout=.02)

    def test_inspect_socket_is_read_only_and_handles_quoted_titles(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'sankasi').mkdir()
            listener = socket.socket(socket.AF_UNIX)
            listener.bind(str(root / 'sankasi/compositor.sock'))
            listener.listen(1)
            received = []
            expected = report()
            expected['windows'][0]['title'] = "quoted ' triple ''' and newline\n"
            def publish():
                stream, _ = listener.accept()
                with stream:
                    stream.settimeout(.03)
                    try:
                        received.append(stream.recv(1))
                    except TimeoutError:
                        received.append(b'')
                    stream.sendall(json.dumps(expected).encode())
                listener.close()
            worker = threading.Thread(target=publish)
            worker.start()
            self.assertEqual(check.inspect_report(root), expected)
            worker.join()
            self.assertEqual(received, [b''])


class KeyboardSyntax(unittest.TestCase):
    def test_all_live_chords_are_accepted_by_the_real_key_driver(self):
        path = Path(__file__).parents[1] / 'sk-press.py'
        spec = importlib.util.spec_from_file_location('key_driver', path)
        driver = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(driver)
        self.assertEqual(driver.parse_chord(check.NEW_WORKSPACE_KEY), [125, 29, 13])
        for digit in range(1, 10):
            self.assertEqual(driver.parse_chord(check.workspace_key(digit - 1)), [125, digit + 1])
            self.assertEqual(driver.parse_chord(check.workspace_key(digit - 1, move=True)), [125, 42, digit + 1])
            self.assertEqual(driver.parse_chord(check.workspace_key(digit - 1, remove=True)), [125, 29, digit + 1])


class LiveFlowCleanup(unittest.TestCase):
    def test_success_and_capture_failure_restore_workspaces_and_only_close_our_process(self):
        import io
        import os
        from contextlib import ExitStack, redirect_stdout
        from types import SimpleNamespace
        from unittest.mock import patch

        from PIL import Image, ImageDraw
        for reject_capture in [False, True]:
            with self.subTest(reject_capture=reject_capture), tempfile.TemporaryDirectory() as directory, ExitStack() as stack:
                root = Path(directory)
                state = {'active_workspace': 2, 'workspaces': [], 'windows': [{'id': 7, 'workspace': 2, 'focused': True}],
                         'bands': [], 'output': {'logical_w': 800}}
                count = 4
                def refresh():
                    state['workspaces'] = [{'index': i, 'active': i == state['active_workspace'],
                        'windows': sum(w['workspace'] == i for w in state['windows'])} for i in range(count)]
                    for item in state['windows']:
                        item['focused'] = item['workspace'] == state['active_workspace'] and (item['id'] == 41 or len(state['windows']) == 1)
                refresh()
                class Process:
                    closed = False
                    def poll(self): return 0 if self.closed else None
                    def terminate(self):
                        self.closed = True
                        state['windows'] = [w for w in state['windows'] if w['id'] != 41]
                        refresh()
                    def wait(self, timeout=None): return 0
                process = Process()
                def launch(*args, **kwargs):
                    state['windows'].append({'id': 41, 'workspace': state['active_workspace'], 'focused': True, 'app_id': 'sankasi-terminal'})
                    refresh()
                    return process
                def run(command, **kwargs):
                    nonlocal count
                    if command[0].endswith('sk-click'):
                        state['bands'] = [{'namespace': 'sankasi-hub-menu', 'bounds': {'x': 12, 'y': 28, 'w': 320, 'h': 200}}]
                    else:
                        key = command[1]
                        if key == check.NEW_WORKSPACE_KEY:
                            state['active_workspace'] = count
                            count += 1
                        elif key.startswith('Super_L+Control_L+'):
                            self.assertEqual(int(key.rsplit('+', 1)[1]), count)
                            self.assertFalse(any(w['workspace'] == count - 1 for w in state['windows']))
                            count -= 1
                            state['active_workspace'] = min(state['active_workspace'], count - 1)
                        elif key.startswith('Super_L+Shift_L+'):
                            owned = next(w for w in state['windows'] if w['id'] == 41)
                            self.assertTrue(owned['focused'])
                            owned['workspace'] = int(key.rsplit('+', 1)[1]) - 1
                        elif key.startswith('Super_L+'):
                            state['active_workspace'] = int(key.rsplit('+', 1)[1]) - 1
                        elif key == 'Escape':
                            state['bands'] = []
                        elif key != 'Print':
                            self.fail(f'unexpected input {key}')
                    refresh()
                    return SimpleNamespace(returncode=0)
                class LaunchSocket:
                    def __enter__(self): return self
                    def __exit__(self, *args): pass
                    def settimeout(self, value): pass
                    def connect(self, path): self.assert_path = path
                    def sendall(self, data):
                        self.command = data.decode()
                        state['active_workspace'] = int(self.command.split()[1])
                        refresh()
                    def recv(self, size): return b''
                baseline = Image.new('RGB', (800, 600), (15, 18, 20))
                popup = baseline.copy()
                ImageDraw.Draw(popup).rectangle((12, 28, 332, 228), fill=(45, 50, 60))
                images = iter([baseline, popup])
                observer = SimpleNamespace(file_versions=lambda path: {}, fresh_print=lambda path, before: (root / 'fresh.png', next(images)))
                spec = SimpleNamespace(loader=SimpleNamespace(exec_module=lambda module: None))
                stack.enter_context(patch.object(check.Path, 'home', return_value=root))
                stack.enter_context(patch.dict(os.environ, {'XDG_RUNTIME_DIR': str(root)}))
                stack.enter_context(patch('sys.argv', ['check', '--appgrid-x', '20', '--bar-y', '14']))
                stack.enter_context(patch.object(check, 'inspect_report', side_effect=lambda runtime: copy.deepcopy(state)))
                stack.enter_context(patch.object(check.subprocess, 'Popen', side_effect=launch))
                stack.enter_context(patch.object(check.subprocess, 'run', side_effect=run))
                stack.enter_context(patch.object(check.subprocess, 'check_output', side_effect=lambda cmd, **kwargs: ('wrong pane' if reject_capture else 'WORKSPACES') if cmd[0] == 'tesseract' else 'sankasi-hub-menu\n'))
                stack.enter_context(patch.object(check.importlib.util, 'spec_from_file_location', return_value=spec))
                stack.enter_context(patch.object(check.importlib.util, 'module_from_spec', return_value=observer))
                stack.enter_context(patch.object(check.socket, 'socket', return_value=LaunchSocket()))
                output = stack.enter_context(redirect_stdout(io.StringIO()))
                self.assertEqual(check.main(), int(reject_capture))
                self.assertIn('FAIL BL404' if reject_capture else 'PASS BL404', output.getvalue())
                self.assertEqual(count, 4)
                self.assertEqual(state['active_workspace'], 2)
                self.assertEqual(state['windows'], [{'id': 7, 'workspace': 2, 'focused': True}])
                self.assertTrue(process.closed)
