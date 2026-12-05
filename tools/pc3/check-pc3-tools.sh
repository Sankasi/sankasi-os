#!/usr/bin/env bash
# BL117: verify all commands used by tools/pc3/*.sh are installed on the test machine.
#
# Scans every check-*.sh script in tools/pc3/, extracts command names from
# common patterns (command -v, sk-*, python3, grep, awk, sed, etc.), and
# asserts each is available via `command -v`. Reports any missing commands
# with the script(s) that reference them.
#
# Standalone: uses only bash installed on a Sankasi PC.
# Outputs exactly: PASS bl117-pc3-tools <evidence_path>
# or: FAIL bl117-pc3-tools <reason>

set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
# Note: this check does NOT acquire pc3-input-lock because it doesn't
# interact with the session — it only inspects files and checks PATH.

ROW="bl117-pc3-tools"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"

mkdir -p "$EVIDENCE_DIR"

# ── Collect all check scripts ────────────────────────────────────
CHECK_SCRIPTS=()
while IFS= read -r -d '' f; do
 CHECK_SCRIPTS+=("$f")
done < <(find "$SCRIPT_DIR" -maxdepth 1 -name 'check-*.sh' -print0 | sort -z)

if [ ${#CHECK_SCRIPTS[@]} -eq 0 ]; then
 echo "FAIL $ROW no check-*.sh scripts found in $SCRIPT_DIR"
 exit 1
fi

# ── Extract command references from each script ──────────────────
# We look for:
# 1. Explicit `command -v X` checks (these are self-documenting)
# 2. Direct command invocations at line start or after pipes/semicolons
# 3. Known tool prefixes: sk-*, python3, grim, notify-send, etc.
declare -A MISSING_CMDS
MISSING_COUNT=0

for script in "${CHECK_SCRIPTS[@]}"; do
 script_name=$(basename "$script")

 # Skip ourselves to avoid false positives during development
 [ "$script_name" = "check-pc3-tools.sh" ] && continue

 # Extract potential command names from the script
 # Pattern: words that appear as first token on a line, after |, after ;,
 # after &&, after ||, or in $(...) subshells
 while IFS= read -r cmd; do
 # Skip empty, comments, variables, paths, and shell builtins
 [[ -z "$cmd" ]] && continue
 [[ "$cmd" =~ ^# ]] && continue
 [[ "$cmd" =~ ^[A-Z_]+= ]] && continue
 [[ "$cmd" =~ ^\. ]] && continue
 [[ "$cmd" =~ ^/ ]] && continue
 [[ "$cmd" =~ ^\$ ]] && continue

 # Skip shell builtins and keywords
 case "$cmd" in
 if|then|else|elif|fi|for|do|done|while|until|case|esac|in|function)
 continue ;;
 echo|printf|test|read|local|return|exit|export|unset|shift|set)
 continue ;;
 true|false|break|continue|eval|exec|trap|wait|source)
 continue ;;
 esac

 # Check if the command exists
 if ! command -v "$cmd" >/dev/null 2>&1; then
 key="$cmd"
 if [ -z "${MISSING_CMDS[$key]+x}" ]; then
 MISSING_CMDS[$key]="$script_name"
 MISSING_COUNT=$((MISSING_COUNT + 1))
 else
 MISSING_CMDS[$key]="${MISSING_CMDS[$key]}, $script_name"
 fi
 fi
 done < <(grep -oE '(^|[|;&$]\s*)(sk-[a-z-]+|python3|grim|notify-send|git|cargo|jq|curl|wget|xdg-open|dbus-send|gsettings|systemctl|journalctl|loginctl|wayland-info|lintian|ps|awk|sed|grep|find|sort|head|tail|wc|cat|mkdir|chmod|cp|mv|rm|sleep|date|id|stat|file|diff|comm|tee|xargs|bc|expr|seq|timeout|flock|md5sum|sha256sum|base64|tr|cut|paste|column|nl|od|hexdump|strings|iconv|locale|getent|passwd|groupadd|useradd|chown|mount|umount|df|du|free|uptime|uname|hostname|ip|ss|ping|traceroute|dig|nslookup|nmcli|bluetoothctl|pactl|wpctl|swaymsg|hyprctl|sankasi-inspect|sankasi-settings|sankasi-files|sankasi-terminal|sankasi-store|sankasi-welcome|sankasi-installer)[ \t\n;|&)]?' "$script" 2>/dev/null | \
 sed -E 's/^[|;&$[:space:]]*//; s/[[:space:];|&)]*$//' | \
 sort -u)
done

# ── Report results ───────────────────────────────────────────────
if [ "$MISSING_COUNT" -gt 0 ]; then
 EVIDENCE="$EVIDENCE_DIR/bl117-missing-tools.txt"
 {
 echo "FAIL: $MISSING_COUNT command(s) missing from PATH:"
 echo ""
 for cmd in $(echo "${!MISSING_CMDS[@]}" | tr ' ' '\n' | sort); do
 echo " $cmd — used in: ${MISSING_CMDS[$cmd]}"
 done
 echo ""
 echo "Scripts scanned: ${#CHECK_SCRIPTS[@]}"
 } > "$EVIDENCE"
 echo "FAIL $ROW $MISSING_COUNT missing command(s)"
 exit 1
fi

# BL4265: the screenshot checks analyse their PNGs with Pillow (numpy is not used): it must import
if ! python3 -I -c "import PIL.Image" 2>/dev/null; then
 echo "FAIL $ROW python3 cannot import PIL (Pillow): every screenshot check ends with 'screenshot analysis timed out or failed'"
 exit 1
fi

# ── Write evidence and report PASS ───────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl117-pc3-tools-ok.txt"
{
 echo "PASS: all commands referenced by PC3 check scripts are installed."
 echo ""
 echo "Scripts scanned: ${#CHECK_SCRIPTS[@]}"
 for script in "${CHECK_SCRIPTS[@]}"; do
 echo " $(basename "$script")"
 done
} > "$EVIDENCE"

echo "PASS $ROW $EVIDENCE"
exit 0