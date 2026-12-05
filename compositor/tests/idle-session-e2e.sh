#!/bin/sh
# D09 idle CPU, the whole session (not the compositor alone): the real chain (sankasi-session, compositor-supervise,
# compositor-panels, the compositor and the panels it starts: top bar, dock and the rest), headless at 3840x2160 with
# every changed frame composed on the CPU as the DRM path does. After the panels settle, with no input at all, for
# IDLE_SECONDS (default 20) it reads the CPU time of every process in the session and the compositor's own once-a-second
# "row919: fps_log" lines (loops, composed frames). It fails if more than IDLE_MAX_FRAMES (2) frames were composed, or any process spent more than
# IDLE_MAX_PERCENT (default 2) of a core, or the session as a whole more than 2 * that, or woke up too often.
#
#   cargo build --release --manifest-path compositor/Cargo.toml
#   cargo build --release --features wayland --manifest-path engine/Cargo.toml
#   compositor/tests/idle-session-e2e.sh [OUT_DIR]
# Prints one table (process, percent of a core, ticks) and PASS or FAIL.
set -eu
R=$(cd "$(dirname "$0")/../.." && pwd)
OUT=${1:-$(mktemp -d /tmp/sankasi-idle.XXXX)}   # short: socket paths must fit AF_UNIX
if [ "${E2E_INNER:-}" != 1 ]; then
    mkdir -p "$OUT"
    E2E_INNER=1 E2E_HOME="$HOME" exec unshare -r -m "$0" "$OUT"
fi
mount -t tmpfs none /dev/dri 2>/dev/null || true
mount -t tmpfs none /dev/input 2>/dev/null || true
mount -t tmpfs none /var/lib
P=/var/lib/sankasi/packages
mkdir -p "$P"
for a in top-bar:org.sankasi.top-bar dock:org.sankasi.dock home:org.sankasi.home files:org.sankasi.files launcher:org.sankasi.launcher quick-panel:org.sankasi.quickpanel \
         notification-centre:org.sankasi.notification-centre; do
    PYTHONPATH="$R" python3 -c 'import sys; from tests.signed_install import sign_copy; sign_copy(sys.argv[1], sys.argv[2])' \
        "$R/apps/${a%%:*}" "$P/${a#*:}"
done
TRUSTED=$(PYTHONPATH="$R" python3 -c 'from tests.signed_install import PLATFORM_KEY; print(PLATFORM_KEY)')
USERBASE=$(python3 -c 'import site; print(site.getuserbase())')
TGT=${CARGO_TARGET_DIR:-}
UI=${SANKASI_UI_BIN:-${TGT:+$TGT/release/sankasi-ui}}; UI=${UI:-$R/engine/target/release/sankasi-ui}
COMP=${SANKASI_COMPOSITOR_BIN:-${TGT:+$TGT/release/sankasi-compositor}}; COMP=${COMP:-$R/compositor/target/release/sankasi-compositor}
for b in "$UI" "$COMP"; do [ -x "$b" ] || { echo "SKIP: build $b first"; exit 0; }; done

ROOT="$OUT/root"
mkdir -p "$ROOT/usr/lib/sankasi" "$ROOT/usr/bin" "$OUT/bin"
cp "$R/image/files/usr/lib/sankasi/compositor-supervise" "$ROOT/usr/lib/sankasi/"
printf '#!/usr/bin/python3\nimport sys\nfrom sankasi_shell.compositor_panels import main\nsys.exit(main())\n' \
    > "$ROOT/usr/lib/sankasi/compositor-panels"
ln -s "$COMP" "$ROOT/usr/bin/sankasi-compositor"
sed -e "s#/usr/lib/sankasi/#$ROOT/usr/lib/sankasi/#g" -e "s#/usr/bin/sankasi-compositor#$ROOT/usr/bin/sankasi-compositor#g" \
    "$R/image/files/usr/bin/sankasi-session" > "$OUT/sankasi-session"
printf '#!/bin/sh\nexit 1\n' > "$OUT/bin/systemctl"
chmod +x "$ROOT/usr/lib/sankasi/"* "$OUT/sankasi-session" "$OUT/bin/systemctl"
PANELS="$ROOT/usr/lib/sankasi/compositor-panels"
mkdir -p "$OUT/home/.config/sankasi" "$OUT/run"
printf '{"schema": 1, "home": {"use_package": true}}\n' > "$OUT/home/.config/sankasi/layout.json"
mkdir -p "$OUT/uibin"; ln -sf "$UI" "$OUT/uibin/sankasi-ui"
export HOME="$OUT/home" XDG_RUNTIME_DIR="$OUT/run" SANKASI_NO_LIBSEAT=1 RUST_LOG=info \
    SANKASI_TEST_OUTPUT=3840x2160 SANKASI_HEADLESS_COMPOSE=1 \
    SANKASI_TRUSTED_SIGNING_KEY="$TRUSTED" PYTHONUSERBASE="${PYTHONUSERBASE:-$USERBASE}" \
    PATH="$OUT/bin:$OUT/uibin:$PATH" PYTHONPATH="$R/shell:$R" SANKASI_COMPOSITOR_PANELS="$PANELS" SANKASI_TEST_KEYS=""
unset WAYLAND_DISPLAY WAYLAND_SOCKET SANKASI_SHELL_FD 2>/dev/null || true
LOG="$OUT/home/.local/share/sddm/wayland-session.log"
plain() { sed 's/\x1b\[[0-9;]*m//g' "$LOG" 2>/dev/null; }

