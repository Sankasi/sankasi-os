"""The runtime's side of compositor/tests/folder_picker_s11.rs: an app on its own runtime socket asks for a folder
(files.choose) and then grants it (files.grant) with the token the answer carries. Prints one JSON line.
argv: home [folder|file]; `file` is open-with: the picker is a yes or no about one file. Env: SANKASI_PICKER_SURFACE, SANKASI_PICKER_TOKENS_DIR, HOME (set by the test)."""
import json
import os
import sys
import tempfile

from sankasi_agent import localsock
from sankasi_agent.policy import Policy
from sankasi_agent.tools import Agent
from runtime.host import Host
from runtime.testkit import pack_app

from runtime import sockhost

app = "org.sankasi.files"
work = tempfile.mkdtemp(prefix="sankasi-pe2e-")
host = Host(os.path.join(work, "h"), "t", Agent(os.path.join(work, ".agent"), Policy([])), None)
host.install(pack_app("files", work))
srv = sockhost.serve_in_thread(host, os.path.join(work, "h.sock"))
c = localsock.connect(srv.app_sockets.path_for(app))
f = c.makefile("rwb")


def ask(method, params):
    f.write(json.dumps({"id": 1, "app": app, "method": method, "params": params}).encode() + b"\n")
    f.flush()
    return json.loads(f.readline())


mode = sys.argv[2] if len(sys.argv) > 2 else "folder"
target = os.path.join(sys.argv[1], "Chosen", "in.txt") if mode == "file" else os.path.join(sys.argv[1], "Chosen")
before = ask("files.grant", {"path": target})   # no token: refused
chosen = ask("files.choose", {"start": target} if mode == "file" else {})
out = {"before": before, "choose": chosen}
if chosen.get("ok") and chosen["result"].get("path"):
    out["grant"] = ask("files.grant", {"path": chosen["result"]["path"], "token": chosen["result"]["token"]})
out["roots"] = sorted(host.bridges[app].granted_roots)
print(json.dumps(out), flush=True)
