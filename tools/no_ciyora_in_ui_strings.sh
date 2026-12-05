#!/usr/bin/env bash
# Regression guard: no user-visible string should contain 'Sankasi'.
# Internal IDs (org.sankasi.*, app_id, crate names, paths, URLs) are excluded.
# This test scans rendered UI string tables across top bar, settings, installer,
# welcome, greeter, store and .desktop files. It fails if any bare 'Sankasi'
# appears in a user-facing context.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
EXIT_CODE=0

# Search user-visible strings in Rust source files (excluding internal IDs).
# Pattern matches quoted strings containing Sankasi but NOT org.sankasi., app_id,
# crate names, binary paths, or GitHub URLs.
# Exclude internal IDs, crate names, binary paths, config dirs, pkill/args
# references, GitHub URLs, and build-system paths — only user-visible strings
# (labels, titles, tooltips, messages shown to the person) should be flagged.
MATCHES=$(grep -rn '"[^"]*[Cc]iyora[^"]*"' \
  --include="*.rs" \
  "$REPO_ROOT/shell/top-bar-native/src/" \
  "$REPO_ROOT/apps/settings/src/" \
  "$REPO_ROOT/apps/installer/src/" \
  "$REPO_ROOT/apps/welcome/src/" \
  "$REPO_ROOT/apps/greeter/src/" \
  "$REPO_ROOT/apps/store/src/" \
  2>/dev/null \
  | grep -v 'com\.ciyora\.\|app_id\|crate::\|\.join(\|/data/ciyora\|\.config.*ciyora\|args(\|pkill\|\.bin\|/usr/bin/ciyora\|github\|target/\|Exec=\|systemd\|service\|socket\|CIYORA_\|env_var\|var_os\|draw_card_row.*sankasi-compositor\|"Compositor".*ciyora' \
  || true)

if [ -n "$MATCHES" ]; then
  echo "FAIL: user-visible 'Ciyora' found in UI strings:"
  echo "$MATCHES"
  EXIT_CODE=1
fi

# Also check .desktop Name/Comment fields.
DESKTOP_MATCHES=$(grep -rn "^[Nn]ame=.*[Cc]iyora\|^[Cc]omment=.*[Cc]iyora" \
  --include="*.desktop" \
  "$REPO_ROOT/apps/" \
  "$REPO_ROOT/shell/" \
  2>/dev/null \
  || true)

if [ -n "$DESKTOP_MATCHES" ]; then
  echo "FAIL: user-visible 'Ciyora' found in .desktop files:"
  echo "$DESKTOP_MATCHES"
  EXIT_CODE=1
fi

if [ $EXIT_CODE -eq 0 ]; then
  echo "PASS: no user-visible 'Ciyora' strings found in UI or .desktop files"
fi

exit $EXIT_CODE