#!/usr/bin/env python3
"""Files Empty Trash on PC3. Files runs with XDG_DATA_HOME pointing at a scratch dir, so its Trash is a throwaway
($XDG_DATA_HOME/Trash with 3 files + .trashinfo) and the real Trash is never touched. In the Trash view the header shows
the Empty Trash button (control `TrashEmpty`); clicking it opens the confirmation sheet (debug `dialog=true`); Cancel
keeps all 3 files on disk; the second time Erase (`TrashEmptyConfirm`) empties files/ and info/ on disk."""
import os
import shutil
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from files_fx_lib import Files

HOME = os.path.expanduser("~")
DATA = f"{HOME}/files-trash-test-data"
FILES = f"{DATA}/Trash/files"
INFO = f"{DATA}/Trash/info"
shutil.rmtree(DATA, ignore_errors=True)
os.makedirs(FILES)
os.makedirs(INFO)
for i in range(3):
    open(f"{FILES}/gone{i}.txt", "w").write("x")
    open(f"{INFO}/gone{i}.txt.trashinfo", "w").write("[Trash Info]\nPath=/tmp/x\nDeletionDate=2026-11-26T10:00:00\n")
f = Files("files-empty-trash", FILES, env={"XDG_DATA_HOME": DATA})
try:
    err = f.start()
    if err:
        print(f"FAIL files-empty-trash {err}")
        raise SystemExit
    if "TrashEmpty" not in f.controls():
        f.fail("header button", f"no TrashEmpty control in the Trash view (got {sorted(f.controls())[:14]})")
    f.shot("empty-trash-header")
    f.act("Empty Trash opens the sheet", "TrashEmpty", lambda s: s["dialog"] == "true")
    f.shot("empty-trash-sheet")
    if len(os.listdir(FILES)) != 3:
        f.fail("sheet asks first", f"files already erased before confirming: {os.listdir(FILES)}")
    f.act("Cancel closes it", "TrashEmptyCancel", lambda s: s["dialog"] == "false")
    if len(os.listdir(FILES)) != 3:
        f.fail("cancel keeps files", f"{os.listdir(FILES)}")
    else:
        f.passed.append("Cancel kept the 3 files")
    f.act("Empty Trash again", "TrashEmpty", lambda s: s["dialog"] == "true")
    f.act("Erase confirms", "TrashEmptyConfirm", lambda s: s["dialog"] == "false")
    left, info = os.listdir(FILES), os.listdir(INFO)
    if left or info:
        f.fail("erased on disk", f"files={left} info={info}")
    else:
        f.passed.append("files/ and info/ are empty on disk")
finally:
    f.stop()
    shutil.rmtree(DATA, ignore_errors=True)
print(f.verdict())
