#!/usr/bin/env bash
# BL4431: no two debs ship the same path. dpkg refuses an install when a file is also in another package ("trying to overwrite ... which is also in
# package ..."), unless one Replaces the other; this test reads the built debs and fails on any path shipped by two packages (directories and the
# per-package doc dirs are not files and are ignored), naming the path and both packages.
#
# Usage: image/tests/test-no-duplicate-paths.sh [RELEASE_DIR]    (default: $SANKASI_RELEASE_DIR or /srv/sankasi/release/sankasi)
# Uses the newest deb of each package. --self-test builds two tiny debs that share a path and checks that it is reported.
set -euo pipefail
if [ "${1:-}" = "--self-test" ]; then
    T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
    for p in a b; do
        mkdir -p "$T/$p/DEBIAN" "$T/$p/usr/share/x"
        echo shared > "$T/$p/usr/share/x/same.txt"
        printf 'Package: sk-%s\nVersion: 1\nArchitecture: all\nMaintainer: t <t@t>\nDescription: t\n t\n' "$p" > "$T/$p/DEBIAN/control"
        dpkg-deb --build --root-owner-group "$T/$p" "$T/sk-${p}_1_all.deb" >/dev/null
    done
    if bash "$0" "$T" >/dev/null 2>&1; then echo "FAIL: the self-test did not notice a shared path" >&2; exit 1; fi
    echo "self-test ok"; exit 0
fi
RELEASE_DIR="${1:-${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}}"
python3 -I - "$RELEASE_DIR" <<'PY'
import glob, os, re, subprocess, sys
d = sys.argv[1]
newest = {}
for deb in glob.glob(os.path.join(d, "*.deb")):
    pkg = subprocess.run(["dpkg-deb", "-f", deb, "Package"], capture_output=True, text=True).stdout.strip()
    if pkg and (pkg not in newest or os.path.getmtime(deb) > os.path.getmtime(newest[pkg])):
        newest[pkg] = deb
if len(newest) < 2:
    print(f"FAIL: fewer than two debs in {d}"); sys.exit(1)
owner, dup = {}, []
for pkg, deb in sorted(newest.items()):
    out = subprocess.run(["dpkg-deb", "-c", deb], capture_output=True, text=True).stdout
    for line in out.splitlines():
        parts = line.split(None, 5)
        if len(parts) < 6 or parts[0].startswith("d"):
            continue
        path = parts[5].split(" -> ")[0].lstrip("./")
        if path.startswith("usr/share/doc/") or path.startswith("usr/share/lintian/"):
            continue  # per-package by name
        if path in owner and owner[path] != pkg:
            dup.append((path, owner[path], pkg))
        else:
            owner[path] = pkg
if dup:
    print(f"FAIL: {len(dup)} path(s) shipped by two packages:")
    for path, a, b in dup[:40]:
        print(f"  /{path}: {a} and {b}")
    sys.exit(1)
print(f"ok: {len(owner)} files in {len(newest)} packages, none shipped twice")
PY
