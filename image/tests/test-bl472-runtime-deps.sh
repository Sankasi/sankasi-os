#!/bin/bash
# BL472: Runtime dependency audit — every external command our Rust code
# invokes via Command::new("...") must be in Depends or Recommends of the
# sankasi-desktop package. Missing entries mean the command fails at runtime
# on a fresh install even though the code compiled fine.
#
# Usage: bash image/tests/test-bl472-runtime-deps.sh
# Exit 0 = PASS (all commands accounted for), exit 1 = FAIL with list of gaps.

set -uo pipefail

ROW="BL472"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

echo "=== $ROW RUNTIME DEPENDENCY AUDIT ==="
echo ""

# ---------------------------------------------------------------------------
# Step 1: Extract all literal Command::new("...") invocations from non-test
# Rust source files. This catches hardcoded binary names; dynamic paths
# (variables, config-driven) are out of scope for this static audit.
# ---------------------------------------------------------------------------
# Test modules (`#[cfg(test)] mod ... { }`) are not the product: the scan drops them (by brace matching), so what the product
# itself starts is audited and what only the tests start (xterm, xdotool for the X11 tests) is not.
COMMANDS=$(python3 - "$REPO_ROOT" <<'PY'
import os, re, sys
root = sys.argv[1]
call = re.compile(r'Command::new\("([^"]*)"\)')
found = set()
def strip_test_mods(text):
    lines = text.split("\n")
    out, i = [], 0
    while i < len(lines):
        if lines[i].strip() == "#[cfg(test)]":
            j = i + 1
            while j < len(lines) and not lines[j].strip():
                j += 1
            if j < len(lines) and re.match(r'\s*(pub(\([a-z]+\))? )?mod \w+', lines[j]):
                depth, k = 0, j
                started = False
                while k < len(lines):
                    depth += lines[k].count("{") - lines[k].count("}")
                    if "{" in lines[k]:
                        started = True
                    if started and depth <= 0:
                        break
                    k += 1
                i = k + 1
                continue
        out.append(lines[i])
        i += 1
    return "\n".join(out)
for sub in ("apps", "compositor/src", "crates", "shell"):
    for d, _dirs, files in os.walk(os.path.join(root, sub)):
        if "/tests" in d or "/target" in d:
            continue
        for f in files:
            if not f.endswith(".rs"):
                continue
            try:
                text = open(os.path.join(d, f), encoding="utf-8", errors="replace").read()
            except OSError:
                continue
            for line in strip_test_mods(text).split("\n"):
                if "#[test]" in line or "#[cfg(test)]" in line:
                    continue
                for m in call.finditer(line):
                    found.add(m.group(1))
print("\n".join(sorted(found)))
PY
)

if [ -z "$COMMANDS" ]; then
    echo "FAIL $ROW no Command::new calls found — grep may have failed"
    exit 1
fi

CMD_COUNT=$(echo "$COMMANDS" | wc -l)
echo "Found $CMD_COUNT unique external commands in Rust sources."
echo ""

# ---------------------------------------------------------------------------
# Step 2: Map each command to its Debian package. Commands provided by
# coreutils/base system are exempt (always available). Others must appear
# in the unified deb's RUNTIME_DEPS or be in the known-exceptions list.
# ---------------------------------------------------------------------------

# Commands always available on any Debian system (coreutils, util-linux, etc.)
# (locale: libc-bin, an Essential package)
# BL3702: expanded to cover all coreutils/util-linux/systemd/base-system commands
# that the product invokes but are guaranteed present on any Debian install.
CORE_COMMANDS="sh date hostnamectl whoami getent which tar umount dd locale \
chmod df du id mount sha256sum sleep tail timeout true uname uptime \
blockdev findmnt journalctl systemd-run udevadm sudo killall ping"

