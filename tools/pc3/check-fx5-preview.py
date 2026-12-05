#!/usr/bin/env python3
"""FX5/FX14 quick look on PC3: select a file, Space opens the preview pane (debug state `preview=true`), the pane follows the
selection (Down), Space closes it, Space + Escape closes it, and the pane's close button (the `PreviewClose` control)
closes it. grim screenshot of the open pane is the evidence."""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from files_fx_lib import Files

HOME = os.path.expanduser("~")
TEST = f"{HOME}/files-fx5-test"
f = Files("files-fx5-preview", TEST)
os.makedirs(f"{TEST}/folder", exist_ok=True)
open(f"{TEST}/a-note.txt", "w").write("first line of the note\nsecond line\n")
open(f"{TEST}/b-note.txt", "w").write("another file\n")
try:
    err = f.start()
    if err:
        print(f"FAIL files-fx5-preview {err}")
        raise SystemExit
    f.press("Down")
    f.keys("Space opens the pane", ["space"], lambda s: s["preview"] == "true")
    f.shot("fx5-preview-open")
    if "PreviewClose" not in f.controls():
        f.fail("pane drawn", "no PreviewClose control reported while the pane is open")
    first = f.last_state(0)["selected"]
    f.keys("Down moves the selection (pane stays open)", ["Down"], lambda s: s["selected"] != first and s["preview"] == "true")
    f.keys("Space closes the pane", ["space"], lambda s: s["preview"] == "false")
    f.keys("Space again opens it", ["space"], lambda s: s["preview"] == "true")
    f.keys("Escape closes it", ["Escape"], lambda s: s["preview"] == "false")
    f.keys("Space once more", ["space"], lambda s: s["preview"] == "true")
    f.act("Close button", "PreviewClose", lambda s: s["preview"] == "false")
finally:
    f.stop()
print(f.verdict())
