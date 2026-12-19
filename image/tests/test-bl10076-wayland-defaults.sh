#!/usr/bin/env bash
# BL10076 (design review 17 Dec 10:35 PM: "remove X11 support, we use Wayland right?" / "all apps should be using Wayland"):
# the tests of the shipped path, run against the repository's own files - no build, no host.
#
#   image/tests/test-bl10076-wayland-defaults.sh
#
# What is pinned:
#   * the session default: the environment.d file carries ELECTRON_OZONE_PLATFORM_HINT=wayland and nothing else forces
#     an app onto X11 anywhere in the image (no shipped file says ozone-platform=x11);
#   * the session actually reads it: start-session.sh's environment.d loop exports the hint to what it launches, and does
#     not override a variable the session already carries;
#   * the migration: an app the person forced onto X11 during the BL9648 workaround is moved to Wayland, with the
#     original kept out of the way, and a second run does nothing.
set -uo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
IMAGE_DIR=$(cd "$HERE/.." && pwd)
MIGRATE="$IMAGE_DIR/usr/bin/sankasi-wayland-migrate"

PASS=0
FAIL=0
ok() { echo "  PASS: $1"; PASS=$((PASS + 1)); }
nope() { echo "  FAIL: $1" >&2; FAIL=$((FAIL + 1)); }

TMP=$(mktemp -d /tmp/bl10076.XXXXXX)
trap 'rm -rf "$TMP"' EXIT

# ---------------------------------------------------------------------------
# 1. the system default, and nothing in the image forcing X11
# ---------------------------------------------------------------------------
echo "BL10076: the system default"
ENV_FILE="$IMAGE_DIR/files/session-env/10-sankasi-wayland.conf"
if [ -f "$ENV_FILE" ] && grep -q '^ELECTRON_OZONE_PLATFORM_HINT=wayland$' "$ENV_FILE"; then
    ok "the shipped environment.d file sets ELECTRON_OZONE_PLATFORM_HINT=wayland"
else
    nope "no shipped environment.d file sets the Wayland hint ($ENV_FILE)"
fi

CHROME_FLAGS="$IMAGE_DIR/files/chromium.d/sankasi-wayland"
if [ -f "$CHROME_FLAGS" ] && grep -q -- '--ozone-platform=wayland' "$CHROME_FLAGS" \
   && grep -q 'WaylandWindowDecorations' "$CHROME_FLAGS" && grep -q 'WebRTCPipeWireCapturer' "$CHROME_FLAGS"; then
    ok "the chromium.d snippet puts Chromium on Wayland with the decoration and PipeWire features"
else
    nope "the chromium.d snippet does not put Chromium on Wayland"
fi

# The owner's question is "remove X11 support": the image must not itself force any app onto it. Xwayland itself stays -
# the row keeps it for legacy X11 clients - so only the forcing tokens are looked for.
# A comment naming the old workaround is not forcing anything, and the migration tool necessarily spells the token it
# replaces: those are excluded. What must not exist is a line that a shell or a .desktop would act on.
forced=$(grep -rn -- '--ozone-platform=x11\|--ozone-platform-hint=x11\|ELECTRON_OZONE_PLATFORM_HINT=x11' \
    "$IMAGE_DIR" 2>/dev/null \
  | grep -v '/sankasi-wayland-migrate:\|/test-bl10076-wayland-defaults.sh:\|/test-package-contents.sh:' \
  | sed 's/^[^:]*:[0-9]*://' \
  | grep -v '^[[:space:]]*#' || true)
if [ -z "$forced" ]; then
    ok "no shipped file forces an app onto X11"
else
    nope "these shipped files force X11: $forced"
fi

# ---------------------------------------------------------------------------
# 2. the session reads the environment.d file (the shipped path that runs at login)
# ---------------------------------------------------------------------------
echo "BL10076: the session's environment"
# start-session.sh is the greetd session command; running it whole would start a compositor. What is tested is its
# environment.d loop, lifted out of the file by the same markers the file carries, and run in a shell.
if ! grep -q 'environment.d' "$IMAGE_DIR/start-session.sh"; then
    nope "start-session.sh never reads environment.d, so the hint reaches nothing it launches"
