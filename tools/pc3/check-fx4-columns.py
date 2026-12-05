#!/usr/bin/env python3
"""FX4 column view on PC3: the column button (and Ctrl+3) switches Files to columns (debug `view=columns`); Down selects a
folder and its contents open as a second column (`col_n`), Right goes into it and selects its first row, Left goes back,
the button returns to the list. grim screenshot of the open columns is the evidence."""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from files_fx_lib import Files

HOME = os.path.expanduser("~")
TEST = f"{HOME}/files-fx4-test"
f = Files("files-fx4-columns", TEST)
os.makedirs(f"{TEST}/alpha/inner", exist_ok=True)
open(f"{TEST}/alpha/inner/deep.txt", "w").write("d")
open(f"{TEST}/alpha/a1.txt", "w").write("a")
os.makedirs(f"{TEST}/beta", exist_ok=True)
open(f"{TEST}/zfile.txt", "w").write("z")
try:
    err = f.start()
    if err:
        print(f"FAIL files-fx4-columns {err}")
        raise SystemExit
    f.act("Column button", "ViewColumns", lambda s: s["view"] == "columns")
    f.keys("Down selects the first folder", ["Down"], lambda s: s["col_sel"] == "alpha" and int(s["col_n"]) == 2)
    f.shot("fx4-columns-two")
    f.keys("Right enters it", ["Right"], lambda s: s["col_sel"] == "inner" and int(s["col_n"]) == 3 and int(s["col_active"]) == 1)
    f.shot("fx4-columns-three")
    f.keys("Left goes back to the parent column", ["Left"], lambda s: int(s["col_active"]) == 0)
    f.keys("Ctrl+1 list", ["--ctrl", "1"], lambda s: s["view"] == "list")
    f.keys("Ctrl+3 columns", ["--ctrl", "3"], lambda s: s["view"] == "columns")
    f.act("Column button returns to the list", "ViewColumns", lambda s: s["view"] == "list")
finally:
    f.stop()
print(f.verdict())
