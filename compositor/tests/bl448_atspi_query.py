#!/usr/bin/env python3
"""BL448: libatspi client of real Settings and Files, in a private session."""
import json
import sys
import time
import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib


def wait_for(description, predicate):
    deadline = time.monotonic() + 40
    while time.monotonic() < deadline:
        while GLib.MainContext.default().pending():
            GLib.MainContext.default().iteration(False)
        result = predicate()
        if result:
            return result
        time.sleep(0.03)
    raise AssertionError("timed out: " + description)


def children(node):
    # The UI may replace a pane between ChildCount and GetChildAtIndex.
    # A removed child returns the null accessible; subsequent polls must still
    # find the complete expected tree before the assertions can pass.
    return [child for i in range(node.get_child_count())
            if (child := node.get_child_at_index(i)) is not None]


def walk(node):
    yield node
    for child in children(node):
        yield from walk(child)


def state(node, flag):
    return node.get_state_set().contains(flag)


R, S = Atspi.Role, Atspi.StateType
desktop = Atspi.get_desktop(0)
apps = {}
for name in ("sankasi-settings", "sankasi-files"):
    apps[name] = wait_for(name, lambda: next((a for a in children(desktop) if a.get_name() == name), None))
    assert apps[name].get_role() == R.APPLICATION

settings = wait_for("Settings window", lambda: next(iter(children(apps["sankasi-settings"])), None))
files = wait_for("Files window", lambda: next(iter(children(apps["sankasi-files"])), None))
for window, title in ((settings, "Settings"), (files, "Files")):
    wait_for(title + " published title", lambda: window.get_role() == R.FRAME and window.get_name() == title)
    assert all(state(window, flag) for flag in (S.ENABLED, S.SHOWING, S.VISIBLE))

settings_nodes = wait_for("Settings controls", lambda: list(walk(settings))[1:] or None)
tabs = [n for n in settings_nodes if n.get_role() == R.PAGE_TAB]
assert len(tabs) >= 5 and all(n.get_name().strip() for n in tabs)
assert tabs[1].get_component_iface().grab_focus()
wait_for("Settings sidebar focus", lambda: state(tabs[1], S.FOCUSED))

nodes = wait_for("Files controls", lambda: list(walk(files))[1:] or None)
back = next(n for n in nodes if n.get_role() == R.PUSH_BUTTON and n.get_name() == "Back")
assert all(state(back, flag) for flag in (S.VISIBLE, S.SHOWING))
# A fresh explicitly opened directory has no forward history.
forward = next(n for n in nodes if n.get_role() == R.PUSH_BUTTON and n.get_name() == "Forward")
assert not state(forward, S.ENABLED) and not state(forward, S.FOCUSABLE)
assert not forward.get_action_iface().do_action(0)
search = next(n for n in nodes if n.get_role() == R.ENTRY and n.get_name() == "Search")
assert all(state(search, flag) for flag in (S.ENABLED, S.EDITABLE, S.FOCUSABLE))
assert "Text" in search.get_interfaces(), search.get_interfaces()
assert Atspi.Text.get_text(search, 0, -1) == ""
file_list = next(n for n in nodes if n.get_role() == R.LIST)
assert file_list.get_name().startswith("Files in ")
assert not state(file_list, S.FOCUSABLE)
assert "Action" not in file_list.get_interfaces(), file_list.get_interfaces()
rows = children(file_list)
assert [r.get_name() for r in rows] == ["A readable folder", "Notes café.txt"]
for i, row in enumerate(rows):
    assert row.get_role() == R.LIST_ITEM
    assert row.get_parent().get_role() == R.LIST
    assert row.get_index_in_parent() == i
    assert all(state(row, flag) for flag in (S.ENABLED, S.VISIBLE, S.SHOWING, S.SELECTABLE, S.FOCUSABLE))
    assert Atspi.Text.get_text(row, 0, -1) == row.get_name()
    assert Atspi.Text.get_character_count(row) == len(row.get_name())
    ext = row.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
    assert ext.width > 10 and ext.height > 10
    hit = file_list.get_component_iface().get_accessible_at_point(ext.x + 2, ext.y + 2, Atspi.CoordType.WINDOW)
    assert hit is not None and hit.get_name() == row.get_name()

# Focus requests must reach the app, not just change a provider fixture.
selected_events = []
listener = Atspi.EventListener.new(lambda ev, *args: selected_events.append((ev.source.get_name(), ev.detail1)))
assert listener.register("object:state-changed:selected")
for row in rows:
    assert row.get_component_iface().grab_focus()
    wait_for("Files row focus and selection " + row.get_name(), lambda: state(row, S.FOCUSED) and state(row, S.SELECTED))
wait_for("selection state event", lambda: ("Notes café.txt", 1) in selected_events)
wait_for("previous row deselected", lambda: not state(rows[0], S.SELECTED))

# The text field gets focus after leaving the directory selection.
assert search.get_component_iface().grab_focus()
wait_for("Files search focus", lambda: state(search, S.FOCUSED))
wait_for("file row loses focus", lambda: not state(rows[1], S.FOCUSED))
assert state(rows[1], S.SELECTED), "selection must survive focus moving to the toolbar"
# A real view change rebuilds the control set: libatspi must refresh cached
# roles/names/parents rather than retaining the old list's object metadata.
toggle = next(n for n in walk(files) if n.get_name() == "Switch list and grid view")
assert toggle.get_action_iface().do_action(0)
def grid_rows():
    lists = [n for n in walk(files) if n.get_role() == R.LIST]
    if not lists:
        return None
    current = children(lists[0])
    if [r.get_name() for r in current] != ["A readable folder", "Notes café.txt"]:
        return None
    ext = current[0].get_component_iface().get_extents(Atspi.CoordType.WINDOW)
    return current if (ext.width, ext.height) == (160, 110) else None
grid = wait_for("real grid view and refreshed cache", grid_rows)
assert grid[0].get_action_iface().do_action(0)
def opened_folder():
    return next((n for n in walk(files) if n.get_role() == R.LIST
                 and n.get_name().endswith("/A readable folder") and n.get_child_count() == 0), None)
wait_for("folder activation reaches real Files directory model", opened_folder)
print("BL448_OK " + json.dumps({"settings_tabs": len(tabs), "files_rows": ["A readable folder", "Notes café.txt"], "grid_and_folder_activation": True, "selection_events": selected_events}, ensure_ascii=False), flush=True)