else
    SESSION_ENV="$TMP/session-env.sh"
    {
        echo 'export HOME="'"$TMP"'/home"'
        # the loop and nothing after it: from its comment to the line that ends the outer loop
        sed -n '/^# BL10076 (owner 17 Dec 10:35 PM: "all apps should be using Wayland"): the session.s environment.d/,/^done$/p' \
            "$IMAGE_DIR/start-session.sh"
        echo 'env | grep -E "^ELECTRON_OZONE_PLATFORM_HINT=|^SANKASI_TEST_KEEP=" | sort'
    } > "$SESSION_ENV"
    mkdir -p "$TMP/home/.config"
    # a person who set the variable themselves keeps their choice
    if ( export ELECTRON_OZONE_PLATFORM_HINT=x11; sh "$SESSION_ENV" ) | grep -q '^ELECTRON_OZONE_PLATFORM_HINT=x11$'; then
        ok "a variable the session already carries is not overridden by the file"
    else
        nope "the session overrode a variable it was already given"
    fi
    mkdir -p "$TMP/home/.config/environment.d"
    cp "$ENV_FILE" "$TMP/home/.config/environment.d/10-sankasi-wayland.conf"
    out=$(env -u ELECTRON_OZONE_PLATFORM_HINT HOME="$TMP/home" XDG_CONFIG_HOME="$TMP/home/.config" sh "$SESSION_ENV")
    if printf '%s\n' "$out" | grep -q '^ELECTRON_OZONE_PLATFORM_HINT=wayland$'; then
        ok "the session exports the hint from environment.d to what it launches"
    else
        nope "the session did not export the hint (got: $(printf '%s' "$out" | tr '\n' ' '))"
    fi
    # and a comment or a malformed line in the file is skipped, not exported as a variable
    printf '# a comment\nnot a variable line\nELECTRON_OZONE_PLATFORM_HINT=wayland\n' > "$TMP/home/.config/environment.d/20-messy.conf"
    out=$(env -u ELECTRON_OZONE_PLATFORM_HINT HOME="$TMP/home" XDG_CONFIG_HOME="$TMP/home/.config" sh "$SESSION_ENV")
    if printf '%s\n' "$out" | grep -q '^ELECTRON_OZONE_PLATFORM_HINT=wayland$' \
       && ! printf '%s\n' "$out" | grep -qi 'comment\|not a variable'; then
        ok "a comment or a malformed line in environment.d is skipped"
    else
        nope "a malformed environment.d line was taken for a variable"
    fi
fi

# ---------------------------------------------------------------------------
# 3. the migration of an existing user's X11 workarounds
# ---------------------------------------------------------------------------
echo "BL10076: migrating an existing user"
HOME_DIR="$TMP/home"
mkdir -p "$HOME_DIR/.local/share/applications" "$HOME_DIR/.config/autostart" "$HOME_DIR/bin"

# PC5's shape, 17 Dec: a Chrome web app forced onto X11, an Electron app's autostart entry with the hint, and the login
# script that carried the hint for everything.
cat > "$HOME_DIR/.local/share/applications/teams-webapp.desktop" <<'DESKTOP'
[Desktop Entry]
Name=Teams
Exec=/opt/google/chrome/google-chrome --app=https://teams.microsoft.com --ozone-platform=x11 --user-data-dir=/home/x/teams %U
Type=Application
DESKTOP
cat > "$HOME_DIR/.config/autostart/claude-desktop.desktop" <<'DESKTOP'
[Desktop Entry]
Name=Claude
Exec=env ELECTRON_OZONE_PLATFORM_HINT=x11 /opt/Claude/claude-desktop --hidden %U
Type=Application
DESKTOP
cat > "$HOME_DIR/bin/autostart-later" <<'SCRIPT'
#!/bin/sh
export ELECTRON_OZONE_PLATFORM_HINT=x11
exec "$@"
SCRIPT
chmod 755 "$HOME_DIR/bin/autostart-later"
# a file with no workaround must not be touched, and a symlink must not be written through
printf '[Desktop Entry]\nName=Untouched\nExec=/usr/bin/xterm\n' > "$HOME_DIR/.local/share/applications/plain.desktop"
ln -s "$HOME_DIR/.local/share/applications/plain.desktop" "$HOME_DIR/.local/share/applications/link.desktop"

if [ ! -x "$MIGRATE" ]; then
    nope "sankasi-wayland-migrate is not shipped executable ($MIGRATE)"
