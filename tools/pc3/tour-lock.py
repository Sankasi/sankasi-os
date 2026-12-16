#!/usr/bin/env python3
"""BL3534: is the session's lock screen up? Reads the compositor's inspect report (the same socket tour-state.py reads) and prints one word:

    locked      the compositor's session lock is up (`session_lock.locked`)
    unlocked    it is not

Nothing is printed (exit 0) when the report cannot be read; the tour then asks logind (`LockedHint`) instead.
"""
import json
import os
import socket
import sys

# BL4484: python3 -I excludes the script directory from sys.path, so runtime_dir
# must be found explicitly. Insert the script's own directory at the front.
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from runtime_dir import compositor_sock


def report(path):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(path)
    data = b""
    while True:
        chunk = s.recv(65536)
        if not chunk:
            break
        data += chunk
    return json.loads(data)


def word(rep):
    return "locked" if (rep.get("session_lock") or {}).get("locked") else "unlocked"


if __name__ == "__main__":
    sock = compositor_sock()
    try:
        print(word(report(sock)))
    except (OSError, ValueError):
        sys.exit(0)
