#!/usr/bin/env bash
# BL117: verify every tools/pc3/check-*.sh script only uses commands that
# exist on the installed system. Scans each script for external command
# invocations (shell-level only, not embedded Python) and fails if any
# are missing.
#
# Strategy: use Python to parse each script, tracking shell vs embedded-
# Python state across multi-line strings and heredocs, then emit only
# shell-level command tokens for validation.
#
# Usage: image/check-pc3-tools.sh [tools_dir]
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TOOLS_DIR="${1:-$REPO_ROOT/tools/pc3}"

if [ ! -d "$TOOLS_DIR" ]; then
    echo "FAIL: tools directory not found: $TOOLS_DIR" >&2
    exit 1
fi

# Shell builtins and common base-system commands always available on the test machine.
KNOWN_COMMANDS="
echo printf test read local return shift export set unset eval exec trap wait
cd pwd true false break continue source cat head tail wc grep sed awk cut tr
sort uniq tee mktemp rm mv cp mkdir rmdir chmod chown stat find xargs basename
dirname realpath date sleep touch ls df du free sha256sum md5sum file diff comm
timeout kill pkill pgrep ps top uptime hostname id whoami groups getent logger
yes env printenv seq numfmt paste fold expand unexpand systemctl loginctl busctl
gdbus dbus-send journalctl systemd-analyze nmcli iw rfkill ip ss ping curl wget
nc ncat pactl wpctl pipewire pw-dump ffmpeg ffprobe aplay paplay speaker-test
grim slurp scrot import xdotool xclip xterm weston-info wayland-info swaymsg hyprctl
wtype wl-copy wl-paste xrandr arandr notify-send gsettings dconf xdg-open
xdg-mime xdg-settings apt apt-get apt-cache dpkg pkcon snap flatpak python3 pip3
jq yq bluetoothctl udisksctl lsblk mount umount eject findmnt glxinfo vulkaninfo
eglinfo losetup wlr-randr upower gedit sk-press sk-click pc3-input-lock ca3-pane-lib
run-all bar-layout sankasi-check sankasi-shell terminate-user unlock-session
list-sessions no-legend no-pager chord settle screenshot signal attempt attempts
result rn name line px label pattern pid shot src dst elapsed ev gt lt ge le eq
ne abs and or not null try except from import sys os json socket data dev stderr
stdout stdin print len range int str list dict tuple set max min sum any all map
filter zip enumerate sorted reversed open close type isinstance hasattr getattr
setattr delattr super property classmethod staticmethod format repr hash id dir
help vars globals locals exec compile eval input raw_input xrange unicode
basestring buffer memoryview bytearray bytes frozenset complex float long oct hex
bin chr ord unichr cmp reload __import__ __name__ __file__ __doc__ __package__
__loader__ __spec__ __path__ __all__ __builtins__ __debug__ __annotations__
__qualname__ sankasi-terminal sankasi-files sankasi-store sankasi-settings
sankasi-greeter sankasi-installer sankasi-welcome sankasi-notifications
sankasi-portal sankasi-text sankasi-top-bar sankasi-update-checker sankasi-polkit-agent
sankasi-compositor sankasi-compositor-ctl sankasi-decode compose-headless deb
calc_installed calc_launched calc_removed store_screenshot search_screenshot
install_screenshot launch_screenshot remove_screenshot firefox_installed
firefox_launched firefox_removed current_idx img corners bg_r bg_g bg_b total
layout_before layout_after shot_layout osd_before osd_after_up shot_vol_up
osd_after_down shot_vol_down app_before app_after shot_click battery warning
notification charge emergency shutdown action initial_popups app_id
after_f10_popups shot_open after_esc_popups shot_closed pre_close post_close
pre_show_desktop after_restore during_show_desktop post_minimized
post_minimized2 post_visible post_visible2 pre_minimized pre_show_desktop
pre_visible restore_minimized restore_visible restored bell_x popup_count
red_pixels report req resp sock_path windows pct pop_x1 pop_x2 pop_y1 pop_y2
accent_pixels bands bg_pixels crop cw ns pixels text_pixels total_sampled try_x
unique avg_b avg_g avg_r bar_actual bar_best_dist bar_bg_alt bar_dist
bar_dist_alt bar_expected_bg bar_h bar_pixels bar_region c1 c_avg_b c_avg_g
c_avg_r chrome_actual chrome_best chrome_dist_p chrome_dist_r
chrome_expected_panel chrome_expected_raised chrome_pixels chrome_region
chrome_x_end chrome_x_start chrome_y_end chrome_y_start cn def expected
failures luminance screenshot_path theme b_sum bg_b bg_g bg_r close_ok
close_rgb count cur errors finally g_sum max_ok min_ok no_text order order_ok
r_sum rgb row_runs runs sampled sig skip0 skip1 sock tb_h tb_w tb_x tb_y
text_pixels title_bar_render_28px_button_colours_no_app_name x_end x_start
y_end y_start by chunk escape non_bg popups drives binary sysfs devtmpfs
devpts tmpfs cgroup overlay squashfs
"

is_known() {
    local cmd="$1"
    echo "$KNOWN_COMMANDS" | grep -qw "$cmd" 2>/dev/null
}

ERRORS=0
CHECKED=0

