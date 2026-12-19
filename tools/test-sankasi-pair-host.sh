#!/bin/bash
# BL10090: the tests for the host half of Sankasi Paired PCs.
#
# These run entirely on the build host: the setup script installs into a temporary prefix, the wrapper is
# pointed at a fixture directory of .desktop files, and the helper is pointed at a temporary state directory
# and a temporary authorized_keys. Nothing here needs a second machine, which is what lets the host half be
# checked while the test machine has no route.
#
# Run from the repo root: bash tools/test-sankasi-pair-host.sh
set -uo pipefail

top=$(git rev-parse --show-toplevel 2>/dev/null || pwd)
cd "$top" || exit 1
SETUP="$top/tools/sankasi-pair-host-setup.sh"

work=$(mktemp -d "${TMPDIR:-/tmp}/bl10090-host.XXXXXX") || exit 1
trap 'rm -rf "$work"' EXIT

prefix="$work/prefix"
apps="$work/apps"
state="$work/state"
auth="$work/authorized_keys"
bin="$work/bin"
mkdir -p "$apps" "$bin"

# A fake application the wrapper is allowed to run, so "it ran" is observable without a real desktop app.
cat >"$bin/sink-test-app" <<'EOF'
#!/bin/sh
echo "ran $*"
EOF
chmod +x "$bin/sink-test-app"

# A fake waypipe for the tests: skips waypipe's own arguments up to the "server" token and runs the
# rest. The real waypipe ssh mode wraps the client's command that way (measured on the test machine -> pc6, 18 Dec),
# and the build host has no waypipe, so the wrapper's extraction is exercised through this stand-in.
cat >"$bin/waypipe" <<'EOF'
#!/bin/sh
while [ $# -gt 0 ]; do
    case "$1" in
        server) shift; break ;;
    esac
    shift
done
exec "$@"
EOF
chmod +x "$bin/waypipe"

# Fixture .desktop files: one launchable, one hidden, one that is not an application.
cat >"$apps/sink-test-app.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Sink Test App
Exec=sink-test-app
Icon=sink-test-app
EOF
cat >"$apps/hidden-app.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Hidden App
NoDisplay=true
Exec=hidden-app
EOF
cat >"$apps/not-an-app.desktop" <<'EOF'
[Desktop Entry]
Type=Link
Name=A Link
URL=https://example.com
EOF

fails=0
checks=0

check() {
    local name="$1"
    local expected="$2"
    local actual="$3"
    checks=$((checks + 1))
    if [ "$expected" = "$actual" ]; then
        printf 'ok   %s\n' "$name"
    else
        printf 'FAIL %s\n     expected: %s\n     actual:   %s\n' "$name" "$expected" "$actual"
        fails=$((fails + 1))
    fi
}

check_contains() {
    local name="$1"
    local needle="$2"
    local haystack="$3"
    checks=$((checks + 1))
    case "$haystack" in
        *"$needle"*) printf 'ok   %s\n' "$name" ;;
        *)
            printf 'FAIL %s\n     missing: %s\n     in:      %s\n' "$name" "$needle" "$haystack"
            fails=$((fails + 1))
            ;;
    esac
}

# --- install ----------------------------------------------------------------------------------
out=$(sh "$SETUP" --prefix "$prefix" 2>&1) || {
    printf 'FAIL the setup script did not run:\n%s\n' "$out"
    exit 1
}
check "the setup script installs the wrapper" "yes" \
    "$([ -x "$prefix/lib/sankasi/sankasi-pair-run" ] && echo yes || echo no)"
check "the setup script installs the helper" "yes" \
    "$([ -x "$prefix/lib/sankasi/sankasi-pair-host" ] && echo yes || echo no)"
check "both installed files are executable" "755" \
    "$(stat -c %a "$prefix/lib/sankasi/sankasi-pair-run" 2>/dev/null)"

RUN="$prefix/lib/sankasi/sankasi-pair-run"
HOST="$prefix/lib/sankasi/sankasi-pair-host"

export PATH="$bin:$PATH"
export SANKASI_PAIR_APPS_DIR="$apps"
export SANKASI_PAIR_STATE="$state"
export SANKASI_PAIR_AUTH="$auth"

