"""Drive the installed observer over an actual read-only Unix socket."""
import json
from pathlib import Path
import socket
import subprocess
import tempfile
import threading
import unittest

OBSERVER = Path(__file__).resolve().parents[1] / 'pc3' / 'tb6-title-observe.py'


def report(title='Terminal — Sankasi OS', focused='sankasi-terminal'):
    return {'focused_window': 7, 'windows': [{'id': 7, 'app_id': focused, 'focused': True, 'title': title}],
            'bands': [{'kind': 'TopBar', 'namespace': 'sankasi-top-bar', 'bounds': {'x': 0, 'y': 0, 'w': 1280, 'h': 28},
                       'a11y': {'tree': {'children': [{'role_name': 'label', 'name': title,
                                                       'x': 500, 'y': 0, 'w': 280, 'h': 28}]}}}]}


class TitleObserverTests(unittest.TestCase):
    def run_observer(self, reports):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'inspect.sock'
            output = Path(directory) / 'evidence.json'
            listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            listener.bind(str(path))
            listener.listen()
            listener.settimeout(.05)
            stop = threading.Event()
            requests = []

            def serve():
                count = 0
                while not stop.is_set():
                    try:
                        connection, _ = listener.accept()
                    except socket.timeout:
                        continue
                    with connection:
                        payload = json.dumps(reports[min(count, len(reports)-1)], ensure_ascii=False).encode()
                        # Multiple writes exercise complete-report reads and Unicode.
                        connection.sendall(payload[:13])
                        connection.sendall(payload[13:])
                        connection.shutdown(socket.SHUT_WR)
                        connection.settimeout(1)
                        requests.append(connection.recv(1024))
                        count += 1

            thread = threading.Thread(target=serve)
            thread.start()
            try:
                result = subprocess.run(['python3', str(OBSERVER), '--socket', str(path), '--app', 'Terminal',
                                         '--timeout', '.4', '--output', str(output)], capture_output=True, text=True, timeout=3)
                evidence = json.loads(output.read_text()) if output.exists() else None
            finally:
                stop.set()
                thread.join(timeout=2)
                listener.close()
            self.assertTrue(requests, 'observer must connect to the socket')
            self.assertTrue(all(request == b'' for request in requests), 'inspect client must never send a request')
            return result, evidence

    def test_waits_for_actual_bar_label_after_focus_changes(self):
        result, evidence = self.run_observer([report('Files — Sankasi OS'), report()])
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(evidence['title'], 'Terminal — Sankasi OS')
        self.assertEqual(evidence['inspect_report']['focused_window'], 7)

    def test_expected_window_title_does_not_substitute_for_missing_bar_tree(self):
        data = report()
        data['bands'][0]['a11y'] = {'undeclared': True}
        result, evidence = self.run_observer([data])
        self.assertNotEqual(result.returncode, 0)
        self.assertIsNone(evidence)
        self.assertIn('bar title', result.stderr)

    def test_stale_focus_and_inexact_labels_never_pass(self):
        for data in (report(focused='sankasi-files'), report('Terminal - Sankasi OS'), report('Terminal Sankasi'), report('Not Terminal — Sankasi OS')):
            with self.subTest(data=data):
                result, evidence = self.run_observer([data])
                self.assertNotEqual(result.returncode, 0)
                self.assertIsNone(evidence)

    def test_hidden_label_does_not_pass(self):
        data = report()
        data['bands'][0]['a11y']['tree']['children'][0]['w'] = 0
        result, evidence = self.run_observer([data])
        self.assertNotEqual(result.returncode, 0)
        self.assertIsNone(evidence)


if __name__ == '__main__':
    unittest.main()
