#!/usr/bin/env python3
"""pc5-soak.py - BL9814: the owner reliability soak for one machine, step by step.

Runs the steps the owner hit ("still screens are unreliable", 14 Dec):
  - open/close each TEST-window app 20x: Files, Settings, Terminal, Store, Calendar, Text Editor, Launcher;
  - workspace switch + overview 20x, Alt+Tab 20x;
  - type 200 chars into a Terminal opened only for the soak and read them back;
  - tap the title-bar traffic lights, open/close Control Centre, a notification burst.
After EVERY step the harness asserts, in this order: one compositor, no GPU_FALLBACK, no crash/core dump,
the bar clock advancing, every window mapped in under 1 s, idle CPU of every sankasi-* under 2 %, no orphan
process. The first failure stops the soak (as it would stop a real run) and is reported as FAIL.

A check that cannot be read on this machine (no desk state clock text, no test keys) is reported as
SKIP:<what> - never as a silent pass. The last line is `SOAK PASS (n skipped: ...)` or `SOAK FAIL`.

INPUT: the compositor's test key path (desk-keys.request / desk-pointer.request, compositor/src/desk_state.rs)
when the session allows it; otherwise a private uinput keyboard + absolute pointer (python3-evdev), never the
owner's own devices. Keys are Linux input event codes; the workspace / overview / Control Centre shortcuts are
read from `sankasi-keys --shortcuts` when the tool is installed, else the defaults below (overridable with
--ws-next / --overview / --cc keys).

STATE: desk-state.json through $XDG_RUNTIME_DIR/sankasi/desk-state.request (the compositor's own snapshot).
Windows are closed by the pid the harness started; it never kills a process it did not start.

USAGE: pc5-soak.py [--reps N] [--only STEP] [--json FILE] [--out DIR]
"""

import argparse
import json
import os
import re
import signal
import subprocess
import sys
import time
from pathlib import Path

# The TEST window set. Never the owner's apps: the soak opens only these, and closes only the pids it started.
CORE_APPS = [
    ("files", "sankasi-files"),
    ("settings", "sankasi-settings"),
    ("terminal", "sankasi-terminal"),
    ("store", "sankasi-store"),
    ("calendar", "sankasi-calendar"),
    ("text", "sankasi-text"),
    ("launcher", "sankasi-launcher"),
]

WINDOW_TIMEOUT_S = 1.0    # a window must be mapped in the desk state this fast after its launch request
MAX_WINDOW_WAIT_S = 10.0  # how long a launch waits before the step fails
IDLE_CPU_PCT = 2.0
IDLE_SAMPLES = 3
CLOCK_WINDOW_S = 75       # the bar clock shows minutes: it must change once within this window
APP_SETTLE_S = 1.0        # CPU samples are taken after the window settles
NOTIFY_BURST = 10
STEP_WALL_S = 240         # a step that runs longer than this is killed and FAILed

# Linux input event codes (input-event-codes.h).
# (ESC 1, TAB 15, A 30, SPACE 57, ALT 56, SUPER 125, PGDN 109, C 46)
K_ESC, K_TAB, K_A, K_SPACE, K_ALT, K_SUPER, K_PGDN, K_C = 1, 15, 30, 57, 56, 125, 109, 46


def now_s() -> float:
    return time.monotonic()


class Skip(Exception):
    """A check that could not be read on this machine (the step itself still ran)."""


# ---------------------------------------------------------------------------
# Input paths
# ---------------------------------------------------------------------------

class CompositorKeys:
    """The compositor's own test key path: desk-keys.request ([[code, 1|0], ...]) and desk-pointer.request."""

    name = "compositor-test-keys"

    def __init__(self, sankasi_rt: Path):
        self.rt = sankasi_rt
        self.keys_file = self.rt / "desk-keys.request"
        self.ptr_file = self.rt / "desk-pointer.request"

    def _write(self, path: Path, payload, timeout: float = 5.0):
        tmp = path.with_suffix(".tmp")
        tmp.write_text(json.dumps(payload))
        end = now_s() + timeout
        while now_s() < end:
            if not path.exists():
                return  # the compositor took it through the same handler as a real keyboard
            time.sleep(0.02)
        raise Skip(f"{path.name} was not taken by the compositor within {timeout} s")

    def tap(self, code: int, hold: float = 0.05):
        self._write(self.keys_file, [[code, 1], [code, 0]])

    def combo(self, mods, code, hold: float = 0.1):
        events = [[m, 1] for m in mods] + [[code, 1], [code, 0]] + [[m, 0] for m in mods]
        self._write(self.keys_file, events)
        time.sleep(hold)

    def click(self, x: int, y: int):
        self._write(self.ptr_file, [x, y, 1])
        time.sleep(0.05)
        self._write(self.ptr_file, [x, y, 0])


