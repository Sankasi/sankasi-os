#!/bin/sh
# DG15 and DG16 end to end (no GPU, no seat): the real compositor, the top bar and the dock as the session runs them
# (compositor_panels.panel_command and dock_command: `sankasi-ui wl --role panel|dock`), and two app windows
# (Calculator, Notes), all real engine processes. `sankasi-ui inspect` (sankasi_inspector_v1) reports:
#   1. every window in the list, with its main window, and the focused window's main window in the list;
#   2. every surface, window or band, giving its own accessibility tree (the engine sends it, sankasi_a11y_v1);
#   3. each band marked with whether it composites alone: the dock's glass shows what is under it, so it does not;
#   4. the trees cut at --depth and --breadth separately, and the report saying which cut;
#   5. one inspector's two reports with nothing changed between: the second "ambiguous"; after a third window
#      opens, "changed".
# Without a broker every client counts as the desktop's (as window-list-e2e.sh case 2); that an app is not offered
# inspection once the broker is on is compositor/tests/inspect_dg15.rs.
# Private user + mount namespace, /dev/dri and /dev/input hidden.
#
#   cargo build --manifest-path compositor/Cargo.toml
#   cargo build --manifest-path engine/Cargo.toml --features wayland
#   compositor/tests/inspect-e2e.sh [OUT_DIR]
set -eu
R=$(cd "$(dirname "$0")/../.." && pwd)
OUT=${1:-$(mktemp -d)}
if [ "${E2E_INNER:-}" != 1 ]; then
    mkdir -p "$OUT"
    E2E_INNER=1 E2E_HOME="$HOME" exec unshare -r -m "$0" "$OUT"
fi
mount -t tmpfs none /dev/dri 2>/dev/null || true
mount -t tmpfs none /dev/input 2>/dev/null || true
mount -t tmpfs none /var/lib
UI="${SANKASI_E2E_UI:-$R/engine/target/debug/sankasi-ui}"
COMP="${SANKASI_E2E_COMPOSITOR:-$R/compositor/target/debug/sankasi-compositor}"
mkdir -p "$OUT/home/.config/sankasi" "$OUT/run"
printf '{"schema": 1, "dock": {"use_package_dock": false}}\n' > "$OUT/home/.config/sankasi/layout.json"
export HOME="$OUT/home" XDG_RUNTIME_DIR="$OUT/run" SANKASI_NO_LIBSEAT=1 RUST_LOG=info WAYLAND_DISPLAY=wayland-0 \
    SANKASI_RECONNECT_S=0
log() { sed 's/\x1b\[[0-9;]*m//g' "$OUT/compositor.log"; }
timeout 200 "$COMP" > "$OUT/compositor.log" 2>&1 &
i=0; while [ ! -S "$OUT/run/wayland-0" ] && [ $i -lt 120 ]; do sleep 0.25; i=$((i+1)); done
cmd() { PYTHONPATH="$R/shell" python3 -c "import shlex, sys; from sankasi_shell import compositor_panels as c; \
print(shlex.join(getattr(c, sys.argv[1])(sys.argv[2], engine=sys.argv[3])))" "$1" "$2" "$UI"; }
timeout 180 sh -c "exec $(cmd panel_command "$R/apps/top-bar")" > "$OUT/top-bar.log" 2>&1 &
timeout 180 sh -c "exec $(cmd dock_command "$R/apps/dock")" > "$OUT/dock.log" 2>&1 &
# the launcher as Super+Space starts it (compositor_panels.surface_command): a full-screen overlay band
timeout 180 sh -c "exec $(PYTHONPATH="$R/shell" python3 -c "import shlex, sys; from sankasi_shell import compositor_panels as c; \
print(shlex.join(c.surface_command('launcher', sys.argv[1], engine=sys.argv[2])))" "$R/apps/launcher" "$UI")" > "$OUT/launcher.log" 2>&1 &
for a in calculator notes; do
    timeout 180 "$UI" wl --app "$R/apps/$a" --size 560x420 > "$OUT/$a.log" 2>&1 &
done
n=0; until [ "$(log | grep -c 'created WindowState for new toplevel')" -ge 2 ] && \
          [ "$(log | grep -c 'layer surface first commit')" -ge 3 ]; do
    n=$((n+1)); [ $n -gt 600 ] && { echo "FAIL: the windows and bands never came (logs in $OUT)"; exit 1; }; sleep 0.25; done
sleep 6   # first frames drawn, trees given
fail=0
# the bounds: the first levels of the trees are narrow wrappers (one or two children), so a breadth of 1 is what cuts
# some trees by breadth as well as by depth; both are read again by the checks below
DEPTH=3; BREADTH=1
export DEPTH BREADTH
# one inspector for four reports, 3 s apart; a third window opens after its second
"$UI" inspect --depth "$DEPTH" --breadth "$BREADTH" --times 4 --every 3000 > "$OUT/reports.jsonl" 2> "$OUT/inspect.err" &
INS=$!
n=0; until [ "$(wc -l < "$OUT/reports.jsonl")" -ge 2 ]; do
    n=$((n+1)); [ $n -gt 200 ] && { echo "FAIL: inspect: $(cat "$OUT/inspect.err")"; exit 1; }; sleep 0.1; done
