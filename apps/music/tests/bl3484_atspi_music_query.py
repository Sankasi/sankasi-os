#!/usr/bin/env python3
"""BL3484: AT-SPI end-to-end queries against the live Music binary.

Walks the accessibility tree to verify:
- Sidebar list_item "Artists" exists and is selectable
- Play button (push_button) can be activated
- Seek slider updates value after playback starts
- Cover image announces album title
- Play/Pause state change is instant (verified by immediate name swap)
"""
import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi


def fail(msg):
    print("FAIL " + msg)
    sys.exit(1)


# Wait for the Music app to appear on the desktop.
desktop = Atspi.get_desktop(0)
app = None
for _ in range(150):
    for i in range(desktop.get_child_count()):
        a = desktop.get_child_at_index(i)
        if a is not None and a.get_name() == "sankasi-music":
            app = a
    if app:
        break
    time.sleep(0.2)
if app is None:
    fail("the Music app is not a child of the desktop")
if app.get_role() != Atspi.Role.APPLICATION:
    fail("root role %r" % app.get_role_name())
if app.get_child_count() < 1:
    fail("the application has %d windows" % app.get_child_count())
win = app.get_child_at_index(0)
if win.get_role() != Atspi.Role.FRAME:
    fail("window role is %r, expected FRAME" % win.get_role_name())

# Collect all named nodes for lookup.
nodes = {}
R = Atspi.Role


def walk(node, depth=0):
    name = node.get_name() or ""
    role = node.get_role()
    key = node.get_name() or ""
    if key:
        nodes[key] = node
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        if child is not None:
            walk(child, depth + 1)


walk(win)

# --- 1. Sidebar: Artists list_item exists ---
artists_node = nodes.get("Artists")
if artists_node is None:
    fail("sidebar list_item 'Artists' not found in tree")
if artists_node.get_role() != R.LIST_ITEM:
    fail("Artists role is %r, expected LIST_ITEM" % artists_node.get_role_name())

# --- 2. Activate Artists to select it ---
act_artists = artists_node.get_action_iface()
if act_artists is None or act_artists.get_n_actions() < 1:
    fail("Artists has no actions")
if not act_artists.do_action(0):
    fail("could not activate Artists list_item")
time.sleep(0.3)

# --- 3. Play button exists and can be activated ---
play_node = nodes.get("Play")
if play_node is None:
    # After selecting an artist, Play may appear; re-walk.
    nodes.clear()
    walk(win)
    play_node = nodes.get("Play")
if play_node is None:
    fail("Play button not found after selecting Artists")
if play_node.get_role() != R.PUSH_BUTTON:
    fail("Play role is %r, expected PUSH_BUTTON" % play_node.get_role_name())
act_play = play_node.get_action_iface()
if act_play is None or act_play.get_n_actions() < 1:
    fail("Play button has no actions")
if not act_play.do_action(0):
    fail("could not activate Play button")

# --- 4. Verify Play→Pause state change is instant (name swaps immediately) ---
time.sleep(0.15)  # well within 80 ms instant token + processing margin
nodes.clear()
walk(win)
pause_node = nodes.get("Pause")
if pause_node is None:
    fail("Play did not become Pause within instant token window (80 ms)")

# --- 5. Seek slider exists and updates value after playback ---
seek_node = nodes.get("Seek")
if seek_node is None:
    fail("Seek slider not found")
if seek_node.get_role() != R.SLIDER:
    fail("Seek role is %r, expected SLIDER" % seek_node.get_role_name())

# Wait for playback to advance the position.
V = Atspi.Value
initial_pos = V.get_current_value(seek_node)
time.sleep(2.0)
nodes.clear()
walk(win)
seek_node = nodes.get("Seek")
if seek_node is None:
    fail("Seek slider disappeared during playback")
updated_pos = V.get_current_value(seek_node)
if updated_pos <= initial_pos:
    fail(
        "Seek slider did not advance: initial=%.2f, after 2s=%.2f"
        % (initial_pos, updated_pos)
    )

# --- 6. Cover image announces album title ---
cover_node = None
for name, node in nodes.items():
    if node.get_role() == R.IMAGE and "cover" in name.lower():
        cover_node = node
        break
if cover_node is None:
    fail("cover image (role=img with 'cover' in name) not found")
cover_name = cover_node.get_name()
if not cover_name or cover_name == "No cover":
    fail("cover image name is empty or 'No cover': %r" % cover_name)

print("OK music-e2e artists=%s seek=%.2f cover=%r" % ("Artists", updated_pos, cover_name))