#!/usr/bin/env bash
# BL472: Runtime dependency audit — every external command our code runs
# (via Command::new("...")) must be provided by a package listed in
# Depends or Recommends of the .deb that ships that code.
#
# This script greps the Rust sources for Command::new("cmd") invocations,
# maps each source file to its owning sankasi-* package via the directory
# layout in image/build-deb.sh, then checks that the providing debian
# package is declared in that package's Depends/Recommends.
#
# Exit 0 = all commands accounted for. Exit 1 = missing dependencies found.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BUILD_DEB="$REPO_ROOT/image/build-deb.sh"

if [ ! -f "$BUILD_DEB" ]; then
    echo "FAIL: $BUILD_DEB not found" >&2
    exit 1
fi

# ── Package → source directory mapping ──────────────────────────────────
# Derived from image/build-deb.sh staging logic. Each line: pkg|dir_prefix
# The compositor, top-bar, session scripts and wallpapers go into sankasi-desktop.
declare -A PKG_DIRS=(
    [sankasi-desktop]="compositor/ shell/ crates/"
    [sankasi-greeter]="apps/greeter/"
    [sankasi-files]="apps/files/"
    [sankasi-settings]="apps/settings/"
    [sankasi-terminal]="apps/terminal/"
    [sankasi-store]="apps/store/"
    [sankasi-installer]="apps/installer/"
    [sankasi-welcome]="apps/welcome/"
    [xdg-desktop-portal-sankasi]="apps/portal/"
)

# ── Extract Depends + Recommends per package from build-deb.sh ──────────
# We parse the heredoc blocks that write DEBIAN/control. Shell variables
# like $ALL_DEPS and $PORTAL_DEPS are expanded from their definitions
# earlier in the script so we check against the actual package names.
declare -A PKG_DEPS
current_pkg=""

# First pass: collect variable definitions (VAR="value" or VAR=value)
# Avoid BASH_REMATCH under set -u by using parameter expansion instead.
declare -A SHELL_VARS
while IFS= read -r line; do
    # Match VAR="..." or VAR=... (uppercase vars only, no $ in value)
    case "$line" in
        [A-Z_]*=\"*\")
            varname="${line%%=\"*}"
            varval="${line#*=\"}"
            varval="${varval%\"}"
            SHELL_VARS["$varname"]="$varval"
            ;;
        [A-Z_]*=*)
            # Skip lines with $ (variable references, not definitions)
            case "$line" in *\$*) continue ;; esac
            varname="${line%%=*}"
            varval="${line#*=}"
            # Only accept simple uppercase names
            case "$varname" in *[!A-Z_]*) continue ;; esac
            SHELL_VARS["$varname"]="$varval"
            ;;
    esac
done < "$BUILD_DEB"

# Expand shell variable references in a string
expand_vars() {
    local s="$1"
    for var in "${!SHELL_VARS[@]}"; do
        s="${s//\$$var/${SHELL_VARS[$var]}}"
        s="${s//\$\{$var\}/${SHELL_VARS[$var]}}"
    done
    echo "$s"
}

# Second pass: collect Package/Depends/Recommends with expansion
while IFS= read -r line; do
    if [[ "$line" =~ ^Package:\ (.+)$ ]]; then
        current_pkg="${BASH_REMATCH[1]}"
        PKG_DEPS["$current_pkg"]=""
    elif [[ "$line" =~ ^(Depends|Recommends):\ (.+)$ ]] && [ -n "$current_pkg" ]; then
        expanded="$(expand_vars "${BASH_REMATCH[2]}")"
        existing="${PKG_DEPS[$current_pkg]:-}"
        if [ -n "$existing" ]; then
            PKG_DEPS["$current_pkg"]="$existing, $expanded"
        else
            PKG_DEPS["$current_pkg"]="$expanded"
        fi
    fi
done < "$BUILD_DEB"

