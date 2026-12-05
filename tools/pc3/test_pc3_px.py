"""Tests for pc3_px.py and pc3-px.sh against mocked inspect output at scales 1, 1.5 and 2 (BL4275).
Run: python3 -m unittest tools/pc3/test_pc3_px.py   (no PC3, no compositor, no evdev needed)."""
import json
import os
import socket
import subprocess
import sys
import tempfile
import threading
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import pc3_px  # noqa: E402

# (scale, logical, physical): what the compositor's inspect "output" holds on a 1920 x 1080 panel at each scale
CASES = [
    (1.0, (1920, 1080), (1920, 1080)),
    (1.5, (1280, 720), (1920, 1080)),
    (2.0, (960, 540), (1920, 1080)),
]


def report(scale, logical, physical):
    o = {"name": "HDMI-A-1", "scale": scale, "logical_w": logical[0], "logical_h": logical[1],
         "physical_w": physical[0], "physical_h": physical[1], "primary": True, "active": True}
    return {"output": o, "outputs": [o], "windows": [], "bands": []}


def write(d, rep):
    p = os.path.join(d, "inspect-%s.json" % rep["output"].get("scale", "none"))
    json.dump(rep, open(p, "w"))
    return p


class Conversions(unittest.TestCase):
    def test_the_factors_follow_the_report_not_a_constant(self):
        for scale, lg, ph in CASES:
            px = pc3_px.Px.from_report(report(scale, lg, ph))
            self.assertAlmostEqual(px.scale, scale, places=6)
            # the minimise button of a unified window: logical (42,46); device units and screenshot px scale by 1920 / logical_w
            k = 1920 / lg[0]
            self.assertEqual(px.device(42, 46), (round(42 * k), round(46 * k)), "scale %s" % scale)
            self.assertEqual(px.shot(42, 46), (round(42 * k), round(46 * k)), "scale %s" % scale)
        # 1.5 is the case a hard-coded 2 gets wrong: 42 -> 63, not 84
        self.assertEqual(pc3_px.Px.from_report(report(*CASES[1])).device(42, 46), (63, 69))

    def test_screenshot_px_to_device_units(self):
        for scale, lg, ph in CASES:
            px = pc3_px.Px.from_report(report(scale, lg, ph))
            # the panel is 1920 wide in both spaces here, so an X11 / xdotool coordinate is its own device unit
            self.assertEqual(px.device_from_shot(500, 300), (500, 300), "scale %s" % scale)
        px = pc3_px.Px(1280, 720, 3840, 2160)  # a 4K panel at 3x: screenshot px are 2x device units
        self.assertEqual(px.device_from_shot(500, 300), (250, 150))

    def test_a_rect_keeps_its_edges(self):
        px = pc3_px.Px.from_report(report(*CASES[2]))
        self.assertEqual(px.shot_rect(159, 77, 642, 28), (318, 154, 1284, 56))
        px = pc3_px.Px.from_report(report(*CASES[1]))
        self.assertEqual(px.shot_rect(100, 100, 300, 200), (150, 150, 450, 300))

    def test_round_trips(self):
        for scale, lg, ph in CASES:
            px = pc3_px.Px.from_report(report(scale, lg, ph))
            for x, y in [(0, 0), (14, 28), (480, 270), (lg[0] - 1, lg[1] - 1)]:
                for to, back in ((px.device, px.from_device), (px.shot, px.from_shot)):
                    bx, by = back(*to(x, y))
                    self.assertAlmostEqual(bx, x, delta=1.0, msg="scale %s %s" % (scale, (x, y)))
                    self.assertAlmostEqual(by, y, delta=1.0)

    def test_sizes_derived_from_the_scale_when_the_logical_size_is_missing(self):
        o = {"scale": 2.0, "physical_w": 1920, "physical_h": 1080}
        px = pc3_px.Px.from_report({"output": o})
        self.assertEqual(px.device(42, 46), (84, 92))
        o = {"scale": 1.5, "logical_w": 1280, "logical_h": 720}
        px = pc3_px.Px.from_report({"output": o})
        self.assertAlmostEqual(px.scale, 1.5)

    def test_the_primary_of_outputs_is_used_when_output_is_absent(self):
        rep = report(*CASES[2])
        rep["outputs"] = [dict(rep["output"], primary=False, logical_w=1920, logical_h=1080, scale=1.0), rep["output"]]
        del rep["output"]
        self.assertEqual(pc3_px.Px.from_report(rep).device(42, 46), (84, 92))

    def test_a_report_without_sizes_is_an_error_not_a_guess(self):
        with self.assertRaises(ValueError):
            pc3_px.Px.from_report({"output": {}})


