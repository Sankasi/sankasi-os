#!/usr/bin/env python3
"""FX15 filter chips + toolbar balance (27 Nov review #8) on PC3. Clicking the search field shows the chip strip (controls
`Chip_Kind_*`); the Images chip narrows the listing (debug `entries=`), All restores it, Folders lists only folders; the
"Over 1 MB" toggle keeps only the big file. The toolbar is balanced: the search pill's centre is not pushed past 80% of the
window width and the Sort button is to its right. grim screenshot of the open chips is the evidence."""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from files_fx_lib import Files

HOME = os.path.expanduser("~")
TEST = f"{HOME}/files-fx15-test"
f = Files("files-fx15-chips", TEST)
os.makedirs(f"{TEST}/sub", exist_ok=True)
for n in ("a.png", "b.png"):
    open(f"{TEST}/{n}", "w").write("x")
for n in ("c.txt", "d.txt", "e.txt"):
    open(f"{TEST}/{n}", "w").write("x")
open(f"{TEST}/big.bin", "wb").write(b"\0" * (2 * 1024 * 1024))
try:
    err = f.start()
    if err:
        print(f"FAIL files-fx15-chips {err}")
        raise SystemExit
    ctl = f.controls()
    w = f.bounds["w"]
    if "Search" in ctl and "SortCycle" in ctl:
        if not (ctl["Search"][0] < 0.8 * w and ctl["Search"][0] < ctl["SortCycle"][0]):
            f.fail("toolbar balance", f"Search centre x={ctl['Search'][0]} of window {w}, Sort x={ctl['SortCycle'][0]}")
        else:
            f.passed.append("toolbar balanced")
    f.act("Search opens the chip strip", "Search", lambda s: s["search"] == "true")
    if "Chip_Kind_Images" not in f.controls():
        f.fail("chips drawn", f"no Chip_Kind_Images control (got {sorted(f.controls())[:20]})")
    f.shot("fx15-chips")
    f.act("Images chip", "Chip_Kind_Images", lambda s: int(s["entries"]) == 3)  # sub + 2 png
    f.act("All chip", "Chip_Kind_Any", lambda s: int(s["entries"]) == 7)
    f.act("Folders chip", "Chip_Kind_Folders", lambda s: int(s["entries"]) == 1)
    f.act("All again", "Chip_Kind_Any", lambda s: int(s["entries"]) == 7)
    f.act("Over 1 MB", "Chip_Large", lambda s: int(s["entries"]) == 2)  # sub + big.bin
finally:
    f.stop()
print(f.verdict())