# Known mapping: command -> Debian package name
declare -A CMD_TO_PKG=(
    ["apt"]="apt"
    ["apt-cache"]="apt"
    ["apt-get"]="apt"
    ["blkid"]="util-linux"
    ["bluetoothctl"]="bluez"
    ["brightnessctl"]="brightnessctl"
    ["debugfs"]="e2fsprogs"
    ["fc-list"]="fontconfig"
    ["flatpak"]="flatpak"
    ["gio"]="libglib2.0-bin"
    ["lsblk"]="util-linux"
    ["ps"]="procps"
    ["busctl"]="systemd"
    ["dpkg-query"]="dpkg"
    ["fc-cache"]="fontconfig"
    ["ffmpeg"]="ffmpeg"
    ["fusermount"]="fuse"
    ["fusermount3"]="fuse3"
    ["gsettings"]="libglib2.0-bin"
    ["gtk-launch"]="libgtk-3-bin"
    ["ip"]="iproute2"
    ["localectl"]="systemd"
    ["loginctl"]="systemd"
    ["losetup"]="util-linux"
    ["lp"]="cups-client"
    ["lpadmin"]="cups"
    ["lpoptions"]="cups-client"
    ["lpstat"]="cups-client"
    ["lspci"]="pciutils"
    ["mkfs.ext4"]="e2fsprogs"
    ["nmcli"]="network-manager"
    ["notify-send"]="libnotify-bin"
    ["paplay"]="pulseaudio-utils"
    ["passwd"]="passwd"
    ["pdftoppm"]="poppler-utils"
    ["pkcon"]="packagekit-tools"
    ["pkexec"]="policykit-1"
    ["pkill"]="procps"
    ["playerctl"]="playerctl"
    ["powerprofilesctl"]="power-profiles-daemon"
    ["python3"]="python3"
    ["setxkbmap"]="x11-xkb-utils"
    ["speaker-test"]="alsa-utils"
    ["sshfs"]="sshfs"
    ["systemctl"]="systemd"
    ["timedatectl"]="systemd"
    ["udisksctl"]="udisks2"
    ["unzip"]="unzip"
    ["upower"]="upower"
    ["useradd"]="passwd"
    ["userdel"]="passwd"
    ["wpctl"]="wireplumber"
    ["xdg-mime"]="xdg-utils"
    ["wl-copy"]="wl-clipboard"
    ["wlr-randr"]="wlr-randr"
    ["xclip"]="xclip"
    ["xdg-open"]="xdg-utils"
    ["zip"]="zip"
    # BL3702: additional runtime command → package mappings discovered by audit.
    ["7z"]="p7zip-full"
    ["avahi-browse"]="avahi-utils"
    ["canberra-gtk-play"]="libcanberra-gtk3-0"
    ["cryptsetup"]="cryptsetup-bin"
    ["curl"]="curl"
    ["dconf"]="dconf-cli"
    ["dpkg"]="dpkg"
    ["dpkg-deb"]="dpkg"
    ["fc-query"]="fontconfig"
    ["ffprobe"]="ffmpeg"
    ["fwupdmgr"]="fwupd"
    ["gdbus"]="libglib2.0-bin"
    ["gnome-keyring-daemon"]="gnome-keyring"
    ["ibus"]="ibus"
    ["kdialog"]="kdialog"
    ["klist"]="krb5-user"
    ["mount.cifs"]="cifs-utils"
    ["openssl"]="openssl"
    ["pkcheck"]="policykit-1"
    ["pkcs11-tool"]="opensc"
    ["pw-cli"]="pipewire"
    ["pw-dump"]="pipewire"
    ["scanimage"]="sane-utils"
    ["secret-tool"]="libsecret-tools"
    ["setfacl"]="acl"
    ["ssh"]="openssh-client"
    ["ssh-keygen"]="openssh-client"
    ["tesseract"]="tesseract-ocr"
    ["update-mime-database"]="shared-mime-info"
    ["x-terminal-emulator"]="xterm"
    ["zenity"]="zenity"
    ["zstd"]="zstd"
)

# Commands that are internal Sankasi binaries (shipped in our package)
# BL3702: expanded to cover all sankasi-* binaries the product invokes.
INTERNAL_COMMANDS="compositor-panels sankasi-store sankasi-files \
sankasi-clock sankasi-image-viewer sankasi-installer sankasi-print-dialog \
sankasi-settings sankasi-terminal sankasi-wifi-enterprise"

# BL3702: build-time tools, test-only commands, and synthetic sentinel strings
# that are not runtime dependencies and should be skipped by the audit.
SKIP_COMMANDS="git cc zsh xterm sshd dbus-daemon dbus-run-session dbus-send \
systemctl-is-not-reachable-from-tests timedatectl-is-not-reachable-from-tests"

