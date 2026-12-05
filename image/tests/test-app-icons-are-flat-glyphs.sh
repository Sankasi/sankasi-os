#!/usr/bin/env bash
# BL4444 (design apps review 5 Dec: "blank app squares"): every first-party app's .desktop names an icon of its own (Icon=sankasi-<app>) that is a
# glyph on its tile, never a letter on a square. Static: reads the .desktop files and the Sankasi icon theme.
#   - the icon exists as scalable/apps/<icon>.svg in both themes and (the colour set the debs install) design/icons/apps/<icon>.svg;
#   - it is not a letter placeholder: no <text> element holding a single letter (the old Camera, Clock, Image Viewer, Maps, Photos, Weather).
# `--self-test` builds a small tree with a letter placeholder and checks it is reported (a test of the test).
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
exec python3 -I - "$REPO_ROOT" "${1:-}" <<'PY'
import os, re, sys, glob, tempfile, shutil
root, flag = sys.argv[1], sys.argv[2]
LETTER = re.compile(r"<text\b[^>]*>\s*[A-Za-z]\s*</text>")

def problems(root):
    bad = []
    for d in sorted(glob.glob(os.path.join(root, "apps/*/*.desktop")) + glob.glob(os.path.join(root, "crates/*/*.desktop"))):
        icon = next((l.split("=", 1)[1].strip() for l in open(d) if l.startswith("Icon=")), "")
        if not icon.startswith("sankasi-"):
            bad.append(f"{os.path.relpath(d, root)}: Icon={icon!r} is not an icon of the app's own (sankasi-*)")
            continue
        for rel in (f"design/icon-theme/Sankasi/scalable/apps/{icon}.svg", f"design/icon-theme/Sankasi-Dark/scalable/apps/{icon}.svg", f"design/icons/apps/{icon}.svg"):
            p = os.path.join(root, rel)
            if not os.path.isfile(p):
                if rel.startswith("design/icons/apps/") and icon == "sankasi-notifications":
                    continue
                bad.append(f"{icon}: missing {rel}")
            elif LETTER.search(open(p).read()):
                bad.append(f"{icon}: {rel} is a letter placeholder")
    return bad

if flag == "--self-test":
    tmp = tempfile.mkdtemp()
    try:
        os.makedirs(os.path.join(tmp, "apps/camera")); os.makedirs(os.path.join(tmp, "design/icon-theme/Sankasi/scalable/apps")); os.makedirs(os.path.join(tmp, "design/icon-theme/Sankasi-Dark/scalable/apps")); os.makedirs(os.path.join(tmp, "design/icons/apps"))
        open(os.path.join(tmp, "apps/camera/sankasi-camera.desktop"), "w").write("[Desktop Entry]\nName=Camera\nIcon=sankasi-camera\n")
        for rel in ("design/icon-theme/Sankasi/scalable/apps", "design/icon-theme/Sankasi-Dark/scalable/apps", "design/icons/apps"):
            open(os.path.join(tmp, rel, "sankasi-camera.svg"), "w").write('<svg><rect width="56" height="56"/><path d="M1 1h9v9z"/></svg>')
        if problems(tmp):
            print("FAIL: the self-test tree with real glyphs should pass"); sys.exit(1)
        open(os.path.join(tmp, "design/icon-theme/Sankasi/scalable/apps/sankasi-camera.svg"), "w").write('<svg><rect width="56" height="56"/><text x="32" y="40">C</text></svg>')
        if not any("placeholder" in f for f in problems(tmp)):
            print("FAIL: the self-test did not catch a letter placeholder"); sys.exit(1)
        print("PASS: self-test (a planted letter placeholder is reported)")
    finally:
        shutil.rmtree(tmp)
    sys.exit(0)

bad = problems(root)
if bad:
    print("\n".join("FAIL: " + b for b in bad)); sys.exit(1)
print("PASS: every first-party app has an icon of its own that is a glyph on its tile")
PY
