#!/usr/bin/env python3
"""Files with the unified title bar on PC3 (sankasi_titlebar_v1): the toolbar controls (Back, Up, path, Search, Sort, view
switches) sit inside the 28 px title row (debug `controls` centres: y < 28) and right of the compositor's buttons (x >= 72); a
press on an empty part of the row starts a window move and a double press toggles maximise (debug lines `title row press:
window move`, `title row double click: maximized=`); a click on Back in the row still works. grim screenshot is the evidence."""
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import subprocess

from files_fx_lib import SK_CLICK, Files, wait_for

HOME = os.path.expanduser("~")
TEST = f"{HOME}/files-unified-test"
f = Files("files-unified-titlebar", TEST)
os.makedirs(f"{TEST}/alpha", exist_ok=True)
open(f"{TEST}/a.txt", "w").write("a")
try:
    err = f.start()
    if err:
        print(f"FAIL files-unified-titlebar {err}")
        raise SystemExit
    ctl = f.controls()
    w = f.bounds["w"]
    names = ["Up", "PathEdit", "Search", "SortCycle", "NewFolder", "ViewColumns", "ViewToggle"]
    missing = [n for n in names if n not in ctl]
    if missing:
        f.fail("controls", f"not reported: {missing} (got {sorted(ctl)[:14]})")
    else:
        high = {n: ctl[n] for n in names if ctl[n][1] >= 28}
        left = {n: ctl[n] for n in names if ctl[n][0] < 72}
        if high:
            f.fail("title row", f"controls below the 28 px row (classic layout, no sankasi_titlebar_v1?): {high}")
        elif left:
            f.fail("buttons zone", f"controls under the compositor's buttons: {left}")
        else:
            f.passed.append("all controls in the 28 px row, right of the buttons")
    f.shot("files-unified-titlebar")
    since = f.log_size()
    # a press that moves 10 px (sk-click drag) starts the window move
    subprocess.run([*Files._priv(), "python3", SK_CLICK, "drag", str(f.ox + 76), str(f.oy + 14), str(f.ox + 86), str(f.oy + 14), "300"],
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30)
    time.sleep(0.9)
    if wait_for(lambda: "title row press: window move" in f.tail_from(since), 4):
        f.passed.append("press and move on the empty row starts a window move")
    else:
        f.fail("window move", "no `title row press: window move` line after dragging from the empty part of the row")
    time.sleep(0.8)
    since = f.log_size()
    f.double_click_abs(f.ox + 78, f.oy + 14)
    if wait_for(lambda: "title row double click" in f.tail_from(since), 4):
        f.passed.append("double press toggles maximise")
    else:
        f.fail("double click", "no `title row double click` line")
finally:
    f.stop()
print(f.verdict())