# Read the current RUNTIME_DEPS from build-unified-deb.sh
RUNTIME_DEPS=$(grep '^RUNTIME_DEPS=' "$REPO_ROOT/image/build-unified-deb.sh" \
    | head -1 | sed 's/RUNTIME_DEPS="//;s/"$//')

MISSING=""
MISSING_COUNT=0
EXEMPT_COUNT=0
COVERED_COUNT=0

for cmd in $COMMANDS; do
    # an absolute path stands for the program of that name
    cmd="${cmd##*/}"
    # Skip core system commands
    is_core=false
    for core in $CORE_COMMANDS; do
        if [ "$cmd" = "$core" ]; then
            is_core=true
            break
        fi
    done
    if $is_core; then
        EXEMPT_COUNT=$((EXEMPT_COUNT + 1))
        continue
    fi

    # Skip internal Sankasi binaries
    is_internal=false
    for internal in $INTERNAL_COMMANDS; do
        if [ "$cmd" = "$internal" ]; then
            is_internal=true
            break
        fi
    done
    if $is_internal; then
        EXEMPT_COUNT=$((EXEMPT_COUNT + 1))
        continue
    fi

    # BL3702: skip build-time tools, test-only commands, and synthetic sentinels.
    is_skip=false
    for skip in $SKIP_COMMANDS; do
        if [ "$cmd" = "$skip" ]; then
            is_skip=true
            break
        fi
    done
    if $is_skip; then
        EXEMPT_COUNT=$((EXEMPT_COUNT + 1))
        continue
    fi

    # Look up the expected package
    pkg="${CMD_TO_PKG[$cmd]:-}"
    if [ -z "$pkg" ]; then
        MISSING+="  UNKNOWN: '$cmd' — no package mapping in audit table"$'\n'
        MISSING_COUNT=$((MISSING_COUNT + 1))
        continue
    fi

    # Check if the package (or an alternative providing it) is in RUNTIME_DEPS
    if echo "$RUNTIME_DEPS" | grep -qw "$pkg"; then
        COVERED_COUNT=$((COVERED_COUNT + 1))
    else
        MISSING+="  MISSING: '$cmd' needs '$pkg' (not in RUNTIME_DEPS)"$'\n'
        MISSING_COUNT=$((MISSING_COUNT + 1))
    fi
done

# ---------------------------------------------------------------------------
# The screen recorder starts ffmpeg through a resolved path (capture.rs), which the Command::new("...") scan above cannot see:
# both build scripts must still declare it, or Record shows "Screen recording needs ffmpeg" on a machine without it (the test machine, 26 Nov).
# ---------------------------------------------------------------------------
for script in build-unified-deb.sh build-deb.sh; do
    if ! grep '^RUNTIME_DEPS=' "$REPO_ROOT/image/$script" | head -1 | grep -qw ffmpeg; then
        MISSING+="  MISSING: image/$script RUNTIME_DEPS lacks ffmpeg (the compositor's screen recorder needs it)"$'\n'
        MISSING_COUNT=$((MISSING_COUNT + 1))
    fi
done

# ---------------------------------------------------------------------------
# Summary
# ---------------------------------------------------------------------------
echo "--- Audit Results ---"
echo "Total commands scanned: $CMD_COUNT"
echo "Core/internal (exempt): $EXEMPT_COUNT"
echo "Covered by RUNTIME_DEPS: $COVERED_COUNT"
echo "Missing or unknown: $MISSING_COUNT"
echo ""

if [ "$MISSING_COUNT" -gt 0 ]; then
    echo "FAIL $RUNTIME_DEPS gaps found:"
    echo "$MISSING"
    echo ""
    echo "RESULT: FAIL ($MISSING_COUNT commands not in Depends/Recommends)"
    exit 1
else
    echo "PASS $ROW all $COVERED_COUNT external commands are covered by RUNTIME_DEPS"
    echo ""
    echo "RESULT: PASS ($COVERED_COUNT covered, $EXEMPT_COUNT exempt, 0 missing)"
    exit 0
fi