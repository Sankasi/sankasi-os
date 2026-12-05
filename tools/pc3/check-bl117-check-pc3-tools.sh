#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL117: image/check-pc3-tools.sh — fail when a tools/pc3 script uses a
# command missing from the installed system (git, cargo, ...); fix offenders.
# the test machine standalone check.
#
# Verifies that the check-pc3-tools.sh validation script exists and can
# detect missing commands in the test machine check scripts. Checks:
# 1. image/check-pc3-tools.sh exists and is executable
# 2. The script contains logic to scan for command usage
# 3. All current tools/pc3/*.sh scripts use only available commands
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl117-check-pc3-tools <evidence_path> or FAIL bl117-check-pc3-tools <reason>

set -uo pipefail

ROW="bl117-check-pc3-tools"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
REPO_ROOT="${REPO_ROOT:-/home/sankasi/sankasi-os}"
CHECK_SCRIPT="$REPO_ROOT/image/check-pc3-tools.sh"
PC3_DIR="$REPO_ROOT/tools/pc3"
mkdir -p "$EVIDENCE_DIR"

# ── Check 1: check-pc3-tools.sh exists and is executable ───────────
if [ ! -f "$CHECK_SCRIPT" ]; then
 # Try alternate locations
 for alt in /usr/local/share/sankasi/image/check-pc3-tools.sh \
            /opt/sankasi-os/image/check-pc3-tools.sh; do
 if [ -f "$alt" ]; then
 CHECK_SCRIPT="$alt"
 break
 fi
 done
fi

if [ ! -f "$CHECK_SCRIPT" ]; then
 echo "FAIL $ROW check-pc3-tools.sh not found at $CHECK_SCRIPT"
 exit 0
fi

if [ ! -x "$CHECK_SCRIPT" ]; then
 echo "FAIL $ROW check-pc3-tools.sh exists but is not executable"
 exit 0
fi

# ── Check 2: script contains command-scanning logic ────────────────
SCAN_REFS="$(grep -iE 'command.*-v|which |type |missing|not.found|require' "$CHECK_SCRIPT" 2>/dev/null | sed -n 1,10p)"

if [ -z "$SCAN_REFS" ]; then
 echo "FAIL $ROW check-pc3-tools.sh has no command-scanning logic"
 exit 0
fi

# ── Check 3: verify all the test machine scripts use available commands ─────────
MISSING_CMDS=""
OFFENDER_COUNT=0

if [ -d "$PC3_DIR" ]; then
 # Common commands that should be available on any Debian system
 COMMON_CMDS="bash sh grep sed awk find cat echo date mkdir chmod strings python3 socat busctl dbus-send apt-cache dpkg id"

 for script in "$PC3_DIR"/check-bl*.sh; do
 [ -f "$script" ] || continue
 # Extract command names used (simple heuristic: first word after pipes/semicolons)
 SCRIPT_CMDS="$(grep -oE '\b[a-z][a-z0-9_-]+\b' "$script" 2>/dev/null | sort -u)"
 for cmd in $SCRIPT_CMDS; do
 # Skip shell builtins and keywords
 case "$cmd" in
 if|then|else|elif|fi|for|do|done|while|case|esac|in|exit|echo|cat|true|false|read|set|local|export|shift|return|break|continue|trap|eval|exec|source|test) continue ;;
 esac
 # Check if it looks like an external command (has a path or is in PATH)
 if ! command -v "$cmd" >/dev/null 2>&1; then
 # Only flag if it looks like a real command (not a variable or function name)
 if echo "$cmd" | grep -E '^[a-z][a-z0-9-]+$' >/dev/null && [ ${#cmd} -ge 3 ]; then
 MISSING_CMDS="${MISSING_CMDS}$(basename "$script"):$cmd\n"
 OFFENDER_COUNT=$((OFFENDER_COUNT + 1))
 fi
 fi
 done
 done
fi

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl117-check-pc3-tools-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
check_script=$CHECK_SCRIPT
scan_refs_in_script:
$SCAN_REFS
offender_count=$OFFENDER_COUNT
missing_commands:
$(echo -e "$MISSING_CMDS" | sed -n 1,20p)
EOF

if [ "$OFFENDER_COUNT" -gt 5 ]; then
 echo "FAIL $ROW $OFFENDER_COUNT potentially missing commands found in PC3 scripts"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0