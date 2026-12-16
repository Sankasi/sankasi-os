"""BL9864: a fake GeoClue on the bus argv[1], as strict as the real one (src/gclue-service-client.c): a client's properties are
"Access denied" to everyone else, and only the manager's InUse and the PropertiesChanged signals are public. Commands on stdin, one a line:
  start N APP | stop N | crash N | quit
Prints "ready", then one line for each command done. Every property read is written to stderr."""
import sys
import threading

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
P = 'org.freedesktop.DBus.Properties'
G = 'org.freedesktop.GeoClue2'
bus = dbus.bus.BusConnection(sys.argv[1])
class Obj(dbus.service.Object):
    @dbus.service.signal(P, signature='sa{sv}as')
    def PropertiesChanged(self, iface, changed, gone): pass
class Manager(Obj):
    in_use = len(sys.argv) > 2 and sys.argv[2] == 'in-use'
    @dbus.service.method(P, in_signature='ss', out_signature='v')
    def Get(self, iface, prop):
        print('manager', prop, file=sys.stderr, flush=True)
        return dbus.Boolean(self.in_use, variant_level=1)
    def sync(self):
        now = bool(active)
        if now != self.in_use:
            self.in_use = now
            self.PropertiesChanged(G + '.Manager', {'InUse': dbus.Boolean(now)}, [])
class Client(Obj):
    @dbus.service.method(P, in_signature='ss', out_signature='v')
    def Get(self, iface, prop):
        raise dbus.exceptions.DBusException('Access denied', name='org.freedesktop.DBus.Error.AccessDenied')
manager = Manager(bus, '/org/freedesktop/GeoClue2/Manager')
clients, active = {}, set()
def command(line):
    w = line.split()
    if w[0] == 'quit':
        bus.flush(); print('done', flush=True); loop.quit(); return
    n = w[1]
    if n not in clients: clients[n] = Client(bus, '/org/freedesktop/GeoClue2/Client/' + n)
    c = clients[n]
    if w[0] == 'start':
        c.PropertiesChanged(G + '.Client', {'DesktopId': w[2]}, [])
        c.PropertiesChanged(G + '.Client', {'Active': dbus.Boolean(True)}, [])
        active.add(n)
    else:
        if w[0] == 'stop': c.PropertiesChanged(G + '.Client', {'Active': dbus.Boolean(False)}, [])
        active.discard(n)
    manager.sync()
    print('done', flush=True)
def read():
    for line in sys.stdin: GLib.idle_add(command, line)
loop = GLib.MainLoop()
name = dbus.service.BusName(G, bus)
threading.Thread(target=read, daemon=True).start()
print('ready', flush=True)
loop.run()
