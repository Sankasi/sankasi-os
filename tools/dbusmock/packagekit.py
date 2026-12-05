"""PackageKit mock template for python-dbusmock (BL2159).

Enough of org.freedesktop.PackageKit for `pkcon get-updates` and `pkcon update`: a repository with updates, an installed
set, progress while installing, and a broken package that fails the transaction and leaves the installed set unchanged.

Parameters: `installed` ({name: version}), `updates` ([[name, version, summary, size]]), `broken` ([name]).
Mock-only methods on the main object: MockInstalledVersion(name) -> version, MockAddUpdate, MockSetBroken(name, on).
"""

import json
import sys
import types

import dbus

BUS_NAME = "org.freedesktop.PackageKit"
MAIN_OBJ = "/org/freedesktop/PackageKit"
MAIN_IFACE = "org.freedesktop.PackageKit"
TX_IFACE = "org.freedesktop.PackageKit.Transaction"
SYSTEM_BUS = True

STATE = types.ModuleType("pkmock_state")
STATE.installed = {}
STATE.updates = []
STATE.broken = set()
STATE.counter = 0
sys.modules["pkmock_state"] = STATE

# PkRoleEnum / PkStatusEnum / PkExitEnum values used
ROLE_GET_UPDATES = 8
ROLE_UPDATE_PACKAGES = 17
EXIT_SUCCESS = 1
EXIT_FAILED = 2
INFO_NORMAL = 5
ERROR_PACKAGE_INSTALL = 18  # PK_ERROR_ENUM_PACKAGE_FAILED_TO_INSTALL

def _wrap(body):
    pre = '''
def _main(self, args):
    import pkmock_state as S
    from gi.repository import GLib
    import dbus
    tx = self
    def emit(name, sig, *a):
        tx.EmitSignal("org.freedesktop.PackageKit.Transaction", name, sig, list(a))
    def set_(prop, value):
        tx.Set("org.freedesktop.PackageKit.Transaction", prop, value)
'''
    indented = "\n".join("    " + l if l.strip() else l for l in body.strip("\n").split("\n"))
    return pre + indented + "\n_main(self, args)\n"


GET_UPDATES = _wrap('''
set_("Role", dbus.UInt32(8))
def run():
    set_("Status", dbus.UInt32(14))
    for name, version, summary, size in S.updates:
        if S.installed.get(name) != version:
            emit("Package", "uss", dbus.UInt32(5), "%s;%s;amd64;mock" % (name, version), summary)
    emit("Finished", "uu", dbus.UInt32(1), dbus.UInt32(10))
    return False
GLib.timeout_add(40, run)
''')

UPDATE_PACKAGES = _wrap('''
ids = list(args[1])
set_("Role", dbus.UInt32(17))
names = [i.split(";")[0] for i in ids]
steps = [10, 30, 50, 70, 90, 100]
state = {"i": 0}
def tick():
    if state["i"] < len(steps):
        p = steps[state["i"]]
        if p >= 50 and any(n in S.broken for n in names):
            emit("ErrorCode", "us", dbus.UInt32(18), "Failed to install %s: the package is broken" % ", ".join(n for n in names if n in S.broken))
            emit("Finished", "uu", dbus.UInt32(2), dbus.UInt32(50))
            return False
        set_("Status", dbus.UInt32(8 if p < 50 else 9))
        set_("Percentage", dbus.UInt32(p))
        state["i"] += 1
        return True
    for i in ids:
        n, v = i.split(";")[:2]
        S.installed[n] = v
    emit("Finished", "uu", dbus.UInt32(1), dbus.UInt32(300))
    return False
GLib.timeout_add(60, tick)
''')


def load(mock, parameters):
    STATE.installed = dict(parameters.get("installed", {}))
    STATE.updates = [list(u) for u in parameters.get("updates", [])]
    STATE.broken = set(parameters.get("broken", []))
    props = {
        "VersionMajor": dbus.UInt32(1), "VersionMinor": dbus.UInt32(3), "VersionMicro": dbus.UInt32(1),
        "BackendName": "mock", "BackendDescription": "dbusmock PackageKit", "BackendAuthor": "Sankasi OS",
        "Roles": dbus.UInt64(0xFFFFFFFF), "Groups": dbus.UInt64(0xFFFFFFFF), "Filters": dbus.UInt64(0xFFFFFFFF),
        "MimeTypes": dbus.Array([], signature="s"), "Locked": False, "NetworkState": dbus.UInt32(3),
        "DistroId": "debian;13;amd64", "Uptime": dbus.UInt32(100),
    }
    mock.AddProperties(MAIN_IFACE, dbus.Dictionary(props, signature="sv"))
    mock.AddMethods(MAIN_IFACE, [
        ("CreateTransaction", "", "o", CREATE),
        ("GetTransactionList", "", "as", "ret = []"),
        ("GetTimeSinceAction", "u", "u", "ret = 0"),
        ("CanAuthorize", "s", "u", "ret = 1"),
        ("StateHasChanged", "s", "", "pass"),
        ("SuggestDaemonQuit", "", "", "pass"),
        ("SetProxy", "ssssss", "", "pass"),
        ("GetPackageHistory", "asu", "a{sa{sv}}", "ret = {}"),
        ("MockInstalledVersion", "s", "s", "import pkmock_state as S; ret = S.installed.get(args[0], '')"),
        ("MockSetInstalled", "ss", "", "import pkmock_state as S; S.installed[args[0]] = args[1]"),
        ("MockAddUpdate", "sssu", "", "import pkmock_state as S; S.updates.append(list(args))"),
        ("MockSetBroken", "sb", "", "import pkmock_state as S; (S.broken.add if args[1] else S.broken.discard)(args[0])"),
    ])


CREATE = '''
import pkmock_state as S
import dbus
S.counter += 1
path = "/%d_mock" % S.counter
obj = self.AddObject(path, "org.freedesktop.PackageKit.Transaction", {
    "Role": dbus.UInt32(0), "Status": dbus.UInt32(0), "LastPackage": "", "Uid": dbus.UInt32(1000),
    "Percentage": dbus.UInt32(101), "AllowCancel": True, "CallerActive": True, "ElapsedTime": dbus.UInt32(0),
    "RemainingTime": dbus.UInt32(0), "Speed": dbus.UInt32(0), "DownloadSizeRemaining": dbus.UInt64(0),
    "TransactionFlags": dbus.UInt64(0),
}, [
    ("SetHints", "as", "", "pass"),
    ("GetUpdates", "t", "", GET_UPDATES_CODE),
    ("UpdatePackages", "tas", "", UPDATE_CODE),
    ("Cancel", "", "", "pass"),
])
ret = path
'''.replace("GET_UPDATES_CODE", "__GU__").replace("UPDATE_CODE", "__UP__")
CREATE = CREATE.replace("__GU__", repr(GET_UPDATES)).replace("__UP__", repr(UPDATE_PACKAGES))
