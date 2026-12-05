#!/usr/bin/env python3
"""A portal client that behaves like an app: it keeps its D-Bus connection for as long as its request or share lives. (A
`gdbus call` exits as soon as the method returns, and xdg-desktop-portal closes the request of a caller that has gone: the
file dialog would be killed the moment it opened.) Used by check-portal-filechooser.sh and check-portal-screencast.sh.

  portal_app.py filechooser OUT TITLE FOLDER     OpenFile; OUT gets {"code": N, "uris": [...]} when the Response comes
  portal_app.py screencast OUT TYPES              CreateSession, SelectSources, Start; OUT is rewritten at each step:
                                                  {"phase": "session|selected|started|closed|failed", "code": N, "node": id, ...}
                                                  and the share is held until OUT.stop exists, the session closes, or 150 s pass
"""
import json
import os
import sys
import time

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib  # noqa: E402

conn = Gio.bus_get_sync(Gio.BusType.SESSION, None)
responses = {}
closed = []


def on_response(_c, _s, path, _i, _sig, params, *_a):
    code, res = params.unpack()
    responses[path.rsplit("/", 1)[-1]] = (code, res)


def on_closed(*_a):
    closed.append(time.time())


conn.signal_subscribe(None, "org.freedesktop.portal.Request", "Response", None, None, Gio.DBusSignalFlags.NONE, on_response)
conn.signal_subscribe(None, "org.freedesktop.portal.Session", "Closed", None, None, Gio.DBusSignalFlags.NONE, on_closed)


def call(iface, method, sig, args):
    return conn.call_sync("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", iface, method, GLib.Variant(sig, args), None, Gio.DBusCallFlags.NONE, -1, None)


def pump(seconds):
    ctx = GLib.MainContext.default()
    end = time.time() + seconds
    while time.time() < end:
        while ctx.iteration(False):
            pass
        time.sleep(0.02)


def wait(token, timeout):
    ctx = GLib.MainContext.default()
    end = time.time() + timeout
    while token not in responses and time.time() < end:
        while ctx.iteration(False):
            pass
        time.sleep(0.02)
    return responses.get(token)


def write(out, obj):
    tmp = out + ".tmp"
    with open(tmp, "w") as f:
        json.dump(obj, f)
    os.replace(tmp, out)


def filechooser(out, title, folder):
    opts = {"handle_token": GLib.Variant("s", "pafc"), "current_folder": GLib.Variant("ay", folder.encode() + b"\0")}
    call("org.freedesktop.portal.FileChooser", "OpenFile", "(ssa{sv})", ("", title, opts))
    r = wait("pafc", 120)
    if r is None:
        write(out, {"code": -1, "why": "no Response"})
        return
    code, res = r
    write(out, {"code": code, "uris": res.get("uris", [])})


def screencast(out, types):
    sess_tok = "pasess"
    call("org.freedesktop.portal.ScreenCast", "CreateSession", "(a{sv})", ({"handle_token": GLib.Variant("s", "pacs"), "session_handle_token": GLib.Variant("s", sess_tok)},))
    r = wait("pacs", 15)
    if not r or r[0] != 0:
        write(out, {"phase": "failed", "step": "CreateSession", "code": r[0] if r else -1})
        return
    session = r[1]["session_handle"]
    write(out, {"phase": "session", "session": session})
    call("org.freedesktop.portal.ScreenCast", "SelectSources", "(oa{sv})", (session, {"handle_token": GLib.Variant("s", "pass"), "types": GLib.Variant("u", types), "cursor_mode": GLib.Variant("u", 2)}))
    r = wait("pass", 15)
    if not r or r[0] != 0:
        write(out, {"phase": "failed", "step": "SelectSources", "code": r[0] if r else -1})
        return
    write(out, {"phase": "selected", "session": session})
    call("org.freedesktop.portal.ScreenCast", "Start", "(osa{sv})", (session, "", {"handle_token": GLib.Variant("s", "past")}))
    write(out, {"phase": "starting", "session": session})
    r = wait("past", 90)
    if not r:
        write(out, {"phase": "failed", "step": "Start", "code": -1, "why": "no Response"})
        return
    code, res = r
    if code != 0:
        write(out, {"phase": "failed", "step": "Start", "code": code})
        return
    streams = res.get("streams", [])
    write(out, {"phase": "started", "session": session, "node": streams[0][0] if streams else None, "streams": [[s[0], {k: str(v) for k, v in s[1].items()}] for s in streams]})
    end = time.time() + 150
    while time.time() < end and not os.path.exists(out + ".stop") and not closed:
        pump(0.2)
    if closed:
        write(out, {"phase": "closed", "session": session})
    else:
        try:
            conn.call_sync("org.freedesktop.portal.Desktop", session, "org.freedesktop.portal.Session", "Close", None, None, Gio.DBusCallFlags.NONE, 5000, None)
        except Exception:
            pass
        write(out, {"phase": "closed-by-app", "session": session})


if __name__ == "__main__":
    kind, out = sys.argv[1], sys.argv[2]
    try:
        os.remove(out + ".stop")
    except OSError:
        pass
    if kind == "filechooser":
        filechooser(out, sys.argv[3], sys.argv[4])
    else:
        screencast(out, int(sys.argv[3]))
