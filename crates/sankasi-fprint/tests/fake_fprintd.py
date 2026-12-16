#!/usr/bin/env python3
"""A fake fprintd (net.reactivated.Fprint) on a private bus, for tests/fprintd_bus.rs.

usage: fake_fprintd.py BUS_ADDRESS STATE_DIR
State files in STATE_DIR: enrolled.json (list of finger ids), nodevice (exists: no reader), verify-script (one result per line, consumed per
VerifyStart; default verify-match), enroll-script (one result per line, default stage-passed x2 then completed).
"""
import json
import os
import sys

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.bus.BusConnection(sys.argv[1])
state = sys.argv[2]
name = dbus.service.BusName("net.reactivated.Fprint", bus)

def read(path, default):
    try:
        with open(os.path.join(state, path)) as f:
            return f.read()
    except OSError:
        return default

def enrolled():
    return json.loads(read("enrolled.json", "[]"))

def save(v):
    with open(os.path.join(state, "enrolled.json"), "w") as f:
        f.write(json.dumps(v))

def pop_script(name, default):
    lines = [l for l in read(name, "").split("\n") if l]
    if not lines:
        return default
    rest = lines[1:]
    with open(os.path.join(state, name), "w") as f:
        f.write("\n".join(rest))
    return lines[0].split(",")

class Manager(dbus.service.Object):
    @dbus.service.method("net.reactivated.Fprint.Manager", out_signature="o")
    def GetDefaultDevice(self):
        if os.path.exists(os.path.join(state, "nodevice")):
            raise dbus.exceptions.DBusException("No devices available", name="net.reactivated.Fprint.Error.NoSuchDevice")
        return dbus.ObjectPath("/net/reactivated/Fprint/Device/0")

class Device(dbus.service.Object):
    claimed = None
    pending = None

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="ss", out_signature="v")
    def Get(self, iface, prop):
        return {"name": dbus.String("Fake fingerprint sensor"), "num-enroll-stages": dbus.Int32(3), "scan-type": dbus.String("press")}[prop]

    @dbus.service.method("net.reactivated.Fprint.Device", in_signature="s")
    def Claim(self, user):
        self.claimed = user

    @dbus.service.method("net.reactivated.Fprint.Device")
    def Release(self):
        self.claimed = None

    @dbus.service.method("net.reactivated.Fprint.Device", in_signature="s", out_signature="as")
    def ListEnrolledFingers(self, user):
        f = enrolled()
        if not f:
            raise dbus.exceptions.DBusException("No fingerprints enrolled", name="net.reactivated.Fprint.Error.NoEnrolledPrints")
        return dbus.Array(f, signature="s")

    @dbus.service.method("net.reactivated.Fprint.Device", in_signature="s")
    def DeleteEnrolledFingers(self, user):
        save([])

    @dbus.service.method("net.reactivated.Fprint.Device", in_signature="s")
    def EnrollStart(self, finger):
        results = ["enroll-stage-passed", "enroll-stage-passed", "enroll-completed"]
        scripted = pop_script("enroll-script", None)
        if scripted:
            results = scripted
        def step(i=[0]):
            r = results[i[0]]
            i[0] += 1
            done = r in ("enroll-completed",) or r.startswith("enroll-failed") or r in ("enroll-data-full", "enroll-disconnected", "enroll-unknown-error")
            if r == "enroll-completed":
                f = enrolled()
                if finger not in f:
                    f.append(finger)
                save(f)
            self.EnrollStatus(r, done)
            return i[0] < len(results) and not done
        GLib.timeout_add(60, step)

    @dbus.service.method("net.reactivated.Fprint.Device")
    def EnrollStop(self):
        pass

    @dbus.service.method("net.reactivated.Fprint.Device", in_signature="s")
    def VerifyStart(self, finger):
        r = pop_script("verify-script", ["verify-match"])[0]
        def fire():
            self.VerifyStatus(r, not r.startswith("verify-retry"))
            return False
        GLib.timeout_add(80, fire)

    @dbus.service.method("net.reactivated.Fprint.Device")
    def VerifyStop(self):
        pass

    @dbus.service.signal("net.reactivated.Fprint.Device", signature="sb")
    def EnrollStatus(self, result, done):
        pass

    @dbus.service.signal("net.reactivated.Fprint.Device", signature="sb")
    def VerifyStatus(self, result, done):
        pass

Manager(bus, "/net/reactivated/Fprint/Manager")
Device(bus, "/net/reactivated/Fprint/Device/0")
GLib.MainLoop().run()
