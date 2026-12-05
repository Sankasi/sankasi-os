#!/usr/bin/env bash
# BL1227: coordinator-requested bright wallpaper; restore exact preferences on exit.
set -euo pipefail
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
for library in pc3-input-lock.sh bright-glass-check.py bl673-switcher-capture.py bl1227-scenes.py bar-layout.sh sk-click.py; do
    test -f "$SCRIPT_DIR/$library" || { echo "FAIL BL1227 missing $library"; exit 1; }
done
. "$SCRIPT_DIR/pc3-input-lock.sh"
python3 - "$SCRIPT_DIR" <<'PY'
import importlib.util
from pathlib import Path
import sys
path = Path(sys.argv[1]) / 'bright-glass-check.py'
spec = importlib.util.spec_from_file_location('bl1227_bright_glass', path)
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)
scene_spec = importlib.util.spec_from_file_location('bl1227_scenes', Path(sys.argv[1]) / 'bl1227-scenes.py')
scenes = importlib.util.module_from_spec(scene_spec)
scene_spec.loader.exec_module(scenes)
raise SystemExit(check.main(row='BL1227', observe=scenes.collect, screencopy=True))
PY