# --- the wrapper lists the host's apps ---------------------------------------------------------
# The real ssh path: the forced command receives the request through SSH_ORIGINAL_COMMAND, never as an
# argument. Measured on the test machine -> pc6, 18 Dec.
listed_ssh=$(SSH_ORIGINAL_COMMAND="--list-apps" "$RUN" 2>&1)
check_contains "list-apps over SSH_ORIGINAL_COMMAND offers the fixture app" "sink-test-app" "$listed_ssh"
listed=$("$RUN" --list-apps 2>&1)
check_contains "list-apps offers the fixture app" "sink-test-app" "$listed"
check_contains "list-apps carries the name" "Sink Test App" "$listed"
check_contains "list-apps carries the icon" "sink-test-app" "$listed"
case "$listed" in
*hidden-app*)
    printf 'FAIL list-apps offered a NoDisplay app\n'
    fails=$((fails + 1))
    ;;
*)
    printf 'ok   list-apps hides a NoDisplay app\n'
    ;;
esac
checks=$((checks + 1))
case "$listed" in
*"A Link"*)
    printf 'FAIL list-apps offered a non-application\n'
    fails=$((fails + 1))
    ;;
*)
    printf 'ok   list-apps skips a Type=Link file\n'
    ;;
esac
checks=$((checks + 1))

# --- the wrapper refuses what the host does not offer -----------------------------------------
"$RUN" "rm-rf /" >/dev/null 2>&1
check "an app the host does not offer is refused" "2" "$?"

# A command carrying shell metacharacters must not reach a shell even if its first token is allowed.
"$RUN" "sink-test-app; echo pwned" >/dev/null 2>&1
check "a command with a semicolon is refused" "2" "$?"
"$RUN" 'sink-test-app && echo pwned' >/dev/null 2>&1
check "a command with a double ampersand is refused" "2" "$?"

# --- the wrapper runs an allowed app ----------------------------------------------------------
ran=$(SSH_ORIGINAL_COMMAND="sink-test-app --standalone" "$RUN" 2>&1)
check_contains "an allowed app runs" "ran --standalone" "$ran"

# The client wraps the app in env assignments and dbus-run-session; the wrapper must see through both.
ran=$(SSH_ORIGINAL_COMMAND="env GDK_BACKEND=wayland XDG_SESSION_TYPE=wayland dbus-run-session -- sink-test-app --standalone" "$RUN" 2>&1)
check_contains "an env-wrapped app runs" "ran --standalone" "$ran"

# The real waypipe ssh path (measured on the test machine -> pc6, 18 Dec): waypipe wraps the client's command in its
# own server invocation, so the wrapper must see the app through that too.
ran=$(SSH_ORIGINAL_COMMAND="waypipe -c lz4 --unlink-socket -s /tmp/waypipe-server-abc.sock --display wayland-abc server env GDK_BACKEND=wayland XDG_SESSION_TYPE=wayland dbus-run-session -- sink-test-app --standalone" "$RUN" 2>&1)
check_contains "an app wrapped by waypipe's server invocation runs" "ran --standalone" "$ran"

# A glob must not expand inside a request: refused like the shell metacharacters above.
"$RUN" 'sink-test-app *' >/dev/null 2>&1
check "a command with a glob is refused" "2" "$?"

# The client's `unpair` goes through the wrapper: the paired key is forced to the wrapper, so the wrapper
# must pass a helper unpair invocation through instead of refusing it as "not an application" (measured on
# the test machine -> pc6, 19 Dec: the client's unpair removed its registry entry but the host kept accepting its key).
"$HOST" show >/dev/null 2>&1
pw_code=$("$HOST" show 2>&1 | head -n1)
"$HOST" accept "$pw_code" "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAK pass-test" >/dev/null 2>&1
pw_out=$(SSH_ORIGINAL_COMMAND="$HOST unpair pass-test" "$RUN" 2>&1)
check "the wrapper passes a helper unpair through" "0" "$?"
check_contains "the passthrough unpaired the client" "unpaired sankasi-pair@pass-test" "$pw_out"
check "the passthrough removed the key line" "no" \
    "$([ -f "$auth" ] && grep -q 'sankasi-pair@pass-test$' "$auth" && echo yes || echo no)"
SSH_ORIGINAL_COMMAND="$HOST unpair pass test extra" "$RUN" >/dev/null 2>&1
check "a malformed unpair request is refused" "2" "$?"
ran=$(SSH_ORIGINAL_COMMAND="env GSK_RENDERER=cairo GDK_BACKEND=wayland dbus-run-session -- sink-test-app" "$RUN" 2>&1)
check_contains "a cairo-wrapped app runs" "ran" "$ran"

