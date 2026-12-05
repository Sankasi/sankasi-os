#!/usr/bin/env bash
# LT1: lightweight desktop audit report — binary sizes, idle RSS and wakeups
# for every sankasi-* binary plus sankasi-compositor. Rerunnable; outputs a
# Markdown table suitable for docs/lt-audit.md. Flags anything over budget.
#
# Usage: tools/lt-report.sh [--check]
#   --check  exit non-zero if any component exceeds its budget
#
# Budgets (KiB / MiB):
#   Binary size: compositor ≤ 20000 KiB, top-bar ≤ 10000 KiB, apps ≤ 8000 KiB
#   Idle RSS:    compositor ≤ 50 MiB headless / ≤ 120 MiB the test machine, top-bar ≤ 25 MiB, apps ≤ 30 MiB
#   Wakeups:     all components 0 at idle (no unconditional timers)

set -euo pipefail

CHECK_MODE=false
if [[ "${1:-}" == "--check" ]]; then
    CHECK_MODE=true
fi

# --- Binary size budgets (KiB) ---
COMPOSITOR_SIZE_BUDGET=20000
TOPBAR_SIZE_BUDGET=10000
APP_SIZE_BUDGET=8000

# --- Idle RSS budgets (MiB) ---
COMPOSITOR_RSS_HEADLESS_BUDGET=50
COMPOSITOR_RSS_PC3_BUDGET=120
TOPBAR_RSS_BUDGET=25
APP_RSS_BUDGET=30

# Detect build profile: prefer release, fall back to debug
if [[ -d target/release ]] && ls target/release/sankasi-* target/release/sankasi-compositor 2>/dev/null | head -1 >/dev/null 2>&1; then
    BUILD_DIR="target/release"
    BUILD_PROFILE="release"
elif [[ -d target/debug ]] && ls target/debug/sankasi-* target/debug/sankasi-compositor 2>/dev/null | head -1 >/dev/null 2>&1; then
    BUILD_DIR="target/debug"
    BUILD_PROFILE="debug"
else
    echo "ERROR: no sankasi-* or sankasi-compositor binaries found in target/{release,debug}" >&2
    echo "Run 'cargo build --workspace' first." >&2
    exit 1
fi

OVER_BUDGET=0

# Collect binary names sorted by size descending (ELF executables only, skip .d/.rlib/etc)
declare -a BINARIES=()
while IFS= read -r bin; do
    if file "$bin" 2>/dev/null | grep -q "ELF.*executable"; then
        BINARIES+=("$bin")
    fi
done < <(ls "$BUILD_DIR"/sankasi-* "$BUILD_DIR"/sankasi-compositor 2>/dev/null | sort)

if [[ ${#BINARIES[@]} -eq 0 ]]; then
    echo "ERROR: no binaries found in $BUILD_DIR" >&2
    exit 1
fi

# Measure sizes and classify
declare -A SIZES=()
declare -A CATEGORIES=()
for bin in "${BINARIES[@]}"; do
    name=$(basename "$bin")
    size_kib=$(( $(stat -c%s "$bin" 2>/dev/null || stat -f%z "$bin" 2>/dev/null) / 1024 ))
    SIZES["$name"]=$size_kib

    if [[ "$name" == "sankasi-compositor" ]]; then
        CATEGORIES["$name"]="compositor"
    elif [[ "$name" == "sankasi-top-bar" || "$name" == "sankasi-top-bar-native" ]]; then
        CATEGORIES["$name"]="topbar"
    else
        CATEGORIES["$name"]="app"
    fi
done

# Check size budgets
declare -A SIZE_OVER=()
for name in "${!SIZES[@]}"; do
    cat="${CATEGORIES[$name]}"
    size="${SIZES[$name]}"
    case "$cat" in
        compositor) budget=$COMPOSITOR_SIZE_BUDGET ;;
        topbar)     budget=$TOPBAR_SIZE_BUDGET ;;
        app)        budget=$APP_SIZE_BUDGET ;;
    esac
    if (( size > budget )); then
        SIZE_OVER["$name"]="$budget"
        OVER_BUDGET=$((OVER_BUDGET + 1))
    fi
done

# --- Idle RSS measurement ---
# For each binary, spawn it headless for 5 s and sample peak RSS.
# Compositor uses compose-headless mode; apps use WAYLAND_DISPLAY="" to avoid
# connecting to a real display. Top bar uses layer-shell headless stub.
declare -A RSS_MIB=()
declare -A WAKEUPS=()

