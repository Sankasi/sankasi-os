#!/bin/sh
# Window audit item 7, workspaces end to end (no GPU, no seat): the real compositor and the engine's Wayland host
# (engine/src/wl.rs, engine/src/window_list.rs). The compositor's own test (compositor/tests/workspace_mgmt_wa7.rs) uses a hand-written
# client; this runs the product's client, so it also proves the engine binds sankasi_workspace_v1, decodes the strip it is told and
# sends its requests, as the dock does.
#   1. Two app windows are open (Calculator and Notes) on the one workspace the session starts with.
#   2. A small desktop client (a package written here: windows.read and windows.write, nothing else) reads `windows.workspaces`,
#      asks `windows.add_workspace`, and then `windows.switch_workspace` to the first one. It is an ordinary client of a compositor
#      with no broker, so it is trusted as before (CG11); the broker case is the compositor test's.
#   3. What it was told at the end is dumped: two workspaces, the first shown, both windows on the first. The compositor's log shows
#      the two requests arriving.
# Private user + mount namespace, /dev/dri and /dev/input hidden.
#
#   cargo build --manifest-path compositor/Cargo.toml
#   cargo build --manifest-path engine/Cargo.toml --features wayland
#   compositor/tests/workspace-e2e.sh [OUT_DIR]
set -eu
R=$(cd "$(dirname "$0")/../.." && pwd)
OUT=${1:-$(mktemp -d)}
if [ "${E2E_INNER:-}" != 1 ]; then
    mkdir -p "$OUT"
    E2E_INNER=1 E2E_HOME="$HOME" exec unshare -r -m "$0" "$OUT"
fi
mount -t tmpfs none /dev/dri 2>/dev/null || true
mount -t tmpfs none /dev/input 2>/dev/null || true
UI="${SANKASI_E2E_UI:-$R/engine/target/debug/sankasi-ui}"
COMP="${SANKASI_E2E_COMPOSITOR:-$R/compositor/target/debug/sankasi-compositor}"
USERBASE=$(python3 -c 'import site; print(site.getuserbase())')
export SANKASI_NO_LIBSEAT=1 RUST_LOG=info WAYLAND_DISPLAY=wayland-0 PYTHONUSERBASE="${PYTHONUSERBASE:-$USERBASE}" SANKASI_RECONNECT_S=0

# the desktop client: every 500 ms one step; step 2 adds a workspace, step 6 shows the first one again
APP="$OUT/wsapp"
mkdir -p "$APP/ui"
cat > "$APP/manifest.json" <<'EOF'
{"id": "org.sankasi.wse2e", "format": 3, "kind": "app", "name": "Workspace e2e", "icon": "overview", "role": "shell", "version": "1.0.0",
 "description": "workspace end to end check", "publisher": "Sankasi OS",
 "device": {"capabilities": {"required": [], "optional": ["keyboard", "mouse"]}, "min_screen": {"width": 320, "height": 480}},
 "entry_points": {"phone": "ui/app.json", "tablet": "ui/app.json", "pc": "ui/app.json"},
 "permissions": ["windows.read", "windows.write"], "transparent": false, "chrome": false}
EOF
cat > "$APP/ui/app.json" <<'EOF'
{"state": {"step": 0},
 "load": [{"as": "workspaces", "bridge": "windows.workspaces"}],
 "tick": {"every": 500, "action": [
   {"set": "state.step", "value": "{{state.step|add:1}}"},
   {"if": "{{state.step == 2}}", "then": [{"bridge": {"method": "windows.add_workspace", "params": {}}, "quiet": true}]},
   {"if": "{{state.step == 6}}", "then": [{"bridge": {"method": "windows.switch_workspace", "params": {"index": 0}}, "quiet": true}]}]},
 "root": {"type": "stack", "dir": "v", "children": [{"type": "text", "text": "workspaces {{data.workspaces.count}}"}]}}
EOF

o="$OUT/run1"
mkdir -p "$o/home/.config/sankasi" "$o/run"
printf '{"schema": 1, "dock": {"use_package_dock": false}}\n' > "$o/home/.config/sankasi/layout.json"
export HOME="$o/home" XDG_RUNTIME_DIR="$o/run"
timeout 240 "$COMP" > "$o/compositor.log" 2>&1 &
i=0; while [ ! -S "$o/run/wayland-0" ] && [ $i -lt 120 ]; do sleep 0.25; i=$((i+1)); done
for a in calculator notes; do
    timeout 200 "$UI" wl --app "$R/apps/$a" --size 480x360 > "$o/$a.log" 2>&1 &
done
n=0; until [ "$(sed 's/\x1b\[[0-9;]*m//g' "$o/compositor.log" | grep -c 'created WindowState for new toplevel')" -ge 2 ]; do
    n=$((n+1)); [ $n -gt 480 ] && { echo "FAIL: the two app windows never came"; exit 1; }; sleep 0.25; done
sleep 2
timeout 120 "$UI" wl --app "$APP" --role overlay --layer top --anchor top,bottom,left,right --exclusive 0 --exit-after-ms 9000 \
    --dump-data "$o/data.json" > "$o/client.log" 2>&1 || true
sed 's/\x1b\[[0-9;]*m//g' "$o/compositor.log" > "$o/compositor.plain"
fail=0
got=$(python3 -c "import json,sys; d=json.load(open(sys.argv[1]))['data']['workspaces']; print(json.dumps([d['active'], d['count'], [w['windows'] for w in d['workspaces']]]))" "$o/data.json") || { echo "FAIL: the client dumped no data"; fail=1; got=""; }
echo "the desktop client was last told (shown, count, windows per workspace): $got"
[ "$got" = "[0, 2, [2, 0]]" ] || { echo "FAIL: expected the first of two workspaces shown with both windows on it"; fail=1; }
grep -q 'workspace request.*Add' "$o/compositor.plain" && echo "ok   the compositor got the add request" || { echo "FAIL: the compositor never got the add request"; fail=1; }
grep -q 'workspace request.*Switch(0)' "$o/compositor.plain" && echo "ok   the compositor got the switch request" || { echo "FAIL: the compositor never got the switch request"; fail=1; }
[ $fail = 0 ] && echo "PASS workspace e2e ($OUT)" || { echo "logs in $OUT"; exit 1; }
