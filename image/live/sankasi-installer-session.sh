#!/bin/sh
# Sankasi OS live image: the installer is the whole session (BL4318, owner decision 3 Dec: "i dont want live").
#
# Started by greetd (initial_session AND default_session of image/live/greetd-installer.toml) as root on the live USB: there is no login screen, no guest session and no live
# desktop. The compositor runs in kiosk mode (SANKASI_GREETER_MODE=1: no wallpaper, bar or dock) with sankasi-installer as its only client, full screen, running with the
# rights an installer needs (root), like the macOS and Windows installers. When the installer ends, its Restart button has already asked for a reboot; if it exits any other way it
# is started again (a crash is not a dead screen), and after repeated failures the machine reboots rather than sitting at a blank console.
#
# Tools: the administration directories are put on PATH here as well (BL4322): blockdev, parted, mkfs.* and mount are in /usr/sbin and /sbin.

PATH="/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin${PATH:+:$PATH}"
export PATH

COMPOSITOR="/usr/bin/sankasi-compositor"
INSTALLER="/usr/bin/sankasi-installer"

# BL9104: log to stderr, serial and the journal only — never to /dev/console. On a simpledrm/efifb-only
# output the compositor owns the framebuffer; writing text to /dev/console overwrites pixels the
# compositor just drew and produces the visible garbage outside the installer window. The journal
# (journalctl -t sankasi-installer-session) and /dev/ttyS0 are the diagnostic channels.
log() {
    echo "sankasi-installer-session: $*" >&2
    [ -w /dev/ttyS0 ] && echo "sankasi-installer-session: $*" > /dev/ttyS0 2>/dev/null || true
    logger -t sankasi-installer-session "$*" 2>/dev/null || true
}

[ -x "$COMPOSITOR" ] || { log "compositor not found at $COMPOSITOR"; exec /usr/bin/systemctl reboot; }
[ -x "$INSTALLER" ] || { log "installer not found at $INSTALLER"; exec /usr/bin/systemctl reboot; }

/usr/bin/plymouth quit 2>/dev/null || true

# BL9104: take the VT (KD_GRAPHICS + KDSKBMODE K_OFF) BEFORE the compositor starts. On a
# simpledrm/efifb-only output the kernel's VT keyboard handler still delivers keystrokes to
# the tty — Enter sends SIGINT to the installer (exit 130), and every keypress echoes onto
# the screen over the graphics. start-session.sh already does this for desktop sessions;
# the installer session must do it too because greetd starts us as the session leader on
# this VT and we still own /dev/tty at this point. After setsid (inside the compositor) the
# ownership is gone and KDSETMODE returns EPERM.
VT_HELPER="/usr/libexec/sankasi/vt-set-graphics"
if [ -x "$VT_HELPER" ]; then
    "$VT_HELPER" || log "vt-set-graphics failed (exit $?), continuing without KD_GRAPHICS/K_OFF"
else
    log "vt-set-graphics not found at $VT_HELPER, VT keyboard will not be suppressed"
fi

export SANKASI_GREETER_MODE=1
export RUST_LOG="${RUST_LOG:-info,zbus=warn,tracing=warn}"
# the installer is driven from the person's seat; a test machine's checks may capture the screen
[ -e /etc/sankasi/test-input ] && export SANKASI_ALLOW_USER_SCREENCOPY=1

CLOG="${XDG_RUNTIME_DIR:-/tmp}/sankasi-installer-compositor.log"
"$COMPOSITOR" >"$CLOG" 2>&1 &
COMPOSITOR_PID=$!
# why the compositor died, on the console and the serial line (a person or a QEMU check sees the reason, not just a reboot)
show_compositor_log() { tail -n 25 "$CLOG" 2>/dev/null | while IFS= read -r l; do log "compositor: $l"; done; }

TRIES=0
while [ -z "$WAYLAND_DISPLAY" ] && [ "$TRIES" -lt 100 ]; do
    sleep 0.1
    TRIES=$((TRIES + 1))
    if ! kill -0 "$COMPOSITOR_PID" 2>/dev/null; then
        log "compositor exited during startup"
        show_compositor_log
        sleep 60
        exec /usr/bin/systemctl reboot
    fi
    if [ -r "/proc/$COMPOSITOR_PID/environ" ]; then
        WAYLAND_DISPLAY=$(tr '\0' '\n' < "/proc/$COMPOSITOR_PID/environ" | grep '^WAYLAND_DISPLAY=' | cut -d= -f2-)
    fi
done
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"

# BL4357: Ctrl+Alt+T asks for a root terminal over the installer. The compositor runs with no-new-privileges and cannot start sudo, so it only creates a request
# file (compositor/src/shell/package_launcher.rs); this loop, which is not confined, starts the terminal through the one sudo rule of the live image.
(
    REQ="${XDG_RUNTIME_DIR:-/tmp}/sankasi/open-root-terminal"
    while kill -0 "$COMPOSITOR_PID" 2>/dev/null; do
        if [ -e "$REQ" ]; then
            rm -f "$REQ"
            log "Ctrl+Alt+T: starting the root terminal"
            sudo -n /usr/libexec/sankasi/installer-terminal >/dev/null 2>&1 &
        fi
        sleep 0.3
    done
) &

FAILS=0
while [ "$FAILS" -lt 3 ]; do
    START=$(date +%s)
    # the compositor refuses to run as root (OR12), so this session runs as _greetd like the greeter does and only the installer is raised to root,
    # through the one sudo rule of the live image (image/live/sankasi-installer-sudoers); the wrapper logs "installer started (uid 0)"
    sudo -n /usr/libexec/sankasi/installer-as-root
    CODE=$?
    log "the installer exited with code $CODE"
    # exit 0: the person pressed Restart (the installer asked for the reboot) or finished; stay out of the way
    if [ "$CODE" -eq 0 ]; then
        CLEAN_EXIT=1
        break
    fi
    # a quick failure counts; a long run that then crashed does not
    [ $(( $(date +%s) - START )) -lt 20 ] && FAILS=$((FAILS + 1)) || FAILS=0
    sleep 1
done

# BL4353: a clean exit is the person's Shut Down or Restart: the compositor closes the installer first (it exits 0) and only then asks logind to power
# off, and the installer's own Restart button asked for the reboot before it exited. Killing the compositor and rebooting here at once turned every
# Shut Down into a restart (the machine came back to the installer, as if nothing had happened). Give the shutdown up to a minute to take the machine
# down; if nothing does, fall through to the reboot below.
if [ "${CLEAN_EXIT:-0}" = "1" ]; then
    log "the installer exited cleanly: waiting for the shutdown or restart already asked for"
    WAITED=0
    while [ "$WAITED" -lt 120 ] && kill -0 "$COMPOSITOR_PID" 2>/dev/null; do
        sleep 0.5
        WAITED=$((WAITED + 1))
    done
fi
kill "$COMPOSITOR_PID" 2>/dev/null || true
wait "$COMPOSITOR_PID" 2>/dev/null || true
[ "$FAILS" -ge 3 ] && log "the installer failed three times in a row: rebooting"
exec /usr/bin/systemctl reboot
