#!/bin/sh
# Sankasi OS greetd default_session wrapper.
#
# BL411: Starts the Sankasi compositor in greeter mode and launches
# sankasi-greeter as the sole client. If the greeter binary is missing
# or fails to start, falls back to agreety so the user is never left
# at a blank console. When the greeter exits (successful login or power
# action), the compositor shuts down and greetd proceeds to the user session.
#
# BL411: If the graphical greeter fails to start (binary missing, compositor
# crash, or greeter exit code != 0 within the first 5 seconds), fall back to
# agreety so users always get a login prompt instead of a dead console.
#
# Environment:
#   WAYLAND_DISPLAY — set by the compositor for the greeter client.
#   SANKASI_GREETER_MODE=1 — tells the compositor to run in greeter mode
#     (no wallpaper, no top bar, no dock; only the greeter surface).

set -e

COMPOSITOR="/usr/bin/sankasi-compositor"

# BL4941: whatever way this script ends — the greeter exits, fails early, or
# greetd kills the wrapper itself when the user session is ready — the greeter
# compositor must never survive as an orphan (PPID 1) on the session's VT.
# Without the trap, a TERM aimed at the wrapper (greetd's session teardown)
# skips the kill/wait lines below and the compositor reparents to init, then
# fights the user compositor for DRM master (the the test laptop flicker).
COMPOSITOR_PID=
bl4941_stop_compositor() {
    if [ -n "$COMPOSITOR_PID" ] && kill -0 "$COMPOSITOR_PID" 2>/dev/null; then
        kill -TERM "$COMPOSITOR_PID" 2>/dev/null || true
        WAITED=0
        while kill -0 "$COMPOSITOR_PID" 2>/dev/null && [ "$WAITED" -lt 50 ]; do
            sleep 0.1
            WAITED=$((WAITED + 1))
        done
        kill -KILL "$COMPOSITOR_PID" 2>/dev/null || true
        wait "$COMPOSITOR_PID" 2>/dev/null || true
    fi
}
trap bl4941_stop_compositor EXIT INT TERM HUP
# set -e aborts also trigger the EXIT trap; keep going so we always clean up.
set +e
GREETER="/usr/bin/sankasi-greeter"
AGREETY="/usr/sbin/agreety"

# BL411: Fall back to agreety if the graphical stack is unavailable.
fallback_to_agreety() {
    echo "sankasi-greeter-session: falling back to agreety" >&2
    # a text login needs the console: let Plymouth go (it was only deactivated, waiting for a compositor frame that will not come)
    /usr/bin/plymouth quit 2>/dev/null || true
    if [ -x "$AGREETY" ]; then
        exec "$AGREETY" --cmd /usr/bin/sankasi-session
    fi
    # No agreety either; nothing we can do.
    echo "sankasi-greeter-session: agreety not found at $AGREETY" >&2
    exit 1
}

if [ ! -x "$COMPOSITOR" ]; then
    echo "sankasi-greeter-session: compositor not found at $COMPOSITOR" >&2
    fallback_to_agreety
fi

if [ ! -x "$GREETER" ]; then
    echo "sankasi-greeter-session: greeter not found at $GREETER" >&2
    fallback_to_agreety
fi

export SANKASI_GREETER_MODE=1
# CA1: the greeter's info log (users, selected user, login attempts, failures) goes to the journal through greetd.
export RUST_LOG="${RUST_LOG:-info,zbus=warn,tracing=warn}"
case "$RUST_LOG" in *zbus*) ;; *) RUST_LOG="$RUST_LOG,zbus=warn,tracing=warn"; export RUST_LOG ;; esac

# SC8: a test machine (/etc/sankasi/test-input, the marker the PC checks' inspect socket already hangs off) lets its checks capture the
# greeter's screen with grim (screencopy is off for any other process by default, BL656). Never set on a production machine.
[ -e /etc/sankasi/test-input ] && export SANKASI_ALLOW_USER_SCREENCOPY=1

# Start the compositor in the background. It binds a Wayland socket and
# prints the display name to stdout once ready.
# BL5139: redirect stderr to /dev/ttyS0 so fbdev fallback diagnostics are
# visible on serial even after setsid detaches from the controlling tty.
# BL5589: only when the serial port is writable. The greeter runs as _greetd and /dev/ttyS0 is root:dialout, so the redirect failed, the shell
# never started the compositor and the login fell back to agreety (found by the the build host test VM, where ttyS0 exists).
if [ -w /dev/ttyS0 ]; then
    "$COMPOSITOR" 2>/dev/ttyS0 &
else
    "$COMPOSITOR" &
fi
COMPOSITOR_PID=$!

# Wait briefly for the compositor to bind its socket. The compositor sets
# WAYLAND_DISPLAY before entering the event loop; we poll for it.
TRIES=0
while [ -z "$WAYLAND_DISPLAY" ] && [ "$TRIES" -lt 50 ]; do
    sleep 0.1
    TRIES=$((TRIES + 1))
    # Check if the compositor died during startup.
    if ! kill -0 "$COMPOSITOR_PID" 2>/dev/null; then
        echo "sankasi-greeter-session: compositor exited during startup" >&2
        fallback_to_agreety
    fi
    # The compositor exports WAYLAND_DISPLAY to its own environment;
    # we read it from /proc if available, otherwise rely on the default.
    if [ -r "/proc/$COMPOSITOR_PID/environ" ]; then
        WAYLAND_DISPLAY=$(tr '\0' '\n' < "/proc/$COMPOSITOR_PID/environ" \
            | grep '^WAYLAND_DISPLAY=' | cut -d= -f2-)
    fi
done

export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"

# Launch the greeter as the foreground process. When it exits, we tear
# down the compositor.
"$GREETER" &
GREETER_PID=$!

# BL411: If the greeter exits with an error within the first 5 seconds,
# treat it as a startup failure and fall back to agreety.
EARLY_CHECK=0
while [ "$EARLY_CHECK" -lt 50 ]; do
    if ! kill -0 "$GREETER_PID" 2>/dev/null; then
        wait "$GREETER_PID" 2>/dev/null
        GREETER_EARLY_EXIT=$?
        if [ "$GREETER_EARLY_EXIT" -ne 0 ]; then
            echo "sankasi-greeter-session: greeter failed early (exit $GREETER_EARLY_EXIT)" >&2
            kill "$COMPOSITOR_PID" 2>/dev/null || true
            wait "$COMPOSITOR_PID" 2>/dev/null || true
            fallback_to_agreety
        fi
        break
    fi
    sleep 0.1
    EARLY_CHECK=$((EARLY_CHECK + 1))
done

# Greeter is running normally; wait for it to finish.
wait "$GREETER_PID" 2>/dev/null
GREETER_EXIT=$?

# BL411: If the greeter crashed (non-zero exit) and agreety is available,
# fall back to agreety so the user can still log in.
if [ "$GREETER_EXIT" -ne 0 ] && [ -x "$AGREETY" ]; then
    echo "sankasi-greeter-session: greeter exited with code $GREETER_EXIT, falling back to agreety" >&2
    # Stop the compositor first — agreety runs on the tty directly.
    kill "$COMPOSITOR_PID" 2>/dev/null || true
    wait "$COMPOSITOR_PID" 2>/dev/null || true
    exec "$AGREETY" --command /usr/bin/sankasi-desktop
fi

# Greeter exited normally; stop the compositor.
kill "$COMPOSITOR_PID" 2>/dev/null || true
wait "$COMPOSITOR_PID" 2>/dev/null || true

exit "$GREETER_EXIT"