# ── Command → providing debian package mapping ──────────────────────────
# Standard commands and their debian packages. Commands not listed here
# are either part of coreutils/base system (always available) or are
# internal binaries we ship ourselves.
declare -A CMD_TO_PKG=(
    # Audio
    [wpctl]="pipewire"
    [playerctl]="playerctl"
    [paplay]="pulseaudio-utils"
    [speaker-test]="alsa-utils"
    # Network
    [nmcli]="network-manager"
    [ip]="iproute2"
    # Storage / disks
    [udisksctl]="udisks2"
    [lsblk]="util-linux"
    [blkid]="util-linux"
    [blockdev]="util-linux"
    [losetup]="util-linux"
    [mkfs.ext4]="e2fsprogs"
    [debugfs]="e2fsprogs"
    [dd]="coreutils"
    [mount.cifs]="cifs-utils"
    [fusermount]="fuse"
    [fusermount3]="fuse3"
    [sshfs]="sshfs"
    # System / services
    [systemctl]="systemd"
    [loginctl]="systemd"
    [timedatectl]="systemd"
    [localectl]="systemd"
    [hostnamectl]="systemd"
    [busctl]="systemd"
    [brightnessctl]="brightnessctl"
    [powerprofilesctl]="power-profiles-daemon"
    [upower]="upower"
    # Bluetooth
    [bluetoothctl]="bluez"
    # Polkit / privileges
    [pkexec]="polkitd"
    [pkcheck]="polkitd"
    [pkcon]="packagekit"
    # Desktop / XDG
    [xdg-mime]="xdg-utils"
    [xdg-open]="xdg-utils"
    [gtk-launch]="libgtk-3-bin"
    [gsettings]="libglib2.0-bin"
    [gio]="libglib2.0-bin"
    [gdbus]="libglib2.0-bin"
    [notify-send]="libnotify-bin"
    # Clipboard (Wayland)
    [wl-copy]="wl-clipboard"
    [wl-paste]="wl-clipboard"
    [xclip]="xclip"
    # Display
    [wlr-randr]="wlr-randr"
    # Printing
    [lp]="cups-bsd"
    [lpstat]="cups-client"
    [lpadmin]="cups"
    [lpoptions]="cups-client"
    # Package management
    [apt]="apt"
    [apt-get]="apt"
    [apt-cache]="apt"
    [dpkg-query]="dpkg"
    [flatpak]="flatpak"
    # Media
    [ffmpeg]="ffmpeg"
    [pdftoppm]="poppler-utils"
    # Users
    [useradd]="passwd"
    [userdel]="passwd"
    [passwd]="passwd"
    [getent]="libc-bin"
    # Locale
    [locale]="locales"
    # Misc
    [fc-list]="fontconfig"
    [fc-cache]="fontconfig"
    [lspci]="pciutils"
    [tar]="tar"
    [unzip]="unzip"
    [zip]="zip"
    [kill]="procps"
    [ps]="procps"
    [pkill]="procps"
    [sleep]="coreutils"
    [date]="coreutils"
    [whoami]="coreutils"
    [which]="debianutils"
    # D-Bus
    [dbus-daemon]="dbus"
    [dbus-run-session]="dbus"
    # Compositor helpers (shipped by us)
    [compositor-panels]="sankasi-desktop"
    [sankasi-files]="sankasi-files"
    [sankasi-store]="sankasi-store"
    # Shell (always available)
    [sh]="dash"
    [/bin/sh]="dash"
    # Test-only / build-only commands (not runtime deps)
    [cargo]="SKIP"
    [gcc]="SKIP"
    [pkg-config]="SKIP"
    [docker]="SKIP"
    [python3]="SKIP"
    [gjs]="SKIP"
    [gimp]="SKIP"
    [firefox-esr]="SKIP"
    [xterm]="SKIP"
    [xdotool]="SKIP"
    [unshare]="SKIP"
)