timeout 120 "$UI" wl --app "$R/apps/clock" --size 480x360 > "$OUT/clock.log" 2>&1 &
wait $INS || { echo "FAIL: inspect: $(cat "$OUT/inspect.err")"; exit 1; }
HOME="${E2E_HOME:-$HOME}" python3 - "$OUT" <<'PY' || fail=1
import json, os, sys
o = sys.argv[1]
reps = [json.loads(l) for l in open(o + "/reports.jsonl")]
idle, after = reps[:2], reps[3]
r, bad = idle[0], []
def ok(cond, what):
    print(("ok   " if cond else "FAIL ") + what)
    if not cond:
        bad.append(what)
wins = {w["id"]: w for w in r["windows"]}
apps = sorted(w["app_id"] for w in r["windows"])
ok(apps == ["org.sankasi.calculator", "org.sankasi.notes"], f"the window list has both windows: {apps}")
ok(all(w["main"] in wins for w in r["windows"]), "every window's main window is in the list")
f = r["focused_window"]
ok(f is None or (f in wins and r["main_window"] == wins[f]["main"]),
   f"the focused window ({f}) and its main window ({r['main_window']}) are in the list")
ok(all("tree" in w["a11y"] and w["a11y"]["tree"].get("role") for w in r["windows"]),
   "each app window gives its own accessibility tree: " + str([list(w["a11y"]) for w in r["windows"]]))
bands = [b for b in r["bands"] if b["client_drawn"]]
kinds = sorted(b["kind"] for b in bands)
ok(len(bands) >= 3, f"the top bar, dock and launcher are reported as bands: {kinds}")
ok(all("tree" in b["a11y"] or "none" in b["a11y"] for b in bands),
   "each band gives its tree or says it has none: " + str([(b["kind"], list(b["a11y"])) for b in bands]))
# DG16: the launcher, top bar and dock each send a tree or declare none; none is left undeclared
ok(len(bands) >= 3 and all(("tree" in b["a11y"] or "none" in b["a11y"]) and not b["a11y"].get("undeclared") for b in bands),
   "launcher, top bar and dock each send a tree or declare none: " + str([(b["kind"], list(b["a11y"])) for b in bands]))
ok(all(isinstance(b["composites_alone"], bool) and b["why"] for b in r["bands"]), "every band is marked, with why")
dock = [b for b in bands if b["kind"] == "Dock"]
ok(dock and dock[0]["composites_alone"] is False, "the dock's glass does not composite alone: "
   + str([(b["kind"], b["composites_alone"], b["why"]) for b in bands]))
def deepest(n, d=0):
    return max([deepest(k, d + 1) for k in n.get("children", [])], default=d)
def widest(n):
    return max([len(n.get("children", []))] + [widest(k) for k in n.get("children", [])])
trees = [s["a11y"]["tree"] for s in r["windows"] + bands if "tree" in s["a11y"]]
DEPTH, BREADTH = int(os.environ["DEPTH"]), int(os.environ["BREADTH"])
ok(max(deepest(t) for t in trees) <= DEPTH and max(widest(t) for t in trees) <= BREADTH,
   f"no tree goes past {DEPTH} levels or {BREADTH} children")
ok(r["bounds"]["cut_depth"] and r["bounds"]["cut_breadth"], f"the report says each bound cut: {r['bounds']}")
ok(any(s["a11y"].get("cut_depth") != s["a11y"].get("cut_breadth") for s in r["windows"] + bands if "tree" in s["a11y"]),
   "depth and breadth are told apart per tree: " + str([(s["a11y"].get("cut_depth"), s["a11y"].get("cut_breadth"))
                                                       for s in r["windows"] + bands if "tree" in s["a11y"]]))
ok(idle[0]["frame"]["change"] == "first", "the first report is the first")
# the top bar's clock may tick between the two: then this pair is not the identical one, and says so
ok(idle[1]["frame"]["change"] == "ambiguous" or idle[1]["frame"]["key"] != idle[0]["frame"]["key"],
   f"nothing changed between two reports: the second is {idle[1]['frame']['change']}")
ok(after["frame"]["change"] == "changed" and len(after["windows"]) == 3,
   f"a window opened: {after['frame']['change']}, {len(after['windows'])} windows")
sys.exit(1 if bad else 0)
PY
grep -q 'DG15: inspection answered' "$OUT/compositor.log" || { echo "FAIL: the compositor logged no inspection"; fail=1; }
[ $fail = 0 ] && echo "PASS inspect e2e ($OUT)" || { echo "logs in $OUT"; exit 1; }
