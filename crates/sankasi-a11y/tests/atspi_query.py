#!/usr/bin/env python3
"""Accerciser-style queries against the accessibility bus (python3-gi, Atspi 2.0): finds the app, walks its tree, checks roles,
names, states and extents, presses "New folder" through the Action interface and moves the focus with GrabFocus."""
import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi


def fail(msg):
    print("FAIL " + msg); sys.exit(1)

desktop = Atspi.get_desktop(0)
app = None
for _ in range(150):
    for i in range(desktop.get_child_count()):
        a = desktop.get_child_at_index(i)
        if a is not None and a.get_name() == "sankasi-files":
            app = a
    if app: break
    time.sleep(0.2)
if app is None:
    fail("the app is not a child of the desktop")
if app.get_role() != Atspi.Role.APPLICATION:
    fail("root role %r" % app.get_role_name())
if app.get_child_count() != 1:
    fail("the application has %d windows" % app.get_child_count())
win = app.get_child_at_index(0)
if win.get_role() != Atspi.Role.FRAME or win.get_name() != "Files":
    fail("window is %r %r" % (win.get_role_name(), win.get_name()))
names = []
nodes = {}
for i in range(win.get_child_count()):
    c = win.get_child_at_index(i)
    names.append((c.get_role(), c.get_name()))
    nodes[c.get_name()] = c
R = Atspi.Role
want = [(R.PUSH_BUTTON, "Back"), (R.PUSH_BUTTON, "New folder"), (R.ENTRY, "Search"), (R.PAGE_TAB, "Documents"), (R.PUSH_BUTTON, "Delete"), (R.SLIDER, "Volume"), (R.TERMINAL, "Terminal")]
if names != want:
    fail("controls %r" % (names,))
# states
def has(c, st): return c.get_state_set().contains(st)
back = nodes["Back"]
for st in (Atspi.StateType.ENABLED, Atspi.StateType.FOCUSABLE, Atspi.StateType.SHOWING, Atspi.StateType.VISIBLE):
    if not has(back, st): fail("Back lacks state %s" % st)
if has(nodes["Delete"], Atspi.StateType.ENABLED): fail("the disabled control is enabled")
if not has(nodes["Search"], Atspi.StateType.EDITABLE): fail("the entry is not editable")
# extents (window coordinates; Wayland gives no screen position)
ext = nodes["New folder"].get_component_iface().get_extents(Atspi.CoordType.WINDOW)
if (ext.x, ext.y, ext.width, ext.height) != (100, 8, 80, 28): fail("extents %r" % ((ext.x, ext.y, ext.width, ext.height),))
hit = win.get_component_iface().get_accessible_at_point(110, 20, Atspi.CoordType.WINDOW)
if hit is None or hit.get_name() != "New folder": fail("point hit %r" % (hit and hit.get_name()))
# action
act = nodes["New folder"].get_action_iface()
if act.get_n_actions() != 1 or act.get_action_name(0) != "click": fail("actions")
if not act.do_action(0): fail("do_action refused")
if nodes["Delete"].get_action_iface().do_action(0): fail("a disabled control accepted an action")
# focus
if not nodes["Search"].get_component_iface().grab_focus(): fail("grab_focus refused")
time.sleep(0.6)
if not has(nodes["Search"], Atspi.StateType.FOCUSED): fail("Search is not focused after GrabFocus")

# --- Text interface: the terminal's visible screen (Atspi.Text methods take the accessible)
term = nodes["Terminal"]
T = Atspi.Text
n = T.get_character_count(term)
screen = T.get_text(term, 0, n)
if not screen.startswith("user@host:~$ ls\nDocuments  Pictures\n"): fail("screen text %r" % screen)
first = T.get_string_at_offset(term, 3, Atspi.TextGranularity.LINE)
if first.content != "user@host:~$ ls" or first.start_offset != 0: fail("line at 3 = %r" % ((first.content, first.start_offset),))
second = T.get_text_at_offset(term, 20, Atspi.TextBoundaryType.LINE_START)
if second.content != "Documents  Pictures\n": fail("line at 20 = %r" % second.content)
if T.get_caret_offset(term) != n: fail("caret %d vs %d" % (T.get_caret_offset(term), n))
if T.get_character_at_offset(term, 0) != ord("u"): fail("character at 0")
if T.get_string_at_offset(term, 0, Atspi.TextGranularity.WORD).content != "user": fail("word at 0")
if T.get_n_selections(term) != 1: fail("n selections %d" % T.get_n_selections(term))
sel = T.get_selection(term, 0)
if (sel.start_offset, sel.end_offset) != (0, 4): fail("selection %r" % ((sel.start_offset, sel.end_offset),))
# --- Value interface: the slider
vs = nodes["Volume"]
V = Atspi.Value
if (V.get_current_value(vs), V.get_minimum_value(vs), V.get_maximum_value(vs), V.get_minimum_increment(vs)) != (30.0, 0.0, 100.0, 5.0): fail("slider values")
V.set_current_value(vs, 45.0)
time.sleep(0.6)
if V.get_current_value(vs) != 45.0: fail("the app did not take the new value")
# --- events: pressing New folder makes the terminal print a line and adds a control
import threading

from gi.repository import GLib

got = {"insert": [], "added": [], "caret": []}
def on_event(ev, *a):
    if ev.type.startswith("object:text-changed:insert"):
        got["insert"].append(ev.any_data)
    elif ev.type.startswith("object:children-changed:add"):
        got["added"].append(ev.detail1)
    elif ev.type.startswith("object:text-caret-moved"):
        got["caret"].append(ev.detail1)
listener = Atspi.EventListener.new(on_event)
for t in ("object:text-changed:insert", "object:children-changed:add", "object:text-caret-moved"):
    listener.register(t)
loop = GLib.MainLoop()
threading.Thread(target=loop.run, daemon=True).start()
time.sleep(0.5)
if not act.do_action(0): fail("do_action refused (second)")
for _ in range(60):
    if got["insert"] and got["added"] and got["caret"]: break
    time.sleep(0.1)
if not any("created folder" in str(x) for x in got["insert"]): fail("no TextChanged:insert with the new line: %r" % (got,))
if 8 not in got["added"]: fail("no ChildrenChanged:add for the new control: %r" % (got,))
if not got["caret"]: fail("no TextCaretMoved")
if win.get_child_count() != 9: fail("child count %d after the add" % win.get_child_count())
after = T.get_text(term, 0, T.get_character_count(term))
if not after.endswith("mkdir created folder\nuser@host:~$ "): fail("screen after %r" % after)
print("OK controls=%d" % len(names))