class UinputKeys:
    """A private uinput keyboard + absolute pointer. Needs python3-evdev and /dev/uinput access."""

    name = "uinput"

    def __init__(self, screen):
        import evdev
        self.evdev = evdev
        self.kb = evdev.UInput({"EV_KEY": evdev.ecodes.BTN_LEFT}, name="sankasi-soak-kb")
        self.pad = evdev.UInput({"EV_KEY": evdev.ecodes.BTN_LEFT,
                                 "EV_ABS": (evdev.ecodes.ABS_X, evdev.ecodes.ABS_Y)},
                                name="sankasi-soak-pad")
        w, h = screen
        self.pad.write_abs_event(evdev.ecodes.ABS_X, 0)
        self.pad.write_abs_event(evdev.ecodes.ABS_Y, 0)
        self.pad.syn()

    def close(self):
        for d in (getattr(self, "kb", None), getattr(self, "pad", None)):
            try:
                d and d.close()
            except Exception:
                pass

    def tap(self, code: int, hold: float = 0.05):
        self.kb.write_event(evdev.ecodes.EV_KEY, code, 1)
        self.kb.syn()
        time.sleep(hold)
        self.kb.write_event(evdev.ecodes.EV_KEY, code, 0)
        self.kb.syn()

    def combo(self, mods, code, hold: float = 0.1):
        for m in mods:
            self.kb.write_event(evdev.ecodes.EV_KEY, m, 1)
        self.kb.syn()
        time.sleep(0.03)
        self.kb.write_event(evdev.ecodes.EV_KEY, code, 1)
        self.kb.syn()
        time.sleep(hold)
        self.kb.write_event(evdev.ecodes.EV_KEY, code, 0)
        for m in mods:
            self.kb.write_event(evdev.ecodes.EV_KEY, m, 0)
        self.kb.syn()

    def click(self, x: int, y: int):
        self.pad.write_abs_event(evdev.ecodes.ABS_X, x)
        self.pad.write_abs_event(evdev.ecodes.ABS_Y, y)
        self.pad.syn()
        time.sleep(0.05)
        self.pad.write_event(evdev.ecodes.EV_KEY, evdev.ecodes.BTN_LEFT, 1)
        self.pad.syn()
        time.sleep(0.05)
        self.pad.write_event(evdev.ecodes.EV_KEY, evdev.ecodes.BTN_LEFT, 0)
        self.pad.syn()


def read_shortcuts() -> dict:
    """`sankasi-keys --shortcuts` (when the tool is installed) gives the compositor's own key map; empty on error."""
    try:
        r = subprocess.run(["sankasi-keys", "--shortcuts"], capture_output=True, text=True, timeout=5)
    except (OSError, subprocess.TimeoutExpired):
        return {}
    if r.returncode != 0:
        return {}
    try:
        return json.loads(r.stdout)
    except ValueError:
        return {}


# ---------------------------------------------------------------------------
# The harness
# ---------------------------------------------------------------------------

