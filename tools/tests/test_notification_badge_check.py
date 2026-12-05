"""BL546: execute the real check against isolated inspect and centre sockets."""
import importlib.util
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import threading
import time
import unittest

ROOT = Path(__file__).resolve().parents[2]
HELPER = ROOT / 'tools/pc3/notification-badge.py'
spec = importlib.util.spec_from_file_location('notification_badge', HELPER)
helper = importlib.util.module_from_spec(spec)
spec.loader.exec_module(helper)


def report(count):
    name = f'Notifications ({count})' if count else 'Notifications'
    return {'bands': [{'namespace': 'sankasi-top-bar', 'a11y': {'tree': {
        'role': 75, 'children': [{'role_name': 'push button', 'name': name}]}}}]}


class BadgeCheckTests(unittest.TestCase):
    def test_inspect_response_has_an_absolute_deadline_even_with_continuous_bytes(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / 'inspect.sock'
            server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            server.bind(str(path))
            server.listen()
            stop = threading.Event()
            errors = []

            def trickle():
                try:
                    with server, server.accept()[0] as client:
                        # Every read receives data within the old two-second
                        # inactivity timeout, but the complete valid JSON takes
                        # over three seconds to arrive.
                        payload = json.dumps({'bands': [], 'padding': 'x' * 120}).encode()
                        for byte in payload:
                            if stop.wait(0.025):
                                break
                            try:
                                client.sendall(bytes([byte]))
                            except (BrokenPipeError, ConnectionResetError):
                                break
                except Exception as error:
                    errors.append(str(error))

            worker = threading.Thread(target=trickle)
            worker.start()
            started = time.monotonic()
            try:
                with self.assertRaisesRegex(helper.CheckFailure, 'deadline'):
                    helper.exchange(path)
                self.assertLess(time.monotonic() - started, 3,
                                'continuous bytes must not keep the check waiting past its overall socket budget')
            finally:
                stop.set()
                worker.join(timeout=2)
                server.close()
            self.assertFalse(worker.is_alive(), 'fixture socket thread must terminate')
            self.assertFalse(errors, errors)

    def test_count_comes_only_from_actual_bar_control(self):
        self.assertEqual(helper.badge_count(report(3)), 3)
        self.assertEqual(helper.badge_count(report(0)), 0)
        for value in [{}, {'notification_count': 4, 'bands': []},
                      {'bands': [{'namespace': 'other-app', 'a11y': {'tree': {'role_name': 'push button', 'name': 'Notifications (5)'}}}]},
                      {'bands': [{'namespace': 'sankasi-top-bar', 'a11y': {'undeclared': True}}]}]:
            with self.subTest(value=value), self.assertRaises(helper.CheckFailure):
                helper.badge_count(value)
        disagree = report(1)
        disagree['bands'] += report(2)['bands']
        with self.assertRaises(helper.CheckFailure):
            helper.badge_count(disagree)

    def test_every_native_bar_output_must_publish_one_badge_control(self):
        consistent = report(3)
        consistent['bands'] += report(3)['bands']
        self.assertEqual(helper.badge_count(consistent), 3)
        for broken in [
            {'namespace': 'sankasi-top-bar', 'a11y': {'undeclared': True}},
            {'namespace': 'sankasi-top-bar', 'a11y': {'tree': {'children': []}}},
            {'namespace': 'sankasi-top-bar', 'a11y': {'tree': {'children': [
                {'role_name': 'push button', 'name': 'Notifications (3)'},
                {'role_name': 'push button', 'name': 'Notifications (3)'}]}}},
        ]:
            with self.subTest(broken=broken), self.assertRaises(helper.CheckFailure):
                value = report(3)
                value['bands'].append(broken)
                helper.badge_count(value)

    def run_fixture(self, fault='', timing=None, check_timeout=10):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            runtime = root / 'runtime'
            (runtime / 'sankasi').mkdir(parents=True)
            config = root / 'state.json'
            # A preexisting badge must never let a failed send pass the check.
            config.write_text(json.dumps({'count': 2, 'entries': [{'summary': 'old', 'read': False}, {'summary': 'older', 'read': False},
                                                                            {'summary': 'already read', 'read': True}], 'clears': 0, 'popup': fault == 'already-open'}))
            fixture = root / 'scripts'
            fixture.mkdir()
            (fixture / 'notification-badge.py').write_text(HELPER.read_text())
            (fixture / 'bar-layout.sh').write_text((ROOT / 'tools/pc3/bar-layout.sh').read_text())
            (runtime / 'sankasi').mkdir()
            (runtime / 'sankasi/top-bar-layout.json').write_text(json.dumps([{'kind': 'notifications', 'x': 400, 'w': 28}]))
            (fixture / 'sk-click.py').write_text('''import json, os, pathlib, socket, sys
root = pathlib.Path(os.environ['MOCK_ROOT'])
p = root / 'state.json'
s = json.loads(p.read_text())
x, y = map(int, sys.argv[2:4])
with (root / 'clicks').open('a') as f: f.write(f'{x},{y}\\n')
if (x,y) == (414,14):
    if os.environ['MOCK_FAULT'] == 'click-error': sys.exit(4)
    if os.environ['MOCK_FAULT'] != 'no-popup': s['popup'] = not s.get('popup', False)
    if os.environ['MOCK_FAULT'] == 'read-on-open' and s.get('popup'):
        s['count'] = 0
        for entry in s['entries']: entry['read'] = True
    pending = p.with_suffix('.ui-tmp'); pending.write_text(json.dumps(s)); pending.replace(p)
elif (x,y) == (390,62):
    if os.environ['MOCK_FAULT'] != 'click-no-clear':
        with socket.socket(socket.AF_UNIX) as c:
            c.connect(str(root / 'runtime/sankasi-notifications.sock'))
            c.sendall(b'"ClearAll"'); c.shutdown(socket.SHUT_WR)
            answer = c.recv(100)
            if json.loads(answer) != 'Ok': sys.exit(3)
elif (x,y) != (180,62):
    raise AssertionError((x,y))
''')
            (fixture / 'pc3-input-lock.sh').write_text('echo locked >> "$MOCK_ROOT/locks"\n')
            notifier = root / 'notify-send'
            notifier.write_text('''#!/usr/bin/env python3
import json, os, pathlib, sys
root = pathlib.Path(os.environ['MOCK_ROOT'])
fault = os.environ['MOCK_FAULT']
if fault == 'notify-error': sys.exit(3)
if fault == 'no-delivery': sys.exit(0)
p = root / 'state.json'
s = json.loads(p.read_text())
s['entries'].append({'summary': sys.argv[-2], 'read': False})
s['count'] += 1
p.with_suffix('.tmp').write_text(json.dumps(s)); p.with_suffix('.tmp').replace(p)
''')
            notifier.chmod(0o700)
            stop = threading.Event()
            errors, requests, observed = [], [], []
            lag_reads = {"send": 0, "clear": 0}
            def serve(path, inspect):
                server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                server.bind(str(path)); server.listen(); server.settimeout(0.05)
                def loop():
                    inspect_reads = 0
                    while not stop.is_set():
                        try:
                            client, _ = server.accept()
                        except socket.timeout:
                            continue
                        try:
                            with client:
                                client.settimeout(1)
                                state = json.loads(config.read_text())
                                if inspect:
                                    inspect_reads += 1
                                    if inspect_reads == 1 and fault in ('late-baseline-inspect', 'split-baseline-delay'):
                                        stop.wait(0.09 if fault == 'split-baseline-delay' else 0.3)
                                    if state.get('popup') and fault == 'late-popup':
                                        stop.wait(0.3)
                                    visible = state['count'] + (1 if fault == 'wrong-total' and state['count'] > 2 else 0)
                                    if fault == 'delayed-badge':
                                        phase = 'send' if state['count'] > 2 else 'clear' if state['count'] == 0 else None
                                        if phase and lag_reads[phase] < 3:
                                            lag_reads[phase] += 1
                                            visible = 2 if phase == 'send' else 3
                                    observed.append(visible)
                                    payload = report(visible)
                                    if state.get('popup'):
                                        payload['bands'].append({'namespace': 'sankasi-notifications', 'bounds': {'x': 90 if fault != 'bad-popup-bounds' else 'invalid', 'y': 32, 'w': 360, 'h': 300}})
                                    if fault == 'second-bar-missing':
                                        payload['bands'].append({'namespace': 'sankasi-top-bar', 'a11y': {'undeclared': True}})
                                    if fault == 'missing-count' or (fault == 'late-bar' and inspect_reads < 3):
                                        payload = {'bands': [], 'notification_count': 99}
                                    data = json.dumps(payload).encode()
                                    # Multi-chunk JSON is deliberate: reading only its first line/recv is insufficient.
                                    if fault == 'slow-inspect':
                                        peer_closed = False
                                        for byte in data:
                                            if stop.wait(0.025):
                                                break
                                            try:
                                                client.sendall(bytes([byte]))
                                            except (BrokenPipeError, ConnectionResetError):
                                                peer_closed = True
                                                break
                                        if peer_closed or stop.is_set():
                                            continue
                                    else:
                                        client.sendall(data[:10]); client.sendall(data[10:])
                                    client.settimeout(0.01)
                                    try:
                                        incoming = client.recv(1)
                                    except socket.timeout:
                                        incoming = b''
                                    if incoming:
                                        raise AssertionError('inspect client sent a request to the read-only socket')
                                else:
                                    raw = b''
                                    while True:
                                        part = client.recv(4096)
                                        if not part: break
                                        raw += part
                                    request = json.loads(raw)
                                    requests.append(request)
                                    if request == 'GetNotifications':
                                        answer = {'Notifications': state['entries']}
                                    elif request == 'ClearAll':
                                        state['clears'] += 1
                                        if fault != 'history-remains': state['entries'] = []
                                        if fault != 'stale-badge': state['count'] = 0
                                        pending = config.with_suffix('.clear-tmp')
                                        pending.write_text(json.dumps(state))
                                        pending.replace(config)
                                        answer = 'Error' if fault == 'clear-error' else 'Ok'
                                    else:
                                        raise AssertionError(request)
                                    if len(requests) == 1 and fault in ('late-baseline-centre', 'split-baseline-delay'):
                                        stop.wait(0.09 if fault == 'split-baseline-delay' else 0.3)
                                    client.sendall(json.dumps(answer).encode())
                        except (BrokenPipeError, ConnectionResetError) as error:
                            if fault not in ('late-baseline-inspect', 'late-baseline-centre', 'split-baseline-delay', 'late-popup'):
                                errors.append(str(error))
                        except Exception as error:
                            errors.append(str(error))
                    server.close()
                worker = threading.Thread(target=loop)
                worker.start()
                return worker
            workers = [serve(runtime / 'sankasi/compositor.sock', True),
                       serve(runtime / 'sankasi-notifications.sock', False)]
            env = dict(os.environ, HOME=str(root), XDG_RUNTIME_DIR=str(runtime), XDG_STATE_HOME=str(root / 'evidence'),
                       SCRIPT_DIR=str(fixture), MOCK_ROOT=str(root), MOCK_FAULT=fault,
                       BL546_NOTIFY_SEND=str(notifier), BL546_POLL_TIMEOUT='0.15', BL546_POLL_INTERVAL='0.005')
            # Never inherit a real session's daemon override in a fixture.
            env.pop('SANKASI_NOTIFICATIONS_SOCKET', None)
            if timing:
                env.update(timing)
            try:
                result = subprocess.run(['bash', str(ROOT / 'tools/pc3/check-notification-badge.sh')],
                                        env=env, text=True, capture_output=True, timeout=check_timeout)
            finally:
                stop.set()
                for worker in workers: worker.join(timeout=2)
            self.assertFalse(errors, errors)
            self.assertEqual((root / 'locks').read_text().splitlines(), ['locked'])
            evidence = list((root / 'evidence/sankasi/evidence').glob('notification-badge-*.json'))
            self.assertEqual(len(evidence), 1, result.stdout + result.stderr)
            saved = json.loads(evidence[0].read_text())
            self.observed_counts = observed
            self.clicks = (root / 'clicks').read_text().splitlines() if (root / 'clicks').exists() else []
            return result, saved, requests

    def test_large_finite_poll_interval_cannot_outlive_the_phase_deadline(self):
        for interval in ['3600', '1e308']:
            with self.subTest(interval=interval):
                started = time.monotonic()
                result, evidence, requests = self.run_fixture(
                    'no-delivery', timing={'BL546_POLL_INTERVAL': interval}, check_timeout=2)
                self.assertLess(time.monotonic() - started, 1.5)
                self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                self.assertIn('FAIL notification-badge', result.stdout)
                self.assertNotIn('Traceback', result.stderr)
                self.assertEqual(evidence['result'], 'FAIL')
                self.assertIn('after_send:', evidence['error'])
                self.assertNotIn('ClearAll', requests)

    def test_response_after_phase_deadline_cannot_authorize_sending_or_clearing(self):
        for fault in ['late-baseline-inspect', 'late-baseline-centre', 'split-baseline-delay']:
            with self.subTest(fault=fault):
                started = time.monotonic()
                result, evidence, requests = self.run_fixture(fault)
                self.assertLess(time.monotonic() - started, 1.5)
                self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                self.assertIn('FAIL notification-badge', result.stdout)
                self.assertNotIn('Traceback', result.stderr)
                self.assertEqual(evidence['result'], 'FAIL')
                self.assertIn('before:', evidence['error'])
                self.assertNotIn('test_summary', evidence, 'an expired baseline cannot authorize a test notification')
                self.assertEqual(requests, [] if fault.endswith('inspect') else ['GetNotifications'])
    def test_popup_wait_deadline_bounds_sleeps_and_never_authorizes_a_late_clear(self):
        for fault, interval in [('no-popup', '3600'), ('no-popup', '1e308'), ('late-popup', '0.005')]:
            with self.subTest(fault=fault, interval=interval):
                started = time.monotonic()
                result, evidence, requests = self.run_fixture(
                    fault, timing={'BL546_POLL_INTERVAL': interval}, check_timeout=2)
                self.assertLess(time.monotonic() - started, 1.5)
                self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                self.assertEqual(evidence['result'], 'FAIL')
                self.assertIn('deadline', evidence['error'])
                self.assertNotIn('ClearAll', requests)

    def test_clear_is_activated_through_the_live_popup_not_directly_by_the_check(self):
        result, evidence, requests = self.run_fixture()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(self.clicks, ['414,14', '180,62', '390,62'])
        self.assertEqual(evidence['clear_method'], 'notification-centre-click')
        self.assertEqual(requests.count('ClearAll'), 1)
        for fault in ['no-popup', 'click-no-clear', 'click-error', 'bad-popup-bounds']:
            with self.subTest(fault=fault):
                result, evidence, requests = self.run_fixture(fault)
                self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertEqual(evidence['result'], 'FAIL')
                self.assertNotIn('ClearAll', requests)

    def test_opening_the_centre_marking_everything_read_is_not_itself_a_clear(self):
        result, evidence, requests = self.run_fixture('read-on-open')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(evidence['popup_before_clear']['bands'][0]['a11y']['tree']['children'][0]['name'], 'Notifications')
        self.assertEqual(evidence['after_clear']['notifications'], [])
        self.assertEqual(self.clicks, ['414,14', '180,62', '390,62'])
        self.assertEqual(requests.count('ClearAll'), 1)

    def test_an_already_open_centre_is_closed_before_deliberately_reopening(self):
        result, evidence, requests = self.run_fixture('already-open')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(self.clicks, ['414,14', '414,14', '180,62', '390,62'])
        self.assertEqual(requests.count('ClearAll'), 1)

    def test_invalid_poll_settings_fail_with_evidence_before_any_session_mutation(self):
        for setting in ['BL546_POLL_TIMEOUT', 'BL546_POLL_INTERVAL']:
            for value in ['nan', 'inf', '-inf', '0', '-1', 'not-a-number']:
                with self.subTest(setting=setting, value=value):
                    result, evidence, requests = self.run_fixture(timing={setting: value})
                    self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                    self.assertIn('FAIL notification-badge', result.stdout)
                    self.assertNotIn('Traceback', result.stderr)
                    self.assertEqual(evidence['result'], 'FAIL')
                    self.assertNotIn('before', evidence)
                    self.assertEqual(requests, [])

    def test_real_socket_send_clear_and_inspect_transitions_pass(self):
        result, evidence, requests = self.run_fixture()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(result.stdout.count('PASS notification-badge'), 1)
        self.assertEqual((evidence['before_count'], evidence['after_send_count'], evidence['after_clear_count']), (2, 3, 0))
        self.assertEqual(evidence['after_clear']['notifications'], [])
        self.assertEqual(requests.count('ClearAll'), 1)

    def test_delayed_bar_repaints_are_polled_after_both_send_and_clear(self):
        result, evidence, requests = self.run_fixture('delayed-badge')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(evidence['result'], 'PASS')
        self.assertEqual((evidence['before_count'], evidence['after_send_count'], evidence['after_clear_count']), (2, 3, 0))
        self.assertEqual(self.observed_counts, [2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 0],
                         'send and clear each precede three stale badge reads, with two live popup reads before the clear click')
        self.assertEqual(requests.count('ClearAll'), 1)
        self.assertEqual(requests.count('GetNotifications'), 9)
        self.assertEqual(evidence['after_clear']['notifications'], [])

    def test_real_check_emits_failure_evidence_for_a_continuously_slow_inspect_response(self):
        result, evidence, requests = self.run_fixture('slow-inspect')
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn('FAIL notification-badge', result.stdout)
        self.assertIn('deadline', evidence['error'])
        self.assertEqual(evidence['result'], 'FAIL')
        self.assertNotIn('PASS notification-badge', result.stdout)
        self.assertNotIn('ClearAll', requests)

    def test_real_check_waits_for_the_native_bar_to_publish_its_badge(self):
        result, evidence, requests = self.run_fixture('late-bar')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(evidence['result'], 'PASS')
        self.assertEqual((evidence['before_count'], evidence['after_send_count'], evidence['after_clear_count']), (2, 3, 0))
        self.assertEqual(requests.count('ClearAll'), 1)

    def test_increased_but_incorrect_badge_total_fails_before_clear(self):
        result, evidence, requests = self.run_fixture('wrong-total')
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(evidence['result'], 'FAIL')
        self.assertEqual(evidence['after_send']['count'], 4)
        self.assertEqual(sum(n['read'] is False for n in evidence['after_send']['notifications']), 3)
        self.assertNotIn('ClearAll', requests)

    def test_missing_or_unobserved_behavior_never_passes(self):
        for fault in ['missing-count', 'no-delivery', 'notify-error', 'history-remains', 'stale-badge', 'clear-error', 'second-bar-missing']:
            with self.subTest(fault=fault):
                result, evidence, requests = self.run_fixture(fault)
                self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertIn('FAIL notification-badge', result.stdout)
                self.assertNotIn('PASS notification-badge', result.stdout)
                self.assertEqual(evidence['result'], 'FAIL')
                if fault in ['missing-count', 'no-delivery', 'notify-error', 'second-bar-missing']:
                    self.assertNotIn('ClearAll', requests)


if __name__ == '__main__':
    unittest.main()
