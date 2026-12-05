#!/usr/bin/env python3
"""BL927: smooth resizing and control press feedback on PC3, from the compositor's own frame timeline (OR19 field capture).
 1. resize: Files is started, un-maximised, and its bottom-right corner dragged in and out over 1.5 s each, twice; every presented pass
    during the drag is judged (a dropped vblank is a gap over 1.5 refresh intervals);
 2. press: six presses on a control in the window (a sidebar row), 300 ms apart; the passes around them are judged the same way.
Run on PC3 over ssh as user sankasi with the input lock (the .sh wrapper). Outputs: PASS MO-RESIZE-PRESS <evidence> or FAIL ... / NOT-RUN ..."""
import json, os, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import wn_frame_lib as W  # noqa: E402
import mo_frames  # noqa: E402
from runtime_dir import compositor_sock, runtime_dir  # BL4451

ALLOWED = float(os.environ.get("MO_ALLOWED_DROPPED_PCT", "5"))
PERF = os.environ.get("SANKASI_PERF_DIR", runtime_dir())
TL = os.path.join(PERF, "compositor-timeline.json")


def capture(seconds):
    try:
        os.remove(TL)
    except OSError:
        pass
    json.dump({"seconds": seconds}, open(os.path.join(PERF, "compositor-timeline.request"), "w"))
    time.sleep(1.5)


def finish(name, idle_ms=250):
    for _ in range(30):
        if os.path.exists(TL) and os.path.getsize(TL) > 0:
            break
        time.sleep(1)
    else:
        raise W.Fail("no field capture written for " + name)
    dst = os.path.join(W.EVIDENCE, "mo-%s-%s.json" % (name, time.strftime("%Y%m%d-%H%M%S")))
    subprocess.run(["cp", TL, dst])
    r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "mo_frames.py"), dst, str(ALLOWED), str(idle_ms)], capture_output=True, text=True)
    return r.returncode, r.stdout.strip(), dst


def main():
    try:
        W.start("/usr/bin/sankasi-files")
        w = W.wait_window("files", 25)
        if not w:
            print("NOT-RUN MO-RESIZE-PRESS Files did not open")
            return 0
        time.sleep(2.0)
        d = W.desk()
        w = W.find("files", d)
        if w.get("maximized", True):
            # un-maximise: Super+Down, as the window shortcuts do
            W.keys("down:super", "tap:down", "up:super")
            d = W.desk()
            w = W.find("files", d)
            if w.get("maximized", True):
                print("NOT-RUN MO-RESIZE-PRESS the window stays maximised, there is no corner to drag")
                return 0
        x, y, ww, hh = int(w["x"]), int(w["y"]), int(w["w"]), int(w["h"])
        sx, sy = 1920 / d["output"]["w"], 1080 / d["output"]["h"]
        cx, cy = int((x + ww - 3) * sx), int((y + hh - 3) * sy)
        # 1. resize
        capture(14)
        for _ in range(2):
            W.sk("drag", cx, cy, cx - 360, cy - 240, 1500, timeout=30)
            time.sleep(0.4)
            W.sk("drag", cx - 360, cy - 240, cx, cy, 1500, timeout=30)
            time.sleep(0.4)
        rc1, out1, ev1 = finish("resize")
        # 2. press
        capture(8)
        px, py = int((x + 90) * sx), int((y + 190) * sy)
        for _ in range(6):
            W.sk("click", px, py)
            time.sleep(0.3)
        rc2, out2, ev2 = finish("press", 100)
        status = "PASS" if rc1 == 0 and rc2 == 0 else "FAIL"
        print("%s MO-RESIZE-PRESS resize: %s | press: %s (evidence: %s, %s)" % (status, out1.splitlines()[0] if out1 else "-", out2.splitlines()[0] if out2 else "-", ev1, ev2))
        for line in (out1 + "\n" + out2).splitlines()[1:]:
            print(line)
        return 0
    except W.Fail as e:
        print("FAIL MO-RESIZE-PRESS %s" % e)
        return 0
    finally:
        W.cleanup()


if __name__ == "__main__":
    sys.exit(main())
