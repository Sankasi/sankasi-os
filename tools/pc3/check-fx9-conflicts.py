#!/usr/bin/env python3
"""FX9/FX10 file operations on PC3, with real keys. TEST has src/a.txt (NEW) and dst/a.txt (OLD). Cut a.txt in src (Ctrl+X),
go to dst, paste (Ctrl+V): the conflict sheet opens instead of overwriting (debug `dialog=true`; dst/a.txt is still OLD on disk).
Skip keeps both files where they were. Then the same again with Keep both: dst has two files, src/a.txt is gone, and Ctrl+Z
(undo the move) puts it back in src without touching dst/a.txt. No Ctrl+C is pressed (BL410): a move uses Ctrl+X."""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from files_fx_lib import Files

HOME = os.path.expanduser("~")
TEST = f"{HOME}/files-fx9-test"
SRC, DST = f"{TEST}/src", f"{TEST}/dst"
os.makedirs(SRC, exist_ok=True)
os.makedirs(DST, exist_ok=True)
open(f"{SRC}/a.txt", "w").write("NEW")
open(f"{DST}/a.txt", "w").write("OLD")
f = Files("files-fx9-conflicts", TEST)


def read(p):
    try:
        return open(p).read()
    except OSError:
        return None


def go_into(name, expect_suffix, step):
    """From a listing of dst then src: Home selects dst; Down moves to src; Return enters the wanted one. Each key waits for
    the state line it must produce, so a lost key shows up as the step that failed, not as a wrong folder later."""
    f.press("KEY_HOME")  # no state line when dst is already the selected row, so it is not verified on its own
    if name == "src":
        f.keys(step + ": Down", ["Down"], lambda s: s["selected"] == "src")
    f.keys(step, ["Return"], lambda s: s["path"].endswith(expect_suffix))


try:
    err = f.start()
    if err:
        print(f"FAIL files-fx9-conflicts {err}")
        raise SystemExit
    # TEST lists dst (row 0) then src (row 1)
    go_into("src", "/src", "Enter src")
    f.keys("Select a.txt", ["Down"], lambda s: s["selected"] == "a.txt")
    f.keys("Cut a.txt (Ctrl+X)", ["--ctrl", "x"], lambda s: s["clip"] == "cut:1")
    f.keys("Back to the parent", ["KEY_BACKSPACE"], lambda s: s["path"].endswith("files-fx9-test"))
    go_into("dst", "/dst", "Enter dst")
    f.keys("Paste opens the conflict sheet", ["--ctrl", "v"], lambda s: s["dialog"] == "true")
    f.shot("fx9-conflict-sheet")
    if read(f"{DST}/a.txt") != "OLD":
        f.fail("no silent overwrite", f"dst/a.txt is {read(DST + '/a.txt')!r} before a choice was made")
    else:
        f.passed.append("dst/a.txt still OLD while asking")
    f.act("Skip", "ConflictSkip", lambda s: s["dialog"] == "false")
    if read(f"{DST}/a.txt") != "OLD" or read(f"{SRC}/a.txt") != "NEW":
        f.fail("skip keeps both", f"dst={read(DST + '/a.txt')!r} src={read(SRC + '/a.txt')!r}")
    else:
        f.passed.append("Skip kept both files")
    # again, now with Keep both
    f.keys("Parent again", ["KEY_BACKSPACE"], lambda s: s["path"].endswith("files-fx9-test"))
    go_into("src", "/src", "Enter src again")
    f.keys("Select a.txt again", ["Down"], lambda s: s["selected"] == "a.txt")
    f.keys("Cut a.txt again", ["--ctrl", "x"], lambda s: s["clip"] == "cut:1")
    f.keys("Parent", ["KEY_BACKSPACE"], lambda s: s["path"].endswith("files-fx9-test"))
    go_into("dst", "/dst", "Enter dst again")
    f.keys("Paste asks again", ["--ctrl", "v"], lambda s: s["dialog"] == "true")
    f.act("Keep both", "ConflictKeepBoth", lambda s: s["dialog"] == "false")
    names = sorted(os.listdir(DST))
    if len(names) != 2 or read(f"{DST}/a.txt") != "OLD" or os.path.exists(f"{SRC}/a.txt"):
        f.fail("keep both", f"dst={names} dst/a.txt={read(DST + '/a.txt')!r} src has a.txt={os.path.exists(SRC + '/a.txt')}")
    else:
        f.passed.append("Keep both: two files in dst, src/a.txt moved")
    f.shot("fx9-after-keep-both")
    f.keys("Ctrl+Z undoes the move", ["--ctrl", "z"], lambda s: True)
    if read(f"{SRC}/a.txt") != "NEW" or read(f"{DST}/a.txt") != "OLD":
        f.fail("undo move", f"src/a.txt={read(SRC + '/a.txt')!r} dst/a.txt={read(DST + '/a.txt')!r} dst={sorted(os.listdir(DST))}")
    else:
        f.passed.append("undo put a.txt back in src without touching dst/a.txt")
finally:
    f.stop()
print(f.verdict())
