#!/usr/bin/env bash
# the test machine helper: temporarily switch greetd from autologin to the Sankasi greeter, and put it back.
# Source it, then:   greeter_mode_on   (removes [initial_session] from /etc/greetd/config.toml, keeping a backup)
#                    greeter_mode_restore   (puts the original file back; safe to call twice or without _on)
# Use with a trap:   trap greeter_mode_restore EXIT
# greetd reads initial_session only when it starts, so no restart is needed: when the graphical session ends,
# greetd starts the default_session (the greeter). Needs `sudo -n` (the the test machine test user has it for sk-press).
GREETD_CONF="${GREETD_CONF:-/etc/greetd/config.toml}"
_GM_BACKUP="${GREETD_BACKUP:-/var/tmp/sankasi-greetd-config.pc3-backup}"
_GM_SUDO="${GM_SUDO:-sudo -n}"

greeter_mode_on() {
    [ -f "$GREETD_CONF" ] || { echo "greeter-mode: $GREETD_CONF not found" >&2; return 1; }
    # an old backup means a previous run died before restoring: keep THAT one (it is the real original)
    if [ ! -f "$_GM_BACKUP" ]; then
        $_GM_SUDO cp -p "$GREETD_CONF" "$_GM_BACKUP" || return 1
    fi
    # drop the [initial_session] table (header up to the next table header or end of file)
    local tmp; tmp=$(mktemp)
    awk '/^\[initial_session\]/{skip=1; next} /^\[/{skip=0} !skip{print}' "$_GM_BACKUP" > "$tmp"
    grep -q '^\[default_session\]' "$tmp" || { rm -f "$tmp"; echo "greeter-mode: no [default_session] in config, not changing it" >&2; return 1; }
    $_GM_SUDO cp "$tmp" "$GREETD_CONF" && rm -f "$tmp"
}

greeter_mode_restore() {
    [ -f "$_GM_BACKUP" ] || return 0
    $_GM_SUDO cp -p "$_GM_BACKUP" "$GREETD_CONF" && $_GM_SUDO rm -f "$_GM_BACKUP"
}

# true when the config currently has an [initial_session] (autologin)
greeter_mode_autologin_on() { grep -q '^\[initial_session\]' "$GREETD_CONF" 2>/dev/null; }
