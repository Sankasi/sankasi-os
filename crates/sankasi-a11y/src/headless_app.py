#!/usr/bin/env python3
"""A screen reader's view of one app on a private accessibility bus (python3-gi, Atspi 2.0): finds the app under the desktop, walks every
control, checks that each expected (role, name) is there with sane extents, and presses the named control through the Action interface."""
import json
import os
import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi


def fail(m):
    print("FAIL " + m); sys.exit(1)

app_name = os.environ["APP"]
expect = [tuple(e) for e in json.loads(os.environ["EXPECT"])]
press = os.environ.get("PRESS", "")
desktop = Atspi.get_desktop(0)
app = None
for _ in range(150):
    for i in range(desktop.get_child_count()):
        a = desktop.get_child_at_index(i)
        if a is not None and a.get_name() == app_name:
            app = a
    if app: break
    time.sleep(0.2)
if app is None: fail("%s is not a child of the desktop" % app_name)
if app.get_role() != Atspi.Role.APPLICATION: fail("root role %r" % app.get_role_name())
if app.get_child_count() < 1: fail("no window")
win = app.get_child_at_index(0)
if win.get_role() != Atspi.Role.FRAME: fail("window role %r" % win.get_role_name())
found = []
def walk(n, depth=0):
    for i in range(n.get_child_count()):
        c = n.get_child_at_index(i)
        if c is None: continue
        found.append((c.get_role_name(), c.get_name(), c))
        if depth < 6: walk(c, depth + 1)
walk(win)
have = [(r, nm) for r, nm, _ in found]
for e in expect:
    if e not in have: fail("missing %r among %r" % (e, have))
for r, nm, c in found:
    ext = c.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
    if ext.width <= 0 or ext.height <= 0: fail("%r %r has extents %r" % (r, nm, (ext.x, ext.y, ext.width, ext.height)))
if press:
    target = [c for r, nm, c in found if nm == press]
    if not target: fail("no control named %r to press" % press)
    act = target[0].get_action_iface()
    if act is None or not act.do_action(0): fail("the press on %r was refused" % press)
print("NODES %r" % (have,))
print("OK controls=%d window=%r" % (len(found), win.get_name()))