timeout 300 "$OUT/sankasi-session" &
session=$!
n=0; until plain | grep -q 'kind=TopBar'; do n=$((n+1)); [ $n -gt 480 ] && { echo "FAIL: the top bar never came"; exit 1; }; sleep 0.25; done
sleep "${SETTLE_SECONDS:-12}"
# D09: a person has used the pointer, with the compositor idle in between (each move is found by a pass that follows an
# idle wait that timed out, which once made the compositor wait 50 ms for good): then it must be idle again
for x in 400 700 1000; do
    printf '[%d, 300]' "$x" > "$XDG_RUNTIME_DIR/sankasi/desk-pointer.request"
    sleep 1.5
done
sleep 5
python3 - "$session" "$LOG" "${IDLE_SECONDS:-20}" "${IDLE_MAX_PERCENT:-2}" <<'PY'
import os, re, sys, time
root_pid, log, secs, per_max = sys.argv[1], sys.argv[2], float(sys.argv[3]), float(sys.argv[4])
hz = os.sysconf("SC_CLK_TCK")
def tree(root):
    kids, seen = {}, {int(root)}
    for p in os.listdir("/proc"):
        if p.isdigit():
            try:
                kids.setdefault(int(open(f"/proc/{p}/stat").read().rsplit(")", 1)[1].split()[1]), []).append(int(p))
            except (OSError, ValueError, IndexError):
                pass
    todo = [int(root)]
    while todo:
        for c in kids.get(todo.pop(), []):
            if c not in seen:
                seen.add(c)
                todo.append(c)
    return seen
def snap():
    r = {}
    for p in map(str, tree(root_pid)):
        try:
            st = open(f"/proc/{p}/stat").read()
            comm = st[st.index("(") + 1:st.rindex(")")]
            f = st[st.rindex(")") + 2:].split()
            cmd = open(f"/proc/{p}/cmdline", "rb").read().replace(b"\0", b" ").decode()[:70]
        except (OSError, ValueError):
            continue
        wake = 0
        threads = {}
        for t in os.listdir(f"/proc/{p}/task"):
            try:
                n = sum(int(l.split()[1]) for l in open(f"/proc/{p}/task/{t}/status") if "voluntary_ctxt_switches" in l)
                threads[(t, open(f"/proc/{p}/task/{t}/comm").read().strip())] = n
                wake += n
            except OSError:
                pass
        r[p] = (comm, cmd, int(f[11]) + int(f[12]), wake, threads)   # utime + stime, context switches, per thread
    return r
def plain():
    return re.sub(r"\x1b\[[0-9;]*m", "", open(log, errors="replace").read())
n0 = len(re.findall(r"row919: fps_log", plain()))
a, t0 = snap(), time.monotonic()
time.sleep(secs)
b, t1 = snap(), time.monotonic()
lines = [l for l in plain().splitlines() if "row919: fps_log" in l][n0:]
rows, total = [], 0.0
for p, (comm, cmd, tb, wb, thb) in b.items():
    if p in a:
        pct = 100 * (tb - a[p][2]) / hz / (t1 - t0)
        total += pct
        rows.append((pct, p, comm, cmd, (wb - a[p][3]) / (t1 - t0), {k: (v - a[p][4].get(k, 0)) / (t1 - t0) for k, v in thb.items()}))
rows.sort(reverse=True)
print(f"idle for {t1 - t0:.1f} s, no input; percent of one core:")
for pct, p, comm, cmd, wps, thr in rows[:8]:
    print(f"  {pct:5.2f}%  {wps:6.1f} wakeups/s  {p:>6} {comm:<16} {cmd}")
    for (tid, name), w in sorted(thr.items(), key=lambda kv: -kv[1])[:4]:
        if w >= 0.5:
            print(f"           thread {tid:>7} {name:<16} {w:5.1f} wakeups/s")
print(f"  {total:5.2f}%  all processes of the session")
composed = sum(int(m.group(1)) for l in lines for m in [re.search(r"composed=(\d+)", l)] if m)
loops = sum(int(m.group(1)) for l in lines for m in [re.search(r"loops=(\d+)", l)] if m)
print(f"compositor: {len(lines)} one-second logs, {loops} loops, {composed} frames composed")
bad = []
if composed > int(os.environ.get("IDLE_MAX_FRAMES", 2)):
    bad.append(f"{composed} frames were composed with nothing changing (the dirty sources: {lines[-1][-160:] if lines else ''})")
if rows and rows[0][0] > per_max:
    bad.append(f"{rows[0][2]} ({rows[0][1]}) used {rows[0][0]:.2f}% of a core, over {per_max}%")
if total > 2 * per_max:
    bad.append(f"the session used {total:.2f}%, over {2 * per_max}%")
for pct, p, comm, cmd, wps, thr in rows:
    # the idle compositor waits for events (about 4 passes a second, D09); a panel sleeps in its
    # event loop and wakes for its own timer (the dock 500 ms, the engine's 250 ms safety net): a handful a second
    limit = 10 if comm.startswith("sankasi-composi") else 60
    if wps > limit:
        bad.append(f"{comm} ({p}) woke {wps:.0f} times a second, over {limit}")
if not lines:
    bad.append("the compositor logged no fps_log lines: nothing was measured")
for x in bad:
    print("FAIL:", x)
sys.exit(1 if bad else 0)
PY
rc=$?
kill -TERM $session 2>/dev/null || true
wait $session 2>/dev/null || true
[ $rc = 0 ] && echo "PASS idle session e2e ($OUT)" || { echo "logs in $OUT"; exit 1; }