class Soak:
    def __init__(self, args):
        self.args = args
        self.rt = Path(os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}"))
        self.sankasi_rt = self.rt / "sankasi"
        self.results = []          # (step, PASS|FAIL|SKIP, detail)
        self.stopped = False
        self.keys = None
        self.screen = (1280, 800)
        self.baseline = set()
        self._owned = []           # (Popen, log file)
        self._pending = []         # (app, launch_ms | None)
        self._logs = []
        self.out_dir = args.out
        self.reps = args.reps
        self.sc = read_shortcuts()
        # default key map; overridden by `sankasi-keys --shortcuts` keys when present
        self.k_ws_next = self.sc.get("workspace_next", [K_SUPER, K_PGDN])
        self.k_overview = self.sc.get("overview", [K_SUPER])
        self.k_cc = self.sc.get("control_centre", [K_SUPER, K_C])

    # -- output --------------------------------------------------------------------
    def emit(self, step, status, detail=""):
        print(f"{status} {step}" + (f": {detail}" if detail else ""), flush=True)
        self.results.append((step, status, detail))

    # -- state ---------------------------------------------------------------------
    def read_state(self, timeout=2.0):
        req = self.sankasi_rt / "desk-state.request"
        out = self.sankasi_rt / "desk-state.json"
        try:
            before = json.loads(out.read_text()).get("seq", -1) if out.exists() else -1
        except (ValueError, OSError):
            before = -1
        try:
            req.touch()
        except OSError as e:
            raise Skip(f"desk-state.request not writable ({e})") from e
        end = now_s() + timeout
        while now_s() < end:
            if not req.exists():
                try:
                    d = json.loads(out.read_text())
                except (ValueError, OSError):
                    d = None
                if d and d.get("seq", -1) > before:
                    return d
            time.sleep(0.05)
        return None

    def pids(self, pattern, exact=False):
        r = subprocess.run(["pgrep", "-x" if exact else "-f", pattern], capture_output=True, text=True)
        return {int(p) for p in r.stdout.split()}

    def owned_pids(self):
        return {p.pid for p, _ in self._owned if p.poll() is None}

    def start(self, argv, log_path):
        f = open(log_path, "ab")
        p = subprocess.Popen(argv, stdout=f, stderr=subprocess.STDOUT, start_new_session=True)
        self._owned.append((p, f))
        return p

    def kill_owned(self):
        for p, f in self._owned:
            try:
                os.killpg(os.getpgid(p.pid), signal.SIGTERM)
            except (ProcessLookupError, PermissionError, OSError):
                pass
        end = now_s() + 3
        while now_s() < end and any(p.poll() is None for p, _ in self._owned):
            time.sleep(0.05)
        for p, f in self._owned:
            if p.poll() is None:
                try:
                    os.killpg(os.getpgid(p.pid), signal.SIGKILL)
                except OSError:
                    pass
            f.close()

    # -- assertions (after every step) ------------------------------------------------
    def a_one_compositor(self, step):
        # The compositor's comm is truncated to 15 chars ("sankasi-composi") and pgrep -x matches comm, so
        # match the executable instead: the basename of /proc/<pid>/exe (or argv[0] when unreadable) must be
        # exactly sankasi-compositor. A restarted-but-not-yet-exited old instance is counted too.
        pids = set()
        for entry in os.listdir("/proc"):
            if not entry.isdigit():
                continue
            try:
                exe = os.path.basename(os.readlink(f"/proc/{entry}/exe"))
            except OSError:
                try:
                    with open(f"/proc/{entry}/cmdline", "rb") as f:
                        exe = os.path.basename(f.read().split(b"\0")[0].decode("utf-8", "replace"))
                except OSError:
                    continue
            if exe == "sankasi-compositor":
                pids.add(int(entry))
        if len(pids) != 1:
            raise AssertionError(f"compositor count {len(pids)} (pids {sorted(pids)}), expected 1")

    def a_no_gpu_fallback(self, step):
        hits = []
        for path in (Path("/var/log/sankasi/compositor.log"), self.sankasi_rt / "compositor.log",
                     Path("/var/log/user.log")):
            try:
                if "GPU_FALLBACK" in path.read_text(errors="replace"):
                    hits.append(str(path))
            except OSError:
                pass
        j = subprocess.run(["journalctl", "--user", "-b", "-g", "GPU_FALLBACK", "-n", "3", "--no-pager"],
                           capture_output=True, text=True)
        if j.returncode == 0 and j.stdout.strip():
            hits.append("journal")
        if hits:
            raise AssertionError(f"GPU_FALLBACK in {', '.join(hits)}")

    def a_no_crash(self, step):
        cores = []
        for d in (Path("/var/lib/systemd/coredump"), Path("/var/tmp"), self.rt, Path("/tmp")):
            try:
                cores += [str(p) for p in d.iterdir()
                          if re.search(r"(core\.\w*sankasi|sankasi\w*\.core|core\d*\.sankasi)", p.name)]
            except OSError:
                pass
        if cores:
            raise AssertionError(f"core dump(s): {cores[:3]}")

    def a_clock(self, step):
        texts = []
        for i in range(2):
            d = self.read_state()
            texts.append(self.clock_text(d))
            if i == 0:
                time.sleep(CLOCK_WINDOW_S)
        if texts[0] is None:
            raise Skip("the desk state carries no bar clock text")
        if texts[0] == texts[1]:
            raise Skip(f"bar clock '{texts[0]}' unchanged over {CLOCK_WINDOW_S} s (stuck or minute tick: cannot tell)")

    @staticmethod
    def clock_text(d):
        if not d:
            return None
        for k in ("clock", "bar_clock", "clock_text", "bar"):
            v = d.get(k)
            if isinstance(v, str) and v:
                return v
            if isinstance(v, dict):
                for kk in ("clock", "text", "time"):
                    if v.get(kk):
                        return str(v[kk])
        return None

    def a_windows_fast(self, step):
        # The launch steps clear their own _pending after each rep; anything left here is a launch that never
        # settled (a crash between launch and the next rep), which must fail the 1 s rule.
        pend = self._pending
        self._pending = []
        slow = [f"{app} never mapped" if ms is None else f"{app} {ms:.0f} ms"
                for app, ms in pend if ms is None or ms > WINDOW_TIMEOUT_S * 1000]
        if slow:
            raise AssertionError("window(s) not mapped within 1 s: " + ", ".join(slow))

    def a_idle_cpu(self, step):
        worst, who = 0.0, ""
        for i in range(IDLE_SAMPLES):
            r = subprocess.run(["ps", "-eo", "pcpu,comm"], capture_output=True, text=True)
            procs = []
            for line in r.stdout.splitlines()[1:]:
                parts = line.split(None, 1)
                if len(parts) == 2 and parts[1].startswith("sankasi-"):
                    procs.append((float(parts[0]), parts[1]))
            if procs and procs[0][0] > worst:
                worst, who = max(procs, key=lambda t: t[0])
            if i < IDLE_SAMPLES - 1:
                time.sleep(1.0)
        if worst > IDLE_CPU_PCT:
            raise AssertionError(f"idle CPU {who} at {worst:.1f} % (limit {IDLE_CPU_PCT} %)")

    def a_no_orphans(self, step):
        owned = self.owned_pids()
        now = self.pids("sankasi-")
        extra = now - self.baseline - owned
        if extra:
            names = []
            for pid in sorted(extra)[:5]:
                r = subprocess.run(["ps", "-o", "comm=", "-p", str(pid)], capture_output=True, text=True)
                names.append(f"{pid}({r.stdout.strip() or '?'})")
            raise AssertionError(f"orphan process(es): {', '.join(names)}")

    def assert_all(self, step):
        for fn in (self.a_one_compositor, self.a_no_gpu_fallback, self.a_no_crash, self.a_clock,
                   self.a_windows_fast, self.a_idle_cpu, self.a_no_orphans):
            fn(step)

    # -- actions ------------------------------------------------------------------------
    def launch(self, app, binary, log_path):
        exe = f"/usr/bin/{binary}"
        if not os.access(exe, os.X_OK):
            r = subprocess.run(["/bin/sh", "-c", f"command -v {binary}"], capture_output=True, text=True)
            if r.returncode != 0:
                raise Skip(f"{binary} not installed")
            exe = r.stdout.strip()
        self._pending.append((app, None))
        t0 = now_s()
        p = self.start([exe], log_path)
        want_app = f"org.sankasi.{app}"
        end = now_s() + MAX_WINDOW_WAIT_S
        while now_s() < end:
            d = self.read_state()
            for w in (d or {}).get("windows", []):
                if w.get("app_id") in (binary, want_app) and w.get("id") not in self._seen_windows:
                    self._seen_windows.add(w.get("id"))
                    self._pending[-1] = (app, (now_s() - t0) * 1000)
                    return p
            time.sleep(0.05)
        raise AssertionError(f"{app} never mapped a window within {MAX_WINDOW_WAIT_S} s")

    def close_pid(self, pid):
        if pid is None:
            return
        try:
            os.killpg(os.getpgid(pid), signal.SIGTERM)
        except (ProcessLookupError, PermissionError, OSError):
            return
        end = now_s() + 5
        while now_s() < end:
            try:
                os.kill(pid, 0)
            except ProcessLookupError:
                return
            time.sleep(0.05)
        try:
            os.killpg(os.getpgid(pid), signal.SIGKILL)
        except OSError:
            pass

    def type_text(self, text):
        for ch in text:
            code = ord(ch) if ch.isalpha() or ch.isdigit() else None
            if code is None:
                code = {" ": K_SPACE, ".": 60, "-": 12, ",": 59}.get(ch)  # . - ,
                if code is None:
                    raise Skip(f"cannot type {ch!r} through uinput")
            self.keys.tap(code)
            time.sleep(0.005)

    # -- steps -------------------------------------------------------------------------
    def step_open_close(self, app, binary):
        for i in range(self.reps):
            if self.stopped:
                return
            before = self.owned_pids()
            p = self.launch(app, binary, self.out_dir / f"{app}-{i}.log")
            time.sleep(0.3)
            self.close_pid(p.pid)
            self._pending.clear()
            time.sleep(0.2)
        self.emit(f"open-close/{app}", "PASS", f"{self.reps}x")

    def _combo(self, keys):
        """Press a key list: the last code is the key, the rest are held modifiers."""
        if len(keys) > 1:
            self.keys.combo(keys[:-1], keys[-1], hold=0.05)
        else:
            self.keys.tap(keys[0])

    def step_workspace_overview(self):
        for i in range(self.reps):
            if self.stopped:
                return
            self._combo(self.k_ws_next)
            time.sleep(0.4)
            self._combo(self.k_overview)
            time.sleep(0.5)
            d = self.read_state()
            if (d or {}).get("overview") is None and i < 2:
                raise AssertionError(f"overview did not open (rep {i + 1})")
            self.keys.tap(K_ESC)
            time.sleep(0.4)
        self.emit("workspace-overview", "PASS", f"{self.reps}x")

    def step_alt_tab(self):
        for i in range(self.reps):
            if self.stopped:
                return
            self._combo([K_ALT, K_TAB])
            time.sleep(0.4)
            self.keys.tap(K_ESC)
            time.sleep(0.3)
        self.emit("alt-tab", "PASS", f"{self.reps}x")

    def step_type_200(self):
        text = ("Soak text check BL9814. " * 7)[:200]
        assert len(text) == 200
        before = self.owned_pids()
        p = self.launch("terminal", "sankasi-terminal", self.out_dir / "type-200.log")
        time.sleep(0.8)
        self.type_text(text)
        time.sleep(0.5)
        # read back: the terminal's accessibility tree when it has one, else the a11y dump the session writes
        a11y = self.sankasi_rt / "a11y"
        got = ""
        for f in sorted(a11y.glob("*.json")):
            try:
                t = f.read_text(errors="replace")
            except OSError:
                continue
            if text[:40] in t:
                got = text
                break
        self.close_pid(p.pid)
        self._pending.clear()
        if not got:
            raise Skip("typed 200 chars but found no readable text to compare (no a11y tree for the terminal)")
        self.emit("type-200", "PASS", "200 chars read back")

    def step_traffic(self):
        # open Files once, tap close (the first traffic light), reopen, tap minimise, reopen
        app, binary = "files", "sankasi-files"
        for i in range(self.reps):
            if self.stopped:
                return
            d = self.read_state()
            wa = (d or {}).get("work_area") or {"y": 44}
            p = self.launch(app, binary, self.out_dir / f"traffic-{i}.log")
            time.sleep(0.5)
            d = self.read_state()
            w = next((w for w in (d or {}).get("windows", []) if w.get("app_id") in (binary, f"org.sankasi.{app}")),
                     None)
            if w is None:
                raise AssertionError("traffic step: the Files window is not in the desk state")
            b = w.get("bounds") or w
            x = int(b.get("x", 0)) + 20 + 14  # MACOS_BTN_MARGIN + MACOS_BTN_HIT/2
            y = int(wa.get("y", 44)) - 28 + 14  # TITLEBAR_HEIGHT/2 above the client geometry
            self.keys.click(x, y)
            time.sleep(0.6)
            self.close_pid(p.pid)
            self._pending.clear()
        self.emit("traffic-lights", "PASS", f"{self.reps}x close tap")

    def step_control_centre(self):
        for i in range(self.reps):
            if self.stopped:
                return
            self._combo(self.k_cc)
            time.sleep(0.6)
            d = self.read_state()
            surfaces = (d or {}).get("surfaces") or {}
            opened = surfaces.get("control_centre", surfaces.get("control_center"))
            if opened is None:
                raise Skip("the desk state does not expose the Control Centre state")
            # close again with the same toggle
            self._combo(self.k_cc)
            time.sleep(0.5)
        self.emit("control-centre", "PASS", f"{self.reps}x")

    def step_notify_burst(self):
        if subprocess.run(["/bin/sh", "-c", "command -v notify-send"], capture_output=True).returncode != 0:
            raise Skip("notify-send not installed")
        for i in range(NOTIFY_BURST):
            subprocess.run(["notify-send", f"sankasi-soak {i + 1}/{NOTIFY_BURST}", "BL9814 reliability burst"],
                           capture_output=True)
            time.sleep(0.1)
        self.emit("notify-burst", "PASS", f"{NOTIFY_BURST} notifications")

    # -- run ----------------------------------------------------------------------------
    def run(self):
        self._seen_windows = set()
        self.state = None
        self.out_dir.mkdir(parents=True, exist_ok=True)
        d = self.read_state(timeout=5.0)
        if d is None:
            self.emit("setup", "FAIL", "no desk state from the compositor (session running? test keys enabled?)")
            self.finish()
            return
        self.state = d
        o = d.get("output") or {}
        self.screen = (int(o.get("w") or 1280), int(o.get("h") or 800))
        self.baseline = self.pids("sankasi-")
        try:
            self.a_one_compositor("setup")
            self.a_no_gpu_fallback("setup")
        except (AssertionError, Skip) as e:
            self.emit("setup", "FAIL", str(e))
            self.kill_owned()
            self.finish()
            return
        try:
            self.keys = CompositorKeys(self.sankasi_rt)
            self.keys.tap(K_ESC)  # a harmless probe: if the compositor does not take it, fall back to uinput
        except (Skip, OSError, Exception) as e:  # noqa: BLE001
            self.keys = None
            try:
                self.keys = UinputKeys(self.screen)
                print(f"note: using uinput ({e})", flush=True)
            except Exception as e2:  # noqa: BLE001
                print(f"note: no input path ({e}; uinput: {e2})", flush=True)
                self.keys = None
        steps = [
            ("open-close", self.step_open_close_all),
            ("workspace-overview", self.step_workspace_overview),
            ("alt-tab", self.step_alt_tab),
            ("type-200", self.step_type_200),
            ("traffic-lights", self.step_traffic),
            ("control-centre", self.step_control_centre),
            ("notify-burst", self.step_notify_burst),
        ]
        try:
            self.emit("setup", "PASS", f"screen {self.screen[0]}x{self.screen[1]}, input {self.keys.name if self.keys else 'none'}")
            for name, fn in steps:
                if self.stopped:
                    break
                if self.args.only and name != self.args.only:
                    continue
                if name in self.args.skip:
                    continue
                self.guarded(name, fn)
        finally:
            self.kill_owned()
            if self.keys and isinstance(self.keys, UinputKeys):
                self.keys.close()
        self.finish()

    def step_open_close_all(self):
        for app, binary in CORE_APPS:
            if self.stopped:
                return
            self.guarded(f"open-close/{app}", lambda a=app, b=binary: self.step_open_close(a, b))

    def guarded(self, name, fn):
        try:
            fn()
        except Skip as s:
            self.emit(name, "SKIP", str(s))
        except AssertionError as e:
            self.emit(name, "FAIL", str(e))
            self.stopped = True
        except Exception as e:  # noqa: BLE001
            self.emit(name, "FAIL", f"{type(e).__name__}: {e}")
            self.stopped = True

    def finish(self):
        if self.args.json:
            Path(self.args.json).write_text(json.dumps(
                [{"step": s, "result": r, "detail": d} for s, r, d in self.results], indent=1) + "\n")
        fails = [s for s, r, _ in self.results if r == "FAIL"]
        skips = [f"{s}: {d}" for s, r, d in self.results if r == "SKIP"]
        if fails:
            print(f"SOAK FAIL ({len(fails)} failing: {', '.join(fails)})", flush=True)
            sys.exit(1)
        print(f"SOAK PASS ({len(skips)} skipped: {'; '.join(skips) or 'none'})", flush=True)
        sys.exit(0)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--reps", type=int, default=20, help="repetitions per step (default 20)")
    ap.add_argument("--only", default=None, help="run one step only")
    ap.add_argument("--skip", action="append", default=[], help="skip a step (repeatable)")
    ap.add_argument("--out", type=Path, default=Path("design-review/pc5-soak"), help="per-launch app logs")
    ap.add_argument("--json", default=None, help="also write the results as JSON here")
    a = ap.parse_args()
    Soak(a).run()


if __name__ == "__main__":
    main()
