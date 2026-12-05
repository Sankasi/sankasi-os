#!/usr/bin/env python3
"""FX7 sidebar width on PC3: Files starts with the token width; dragging the sidebar edge with the real pointer changes it
(read from the debug state line `sidebar_w=`), it never goes below the minimum, and the rows still select after the drag."""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import subprocess
import time

from files_fx_lib import SK_CLICK, Files

HOME = os.path.expanduser("~")
TEST = f"{HOME}/files-fx7-test"
f = Files("files-fx7-sidebar-resize", TEST)
os.makedirs(TEST, exist_ok=True)
for n in ("a.txt", "b.txt"):
    open(f"{TEST}/{n}", "w").write(n)


def drag(x1, y1, x2, y2):
    subprocess.run([*Files._priv(), "python3", SK_CLICK, "drag", str(x1), str(y1), str(x2), str(y2), "600"],
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30)
    time.sleep(0.9)


try:
    err = f.start()
    if err:
        print(f"FAIL files-fx7-sidebar-resize {err}")
        raise SystemExit
    st = f.last_state(0)
    w0 = int(st["sidebar_w"])
    y = f.bounds["y"] + f.bounds["h"] // 2
    x0 = f.bounds["x"] + w0
    since = f.log_size()
    drag(x0, y, x0 + 80, y)
    s2 = f._expect("Drag the edge 80 px right", since, lambda s: abs(int(s["sidebar_w"]) - (w0 + 80)) <= 3, "dragging the sidebar edge", 5)
    f.shot("fx7-sidebar-wider")
    w1 = int(s2["sidebar_w"]) if s2 else w0
    since = f.log_size()
    drag(f.bounds["x"] + w1, y, f.bounds["x"] + 20, y)
    f._expect("Drag far left stops at the minimum (200)", since, lambda s: int(s["sidebar_w"]) == 200, "dragging the edge to the far left", 5)
    # a row still selects after the resize: press Down, the debug state names a selected file
    f.keys("Down selects a row", ["Down"], lambda s: s["selected"] != "none")
finally:
    f.stop()
print(f.verdict())
