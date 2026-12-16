#!/usr/bin/env python3
"""A fake gnome-keyring Secret Service (org.freedesktop.secrets) on a private bus, for tests/bl3523_secret_service.rs.

usage: fake_secret_service.py BUS_ADDRESS STATE_DIR
It implements the calls SecretServiceKeyring makes, with gnome-keyring 48's names and signatures (checked against the real daemon with
busctl and dbus-python): Service.ReadAlias/OpenSession/SetAlias, org.gnome.keyring.InternalUnsupportedGuiltRiddenInterface
UnlockWithMasterPassword/ChangeWithMasterPassword/CreateWithMasterPassword (a wrong password raises org.gnome.keyring.Error.Denied), and the
collection's Locked property. State in STATE_DIR: password (the collection's), locked ("1"/"0"), nocollection (exists: no collection),
log (one line per call: what and with which passwords, for the test to read).
"""
import os
import sys

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.bus.BusConnection(sys.argv[1])
state = sys.argv[2]
name = dbus.service.BusName("org.freedesktop.secrets", bus)
COLL = "/org/freedesktop/secrets/collection/login"
SESSION = "/org/freedesktop/secrets/session/s1"
INTERNAL = "org.gnome.keyring.InternalUnsupportedGuiltRiddenInterface"

def read(n, d=""):
    try:
        return open(os.path.join(state, n)).read()
    except OSError:
        return d

def write(n, v):
    open(os.path.join(state, n), "w").write(v)

def log(line):
    with open(os.path.join(state, "log"), "a") as f:
        f.write(line + "\n")

def pw(secret):
    return bytes(secret[2]).decode()

def denied():
    return dbus.DBusException("The password was invalid", name="org.gnome.keyring.Error.Denied")

class Service(dbus.service.Object):
    def __init__(self):
        super().__init__(bus, "/org/freedesktop/secrets")

    @dbus.service.method("org.freedesktop.Secret.Service", in_signature="s", out_signature="o")
    def ReadAlias(self, alias):
        if alias == "default" and not os.path.exists(os.path.join(state, "nocollection")) and read("alias", "1") == "1":
            return dbus.ObjectPath(COLL)
        return dbus.ObjectPath("/")

    @dbus.service.method("org.freedesktop.Secret.Service", in_signature="sv", out_signature="vo")
    def OpenSession(self, algorithm, inp):
        assert algorithm == "plain"
        return dbus.String("", variant_level=1), dbus.ObjectPath(SESSION)

    @dbus.service.method("org.freedesktop.Secret.Service", in_signature="so", out_signature="")
    def SetAlias(self, alias, path):
        log("setalias %s %s" % (alias, path))
        write("alias", "1" if str(path) == COLL else "0")

    @dbus.service.method(INTERNAL, in_signature="o(oayays)", out_signature="")
    def UnlockWithMasterPassword(self, coll, secret):
        log("unlock %s" % pw(secret))
        if pw(secret) != read("password"):
            raise denied()
        write("locked", "0")

    @dbus.service.method(INTERNAL, in_signature="o(oayays)(oayays)", out_signature="")
    def ChangeWithMasterPassword(self, coll, original, master):
        log("change %s %s" % (pw(original), pw(master)))
        if pw(original) != read("password"):
            raise denied()
        write("password", pw(master))

    @dbus.service.method(INTERNAL, in_signature="a{sv}(oayays)", out_signature="o")
    def CreateWithMasterPassword(self, props, master):
        log("create %s %s" % (props.get("org.freedesktop.Secret.Collection.Label"), pw(master)))
        try:
            os.remove(os.path.join(state, "nocollection"))
        except OSError:
            pass
        write("password", pw(master))
        write("locked", "0")
        write("alias", "0")
        return dbus.ObjectPath(COLL)

class Collection(dbus.service.Object):
    def __init__(self):
        super().__init__(bus, COLL)

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="ss", out_signature="v")
    def Get(self, iface, prop):
        assert (iface, prop) == ("org.freedesktop.Secret.Collection", "Locked")
        return dbus.Boolean(read("locked", "1") == "1", variant_level=1)

Service(); Collection()
GLib.MainLoop().run()