class Cli(unittest.TestCase):
    def run_cli(self, rep, *args):
        with tempfile.TemporaryDirectory() as d:
            env = dict(os.environ, INSPECT_JSON=write(d, rep))
            return subprocess.run([sys.executable, "-I", os.path.join(HERE, "pc3_px.py"), *args], env=env, capture_output=True, text=True)

    def test_cli_at_each_scale(self):
        for scale, lg, ph in CASES:
            rep = report(scale, lg, ph)
            k = 1920 / lg[0]
            r = self.run_cli(rep, "device", "42", "46")
            self.assertEqual(r.stdout.split(), [str(round(42 * k)), str(round(46 * k))], r.stderr)
            r = self.run_cli(rep, "shot", "10", "20", "100", "50")
            self.assertEqual(r.stdout.split(), [str(round(10 * k)), str(round(20 * k)), str(round(110 * k) - round(10 * k)), str(round(70 * k) - round(20 * k))])
            r = self.run_cli(rep, "scale")
            self.assertAlmostEqual(float(r.stdout), scale, places=3)
            r = self.run_cli(rep, "logical-size")
            self.assertEqual(r.stdout.split(), [str(lg[0]), str(lg[1])])

    def test_cli_fails_loudly_without_sizes(self):
        r = self.run_cli({"output": {}}, "device", "1", "2")
        self.assertEqual(r.returncode, 1)
        self.assertIn("cannot read the output sizes", r.stderr)


class Socket(unittest.TestCase):
    def test_reads_the_scale_from_the_inspect_socket(self):
        for scale, lg, ph in CASES:
            with tempfile.TemporaryDirectory() as d:
                path = os.path.join(d, "compositor.sock")
                srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                srv.bind(path)
                srv.listen(1)

                def serve():
                    c, _ = srv.accept()
                    c.sendall(json.dumps(report(scale, lg, ph)).encode() + b"\n")
                    c.close()

                t = threading.Thread(target=serve, daemon=True)
                t.start()
                env = dict(os.environ, INSPECT_SOCK=path)
                env.pop("INSPECT_JSON", None)
                r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "pc3_px.py"), "device", "42", "46"], env=env, capture_output=True, text=True, timeout=20)
                t.join(5)
                srv.close()
                k = 1920 / lg[0]
                self.assertEqual(r.stdout.split(), [str(round(42 * k)), str(round(46 * k))], r.stderr)