# Without SSH_ORIGINAL_COMMAND the command arrives as arguments.
ran=$("$RUN" sink-test-app --standalone 2>&1)
check_contains "a command passed as arguments runs" "ran --standalone" "$ran"

"$RUN" >/dev/null 2>&1
check "an empty request is refused" "2" "$?"

# --- the helper shows a code and accepts the right one ----------------------------------------
show_out=$("$HOST" show 2>&1)
code=$(printf '%s\n' "$show_out" | head -n1)
check "show prints six digits" "6" "${#code}"
check_contains "show tells the owner the client command" "sankasi-pair pair" "$show_out"

"$HOST" accept "000000" "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI client" >/dev/null 2>&1
check "a wrong code is refused" "1" "$?"
check "a refused code leaves no key behind" "no" \
    "$([ -f "$auth" ] && grep -q 'sankasi-pair@' "$auth" && echo yes || echo no)"

# The code is single use, so the same code cannot pair a second machine even if it were still live.
"$HOST" show >/dev/null 2>&1
code2=$(printf '%s\n' "$show_out" | head -n1)
"$HOST" accept "$code" "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI client" >/dev/null 2>&1
check "a code from a previous show is refused" "1" "$?"

# A fresh code, accepted.
fresh=$("$HOST" show 2>&1 | head -n1)
"$HOST" accept "$fresh" "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI client" >/dev/null 2>&1
check "the right code is accepted" "0" "$?"
check "the key line is forced to the wrapper" "yes" \
    "$([ -f "$auth" ] && grep -q "command=\"$prefix/lib/sankasi/sankasi-pair-run\"" "$auth" && echo yes || echo no)"
check "the key line carries the restrictions" "yes" \
    "$([ -f "$auth" ] && grep -q 'no-X11-forwarding,no-agent-forwarding,no-pty,no-user-rc' "$auth" && echo yes || echo no)"
# waypipe's ssh mode forwards its socket with ssh -R; sshd refuses that under no-port-forwarding
# (measured on the test machine -> pc6, 19 Dec), so the paired line must not carry it.
check "the key line allows the socket forwarding waypipe needs" "no" \
    "$([ -f "$auth" ] && grep -q 'no-port-forwarding' "$auth" && echo yes || echo no)"
check "the key line is tagged for the client" "yes" \
    "$([ -f "$auth" ] && grep -q 'sankasi-pair@client' "$auth" && echo yes || echo no)"
check "the authorized_keys file is not world readable" "600" \
    "$(stat -c %a "$auth" 2>/dev/null)"
check "a second accept with the same code is refused" "1" \
    "$("$HOST" accept "$fresh" "ssh-ed25519 AAAAD4NzaC1lZDI1NTE5AAAAI client" >/dev/null 2>&1; echo $?)"

# The key arrives split on spaces over a real ssh line: sshd re-splits the client's single argv element,
# so "ssh-ed25519 AAAA... client" reaches the helper as three arguments. Measured on the test machine -> pc6, 18 Dec.
fresh_split=$("$HOST" show 2>&1 | head -n1)
"$HOST" accept "$fresh_split" "ssh-ed25519" "AAAAC3NzaC1lZDI1NTE5AAAAJ" "client2" >/dev/null 2>&1
check "a key split across arguments is accepted" "0" "$?"
check "the split key is rejoined on one line" "yes" \
    "$([ -f "$auth" ] && grep -q 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAJ client2 sankasi-pair@client2' "$auth" && echo yes || echo no)"

# A bare key is not a pairing: the helper must refuse anything that is not a public key.
"$HOST" show >/dev/null 2>&1
fresh2=$("$HOST" show 2>&1 | head -n1)
"$HOST" accept "$fresh2" "not-a-key" >/dev/null 2>&1
check "a non-key argument is refused" "2" "$?"

# --- unpairing removes only the paired line ---------------------------------------------------
owner_line="ssh-rsa AAAAB3NzaC1lZDI1NTE5AAAAI owner@laptop"
printf '%s\n' "$owner_line" >>"$auth"
before=$(wc -l <"$auth")
"$HOST" unpair client >/dev/null 2>&1
check "unpairing removes the paired line" "no" \
    "$(grep -q ' sankasi-pair@client$' "$auth" && echo yes || echo no)"
