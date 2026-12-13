#!/usr/bin/env python3
"""BL5589: read the compositor's inspect report for the tour's typing and browsing proofs.

  tour-report.py has TEXT   exit 0 when TEXT (case-insensitive) is anywhere in the report, 1 when not, 2 when the report cannot be read
  tour-report.py dump       the report as one line of JSON

The socket is the one the other tour helpers use (runtime_dir.compositor_sock), not a path of its own."""
import json
import socket
import sys
import os

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from runtime_dir import compositor_sock  # noqa: E402


def report():
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(3)
    s.connect(compositor_sock())
    data = b""
    while True:
        chunk = s.recv(65536)
        if not chunk:
            break
        data += chunk
    return json.loads(data.split(b"\n")[0])


def main(argv):
    if len(argv) < 2 or argv[1] not in ("has", "dump") or (argv[1] == "has" and len(argv) < 3):
        sys.stderr.write(__doc__)
        return 2
    try:
        text = json.dumps(report())
    except Exception as e:
        sys.stderr.write("tour-report: cannot read the compositor report: %s\n" % e)
        return 2
    if argv[1] == "dump":
        print(text)
        return 0
    return 0 if argv[2].lower() in text.lower() else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