class Shell(unittest.TestCase):
    """pc3-px.sh with a stub injector: what sk-click.py would be told at each scale."""

    def run_sh(self, scale_case, snippet):
        scale, lg, ph = scale_case
        with tempfile.TemporaryDirectory() as d:
            log = os.path.join(d, "calls.txt")
            stub = os.path.join(d, "stub-click.py")
            open(stub, "w").write("import sys\nopen(%r, 'a').write(' '.join(sys.argv[1:]) + '\\n')\n" % log)
            env = dict(os.environ, INSPECT_JSON=write(d, report(scale, lg, ph)), SCRIPT_DIR=HERE, PX_SK_CLICK=stub)
            r = subprocess.run(["bash", "-c", '. "$SCRIPT_DIR/pc3-px.sh"; ' + snippet], env=env, capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)
            return r.stdout.strip(), (open(log).read().splitlines() if os.path.exists(log) else [])

    def test_click_move_drag_reach_the_injector_in_device_units(self):
        for case in CASES:
            k = 1920 / case[1][0]
            d = lambda v: str(round(v * k))
            _, calls = self.run_sh(case, "px_click 42 46; px_move 480 14; px_drag 240 59 5 59")
            self.assertEqual(calls, ["click %s %s" % (d(42), d(46)), "move %s %s" % (d(480), d(14)),
                                     "drag %s %s %s %s" % (d(240), d(59), d(5), d(59))], "scale %s" % case[0])

    def test_px_helpers_print(self):
        out, _ = self.run_sh(CASES[2], 'px_device 42 46; px_shot 159 77 642 28; px_scale; px_logical_size')
        self.assertEqual(out.splitlines(), ["84 92", "318 154 1284 56", "2", "960 540"])
        out, _ = self.run_sh(CASES[1], 'px_device 42 46; px_scale')
        self.assertEqual(out.splitlines(), ["63 69", "1.5"])


class ClickWrapper(unittest.TestCase):
    """pc3-click.py: sk-click.py with logical positions; a stub injector records what it was told."""

    def run_click(self, case, *args, env_extra=None, sizes=True):
        scale, lg, ph = case
        with tempfile.TemporaryDirectory() as d:
            log = os.path.join(d, "calls.txt")
            stub = os.path.join(d, "stub-sk-click.py")
            open(stub, "w").write("import sys\nopen(%r, 'a').write(' '.join(sys.argv[1:]) + '\\n')\n" % log)
            rep = report(scale, lg, ph) if sizes else {"output": {}}
            env = dict(os.environ, INSPECT_JSON=write(d, rep), SK_CLICK_PY=stub, **(env_extra or {}))
            r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "pc3-click.py"), *args], env=env, capture_output=True, text=True)
            return r, (open(log).read().splitlines() if os.path.exists(log) else [])

    def test_every_pointer_verb_is_converted_at_each_scale(self):
        for case in CASES:
            k = 1920 / case[1][0]
            d = lambda v: str(round(v * k))
            for verb in ("click", "double-click", "right-click", "move"):
                r, calls = self.run_click(case, verb, "42", "46")
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(calls, ["%s %s %s" % (verb, d(42), d(46))], "scale %s %s" % (case[0], verb))
            r, calls = self.run_click(case, "drag", "240", "59", "5", "59", "700")
            self.assertEqual(calls, ["drag %s %s %s %s 700" % (d(240), d(59), d(5), d(59))], "scale %s drag (the 700 ms is not a position)" % case[0])
            r, calls = self.run_click(case, "modclick", "300", "200", "ctrl", "6")
            self.assertEqual(calls, ["modclick %s %s ctrl 6" % (d(300), d(200))])

    def test_a_missing_verb_is_a_click_and_seq_passes_through(self):
        r, calls = self.run_click(CASES[2], "42", "46")
        self.assertEqual(calls, ["click 84 92"])
        r, calls = self.run_click(CASES[2], "seq", "down:super", "tap:tab", "up:super")
        self.assertEqual(calls, ["seq down:super tap:tab up:super"])
        r, calls = self.run_click(CASES[1], "key", "a", "ctrl")
        self.assertEqual(calls, ["key a ctrl"])

    def test_device_units_pass_through_when_asked(self):
        r, calls = self.run_click(CASES[2], "click", "84", "92", env_extra={"PC3_CLICK_DEVICE": "1"})
        self.assertEqual(calls, ["click 84 92"])

    def test_no_sizes_means_no_click(self):
        r, calls = self.run_click(CASES[2], "click", "42", "46", sizes=False)
        self.assertEqual(r.returncode, 1)
        self.assertEqual(calls, [], "a click at an unconverted place is worse than none")
        self.assertIn("not clicking", r.stderr)


if __name__ == "__main__":
    unittest.main()
