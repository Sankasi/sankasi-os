#!/bin/bash
# tools/file-soak-p0.sh - BL9814: file a P0 backlog row for a failed (or un-checkable) soak run.
# Inserts one "- [ ] BL-SOAK-<loop>-<timestamp>" row into the open list of docs/backlog.md and commits it.
# Never touches a done row; the coordinator renumbers BL-SOAK rows when it files the real BL id.
# Usage: file-soak-p0.sh <loop> <result-file>
set -euo pipefail

LOOP="${1:?loop name}"
RESULT="${2:?result file}"
REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BACKLOG="$REPO_ROOT/docs/backlog.md"
[ -f "$BACKLOG" ] || { echo "file-soak-p0: no $BACKLOG" >&2; exit 1; }

# Idempotent: one row per loop per result content.
SUMMARY="$(grep -m1 '^FAIL\|^SKIP' "$RESULT" || echo 'un-checkable check(s) skipped')"
DETAIL="$(tail -5 "$RESULT" | tr '\n' ' ' | cut -c1-400)"
STAMP="$(date -u '+%Y-%m-%d %H:%M UTC')"

# A soak row for the same failure already filed today: do not file again.
TAG="soak-$LOOP"
if grep -qF "$TAG" "$BACKLOG" && grep -F "$TAG" "$BACKLOG" | grep -qF "$(date -u '+%Y-%m-%d')"; then
    echo "file-soak-p0: a $TAG row from today already exists; not filing again"
    exit 0
fi

ID="BL-SOAK-$LOOP-$(date -u '+%Y%m%d%H%M%S')"
ROW="- [ ] $ID ($LOOP/reliability-soak, P0) $TAG: the $LOOP soak did not pass ($SUMMARY). $DETAIL [filed $STAMP by tools/file-soak-p0.sh]"

tmp="$(mktemp)"
# insert the row after the first "- [ ]" line so it lands in the open list
awk -v row="$ROW" '!ins && /^- \[ \]/ {print; print row; ins=1; next} {print} END {if (!ins) print row}' \
    "$BACKLOG" > "$tmp"
if ! grep -qF "$ID" "$tmp"; then
    echo "file-soak-p0: insert failed" >&2
    rm -f "$tmp"
    exit 1
fi
mv "$tmp" "$BACKLOG"

cd "$REPO_ROOT"
git add docs/backlog.md
git commit -m "backlog: $ID filed - $TAG soak FAIL/SKIP on $LOOP ($SUMMARY)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" -- docs/backlog.md >/dev/null
echo "file-soak-p0: filed a P0 row for $TAG"
