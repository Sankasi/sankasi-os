#!/usr/bin/env bash
# BL4431: every first-party app with a .desktop file has a deb. Static: reads the repo and image/build-deb.sh (no build needed).
#
#   - each *.desktop under apps/ and crates/ names a binary in Exec=; that binary must be copied into a package by build-deb.sh
#     (a `cp ".../release/BIN"` inside a "=== Packaging PKG ===" section, or a `package_app PKG BIN ...` call);
#   - every such package must be pulled in by sankasi-desktop-full (Depends), or be part of the desktop/core packages themselves;
#   - Help (apps/help, no .desktop file: opened from the apps' own F1 and the top bar) is listed on its own, not required.
#
# Fails and names the app when one is missing. A test of the test: with the `--self-test` flag it checks that dropping an app's package is reported.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
exec python3 -I - "$REPO_ROOT" "${1:-}" <<'PY'
import os, re, sys, glob
root, flag = sys.argv[1], sys.argv[2]
script = open(os.path.join(root, "image/build-deb.sh")).read()

def packages_of(text):
    """binary -> package, from the sections and package_app calls of build-deb.sh"""
    bins, pkg = {}, None
    for line in text.split("\n"):
        m = re.search(r'echo "=== Packaging (\S+)', line)
        if m:
            pkg = m.group(1)
        m = re.search(r'cp "\$CARGO_TARGET_DIR/release/([A-Za-z0-9_.-]+)"', line)
        if m and pkg:
            bins.setdefault(m.group(1), pkg)
        m = re.match(r'\s*package_app\s+(\S+)\s+(\S+)\s', line)
        if m:
            bins[m.group(2)] = m.group(1)
    return bins

def desktop_apps():
    out = {}
    for d in glob.glob(os.path.join(root, "apps/*/*.desktop")) + glob.glob(os.path.join(root, "crates/*/*.desktop")):
        exec_line = next((l for l in open(d) if l.startswith("Exec=")), None)
        if not exec_line:
            continue
        binary = os.path.basename(exec_line[5:].split()[0])
        out[binary] = os.path.relpath(d, root)
    return out

def check(text):
    bins = packages_of(text)
    full = re.search(r"Package: sankasi-desktop-full\n.*?\nDepends: ([^\n]*)", text, re.S)
    depends = full.group(1) if full else ""
    problems = []
    for binary, desktop in sorted(desktop_apps().items()):
        pkg = bins.get(binary)
        if not pkg:
            problems.append(f"{desktop}: no deb ships {binary}")
        elif not (pkg in ("sankasi-desktop", "sankasi-core") or re.search(r"(^|[ ,])" + re.escape(pkg) + r"( |,|$)", depends)):
            problems.append(f"{desktop}: {pkg} ships {binary} but sankasi-desktop-full does not depend on it")
    return problems

problems = check(script)
if flag == "--self-test":
    broken = re.sub(r"(?m)^package_app sankasi-weather .*$", "", script)
    assert any("weather" in p for p in check(broken)), "the check does not notice a dropped package"
    print("self-test ok")
elif problems:
    print("FAIL: apps with a .desktop file and no installable deb:", *problems, sep="\n  ")
    sys.exit(1)
else:
    print(f"ok: {len(desktop_apps())} apps with a .desktop file, each shipped by a deb that sankasi-desktop-full pulls in (Help has no .desktop file and is listed separately)")
PY
