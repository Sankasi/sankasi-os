#!/usr/bin/env python3
"""A small StatusNotifierItem + com.canonical.dbusmenu test app (Gio only: python3-gi, no python3-dbus).

    sni-test-app.py LOGFILE [TITLE [NAME_SUFFIX]]

Owns org.example.SniTestApp on the session bus, serves /StatusNotifierItem (a 22x22 green pixmap icon, Status Active, a
menu at /MenuBar) and the menu (Say hello, a separator, a check item, Quit), registers with
org.kde.StatusNotifierWatcher, and appends one line to LOGFILE per call it receives:
    activate, context-menu, secondary-activate, scroll, menu-click ID LABEL, quit
Quitting through the menu exits the app. Used by tools/pc3/check-tb-sni-tray.sh and the host's headless test."""
import sys

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

LOG = sys.argv[1] if len(sys.argv) > 1 else "/tmp/sni-test-app.log"
TITLE = sys.argv[2] if len(sys.argv) > 2 else "SNI Test App"
NAME = "org.example.SniTestApp" + (sys.argv[3] if len(sys.argv) > 3 else "")
LOOP = GLib.MainLoop()
state = {"checked": 0}


def log(line):
    with open(LOG, "a") as f:
        f.write(line + "\n")


ITEM_XML = """
<node>
  <interface name="org.kde.StatusNotifierItem">
    <property name="Category" type="s" access="read"/>
    <property name="Id" type="s" access="read"/>
    <property name="Title" type="s" access="read"/>
    <property name="Status" type="s" access="read"/>
    <property name="IconName" type="s" access="read"/>
    <property name="IconPixmap" type="a(iiay)" access="read"/>
    <property name="ItemIsMenu" type="b" access="read"/>
    <property name="Menu" type="o" access="read"/>
    <method name="Activate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
    <method name="SecondaryActivate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
    <method name="ContextMenu"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
    <method name="Scroll"><arg type="i" direction="in"/><arg type="s" direction="in"/></method>
  </interface>
</node>"""

MENU_XML = """
<node>
  <interface name="com.canonical.dbusmenu">
    <method name="GetLayout">
      <arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="as" direction="in"/>
      <arg type="u" direction="out"/><arg type="(ia{sv}av)" direction="out"/>
    </method>
    <method name="Event">
      <arg type="i" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="in"/><arg type="u" direction="in"/>
    </method>
    <method name="AboutToShow"><arg type="i" direction="in"/><arg type="b" direction="out"/></method>
    <property name="Version" type="u" access="read"/>
    <property name="Status" type="s" access="read"/>
  </interface>
</node>"""


def pixmap():
    w = h = 22
    px = []
    for y in range(h):
        for x in range(w):
            edge = x in (0, w - 1) or y in (0, h - 1)
            px += [255, 255, 255, 255] if edge else [255, 40, 200, 80]  # A R G B: white frame, green fill
    return GLib.Variant("a(iiay)", [(w, h, px)])


def item_prop(conn, sender, path, iface, name):
    return {
        "Category": GLib.Variant("s", "ApplicationStatus"),
        "Id": GLib.Variant("s", "sni-test-app"),
        "Title": GLib.Variant("s", TITLE),
        "Status": GLib.Variant("s", "Active"),
        "IconName": GLib.Variant("s", "applications-other"),
        "IconPixmap": pixmap(),
        "ItemIsMenu": GLib.Variant("b", False),
        "Menu": GLib.Variant("o", "/MenuBar"),
    }.get(name)


def item_call(conn, sender, path, iface, method, params, inv):
    log({"Activate": "activate", "ContextMenu": "context-menu", "SecondaryActivate": "secondary-activate", "Scroll": "scroll"}[method])
    inv.return_value(None)


def node(i, props, kids=()):
    return GLib.Variant("(ia{sv}av)", (i, props, list(kids)))


def layout():
    kids = [
        node(1, {"label": GLib.Variant("s", "_Say hello")}),
        node(2, {"type": GLib.Variant("s", "separator")}),
        node(3, {"label": GLib.Variant("s", "Check me"), "toggle-type": GLib.Variant("s", "checkmark"), "toggle-state": GLib.Variant("i", state["checked"])}),
        node(4, {"label": GLib.Variant("s", "Quit SNI test")}),
    ]
    return GLib.Variant("(u(ia{sv}av))", (1, (0, {}, kids)))


LABELS = {1: "Say hello", 3: "Check me", 4: "Quit SNI test"}


def menu_call(conn, sender, path, iface, method, params, inv):
    if method == "GetLayout":
        inv.return_value(layout())
    elif method == "AboutToShow":
        inv.return_value(GLib.Variant("(b)", (False,)))
    elif method == "Event":
        i, ev, _data, _ts = params.unpack()
        if ev == "clicked":
            log("menu-click %d %s" % (i, LABELS.get(i, "?")))
            if i == 3:
                state["checked"] = 1 - state["checked"]
            if i == 4:
                log("quit")
                GLib.idle_add(LOOP.quit)
        inv.return_value(None)


def menu_prop(conn, sender, path, iface, name):
    return {"Version": GLib.Variant("u", 3), "Status": GLib.Variant("s", "normal")}.get(name)


def on_bus(conn, name):
    conn.register_object("/StatusNotifierItem", Gio.DBusNodeInfo.new_for_xml(ITEM_XML).interfaces[0], item_call, item_prop, None)
    conn.register_object("/MenuBar", Gio.DBusNodeInfo.new_for_xml(MENU_XML).interfaces[0], menu_call, menu_prop, None)


def on_name(conn, name):
    try:
        conn.call_sync("org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher", "org.kde.StatusNotifierWatcher",
                       "RegisterStatusNotifierItem", GLib.Variant("(s)", (NAME,)), None, Gio.DBusCallFlags.NONE, 5000, None)
        log("registered")
    except GLib.Error as e:
        log("register failed: %s" % e.message)


Gio.bus_own_name(Gio.BusType.SESSION, NAME, Gio.BusNameOwnerFlags.NONE, on_bus, on_name, lambda *_: None)
LOOP.run()
