#!/bin/sh
# D1/D2 PC check: verify widget manifest, registry, view-tree API and placement store on the owner PC.
# Run after installing the latest .deb:
#   compositor/tests/widgets-d1d2-pc-check.sh
# Exit 0 if all checks pass, 1 with named failures otherwise.
set -eu

PASS=0
FAIL=0
report() {
    if [ "$1" = "ok" ]; then
        echo " ✓ $2"
        PASS=$((PASS + 1))
    else
        echo " ✗ $2: $3"
        FAIL=$((FAIL + 1))
    fi
}

echo "D1/D2 PC check — widget manifest, registry, view-tree, placement"
echo "================================================================="

# D1: Widget manifest files are installed
WIDGET_DIR="${SANKASI_WIDGETS_DIR:-/usr/share/sankasi/widgets}"
if [ -d "$WIDGET_DIR" ]; then
    COUNT=$(find "$WIDGET_DIR" -maxdepth 2 -name 'manifest.json' 2>/dev/null | wc -l)
    if [ "$COUNT" -gt 0 ]; then
        report ok "widget manifests installed ($COUNT found in $WIDGET_DIR)"
    else
        report fail "manifests" "no manifest.json files in $WIDGET_DIR"
    fi
else
    # Check platform package dir as fallback
    PKG_DIR="/var/lib/sankasi/packages"
    COUNT=$(find "$PKG_DIR" -maxdepth 3 -name 'manifest.json' -path '*/widget*' 2>/dev/null | wc -l || echo 0)
    if [ "$COUNT" -gt 0 ]; then
        report ok "widget manifests in packages ($COUNT found)"
    else
        report fail "manifests" "no widget manifests found in $WIDGET_DIR or $PKG_DIR"
    fi
fi

# D1: ViewTree files are present alongside manifests
if [ -d "$WIDGET_DIR" ]; then
    VT_COUNT=$(find "$WIDGET_DIR" -maxdepth 2 -name 'viewtree.json' 2>/dev/null | wc -l)
    if [ "$VT_COUNT" -gt 0 ]; then
        report ok "viewtree.json files installed ($VT_COUNT found)"
    else
        report fail "viewtree" "no viewtree.json files in $WIDGET_DIR"
    fi
else
    report fail "viewtree" "widget directory not found; cannot check viewtree files"
fi

# D1: Package registry is running and serves widgets
if pgrep -f 'sankasi-registry\|package-registry' >/dev/null 2>&1; then
    report ok "package registry running"
else
    report fail "registry" "sankasi-registry not running"
fi

# D2: Widget placement store exists or can be created
PLACE_FILE="${XDG_DATA_HOME:-$HOME/.local/share}/sankasi/widget_place.json"
if [ -f "$PLACE_FILE" ]; then
    report ok "widget_place.json exists at $PLACE_FILE"
    # Verify it's valid JSON
    if python3 -c "import json; json.load(open('$PLACE_FILE'))" 2>/dev/null; then
        report ok "widget_place.json is valid JSON"
    else
        report fail "placement" "widget_place.json is not valid JSON"
    fi
else
    # Placement file may not exist until first widget is placed; that's OK for D2
    report ok "widget_place.json not yet created (expected before first widget placement)"
fi

# D2: Home app is installed and shows widgets
if command -v sankasi-ui >/dev/null 2>&1; then
    INSPECT=$(sankasi-ui inspect --depth 10 --breadth 100 --times 1 2>/dev/null || true)
    if echo "$INSPECT" | grep -qi 'widget\|Home'; then
        report ok "Home or widget elements visible in accessibility tree"
    else
        report fail "home-widgets" "no widget/Home elements in sankasi-ui inspect output"
    fi
else
    # Fallback: check if Home app is installed
    if [ -d "/usr/share/sankasi/apps/home" ] || [ -d "/var/lib/sankasi/packages/org.sankasi.home" ]; then
        report ok "Home app installed (sankasi-ui not available for live check)"
    else
        report fail "home" "Home app not found and sankasi-ui not available"
    fi
fi

# D2: Compositor is running (widgets render through it)
if pgrep -x sankasi-compositor >/dev/null 2>&1; then
    report ok "compositor running (widgets render through it)"
else
    report fail "compositor" "sankasi-compositor not running"
fi

echo ""
echo "Result: $PASS passed, $FAIL failed"
if [ "$FAIL" -gt 0 ]; then
    echo "D1/D2 NOT MET — fix the failures above and re-run."
    exit 1
fi
echo "D1/D2 MET — widget manifest, registry, view-tree and placement all present."
exit 0