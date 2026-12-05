# Shared helpers for the repo-level checks (SB1, SB2, SB4, SB7). Source it; it needs no the test machine and no display.
#   REPO        the repository root (this checkout)
#   WORK        a scratch directory on /data (fresh per run, removed on exit unless KEEP=1)
#   OUT         the evidence directory (set with --evidence DIR; default: none, output to stdout only)
#   say / fail  print a line (also copied to OUT/<name>.txt) / print FAIL and exit 1
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SCRATCH_ROOT="${REPO_CHECKS_SCRATCH:-/srv/sankasi/repo-checks-scratch}"
OUT=""
CHECK_NAME="${CHECK_NAME:-check}"
while [ $# -gt 0 ]; do
    case "$1" in
        --evidence) OUT="$2"; shift 2;;
        *) break;;
    esac
done
[ -n "$OUT" ] && mkdir -p "$OUT"
mkdir -p "$SCRATCH_ROOT"
WORK=$(mktemp -d "$SCRATCH_ROOT/${CHECK_NAME}.XXXXXX")
_cleanup() { [ "${KEEP:-0}" = 1 ] || rm -rf "$WORK"; }
trap _cleanup EXIT
say() { echo "$*"; [ -n "$OUT" ] && echo "$*" >> "$OUT/$CHECK_NAME.txt"; return 0; }
fail() { say "FAIL $CHECK_NAME $*"; exit 1; }
[ -n "$OUT" ] && : > "$OUT/$CHECK_NAME.txt"
true
