#!/usr/bin/env python3
"""FX3 tab strip on PC3: Ctrl+T shows the strip with two pills and a +, clicking a pill / its close button / + works,
reads the tab count, active tab and titles from the Files debug log, grim screenshot as evidence."""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from files_fx_lib import Files

HOME = os.path.expanduser("~")
TEST = f"{HOME}/files-fx3-test"
f = Files("files-fx3-tabs", TEST)
os.makedirs(f"{TEST}/alpha", exist_ok=True)
open(f"{TEST}/a.txt", "w").write("a")
try:
    err = f.start()
    if err:
        print(f"FAIL files-fx3-tabs {err}")
        raise SystemExit
    f.keys("Ctrl+T opens a second tab", ["--ctrl", "t"], lambda s: int(s["tabs"]) == 2 and int(s["active_tab"]) == 1)
    ctl = f.controls()
    for k in ("Tab_0", "Tab_1", "TabNew"):
        if k not in ctl:
            f.fail("strip", f"control {k} not drawn (got {sorted(ctl)[:16]})")
    f.shot("fx3-tabs-two")
    f.act("Click the first tab pill", "Tab_0", lambda s: int(s["active_tab"]) == 0)
    f.act("Click the + button", "TabNew", lambda s: int(s["tabs"]) == 3)
    f.act("Close tab 0 (x)", "TabClose_0", lambda s: int(s["tabs"]) == 2)
    f.act("Close another", "TabClose_0", lambda s: int(s["tabs"]) == 1)
    if "TabNew" in f.controls():
        f.fail("strip gone", "TabNew still registered with a single tab")
finally:
    f.stop()
if f.proc:
    print(f.verdict())
