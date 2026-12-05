"""Shared harness for the Files FX checks (tools/pc3/check-fx<N>-*.sh). Follows CHECK-RULES.md: real input through
sk-press / sk-click.py, effects read from Files' debug log (`state ...` and `controls ...` lines), a grim screenshot as
evidence. Same calibration as check-files-controls.py. Builders never run this on PC3; the coordinator does."""
import json
import os
import re
import shutil
import socket
import subprocess
import tempfile
import time

RT = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCK = f"{RT}/sankasi/compositor.sock"
HOME = os.path.expanduser("~")
LOG = f"{HOME}/.local/state/sankasi/files-debug.log"
FLAG = f"{HOME}/.config/sankasi/files-debug"
BIN = "/usr/bin/sankasi-files"
SK_PRESS = "/usr/local/bin/sk-press"
SK_CLICK = os.path.join(os.path.dirname(os.path.abspath(__file__)), "pc3-click.py")
EVID = f"{HOME}/.local/state/sankasi/evidence"


def wait_for(fn, timeout):
    end = time.time() + timeout
    while time.time() < end:
        v = fn()
        if v:
            return v
        time.sleep(0.25)
    return None


class Files:
    def __init__(self, row, test_dir, env=None):
        self.row, self.test_dir = row, test_dir
        self.extra_env = env or {}
        self.proc = None
        self.failures, self.passed = {}, []
        self.ox = self.oy = 0
        self.bounds = None
        self.calibration = ""
        self.evidence_dir = None

    # ---- log access
    def log_size(self):
        try:
            return os.path.getsize(LOG)
        except OSError:
            return 0

    def tail_from(self, since):
        try:
            with open(LOG, "rb") as f:
                f.seek(since)
                return f.read().decode("utf-8", "replace")
        except OSError:
            return ""

    def last_state(self, since=0):
        hit = None
        for line in self.tail_from(since).splitlines():
            m = re.search(r" state (.*)$", line)
            if m:
                hit = dict(p.split("=", 1) for p in m.group(1).split(" ") if "=" in p)
        return hit

    def controls(self):
        latest = None
        for line in self.tail_from(0).splitlines():
            m = re.search(r" controls (.*)$", line)
            if m:
                latest = m.group(1)
        out = {}
        for tok in (latest or "").split(" "):
            if "=" in tok:
                k, v = tok.split("=", 1)
                x, y = v.split(",")
                out.setdefault(k, (int(x), int(y)))
        return out

    # ---- input
    @staticmethod
    def _priv():
        """sk-click needs uinput: run it directly when that is writable (a20's sudo-less click), else through sudo -n."""
        return [] if os.access("/dev/uinput", os.W_OK) else ["sudo", "-n"]

    def click_abs(self, x, y):
        subprocess.run([*self._priv(), "python3", SK_CLICK, "click", str(int(x)), str(int(y))],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30)
        time.sleep(0.9)

    def double_click_abs(self, x, y):
        """A real double click (sk-click double-click: both presses inside the app's double-click time)."""
        subprocess.run([*self._priv(), "python3", SK_CLICK, "double-click", str(int(x)), str(int(y))],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30)
        time.sleep(0.9)

    def press(self, *args):
        subprocess.run(["sudo", "-n", SK_PRESS, "--settle", "0.8", "--hold", "0.1", *args],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30)
        time.sleep(0.6)

    def fail(self, step, why):
        self.failures[step] = why

    # ---- life cycle
    def _window(self):
        try:
            s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            s.settimeout(5)
            s.connect(SOCK)
            d = b""
            while True:
                c = s.recv(65536)
                if not c:
                    break
                d += c
            for w in json.loads(d).get("windows", []):
                if w.get("kind") != "popup" and (w.get("app_id") or "") == "sankasi-files" and not w.get("minimized"):
                    return w.get("bounds") or {}
        except Exception:
            pass
        return None

    def start(self):
        """Launch Files on test_dir with the debug log on and calibrate the window origin. Returns an error or None."""
        if self._priv():
            try:
                subprocess.run(["sudo", "-n", "true"], check=True, timeout=5)
            except Exception:
                return "sudo -n unavailable and /dev/uinput not writable (sk-click and sk-press need one of them)"
        if not os.access(BIN, os.X_OK):
            return f"{BIN} not installed"
        os.makedirs(os.path.dirname(FLAG), exist_ok=True)
        open(FLAG, "w").close()
        subprocess.run(["pkill", "-x", "sankasi-files"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(0.5)
        since = self.log_size()
        env = dict(os.environ, SANKASI_FILES_DEBUG="1", **self.extra_env)
        self.proc = subprocess.Popen([BIN, self.test_dir], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.bounds = wait_for(self._window, 10)
        if not self.bounds:
            return "the Files window did not appear"
        if not wait_for(lambda: self.last_state(since) and self.controls(), 10):
            return f"Files wrote no state/controls lines to {LOG}"
        b = self.bounds
        # The window origin comes from the compositor's inspect report (the app's surface origin = the client bounds,
        # the same lookup as pc3-lib.sh pc3_window_origin); it does not depend on the app logging a click.
        self.ox, self.oy = int(b["x"]), int(b["y"])
        # Cross-check with a real click on an empty bit of the sidebar when the app logs it (`click at (x, y)`), and
        # trust the app's own coordinates if they differ from the report.
        # the status bar: Files handles no click there, so the calibration click can never navigate (the sidebar bottom is a
        # drive row in some layouts: it opened /share and derailed a later check)
        cx, cy = b["x"] + 400, b["y"] + b["h"] - 10
        before = self.log_size()
        self.click_abs(cx, cy)
        got = wait_for(lambda: re.findall(r"click at \((-?\d+), (-?\d+)\)", self.tail_from(before)), 3)
        if got:
            self.ox, self.oy = cx - int(got[-1][0]), cy - int(got[-1][1])
            self.calibration = "click"
        else:
            self.calibration = "inspect"
        return None

    def stop(self):
        if self.proc:
            try:
                self.proc.terminate()
                self.proc.wait(timeout=5)
            except Exception:
                pass
        subprocess.run(["pkill", "-x", "sankasi-files"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        shutil.rmtree(self.test_dir, ignore_errors=True)
        try:
            os.remove(FLAG)
        except OSError:
            pass

    # ---- steps
    def _expect(self, step, since, expect, what, timeout):
        s2 = wait_for(lambda: (lambda s: s if s and expect(s) else None)(self.last_state(since)), timeout)
        if s2:
            self.passed.append(step)
        else:
            self.fail(step, f"after {what} the state was {self.last_state(since)}")
        return s2

    def act(self, step, name, expect, timeout=5):
        """Click the control the app reported as `name`, then wait for a state line where expect(state) holds."""
        cmap = self.controls()
        if name not in cmap:
            return self.fail(step, f"no `{name}` control reported (got {sorted(cmap)[:16]})")
        since = self.log_size()
        self.click_abs(self.ox + cmap[name][0], self.oy + cmap[name][1])
        return self._expect(step, since, expect, f"clicking {name}", timeout)

    def keys(self, step, args, expect, timeout=5):
        since = self.log_size()
        self.press(*args)
        return self._expect(step, since, expect, "pressing " + " ".join(args), timeout)

    def shot(self, name, timeout=10):
        """Publish only a fresh, successfully captured and decoded PNG.

        A private candidate prevents grim failure from reusing an earlier check's
        image. Each action retains its own file, even when callers repeat a name.
        Recording failure here also protects checks that ignore the return value.
        """
        temporary = None
        try:
            if self.evidence_dir is None:
                os.makedirs(EVID, exist_ok=True)
                self.evidence_dir = tempfile.mkdtemp(prefix=f"{self.row}-", dir=EVID)
            fd, temporary = tempfile.mkstemp(prefix=f".{name}-", suffix=".png", dir=self.evidence_dir)
            os.close(fd)
            captured = subprocess.run(
                ["grim", temporary], stdout=subprocess.DEVNULL,
                stderr=subprocess.PIPE, text=True, timeout=timeout)
            if captured.returncode:
                raise RuntimeError(f"grim exited {captured.returncode}: {captured.stderr.strip() or 'no error text'}")
            from PIL import Image
            with Image.open(temporary) as image:
                if image.format != "PNG":
                    raise ValueError("grim output is not a PNG")
                image.verify()
            with Image.open(temporary) as image:
                image.load()
            path = os.path.join(self.evidence_dir, os.path.basename(temporary)[1:])
            os.replace(temporary, path)
            temporary = None
            return path
        except subprocess.TimeoutExpired:
            self.fail(f"screenshot:{name}", f"grim timed out after {timeout} seconds")
        except Exception as exc:
            self.fail(f"screenshot:{name}", str(exc))
        finally:
            if temporary is not None:
                try:
                    os.remove(temporary)
                except OSError:
                    pass
        return None

    def verdict(self):
        if self.failures:
            reasons = "; ".join(f"{k}: {v}" for k, v in self.failures.items())
            evidence = f"; evidence={self.evidence_dir}" if self.evidence_dir else ""
            return f"FAIL {self.row} {reasons}{evidence}"
        return f"PASS {self.row} {self.evidence_dir or EVID} ({len(self.passed)} steps, origin from {self.calibration}: {', '.join(self.passed)})"
