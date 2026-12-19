#!/bin/sh
# Sankasi session entry point — exec'd by greetd as the login session command.
# Runs sankasi-compositor in the foreground so the logind session stays alive
# and libseat can take the seat. On crash, respawns the compositor up to
# MAX_CRASHES times within CRASH_WINDOW seconds; if the limit is exceeded the
# session exits and greetd returns to the greeter (SC8: no black screen).
#
# BL410: do NOT use set -e. Children (sankasi-welcome, wait) may exit with
# non-zero status from signals or normal operation; set -e would kill this
# script on any such exit even though we trap the signals ourselves. All
# error handling is explicit below.

export XDG_SESSION_TYPE=wayland
export XDG_CURRENT_DESKTOP=sankasi

# BL10076 (design review 17 Dec 10:35 PM: "all apps should be using Wayland"): the session's environment.d, read with the same
# rules as systemd-environment-d-generator(5) - the person's own directory, then the data dirs, then /etc - so an app the
# session launches gets ELECTRON_OZONE_PLATFORM_HINT=wayland (image/files/session-env/10-sankasi-wayland.conf) whether or
# not a user manager is involved. A variable the session already carries wins: this never overrides the person's choice.
for env_dir in "${XDG_CONFIG_HOME:-$HOME/.config}/environment.d" /usr/share/environment.d /etc/environment.d; do
    [ -d "$env_dir" ] || continue
    for env_file in "$env_dir"/*.conf; do
        [ -f "$env_file" ] || continue
        while IFS= read -r line || [ -n "$line" ]; do
            case "$line" in
                ''|\#*) continue ;;
                *=*) ;;
                *) continue ;;
            esac
            key=${line%%=*}
            case "$key" in *[!A-Za-z0-9_]*|'') continue ;; esac
            # A variable this session already carries is the person's, not the file's: never overridden here.
            eval '[ -n "${'"$key"'+set}" ]' && continue
            export "$line"
        done < "$env_file"
    done
done

# Flathub apps (installed by the Store into the user installation) export their .desktop files and icons here; the
# XDG spec wants them in XDG_DATA_DIRS, which also lets xdg-desktop-portal and the launcher find them.
export XDG_DATA_DIRS="${XDG_DATA_DIRS:-/usr/local/share:/usr/share}:${HOME}/.local/share/flatpak/exports/share:/var/lib/flatpak/exports/share"

# NVIDIA GBM/EGL: pick the nvidia-drm backend when modeset=1 is active.
export GBM_BACKEND=nvidia-drm
export __GLX_VENDOR_LIBRARY_NAME=nvidia

# No SANKASI_WALLPAPER here: that variable overrides the person's choice in Settings (desktop.json), so the picture
# chosen in Settings was never shown (the test machine 26 Nov: inspect said `default`). The compositor falls back to the shipped
# default (default.png) when nothing is chosen.

# RUST_LOG is not exported for the whole session (the apps the compositor starts inherit its environment, and env_logger apps log
# errors only without it): the compositor adds zbus=warn,tracing=warn itself, each daemon below is started with its own RUST_LOG.

# BL1337: carry the greeter's explicit test-machine capture opt-in into the
# logged-in desktop too. greetd starts a fresh user session, so the greeter's
# environment is not inherited. Normal installations keep capture off unless
# the person opts in through desktop.json or the session environment.
[ -e /etc/sankasi/test-input ] && export SANKASI_ALLOW_USER_SCREENCOPY=1

# Session logging — capture stdout/stderr for diagnostics.
LOG_DIR="${HOME:-/root}/.local/state/sankasi"
mkdir -p "$LOG_DIR"
# BL9928: older builds wrote the code of every key typed, passwords included, into these logs. Take those lines out once, and let nobody else
# read the logs. (The debug logs of Terminal, Files and the Store, the on-screen keyboard's, and the compositor's own in the runtime folder.)
remove_logged_keys() {
    chmod 700 "$1" 2>/dev/null || true
    [ -e "$1/.keys-removed-2" ] && return 0
    for f in "$1"/*.log "$1"/*.log.[0-9]; do
        [ -f "$f" ] && [ ! -L "$f" ] || continue
        chmod 600 "$f" 2>/dev/null || true
        LC_ALL=C sed -i -E "/keyboard key event|keycode|key code=|[ ]key [0-9]+(:| ->)|toolkit-key|shortcut code=|pid=[0-9]+ (text |hist (query|pick) |palette query |prefs key [0-9]|osc133 )|query=|search: \"|BL9701: (key|committing) '|password was submitted|PIN was submitted/d" "$f" 2>/dev/null || return 0
    done
    : > "$1/.keys-removed-2"
}
remove_logged_keys "$LOG_DIR"
[ -d "${XDG_RUNTIME_DIR:-}/sankasi" ] && remove_logged_keys "$XDG_RUNTIME_DIR/sankasi"
# BL10076: take the apps this person forced onto X11 during the BL9648 Chrome-on-Wayland workaround back to Wayland,
# once per login and before anything is launched. It rewrites only files carrying --ozone-platform=x11 or
# ELECTRON_OZONE_PLATFORM_HINT=x11, keeps the original under ~/.local/state/sankasi/wayland-migrate/, and is silent when
# there is nothing to do. A failure here must not cost the session its desktop, so it is logged and passed over.
if [ -x /usr/bin/sankasi-wayland-migrate ]; then
    /usr/bin/sankasi-wayland-migrate --quiet >>"$LOG_DIR/wayland-migrate.log" 2>&1 ||
        echo "sankasi-session: sankasi-wayland-migrate failed; see $LOG_DIR/wayland-migrate.log" >&2
fi

SESSION_LOG="$LOG_DIR/session.log"
# The log is capped (the test machine 26 Nov: 658 MB): at start a log over SESSION_LOG_MAX_MB (default 64) becomes session.log.1 (one old file kept),
# and while the session runs a watcher moves a log over the cap to session.log.1 and truncates it in place (the session holds it open
# in append mode, so it carries on writing at the new end).
SESSION_LOG_MAX_MB="${SESSION_LOG_MAX_MB:-64}"
if [ -f "$SESSION_LOG" ] && [ "$(stat -c %s "$SESSION_LOG" 2>/dev/null || echo 0)" -gt $((SESSION_LOG_MAX_MB * 1024 * 1024)) ]; then
    mv -f "$SESSION_LOG" "$SESSION_LOG.1"
fi
exec >>"$SESSION_LOG" 2>&1
SESSION_PID=$$
(
    while sleep 300 && kill -0 "$SESSION_PID" 2>/dev/null; do
        [ -f "$SESSION_LOG" ] || continue
        if [ "$(stat -c %s "$SESSION_LOG" 2>/dev/null || echo 0)" -gt $((SESSION_LOG_MAX_MB * 1024 * 1024)) ]; then
            cp -f "$SESSION_LOG" "$SESSION_LOG.1" && : > "$SESSION_LOG"
            echo "=== session.log passed ${SESSION_LOG_MAX_MB} MB: the old part is in session.log.1 ==="
        fi
    done
) </dev/null &
# The daemons' own logs (the top bar, notifications, the polkit agent) are capped the same way, checked every minute: a runaway
# writer (the top bar's zbus at INFO reached 29.9 GB on the test machine, 26 Nov) must not fill the disk before the next 5-minute check.
DAEMON_LOG_MAX_MB="${DAEMON_LOG_MAX_MB:-32}"
(
    while sleep 60 && kill -0 "$SESSION_PID" 2>/dev/null; do
        for f in top-bar.log notifications.log polkit-agent.log; do
            [ -f "$LOG_DIR/$f" ] || continue
            if [ "$(stat -c %s "$LOG_DIR/$f" 2>/dev/null || echo 0)" -gt $((DAEMON_LOG_MAX_MB * 1024 * 1024)) ]; then
                # keep the newest 1 MB as .1 (a 30 GB copy is what filled the disk), then truncate in place
                tail -c 1048576 "$LOG_DIR/$f" > "$LOG_DIR/$f.1" 2>/dev/null
                : > "$LOG_DIR/$f"
            fi
        done
    done
) </dev/null &
echo "=== Sankasi session start $(date -Iseconds) ==="

# BL491: first login creates XDG user dirs (Desktop, Documents, Downloads, Music, Pictures, Videos, Templates, Public)
# in the user's language and writes ~/.config/user-dirs.dirs. Uses xdg-user-dirs-update when available; falls back to
# creating the standard English dirs and writing the config file directly so the session never fails without the tool.
if command -v xdg-user-dirs-update >/dev/null 2>&1; then
    xdg-user-dirs-update
else
    USER_DIRS_FILE="${HOME:-/root}/.config/user-dirs.dirs"
    if [ ! -f "$USER_DIRS_FILE" ]; then
        mkdir -p "${HOME:-/root}/.config"
        for d in Desktop Documents Downloads Music Pictures Videos Templates Public; do
            mkdir -p "${HOME:-/root}/$d"
        done
        cat > "$USER_DIRS_FILE" <<'EOF'
XDG_DESKTOP_DIR="$HOME/Desktop"
XDG_DOWNLOAD_DIR="$HOME/Downloads"
XDG_TEMPLATES_DIR="$HOME/Templates"
XDG_PUBLICSHARE_DIR="$HOME/Public"
XDG_DOCUMENTS_DIR="$HOME/Documents"
XDG_MUSIC_DIR="$HOME/Music"
XDG_PICTURES_DIR="$HOME/Pictures"
XDG_VIDEOS_DIR="$HOME/Videos"
EOF
        echo "BL491: created XDG user dirs and $USER_DIRS_FILE (xdg-user-dirs-update not available)"
    fi
fi

# xdg-desktop-portal (and the Sankasi backend it starts) are D-Bus activated: they must see which desktop this is, or the
# frontend would not read sankasi-portals.conf and apps would get no file dialog, settings or notifications from us.
if command -v dbus-update-activation-environment >/dev/null 2>&1; then
 dbus-update-activation-environment --systemd XDG_CURRENT_DESKTOP="$XDG_CURRENT_DESKTOP" XDG_SESSION_TYPE="$XDG_SESSION_TYPE" XDG_DATA_DIRS="$XDG_DATA_DIRS" >/dev/null 2>&1 || true
fi

# SC8 crash-recovery parameters: allow up to MAX_CRASHES compositor crashes
# within CRASH_WINDOW seconds. Beyond that, exit so greetd shows the greeter
# instead of looping into a black screen.
MAX_CRASHES=3
CRASH_WINDOW=60
CRASH_COUNT=0
CRASH_WINDOW_START=""

WAYLAND_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/wayland-0"

# First-boot Welcome: the compositor starts it (BL20) once it is up, and the wizard decides by itself (is_done: the
# per-user ~/.config/sankasi/welcome-done, or the installer's /var/lib/sankasi/welcome-done pending). It used to be run here, BEFORE
# the compositor, where it could only die with "NoCompositor" (three panics in welcome.log on every first login).

# BL410: set KD_GRAPHICS + K_OFF on the controlling tty BEFORE setsid
# detaches the session. After setsid the compositor no longer owns tty7
# (/dev/ttyN is root:tty 0600) and gets EPERM on KDSETMODE/KDSKBMODE.
# The helper runs in this process which still holds the controlling tty.
VT_HELPER="/usr/libexec/sankasi/vt-set-graphics"
if [ -x "$VT_HELPER" ]; then
 "$VT_HELPER" || echo "BL410: vt-set-graphics failed (exit $?), continuing without KD_GRAPHICS/K_OFF" >&2
fi

# BL410: restore VT mode on exit so the console is usable if greetd
# restarts agreety on this tty. Trap terminal signals so the respawn
# loop survives Ctrl+C — without this, a child dying from SIGINT causes
# wait to return non-zero and the script exits even though we trapped
# the signal ourselves (dash/sh don't distinguish signal-death from
# explicit exit in wait's return value when set -e was removed).
cleanup_vt() {
 if [ -x "$VT_HELPER" ]; then
 "$VT_HELPER" --restore || true
 fi
 # SC8 (the test machine 26 Nov): after the crash limit the polkit agent and its supervisor loop outlived the script and kept the logind
 # session "closing" for good, so greetd never got the seat back for a clean greeter / autologin. End the session's helpers.
 [ -n "$POLKIT_SUP_PID" ] && kill "$POLKIT_SUP_PID" 2>/dev/null
 pkill -u "$(id -u)" -f '^/usr/bin/sankasi-polkit-agent' 2>/dev/null || true
}
trap cleanup_vt EXIT
trap '' INT QUIT TSTP HUP

# Compositor respawn loop with crash-rate limiting (SC8).
while true; do
 # Clean up stale Wayland socket from previous iteration.
 rm -f "$WAYLAND_SOCK" 2>/dev/null || true

 # BL410: start compositor in a new session with no controlling tty.
 # The compositor no longer needs to set KD_GRAPHICS/K_OFF itself;
 # vt-set-graphics already did that above while we still owned the tty.
 setsid /usr/bin/sankasi-compositor </dev/null &
 COMPOSITOR_PID=$!

 # Wait up to 10s for the Wayland socket to appear.
 WAIT=0
 while [ ! -S "$WAYLAND_SOCK" ] && [ "$WAIT" -lt 10 ]; do
 sleep 0.5
 WAIT=$((WAIT + 1))
 done

 if [ ! -S "$WAYLAND_SOCK" ]; then
 echo "ERROR: wayland-0 socket did not appear after 10s" >&2
 kill "$COMPOSITOR_PID" 2>/dev/null || true
 # Socket failure counts as a crash for rate-limiting purposes.
 CRASH_COUNT=$((CRASH_COUNT + 1))
 NOW=$(date +%s)
 if [ -z "$CRASH_WINDOW_START" ]; then
 CRASH_WINDOW_START=$NOW
 fi
 ELAPSED=$((NOW - CRASH_WINDOW_START))
 if [ "$ELAPSED" -gt "$CRASH_WINDOW" ]; then
 CRASH_COUNT=1
 CRASH_WINDOW_START=$NOW
 fi
 if [ "$CRASH_COUNT" -ge "$MAX_CRASHES" ]; then
 echo "SC8: compositor failed $CRASH_COUNT times in ${ELAPSED}s — returning to greeter" >&2
 exit 1
 fi
 echo "SC8: compositor socket failure ($CRASH_COUNT/$MAX_CRASHES), retrying..." >&2
 continue
 fi
 echo "Wayland socket ready after ${WAIT}x0.5s"

 # Export WAYLAND_DISPLAY so child processes (top bar, etc.) can find the
 # compositor socket. Derived from the socket basename (wayland-0 → wayland-0).
 export WAYLAND_DISPLAY="$(basename "$WAYLAND_SOCK")"

 # BL707: the X11 display Xwayland serves. The compositor writes it to $XDG_RUNTIME_DIR/sankasi/xwayland-display (":N") once
 # Xwayland is up; the top bar, and through it every app the launcher starts, runs under this script, not under the
 # compositor, so it must carry DISPLAY from here or an X11 app (xterm) never finds its server. Wait a few seconds for the
 # file; no Xwayland (binary missing, SANKASI_NO_XWAYLAND) means no file and no DISPLAY.
 XDISP_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/xwayland-display"
 if [ -x /usr/bin/Xwayland ] && [ -z "${SANKASI_NO_XWAYLAND:-}" ]; then
 XWAIT=0
 while [ ! -s "$XDISP_FILE" ] && [ "$XWAIT" -lt 20 ] && kill -0 "$COMPOSITOR_PID" 2>/dev/null; do
 sleep 0.25
 XWAIT=$((XWAIT + 1))
 done
 fi
 if [ -s "$XDISP_FILE" ]; then
 DISPLAY="$(head -n1 "$XDISP_FILE")"
 export DISPLAY
 echo "Xwayland display $DISPLAY"
 fi

 # BL685: the polkit authentication agent: registers with polkitd for this logind session and shows the themed
 # password dialog when an action (Store installs, pkexec) needs authentication. Restarted if it dies.
 POLKIT_SUP_PID=""
 if [ -x /usr/bin/sankasi-polkit-agent ]; then
 (
 while kill -0 "$COMPOSITOR_PID" 2>/dev/null; do
 echo "$(date -Iseconds) starting sankasi-polkit-agent" >>"$LOG_DIR/polkit-agent.log"
 RUST_LOG=info,zbus=warn,tracing=warn /usr/bin/sankasi-polkit-agent >>"$LOG_DIR/polkit-agent.log" 2>&1
 AGENT_EXIT=$?
 # say why it ended (a crash, a missing system bus ...), so a dead agent is never silent
 echo "$(date -Iseconds) sankasi-polkit-agent exited with status $AGENT_EXIT" >>"$LOG_DIR/polkit-agent.log"
 sleep 2
 done
 ) &
 POLKIT_SUP_PID=$!
 fi

 # The notification daemon: owns org.freedesktop.Notifications on the session bus and draws the toasts (a Wayland client,
 # so it starts after the socket exists, with WAYLAND_DISPLAY set). Restarted if it dies; not started a second time when
 # one is already running (D-Bus activation may have started it).
 NOTIF_SUP_PID=""
 if [ -x /usr/bin/sankasi-notifications ]; then
 # session bus address for the daemon and for activation: the user bus systemd/pam_systemd runs
 if [ -z "${DBUS_SESSION_BUS_ADDRESS:-}" ] && [ -S "${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/bus" ]; then
 export DBUS_SESSION_BUS_ADDRESS="unix:path=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/bus"
 fi
 # services the bus activates (and the systemd user manager) must see the display too
 # Import the complete display environment after the compositor socket is ready.  Apps
 # launched by the user manager (including Electron autostart entries) otherwise inherit
 # the pre-compositor environment after a compositor restart and can exit immediately
 # because the Wayland socket/runtime is not discoverable.
 dbus-update-activation-environment --systemd \
  WAYLAND_DISPLAY XDG_RUNTIME_DIR DBUS_SESSION_BUS_ADDRESS DISPLAY \
  ELECTRON_OZONE_PLATFORM_HINT XDG_CURRENT_DESKTOP XDG_SESSION_TYPE >/dev/null 2>&1 || true
 (
 while kill -0 "$COMPOSITOR_PID" 2>/dev/null; do
 if ! pgrep -u "$(id -u)" -f '^/usr/bin/sankasi-notifications' >/dev/null 2>&1; then
 echo "$(date -Iseconds) starting sankasi-notifications" >>"$LOG_DIR/notifications.log"
 RUST_LOG=info,zbus=warn,tracing=warn /usr/bin/sankasi-notifications >>"$LOG_DIR/notifications.log" 2>&1
 echo "$(date -Iseconds) sankasi-notifications exited with status $?" >>"$LOG_DIR/notifications.log"
 fi
 sleep 2
 done
 ) &
 NOTIF_SUP_PID=$!
 fi

 # BL1716: the desktop icon layer (icons, the desktop sheaf, the desktop menu): a Bottom-layer client, so it sits under every window
 # and below the bar. Supervised, never started twice. BL4747: the restart backs off exponentially (2 s doubling up to 5 min)
 # so a crash-looping desktop cannot spam restarts (102k on the test laptop) or keep the compositor out of idle; after 10 fast
 # failures it stops and logs one line. A long-lived run resets the backoff.
 # SANKASI_DESKTOP_BIN overrides the binary path (the BL4747 backoff test stubs it).
 DESKTOP_BIN="${SANKASI_DESKTOP_BIN:-/usr/bin/sankasi-desktop}"
 DESKTOP_SUP_PID=""
 if [ -x "$DESKTOP_BIN" ]; then
 (
 DESKTOP_BACKOFF=2
 DESKTOP_FAST_FAILS=0
 while kill -0 "$COMPOSITOR_PID" 2>/dev/null; do
 if ! pgrep -f "^$DESKTOP_BIN" >/dev/null 2>&1; then
 echo "$(date -Iseconds) starting sankasi-desktop" >>"$LOG_DIR/desktop.log"
 DESKTOP_STARTED=$(date +%s)
 RUST_LOG=info "$DESKTOP_BIN" >>"$LOG_DIR/desktop.log" 2>&1
 RC=$?
 echo "$(date -Iseconds) sankasi-desktop exited with status $RC" >>"$LOG_DIR/desktop.log"
 # BL4747: a quick exit 0 is a failure too (the desktop got its surface, was refused, and
 # quit cleanly - the the test laptop loop); only a run that lived a minute counts as success.
 DESKTOP_LIVED=$(( $(date +%s) - DESKTOP_STARTED ))
 if [ "$DESKTOP_LIVED" -lt 60 ]; then
  DESKTOP_FAST_FAILS=$((DESKTOP_FAST_FAILS + 1))
  if [ "$DESKTOP_FAST_FAILS" -ge 10 ]; then
   echo "$(date -Iseconds) BL4747: sankasi-desktop failed 10 times in a row (last exit $RC after ${DESKTOP_LIVED}s); giving up until the compositor restarts" >>"$LOG_DIR/desktop.log"
   break
  fi
  sleep "$DESKTOP_BACKOFF"
  DESKTOP_BACKOFF=$((DESKTOP_BACKOFF * 2))
  [ "$DESKTOP_BACKOFF" -gt 300 ] && DESKTOP_BACKOFF=300
 else
  DESKTOP_BACKOFF=2
  DESKTOP_FAST_FAILS=0
 fi
 fi
 sleep 2
 done
 ) &
 DESKTOP_SUP_PID=$!
 fi

 # BL10123: separate bottom-anchored Dock layer-shell client.
 if [ -x /usr/bin/sankasi-dock ]; then
 ( while kill -0 "$COMPOSITOR_PID" 2>/dev/null; do
     if ! pgrep -u "$(id -u)" -f '^/usr/bin/sankasi-dock' >/dev/null 2>&1; then
       /usr/bin/sankasi-dock >>"$LOG_DIR/dock.log" 2>&1
     fi
     sleep 2
   done ) &
 fi

 # Top bar supervisor: start the bar after the socket exists, restart on death.
 TOP_BAR_PID=""
 if [ -x /usr/bin/sankasi-top-bar ]; then
 while kill -0 "$COMPOSITOR_PID" 2>/dev/null; do
 if [ -z "$TOP_BAR_PID" ] || ! kill -0 "$TOP_BAR_PID" 2>/dev/null; then
 echo "$(date -Iseconds) starting sankasi-top-bar"
 RUST_LOG=info,zbus=warn,tracing=warn /usr/bin/sankasi-top-bar \
 >>"$LOG_DIR/top-bar.log" 2>&1 &
 TOP_BAR_PID=$!
 fi
 # BL9778: block until the bar exits (it does when the compositor goes) instead of waking every second; the pause
 # only keeps a bar that dies at once from restarting in a tight loop
 wait "$TOP_BAR_PID" 2>/dev/null || true
 sleep 1
 done
 # Compositor exited; clean up top bar.
 kill "$TOP_BAR_PID" 2>/dev/null || true
 wait "$TOP_BAR_PID" 2>/dev/null || true
 fi

 # BL9701: on-screen keyboard for tablet mode (detachable PC5).
 # Starts with the session; auto-show logic is internal to the app.
 if [ -x /usr/bin/sankasi-keyboard ]; then
 echo "$(date -Iseconds) starting sankasi-keyboard" >>"$LOG_DIR/keyboard.log"
 RUST_LOG=info /usr/bin/sankasi-keyboard >>"$LOG_DIR/keyboard.log" 2>&1 &
 KEYBOARD_PID=$!
 fi

 # Reap compositor exit status.
 wait "$COMPOSITOR_PID"
 COMP_EXIT=$?
 # the notification daemon's toast surface died with the compositor: end it so the next round starts a fresh one
 pkill -u "$(id -u)" -f '^/usr/bin/sankasi-notifications' 2>/dev/null || true
 # likewise the desktop icon layer and its supervisor
 [ -n "${DESKTOP_SUP_PID:-}" ] && kill "$DESKTOP_SUP_PID" 2>/dev/null
 pkill -u "$(id -u)" -f '^/usr/bin/sankasi-desktop' 2>/dev/null || true
 # likewise the polkit agent and its supervisor: they belong to the compositor that just died (a new round starts its own)
 [ -n "$POLKIT_SUP_PID" ] && kill "$POLKIT_SUP_PID" 2>/dev/null
 pkill -u "$(id -u)" -f '^/usr/bin/sankasi-polkit-agent' 2>/dev/null || true

 # Normal exit (exit code 0) means intentional shutdown — don't respawn.
 if [ "$COMP_EXIT" -eq 0 ]; then
 echo "Compositor exited normally (exit 0)"
 break
 fi

 # BL714: the compositor's own crash report (signal handler / panic hook): name it in the session log
 CRASH_MARKER="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor-crashed"
 if [ -s "$CRASH_MARKER" ]; then
 echo "SC8: crash report: $(head -n1 "$CRASH_MARKER")"
 mv -f "$CRASH_MARKER" "$CRASH_MARKER.last" 2>/dev/null || true
 fi

 # Compositor crashed — apply rate limiting (SC8).
 CRASH_COUNT=$((CRASH_COUNT + 1))
 NOW=$(date +%s)
 if [ -z "$CRASH_WINDOW_START" ]; then
 CRASH_WINDOW_START=$NOW
 fi
 ELAPSED=$((NOW - CRASH_WINDOW_START))
 if [ "$ELAPSED" -gt "$CRASH_WINDOW" ]; then
 # Outside the window — reset the counter; this is an isolated crash.
 CRASH_COUNT=1
 CRASH_WINDOW_START=$NOW
 fi

 if [ "$CRASH_COUNT" -ge "$MAX_CRASHES" ]; then
 echo "SC8: compositor crashed $CRASH_COUNT times in ${ELAPSED}s — returning to greeter" >&2
 echo "=== Sankasi session end (crash limit) $(date -Iseconds) ==="
 exit 1
 fi

 echo "SC8: compositor crashed (exit $COMP_EXIT, $CRASH_COUNT/$MAX_CRASHES in ${ELAPSED}s), respawning..." >&2
 # Brief pause before respawn to avoid tight loops.
 sleep 1
done

echo "=== Sankasi session end $(date -Iseconds) ==="