else
    # The migration is gated by the compositor's renderer probe.  Test the
    # fail-closed behavior without touching the host marker.
    marker=$TMP/sankasi-dmabuf-selftest.ok
    marker_saved=$(mktemp)
    marker_exists=0
    if [ -e "$marker" ]; then cp -p "$marker" "$marker_saved"; marker_exists=1; rm -f "$marker"; fi
    gated=$(SANKASI_DMABUF_MARKER="$marker" $MIGRATE --home "$HOME_DIR" 2>&1)
    if printf '%s\n' "$gated" | grep -q 'dmabuf self-test not passed'; then
        ok "migration stays on X11 until the dmabuf self-test passes"
    else
        nope "migration did not fail closed without the dmabuf self-test marker"
    fi
    if [ "$marker_exists" -eq 1 ]; then mkdir -p "$(dirname "$marker")"; cp -p "$marker_saved" "$marker"; fi
    rm -f "$marker_saved"
    # Enable the rest of this migration fixture after the fail-closed check.
    mkdir -p "$(dirname "$marker")"
    : > "$marker"
    out=$(SANKASI_DMABUF_MARKER="$marker" "$MIGRATE" --home "$HOME_DIR" 2>&1); rc=$?
    if [ "$rc" -ne 0 ]; then
        nope "the migration failed (exit $rc): $out"
    fi
    grep -q -- '--ozone-platform=wayland' "$HOME_DIR/.local/share/applications/teams-webapp.desktop" \
        && ! grep -q -- '--ozone-platform=x11' "$HOME_DIR/.local/share/applications/teams-webapp.desktop" \
        && ok "a .desktop forced onto X11 by --ozone-platform=x11 is moved to Wayland" \
        || nope "the .desktop still forces X11: $(grep Exec "$HOME_DIR/.local/share/applications/teams-webapp.desktop")"
    grep -q 'ELECTRON_OZONE_PLATFORM_HINT=wayland' "$HOME_DIR/.config/autostart/claude-desktop.desktop" \
        && ok "an autostart entry carrying the X11 hint is moved to Wayland" \
        || nope "the autostart entry still carries the X11 hint"
    if grep -q 'ELECTRON_OZONE_PLATFORM_HINT=wayland' "$HOME_DIR/bin/autostart-later" \
       && grep -q -- '--password-store=basic' "$HOME_DIR/bin/autostart-later" \
       && grep -q -- '--disable-features=Vulkan' "$HOME_DIR/bin/autostart-later" \
       && [ -x "$HOME_DIR/bin/autostart-later" ]; then
        ok "~/bin/autostart-later is moved to Wayland, disables Vulkan, and stays executable"
    else
        nope "~/bin/autostart-later was not moved, or lost its mode"
    fi
    # the rest of the Exec line survives: an app that lost its --app= or --user-data-dir would open a fresh profile
    grep -q -- '--app=https://teams.microsoft.com' "$HOME_DIR/.local/share/applications/teams-webapp.desktop" \
        && grep -q -- '--user-data-dir=' "$HOME_DIR/.local/share/applications/teams-webapp.desktop" \
        && ok "the rest of the Exec line is left alone" \
        || nope "the rewrite dropped part of the Exec line"
    # the original is kept, and not beside the entry
    kept=$(find "$HOME_DIR/.local/state/sankasi/wayland-migrate" -name '*.orig' 2>/dev/null | wc -l)
    if [ "$kept" -ge 3 ]; then
        ok "the originals are kept under ~/.local/state/sankasi/wayland-migrate ($kept of them)"
    else
        nope "only $kept original(s) were kept; the rewrite is not reversible"
    fi
    grep -q -- '--ozone-platform=x11' "$HOME_DIR/.local/state/sankasi/wayland-migrate/.local/share/applications/teams-webapp.desktop.orig" \
        && ok "the kept original is the pre-rewrite file" \
        || nope "the kept original is not the file as it was"
    # a file with no workaround, and a symlink, are left alone
    grep -q 'Exec=/usr/bin/xterm' "$HOME_DIR/.local/share/applications/plain.desktop" \
        && ok "a .desktop with no X11 workaround is untouched" \
        || nope "a .desktop with no workaround was rewritten"
    if [ -L "$HOME_DIR/.local/share/applications/link.desktop" ] \
       && ! grep -q 'wayland' "$HOME_DIR/.local/share/applications/plain.desktop.orig" 2>/dev/null; then
        ok "a symlink is not written through"
    else
        nope "a symlink was written through"
    fi
    # idempotent: a second run changes nothing and says so
    before=$(cat "$HOME_DIR/.local/share/applications/teams-webapp.desktop" "$HOME_DIR/.config/autostart/claude-desktop.desktop" "$HOME_DIR/bin/autostart-later" | md5sum)
    out2=$(SANKASI_DMABUF_MARKER="$marker" "$MIGRATE" --home "$HOME_DIR" 2>&1)
    after=$(cat "$HOME_DIR/.local/share/applications/teams-webapp.desktop" "$HOME_DIR/.config/autostart/claude-desktop.desktop" "$HOME_DIR/bin/autostart-later" | md5sum)
    kept2=$(find "$HOME_DIR/.local/state/sankasi/wayland-migrate" -name '*.orig' 2>/dev/null | wc -l)
    if [ "$before" = "$after" ] && [ "$kept2" -eq "$kept" ]; then
        ok "a second run changes nothing ($out2)"
    else
        nope "a second run changed the files or added another backup"
    fi
    # --dry-run reports without touching
    printf '[Desktop Entry]\nExec=chrome --ozone-platform=x11\n' > "$HOME_DIR/.local/share/applications/dry.desktop"
    out3=$(SANKASI_DMABUF_MARKER="$marker" "$MIGRATE" --home "$HOME_DIR" --dry-run 2>&1)
    if printf '%s\n' "$out3" | grep -q 'would rewrite' && grep -q -- '--ozone-platform=x11' "$HOME_DIR/.local/share/applications/dry.desktop"; then
        ok "--dry-run reports the file and leaves it alone"
    else
        nope "--dry-run did not report, or wrote anyway"
    fi
    # and the session's own call is the shipped path: start-session.sh runs the tool before anything is launched
    if grep -q 'sankasi-wayland-migrate' "$IMAGE_DIR/start-session.sh"; then
        ok "the session runs the migration at login (start-session.sh)"
    else
        nope "start-session.sh never runs the migration, so an existing user is never moved"
    fi
    # a bad home is refused, not silently walked
    if "$MIGRATE" --home relative/path >/dev/null 2>&1; then
        nope "a relative --home was accepted"
    else
        ok "a relative --home is refused"
    fi
fi

echo
echo "Results: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