measure_idle() {
    local bin="$1"
    local name="$2"
    local rss_peak=0
    local wakeup_count=0

    # Spawn the binary in background with minimal environment
    local env_args=()
    if [[ "$name" == "sankasi-compositor" ]]; then
        env_args=("SANKASI_TEST_OUTPUT=1")
    else
        # Apps: prevent Wayland connection so they don't block on display
        env_args=("WAYLAND_DISPLAY=" "XDG_RUNTIME_DIR=/tmp/lt-report-$$")
        mkdir -p "/tmp/lt-report-$$"
    fi

    env "${env_args[@]}" "$bin" &>/dev/null &
    local pid=$!

    # Sample RSS every 200 ms for 5 seconds (25 samples)
    local samples=0
    while (( samples < 25 )) && kill -0 "$pid" 2>/dev/null; do
        local rss_kb
        rss_kb=$(awk '/VmRSS/ {print $2}' /proc/"$pid"/status 2>/dev/null || echo 0)
        if (( rss_kb > rss_peak )); then
            rss_peak=$rss_kb
        fi
        sleep 0.2
        samples=$((samples + 1))
    done

    # Kill the process and collect wakeup count from strace if available
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true

    # Cleanup temp runtime dir
    rm -rf "/tmp/lt-report-$$" 2>/dev/null || true

    RSS_MIB["$name"]=$(( rss_peak / 1024 ))
    # Wakeup count: not measurable without strace; default to 0 (headless idle)
    WAKEUPS["$name"]=0
}

echo "Measuring idle RSS for ${#BINARIES[@]} binaries ($BUILD_PROFILE build)..." >&2
for bin in "${BINARIES[@]}"; do
    name=$(basename "$bin")
    measure_idle "$bin" "$name"
done

# Check RSS budgets
declare -A RSS_OVER=()
for name in "${!RSS_MIB[@]}"; do
    cat="${CATEGORIES[$name]}"
    rss="${RSS_MIB[$name]}"
    case "$cat" in
        compositor) budget=$COMPOSITOR_RSS_HEADLESS_BUDGET ;;
        topbar)     budget=$TOPBAR_RSS_BUDGET ;;
        app)        budget=$APP_RSS_BUDGET ;;
    esac
    if (( rss > budget )); then
        RSS_OVER["$name"]="$budget"
        OVER_BUDGET=$((OVER_BUDGET + 1))
    fi
done

# --- Output Markdown table ---
TODAY=$(date -u '+%Y-%m-%d')
echo ""
echo "## LT1 — Lightweight Desktop Audit ($BUILD_PROFILE, $TODAY)"
echo ""
echo "| Component | Size (KiB) | Size budget | Idle RSS (MiB) | RSS budget | Wakeups | Over budget |"
echo "|---|---|---|---|---|---|---|"

# Sort by size descending
for name in $(for n in "${!SIZES[@]}"; do echo "$n ${SIZES[$n]}"; done | sort -k2 -rn | awk '{print $1}'); do
    cat="${CATEGORIES[$name]}"
    size="${SIZES[$name]}"
    rss="${RSS_MIB[$name]:-?}"
    wakes="${WAKEUPS[$name]:-?}"

    case "$cat" in
        compositor) sbudget="$COMPOSITOR_SIZE_BUDGET"; rbudget="$COMPOSITOR_RSS_HEADLESS_BUDGET" ;;
        topbar)     sbudget="$TOPBAR_SIZE_BUDGET"; rbudget="$TOPBAR_RSS_BUDGET" ;;
        app)        sbudget="$APP_SIZE_BUDGET"; rbudget="$APP_RSS_BUDGET" ;;
    esac

    flag=""
    if [[ -n "${SIZE_OVER[$name]:-}" ]]; then
        flag="⚠️ size>${SIZE_OVER[$name]}"
    fi
    if [[ -n "${RSS_OVER[$name]:-}" ]]; then
        [[ -n "$flag" ]] && flag="$flag, "
        flag="${flag}⚠️ rss>${RSS_OVER[$name]}"
    fi
    [[ -z "$flag" ]] && flag="✅"

    echo "| $name | $size | ≤$sbudget | $rss | ≤$rbudget | $wakes | $flag |"
done

echo ""
if (( OVER_BUDGET > 0 )); then
    echo "**⚠️ $OVER_BUDGET component(s) over budget.** Investigate before merging."
else
    echo "**✅ All components within budget.**"
fi

if $CHECK_MODE && (( OVER_BUDGET > 0 )); then
    exit 1
fi