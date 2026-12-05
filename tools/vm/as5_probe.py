#!/usr/bin/env python3
"""Read measured update evidence inside the disposable BL408 guest."""
import base64
import json
import os
import pathlib
import pwd
import re
import socket
import subprocess
import sys

user = pwd.getpwnam("sankasi")
result = {"windows": [], "updates": "", "update_all": None, "progress": 0, "done": "", "version": ""}
stderr = pathlib.Path('/var/lib/bl408/store-stderr.log')
if stderr.exists():
    with stderr.open('rb') as stream:
        stream.seek(max(0, os.fstat(stream.fileno()).st_size - 4000))
        result['store_stderr'] = stream.read().decode('utf-8', 'replace')
try:
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
        sock.settimeout(5)
        sock.connect(f"/run/user/{user.pw_uid}/sankasi/compositor.sock")
        data = bytearray()
        while chunk := sock.recv(65536):
            data.extend(chunk)
            if len(data) > 16 * 1024 * 1024:
                raise ValueError("inspect response too large")
        result["windows"] = json.loads(data).get("windows", [])
except (OSError, ValueError) as error:
    result["inspect_error"] = str(error)
log = pathlib.Path(user.pw_dir) / ".local/state/sankasi/store.log"
if log.exists():
    with log.open("rb") as stream:
        stream.seek(max(0, os.fstat(stream.fileno()).st_size - 2_000_000))
        text = stream.read().decode("utf-8", "replace")
    updates = re.findall(r"[^\n]*updates: total=[^\n]*", text)
    if updates:
        result["updates"] = updates[-1]
    hits = re.findall(r"control update-all (-?\d+),(-?\d+),(\d+),(\d+)", text)
    if hits:
        result["update_all"] = list(map(int, hits[-1]))
    clicks = re.findall(r"click at \((-?\d+), (-?\d+)\)", text)
    result["click"] = list(map(int, clicks[-1])) if clicks else None
    result["progress"] = len(re.findall(r"tx progress UpdateAll", text))
    done = re.findall(r"[^\n]*tx done UpdateAll[^\n]*", text)
    if done:
        result["done"] = done[-1]
    result["log_tail"] = text[-4000:]
version = subprocess.run(["dpkg-query", "-W", "-f=${Version}", "sankasi-desktop"], capture_output=True, text=True)
if version.returncode == 0:
    result["version"] = version.stdout
tree_path = pathlib.Path(f"/run/user/{user.pw_uid}/sankasi/a11y/sankasi-store.json")
if result["update_all"] is None and tree_path.exists():
    try:
        tree = json.loads(tree_path.read_text())
        for control in tree.get("children", []):
            if control.get("key") == "update-all" and control.get("enabled") and control.get("role_name") == "push button":
                rect = [int(control[k]) for k in ("x", "y", "w", "h")]
                if rect[2] > 0 and rect[3] > 0:
                    result["update_all"] = rect
                    result["control_source"] = "published accessibility tree"
                    break
    except (OSError, ValueError, KeyError):
        pass
print("BL408_PROBE_" + sys.argv[1] + "=" + base64.b64encode(json.dumps(result).encode()).decode() + ":END")
