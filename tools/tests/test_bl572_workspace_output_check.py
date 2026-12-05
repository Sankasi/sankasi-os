import importlib.util
import json
from pathlib import Path
import socket
import tempfile
import threading
import unittest

spec = importlib.util.spec_from_file_location("workspace_check", Path(__file__).resolve().parents[1] / "pc3/bl572-workspace-output-check.py")
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)


class WorkspaceEvidence(unittest.TestCase):
    def test_active_is_a_position_in_filtered_ids(self):
        self.assertEqual(check.parse_view('ok {"ids":[0,3,7],"active":1}'), ([0,3,7],3))

    def test_missing_selected_workspace_is_rejected(self):
        for reply in ('error unknown output', 'ok {"ids":[],"active":null}', 'ok {"ids":[1],"active":5}'):
            with self.subTest(reply=reply), self.assertRaises(ValueError):
                check.parse_view(reply)

    def test_actual_migration_and_exclusive_binding(self):
        check.assert_migration("DP-1", "HDMI-2", 3, ([0],0), ([1,3],3))

    def test_command_success_without_geometry_migration_fails(self):
        with self.assertRaises(ValueError):
            check.assert_migration("DP-1", "DP-1", 3, ([0],0), ([1,3],3))

    def test_wrong_binding_or_active_selection_fails(self):
        for source, target in (([0,3],[1,3]),([0],[1])):
            with self.subTest(source=source,target=target), self.assertRaises(ValueError):
                check.assert_migration("DP-1","HDMI-2",3,(source,0),(target,1))

    def test_negative_output_position_and_logical_geometry(self):
        report={"outputs":[{"name":"left","position_x":-800,"position_y":-100,"logical_w":800,"logical_h":600},
                           {"name":"right","position_x":0,"position_y":0,"logical_w":1280,"logical_h":720}]}
        self.assertEqual(check.window_output(report,{"bounds":{"x":-700,"y":0,"w":240,"h":180}}),"left")
        with self.assertRaises(ValueError):
            check.window_output(report,{"bounds":{"x":2000,"y":0,"w":240,"h":180}})

    def test_inspect_connection_only_reads(self):
        with tempfile.TemporaryDirectory() as directory:
            path=Path(directory)/"inspect.sock"
            with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as server:
                server.bind(str(path));server.listen()
                received=[]
                def serve():
                    with server.accept()[0] as client:
                        client.settimeout(1)
                        client.sendall(b'{"outputs":[]}')
                        client.shutdown(socket.SHUT_WR)
                        received.append(client.recv(10))
                worker=threading.Thread(target=serve);worker.start()
                self.assertEqual(json.loads(check.exchange(path)),{"outputs":[]})
                worker.join(timeout=2);self.assertFalse(worker.is_alive())
                self.assertEqual(received,[b''])

    def test_launch_connection_sends_one_newline_terminated_command(self):
        with tempfile.TemporaryDirectory() as directory:
            path=Path(directory)/"launch.sock"
            received=[]
            with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as server:
                server.bind(str(path));server.listen()
                def serve():
                    with server.accept()[0] as client:
                        client.settimeout(1)
                        received.append(client.recv(4096))
                        client.sendall(b'ok\n')
                worker=threading.Thread(target=serve);worker.start()
                self.assertEqual(check.exchange(path,"workspace-view 7"),"ok")
                worker.join(timeout=2);self.assertFalse(worker.is_alive())
                self.assertEqual(received,[b'workspace-view 7\n'])