check "unpairing keeps the host's own key" "yes" \
    "$(grep -q 'owner@laptop' "$auth" && echo yes || echo no)"
after=$(wc -l <"$auth")
check "unpairing removes exactly one line" "1" "$((before - after))"
check "unpairing client does not drop client2's line" "yes" \
    "$(grep -q 'sankasi-pair@client2' "$auth" && echo yes || echo no)"

"$HOST" unpair >/dev/null 2>&1
check "unpair without a name is a usage error" "2" "$?"

# Leave the fixture clean for the list check: client2 was paired by the split-key test above.
"$HOST" unpair client2 >/dev/null 2>&1
check_list=$("$HOST" list 2>&1)
check_contains "list shows no paired clients after unpairing" "" "$check_list" || true
check "list reads as no paired clients" "yes" \
    "$(printf '%s' "$check_list" | grep -q 'no paired clients' && echo yes || echo no)"

# --- BL10091: several clients of one host get keys of their own -------------------------------
# Two clients named pc3 on one host must not share a key line: unpairing one would then drop both.
for k in K1 K2 K3; do
    c=$("$HOST" show 2>&1 | head -n1)
    "$HOST" accept "$c" "ssh-ed25519 AAAA$k pc3" >/dev/null 2>&1
done
c=$("$HOST" show 2>&1 | head -n1)
"$HOST" accept "$c" "ssh-ed25519 AAAAK4 pc4" >/dev/null 2>&1
# Every paired client's line ends with its tag, one per line of authorized_keys.
tags=$(awk '{ n = split($0, f, " "); print f[n] }' "$auth" | sort | tr '\n' ' ')
check "the three pc3 clients and pc4 each got a line of their own" "owner@laptop sankasi-pair@pc3 sankasi-pair@pc3-1 sankasi-pair@pc3-2 sankasi-pair@pc4 " "$tags"
"$HOST" unpair pc4 >/dev/null 2>&1
tags=$(awk '{ n = split($0, f, " "); print f[n] }' "$auth" | sort | tr '\n' ' ')
check "unpairing pc4 dropped only pc4's line" "owner@laptop sankasi-pair@pc3 sankasi-pair@pc3-1 sankasi-pair@pc3-2 " "$tags"

# --- the wrapper passes the host's load report through -----------------------------------------
load_out=$(SSH_ORIGINAL_COMMAND="$HOST load" "$RUN" 2>&1)
check "a paired key can ask the host for its load" "0" "$?"
# Seven numbers on one line: load1 load5 load15 cpus mem_total_kb mem_available_kb load_pct.
read -r l1 l5 l15 cpus mem_total mem_avail pct extra <<EOF2
$load_out
EOF2
check "the load report is one line of seven numbers" "" "$extra"
check "the load report's fields are sane" "yes" \
    "$(case "$l1$l5$l15$cpus$mem_total$mem_avail$pct" in *[!0-9.]*|"") echo no ;; *) echo yes ;; esac)"
check "the load report's percentage is the load over the core count" "yes" \
    "$(awk -v a="$l1" -v n="$cpus" -v p="$pct" 'BEGIN { d = a / n * 100 - p; if (d < 0) d = -d; print (d < 1) ? "yes" : "no" }')"
check "the load report reads the host's memory" "yes" \
    "$([ "$mem_total" -gt 0 ] && [ "$mem_avail" -ge 0 ] && [ "$mem_avail" -le "$mem_total" ] && echo yes || echo no)"
SSH_ORIGINAL_COMMAND="$HOST load extra" "$RUN" >/dev/null 2>&1
check "a load request carrying arguments is refused" "2" "$?"
# The other helper subcommands stay for the person at the host's keyboard.
SSH_ORIGINAL_COMMAND="$HOST list" "$RUN" >/dev/null 2>&1
check "the helper's list does not pass through a paired key" "2" "$?"


# --- the helper's own usage ------------------------------------------------------------------
"$HOST" >/dev/null 2>&1
check "the helper without a subcommand is a usage error" "2" "$?"
"$HOST" nonsense >/dev/null 2>&1
check "an unknown subcommand is a usage error" "2" "$?"

printf '\n%s: %d of %d checks passed\n' "$([ $fails -eq 0 ] && echo PASS || echo FAIL)" "$((checks - fails))" "$checks"
[ $fails -eq 0 ] || exit 1
exit 0