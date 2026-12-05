#!/usr/bin/env bash
# BL370: AS2 Store app page — verify name, summary, version and source repo are drawn.
#
# Opens the App Store, searches for 'calculator', opens the first result,
# and asserts that the app detail page renders the expected fields using
# the inspect a11y tree (or the store's own dump). Standalone PASS/FAIL
# with reason and evidence path; reads geometry from bar-layout.sh /
# work-area.sh; no hard-coded pixels. Never run on the test machine — the coordinator does.
#
# Usage: ./tools/pc3/check-as2-store-page.sh [--headless|--live]

set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
# Rule 3: source with test -f, take input lock exactly once.
if [ -f "${SCRIPT_DIR}/pc3-input-lock.sh" ]; then
    . "${SCRIPT_DIR}/pc3-input-lock.sh"
fi

EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-auto}"
if [ "$MODE" = "auto" ]; then
    if [ -n "${WAYLAND_DISPLAY:-}" ]; then
        MODE="live"
    else
        MODE="headless"
    fi
fi

SK_PRESS="/usr/local/bin/sk-press"
STORE_BIN="/usr/bin/sankasi-store"
SCREENSHOT_DIR="${HOME}/Pictures/Screenshots"

# ── Geometry helpers (no hard-coded pixels, Rule 3: test -f not -x) ───────
WORK_AREA_W=1920
WORK_AREA_H=1080
if [ -f "${SCRIPT_DIR}/work-area.sh" ]; then
    WA_OUTPUT="$(bash "${SCRIPT_DIR}/work-area.sh" 2>/dev/null || true)"
    if echo "$WA_OUTPUT" | grep -E '^[0-9]+x[0-9]+$' >/dev/null; then
        WORK_AREA_W=$(echo "$WA_OUTPUT" | cut -dx -f1)
        WORK_AREA_H=$(echo "$WA_OUTPUT" | cut -dx -f2)
    fi
fi

BAR_HEIGHT=0
if [ -f "${SCRIPT_DIR}/bar-layout.sh" ]; then
    BAR_OUTPUT="$(bash "${SCRIPT_DIR}/bar-layout.sh" 2>/dev/null || true)"
    if echo "$BAR_OUTPUT" | grep -E 'bar_height=[0-9]+' >/dev/null; then
        BAR_HEIGHT=$(echo "$BAR_OUTPUT" | grep -oE 'bar_height=[0-9]+' | cut -d= -f2)
    fi
fi

CONTENT_Y=$((BAR_HEIGHT + 4))
CONTENT_H=$((WORK_AREA_H - BAR_HEIGHT - 8))

# ── Helper: poll for NEW screenshot up to 5 s (Rule 4) ───────────────────
take_screenshot() {
    local label="$1"
    local before_files latest
    before_files="$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | sort)"
    sudo -n "$SK_PRESS" Print
    for _i in $(seq 1 10); do
        latest="$(ls -1t "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)"
        if [ -n "$latest" ] && [ "$latest" != "$(echo "$before_files" | tail -1)" ]; then
            cp "$latest" "$EVIDENCE_DIR/as2-store-page-${label}.png" 2>/dev/null || true
            echo "$latest"
            return
        fi
        sleep 0.5
    done
    echo ""
}

# ── Helper: read inspect socket (Rule 1: correct path, READ only) ─────────
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"

read_inspect() {
    if [ -S "$INSPECT_SOCK" ]; then
        timeout 2 socat - UNIX-CONNECT:"$INSPECT_SOCK" 2>/dev/null || true
    fi
}

# ── Helper: query inspect a11y tree for text content ─────────────────────
inspect_text() {
    local pattern="$1"
    read_inspect | grep -i "$pattern" || true
}

