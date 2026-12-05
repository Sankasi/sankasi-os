#!/usr/bin/env bash
# BL408: run the measured install/publish/Store-update QEMU test. See --help.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
exec python3 -B "$ROOT/tools/vm/as5_update.py" "$@"