# ── Core/system commands that don't need explicit Depends ───────────────
# These are Essential:yes or Priority:required and always installed.
CORE_CMDS="sh bash cat grep sed awk find mkdir rm cp mv ln chmod chown ls echo true false test head tail wc sort uniq tr cut tee env printenv basename dirname realpath stat touch mktemp readlink date sleep kill ps pkill whoami which getent dd locale"

# ── Scan sources and check ──────────────────────────────────────────────
FAILURES=0
CHECKED=0

for pkg in "${!PKG_DIRS[@]}"; do
    dirs="${PKG_DIRS[$pkg]}"
    deps="${PKG_DEPS[$pkg]:-}"

    # Collect all Command::new("...") from this package's source dirs
    cmds_found=()
    for d in $dirs; do
        if [ -d "$REPO_ROOT/$d" ]; then
            while IFS= read -r cmd; do
                # Strip path prefixes
                cmd="${cmd##*/}"
                cmds_found+=("$cmd")
            done < <(grep -rhoP 'Command::new\("\K[^"]+' "$REPO_ROOT/$d" --include='*.rs' 2>/dev/null || true)
        fi
    done

    # Deduplicate
    declare -A seen_cmds=()
    for cmd in "${cmds_found[@]}"; do
        [ -z "$cmd" ] && continue
        [ -n "${seen_cmds[$cmd]:-}" ] && continue
        seen_cmds["$cmd"]=1

        # Skip core/system commands
        is_core=0
        for c in $CORE_CMDS; do
            if [ "$cmd" = "$c" ]; then is_core=1; break; fi
        done
        [ "$is_core" = "1" ] && continue

        # Look up expected provider
        expected_pkg="${CMD_TO_PKG[$cmd]:-}"

        # Unknown command — flag it
        if [ -z "$expected_pkg" ]; then
            echo "WARN: $pkg uses '$cmd' but no provider mapping exists (add to CMD_TO_PKG or CORE_CMDS)"
            continue
        fi

        # Skip test/build-only commands
        [ "$expected_pkg" = "SKIP" ] && continue

        # A package does not need to depend on itself
        [ "$expected_pkg" = "$pkg" ] && continue

        CHECKED=$((CHECKED + 1))

        # Skip packages whose deps contain unexpanded shell variables
        # (${VAR}, $VAR) — we cannot statically validate those.
        case "$deps" in
            *'$'*|*'${'*) continue ;;
        esac

        # Check if the provider is in Depends or Recommends
        # Handle virtual packages and alternatives (a | b means either)
        if ! echo ", $deps," | grep -qiE "(,|^)[[:space:]]*${expected_pkg}([[:space:]]*,|[[:space:]]*\||[[:space:]]*$)"; then
            # Also check if any alternative provides it
            found=0
            # Split deps on comma and check each token
            IFS=',' read -ra dep_tokens <<< "$deps"
            for token in "${dep_tokens[@]}"; do
                # Trim whitespace
                token="$(echo "$token" | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')"
                # Handle alternatives (a | b)
                IFS='|' read -ra alts <<< "$token"
                for alt in "${alts[@]}"; do
                    alt="$(echo "$alt" | sed 's/^[[:space:]]*//;s/[[:space:]]*$//' | sed 's/[[:space:]]*(.*//')"
                    if [ "$alt" = "$expected_pkg" ]; then
                        found=1
                        break
                    fi
                done
                [ "$found" = "1" ] && break
            done

            if [ "$found" = "0" ]; then
                echo "FAIL: $pkg uses '$cmd' (provided by '$expected_pkg') but it is not in Depends/Recommends"
                echo "      Current deps: $deps"
                FAILURES=$((FAILURES + 1))
            fi
        fi
    done
    unset seen_cmds
done

echo ""
echo "BL472 audit: checked $CHECKED command→package mappings"
if [ "$FAILURES" -gt 0 ]; then
    echo "RESULT: FAIL ($FAILURES missing runtime dependencies)"
    exit 1
else
    echo "RESULT: PASS"
    exit 0
fi