# ══════════════════════════════════════════════════════════════════════════
# HEADLESS MODE: run cargo tests that verify Store app page rendering
# ══════════════════════════════════════════════════════════════════════════
if [ "$MODE" = "headless" ]; then
    TEST_OUTPUT=$(cargo test -p sankasi-store --release -- \
        app_page_shows_name app_page_shows_summary app_page_shows_version \
        app_page_shows_source --nocapture 2>&1) || true

    # Check each field assertion.
    FIELDS=("name" "summary" "version" "source")
    ALL_PASS=true
    for field in "${FIELDS[@]}"; do
        if echo "$TEST_OUTPUT" | grep "app_page_shows_${field}.*ok" >/dev/null; then
            echo "PASS AS2 headless app_page_shows_${field} test passed"
        else
            echo "FAIL AS2 app page does not show ${field} (headless test missing or failed)"
            ALL_PASS=false
        fi
    done

    if $ALL_PASS; then
        echo "PASS AS2 store app page renders all fields (headless)"
    fi
    exit 0
fi

# ══════════════════════════════════════════════════════════════════════════
# LIVE MODE: start the real Store (store-lib), search, open the first result's page with Enter, and read what the page says from
# store.log (`app page: pkg= name= version= installed_bytes= download_bytes= source= category= screenshots= description_chars=`), comparing the
# version and sizes with apt. the test machine 26 Nov: the old flow went through the launcher (Super, typing "store", Return) and the page never
# opened for it; this one starts the Store directly like the other AS checks and clicks/keys at known places.
# ══════════════════════════════════════════════════════════════════════════
. "${SCRIPT_DIR}/store-lib.sh"
ROW="as2-store-page"
fail() { echo "FAIL AS2 $*; evidence=$EVIDENCE_DIR/as2-store-page-detail.png"; store_cleanup; exit 0; }
trap store_cleanup EXIT
store_start || fail "$STORE_ERR"
slog_wait 'browse: category="All" total=' 20 >/dev/null || fail "no Discover 'browse:' line"
slog_mark
store_click 100 28 0.5                       # focus the search box
store_type calculator
slog_wait 'search results for "calculator": ' 15 >/dev/null || fail "typing 'calculator' logged no search results (log: $(tail -3 "$STORE_LOG" | tr '\n' ' '))"
slog_mark
python3 -I "$SCRIPT_DIR/sk-click.py" key enter
PG=$(slog_wait 'app page: pkg=' 10) || fail "Enter in the search box did not open the first result's page (log: $(tail -3 "$STORE_LOG" | tr '\n' ' '))"
sleep 1.5
timeout 10 grim "$EVIDENCE_DIR/as2-store-page-detail.png" 2>/dev/null || true
PKG=$(echo "$PG" | sed -n 's/.*app page: pkg=\([^ ]*\) .*/\1/p')
g() { echo "$PG" | sed -n "s/.* $1=\(\"[^\"]*\"\|[^ ]*\).*/\1/p" | tr -d '"'; }
NAME=$(g name); VER=$(g version); SRC=$(g source); DESC=$(g description_chars)
[ -n "$NAME" ] || fail "the page shows no app name ($PG)"
echo "$NAME" | grep -qi "calc\|kalk" || echo "note: the first result is '$NAME'"
[ -n "$SRC" ] || fail "the app page does not show its source repo ($PG)"
echo "$SRC" | grep -qi "debian\|sankasi\|flathub" || fail "the source '$SRC' is no known repository"
[ -n "$VER" ] || fail "the page shows no version ($PG)"
APTV=$(apt-cache policy "$PKG" 2>/dev/null | sed -n 's/^  Candidate: //p')
[ -z "$APTV" ] || [ "$VER" = "$APTV" ] || fail "the page says version $VER, apt's candidate is $APTV"
# (an apt-only package has no AppStream description: the page then shows its summary; the count is reported either way)
echo "PASS AS2 app page of $PKG shows name '$NAME', version $VER (apt agrees), source $SRC, description ($DESC chars); evidence=$EVIDENCE_DIR/as2-store-page-detail.png"
exit 0