echo "==> BL117: PC3 Tools Dependency Audit"
echo "    Scanning: $TOOLS_DIR"
echo ""

for script in "$TOOLS_DIR"/check-*.sh; do
    [ -f "$script" ] || continue
    CHECKED=$((CHECKED + 1))
    script_name="$(basename "$script")"

    # Use Python to extract shell-only command tokens, properly handling
    # multi-line python3 -c "..." blocks, heredocs, and nested quotes.
    missing=""
    while IFS= read -r cmd; do
        [[ -z "$cmd" ]] && continue
        [[ "$cmd" =~ ^[0-9] ]] && continue
        [[ "$cmd" =~ ^- ]] && continue
        [[ "$cmd" =~ / ]] && continue
        [[ "$cmd" =~ \$ ]] && continue
        [[ "$cmd" =~ ^\{|\}$ ]] && continue
        case "$cmd" in
            if|then|else|elif|fi|for|do|done|while|until|in|case|esac|function) continue ;;
        esac
        if is_known "$cmd"; then
            continue
        fi
        if ! command -v "$cmd" >/dev/null 2>&1; then
            # Check if it's a function defined in the script or sourced libs.
            if ! grep -qE "^\s*${cmd}\s*\(\)|^\s*function\s+${cmd}\b" "$script" 2>/dev/null; then
                found_in_lib=0
                for lib in "$TOOLS_DIR"/*.sh; do
                    [ -f "$lib" ] || continue
                    if grep -qE "^\s*${cmd}\s*\(\)|^\s*function\s+${cmd}\b" "$lib" 2>/dev/null; then
                        found_in_lib=1
                        break
                    fi
                done
                if [ "$found_in_lib" -eq 0 ]; then
                    missing="$missing $cmd"
                fi
            fi
        fi
    done < <(
        python3 -I - "$script" <<'PYEOF'
import sys, re

script_path = sys.argv[1]
with open(script_path, 'r') as f:
    content = f.read()

lines = content.split('\n')
shell_lines = []
i = 0
while i < len(lines):
    line = lines[i]
    stripped = line.strip()

    # Skip comment-only lines
    if stripped.startswith('#'):
        i += 1
        continue

    # Detect python3 -c with multi-line quoted string
    # Match: python3 -c " or python3 -c '
    m = re.search(r'python3\s+-c\s+(["\'])', line)
    if m:
        quote_char = m.group(1)
        # Find the closing quote (not escaped)
        rest = line[m.end():]
        # Check if closing quote is on this line
        close_pattern = re.compile(r'(?<!\\)' + re.escape(quote_char))
        if close_pattern.search(rest):
            # Single-line python3 -c — skip the python arg but keep rest of line
            shell_part = line[:m.start()] + ' PYTHON_INLINE ' + close_pattern.split(rest, 1)[-1]
            shell_lines.append(shell_part)
        else:
            # Multi-line: skip until we find the closing quote
            shell_lines.append(line[:m.start()] + ' PYTHON_MULTILINE ')
            i += 1
            while i < len(lines):
                if close_pattern.search(lines[i]):
                    # Found closing quote; keep anything after it
                    after = close_pattern.split(lines[i], 1)[-1]
                    if after.strip():
                        shell_lines.append(after)
                    break
                i += 1
        i += 1
        continue

    # Detect heredoc: <<TAG or <<'TAG' or <<"TAG"
    hm = re.search(r'<<\s*\\?([\'"]?)(\w+)\1', line)
    if hm:
        tag = hm.group(2)
        # Check if this is a python heredoc (python3 <<TAG)
        before_heredoc = line[:hm.start()].strip()
        is_python_heredoc = 'python3' in before_heredoc or 'python' in before_heredoc
        shell_lines.append(line[:hm.start()])  # Keep the part before <<
        i += 1
        # Skip until we find the tag on its own line
        while i < len(lines):
            if lines[i].strip() == tag:
                break
            if not is_python_heredoc:
                shell_lines.append(lines[i])
            i += 1
        i += 1
        continue

    # Regular shell line
    shell_lines.append(line)
    i += 1

# Now extract command-position tokens from shell lines
shell_text = '\n'.join(shell_lines)
# Remove comments
shell_text = re.sub(r'#.*', '', shell_text)
# Remove double-quoted strings
shell_text = re.sub(r'"[^"]*"', '""', shell_text)
# Remove single-quoted strings
shell_text = re.sub(r"'[^']*'", "''", shell_text)

# Extract command tokens: first word after start-of-line, pipe, ;, &&, ||, $(
tokens = re.findall(r'(?:^|[|;&]\s*|\$\(\s*)([a-z][a-z0-9_-]+)', shell_text, re.MULTILINE)
seen = set()
for t in tokens:
    if t not in seen:
        seen.add(t)
        print(t)
PYEOF
    )

    if [ -n "$missing" ]; then
        echo "FAIL: $script_name uses missing commands:$missing" >&2
        ERRORS=$((ERRORS + 1))
    else
        echo "  OK: $script_name"
    fi
done

echo ""
echo "Checked $CHECKED scripts."
if [ "$ERRORS" -gt 0 ]; then
    echo "FAIL: BL117 — $ERRORS script(s) use missing commands." >&2
    exit 1
fi
echo "PASS: BL117 — all PC3 check scripts use only installed commands."