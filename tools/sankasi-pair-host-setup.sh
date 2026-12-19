#!/bin/sh
# BL10090: the host half of Sankasi Paired PCs.
#
# The row requires the host side to work on plain Debian with only waypipe and openssh installed, so this is a
# POSIX shell script rather than a packaged binary. It installs two files:
#
#   <prefix>/lib/sankasi/sankasi-pair-run   the forced command every paired key is restricted to. It checks the
#                                           app against the host's .desktop files before anything is launched.
#   <prefix>/lib/sankasi/sankasi-pair-host  the helper the client calls to show a pairing code, accept one and
#                                           revoke a key. It also reports the host's load (BL10091), which the
#                                           client's Settings pane shows next to each paired computer.
#
# Usage:
#   sankasi-pair-host-setup.sh [--prefix DIR]
#
# Run as root (or with sudo) to install into /usr; run as an ordinary user to install into ~/.local. With
# --prefix the files go wherever asked, which is what the tests use.
set -eu

PREFIX=""

die() {
    printf 'sankasi-pair-host-setup: %s\n' "$1" >&2
    exit 1
}

while [ $# -gt 0 ]; do
    case "$1" in
        --prefix)
            [ $# -ge 2 ] || die "--prefix needs a directory"
            PREFIX="$2"
            shift 2
            ;;
        --prefix=*)
            PREFIX="${1#--prefix=}"
            shift
            ;;
        -h | --help)
            sed -n '3,19p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *)
            die "unknown option '$1' (try --help)"
            ;;
    esac
done

if [ -z "$PREFIX" ]; then
    if [ "$(id -u)" = "0" ]; then
        PREFIX=/usr
    else
        PREFIX="$HOME/.local"
    fi
fi

WRAP_DIR="$PREFIX/lib/sankasi"
mkdir -p "$WRAP_DIR"

# --- the forced-command wrapper ---------------------------------------------------------------
#
# sshd runs this instead of whatever the client asked for, with the client's command appended as arguments.
# Two things happen here and nothing else: the app is checked against the host's .desktop files, and the
# command is refused if it carries shell metacharacters, because a restricted key must not be able to turn
# the forced command into a shell.
cat >"$WRAP_DIR/sankasi-pair-run" <<'WRAPPER'
#!/bin/sh
# BL10090: the forced command of every paired key. Installed by sankasi-pair-host-setup.sh.
set -eu

# Where the host looks for applications. SANKASI_PAIR_APPS_DIR overrides it (space separated) so the tests can
# point the wrapper at a fixture instead of the real /usr/share/applications.
if [ -n "${SANKASI_PAIR_APPS_DIR:-}" ]; then
    APPS_DIRS="$SANKASI_PAIR_APPS_DIR"
else
    APPS_DIRS="$HOME/.local/share/applications /usr/local/share/applications /usr/share/applications"
fi

# Print one launchable application per line: id<TAB>Name<TAB>Icon<TAB>Exec.
list_apps() {
    for dir in $APPS_DIRS; do
        [ -d "$dir" ] || continue
        for f in "$dir"/*.desktop; do
            [ -f "$f" ] || continue
            id=$(basename "$f" .desktop)
            grep -qE '^(NoDisplay|Hidden)=true' "$f" && continue
            grep -q '^Type=Application' "$f" || continue
            exe=$(sed -n 's/^Exec=//p' "$f" | head -n1)
            [ -n "$exe" ] || continue
            name=$(sed -n 's/^Name=//p' "$f" | head -n1)
            [ -n "$name" ] || name="$id"
            icon=$(sed -n 's/^Icon=//p' "$f" | head -n1)
            printf '%s\t%s\t%s\t%s\n' "$id" "$name" "$icon" "$exe"
        done
    done
}

# The application a requested command would run: the first token after the env assignments and the
# dbus-run-session wrapper the client put around it.
# The application a requested command would run. The client's command arrives wrapped three deep:
# waypipe's own server invocation ("waypipe ... server <cmd>" - waypipe ssh mode runs waypipe on the
# host, measured on the test machine -> pc6, 18 Dec), then the env assignments and the dbus-run-session wrapper the
# client put around the app. The first token that is none of those is the application.
extract_app() {
    app=""
    in_waypipe=0
    for tok in $1; do
        if [ "$in_waypipe" = 1 ]; then
            # Inside waypipe's own arguments; the wrapper ends at the "server" token.
            if [ "$tok" = "server" ]; then
                in_waypipe=0
            fi
            continue
        fi
        case "$tok" in
            waypipe) in_waypipe=1 ;;
            env) ;;
            dbus-run-session) ;;
            --) ;;
            *=*) ;;
            *) app="$tok"; break ;;
        esac
    done
    printf '%s' "$app"
}

# Whether an executable name is one the host's .desktop files would run.
allowlisted() {
    candidate="$1"
    for dir in $APPS_DIRS; do
        [ -d "$dir" ] || continue
        for f in "$dir"/*.desktop; do
            [ -f "$f" ] || continue
            exe=$(sed -n 's/^Exec=//p' "$f" | head -n1 | cut -d' ' -f1)
            [ -n "$exe" ] || continue
            if [ "$(basename -- "$exe")" = "$candidate" ]; then
                return 0
            fi
        done
    done
    return 1
}

# A forced command has to stay one: a command carrying shell metacharacters would let a restricted key reach a
# shell, so it is refused rather than sanitised.
refuse_metacharacters() {
    nl='
'
    case "$1" in
        *"$nl"*) return 1 ;;
    esac
    # ; | & < > ` $ ( ) and the glob characters: a forced command must stay one command, and the
    # request is walked word by word, so a * or ? in it must never expand into file names.
    case "$1" in
        *";"*|*"|"*|*"&"*|*"<"*|*">"*|"*\`"*|*'$'*|*"("*|*")"*|*"?"*|*"["*|*"*"*)
            printf 'sankasi-pair-run: refused a command carrying shell metacharacters\n' >&2
            return 1
            ;;
    esac
    return 0
}

# sshd puts the requested command in SSH_ORIGINAL_COMMAND; some setups pass it as arguments instead.
if [ -n "${SSH_ORIGINAL_COMMAND:-}" ]; then
    requested="$SSH_ORIGINAL_COMMAND"
else
    requested="$*"
fi

# The client's app-list request arrives through SSH_ORIGINAL_COMMAND like any other command: a forced
# command never sees --list-apps as an argument. Measured on the test machine -> pc6, 18 Dec.
if [ "$requested" = "--list-apps" ]; then
    list_apps
    exit 0
fi

# The client's latency probe (Settings > Paired Computers, and `sankasi-pair latency`): an immediate
# empty reply, so what is measured is the ssh round trip and the authentication, not an app launch.
# Measured on the test machine -> pc6, 19 Dec: the probe ran `true`, which the forced command refuses.
if [ "$requested" = "--latency" ]; then
    exit 0
fi
if [ "$#" -eq 1 ] && [ "$1" = "--list-apps" ]; then
    list_apps
    exit 0
fi

if [ -z "$requested" ]; then
    printf 'sankasi-pair-run: nothing requested\n' >&2
    exit 2
fi

if ! refuse_metacharacters "$requested"; then
    printf 'sankasi-pair-run: refused a command carrying shell metacharacters\n' >&2
    exit 2
fi

# The client's `unpair` and `load` reach the helper through this wrapper: the paired key is forced to the
# wrapper, so a helper invocation would otherwise be refused as "not an application" (measured on the test machine -> pc6,
# 19 Dec: unpair removed the client's registry entry but the host kept accepting its key). Only those two pass
# through - unpair with a plain name, load with nothing - and the other subcommands are for the person at the
# host's keyboard.
helper="$(dirname -- "$0")/sankasi-pair-host"
case "$requested" in
    "$helper unpair "* | "$helper load")
        arg="${requested#"$helper "}"
        case "$arg" in
            unpair\ *)
                name="${arg#unpair }"
                case "$name" in
                    *[!A-Za-z0-9._-]* | "")
                        printf 'sankasi-pair-run: refused a malformed unpair request\n' >&2
                        exit 2
                        ;;
                esac
                exec "$helper" unpair "$name"
                ;;
            load)
                # BL10091: Settings > Paired Computers asks each host for its load. A read-only report,
                # so it passes through to every paired client, not only the one that paired first.
                exec "$helper" load
                ;;
            *)
                printf 'sankasi-pair-run: refused a malformed request\n' >&2
                exit 2
                ;;
        esac
        ;;
esac

app_token=$(extract_app "$requested")
if [ -z "$app_token" ]; then
    printf 'sankasi-pair-run: could not read an application from the request\n' >&2
    exit 2
fi

# basename -- : a token that starts with a dash is not an option to basename.
if ! allowlisted "$(basename -- "$app_token")"; then
    printf 'sankasi-pair-run: refused %s: the host does not offer it\n' "$(basename "$app_token")" >&2
    exit 2
fi

exec /bin/sh -c "$requested"
WRAPPER

# --- the pairing helper ------------------------------------------------------------------------
cat >"$WRAP_DIR/sankasi-pair-host" <<'HELPER'
#!/bin/sh
# BL10090: the host's pairing helper. Installed by sankasi-pair-host-setup.sh.
#
#   sankasi-pair-host show            print a six-digit code and the client command that uses it
#   sankasi-pair-host accept CODE KEY  check the code and append the restricted key line
#   sankasi-pair-host unpair NAME      drop the key line tagged for that client
#   sankasi-pair-host list             the clients paired so far
#   sankasi-pair-host load             the host's load for Settings > Paired Computers (BL10091), one line:
#                                      load1 load5 load15 cpus mem_total_kb mem_available_kb load_pct
set -eu

HERE=$(dirname "$0")
WRAPPER="$HERE/sankasi-pair-run"
# SANKASI_PAIR_STATE overrides where the code and the paired list live, so the tests do not touch a real home.
STATE="${SANKASI_PAIR_STATE:-$HOME/.config/sankasi/pair}"
PENDING="$STATE/pending"
PENDING_META="$STATE/pending.meta"
PAIRED="$STATE/paired"
AUTH="${SANKASI_PAIR_AUTH:-$HOME/.ssh/authorized_keys}"
TTL=300

mkdir -p "$STATE"
chmod 700 "$STATE" 2>/dev/null || true

now() {
    date +%s
}

# A six-digit code from the system CSPRNG, the same source the client's library reads.
random_code() {
    od -An -N4 -tu4 /dev/urandom 2>/dev/null | tr -d ' \n' | cut -c1-9 |
        awk '{printf "%06d", $1 % 1000000}'
}

cmd_show() {
    code=$(random_code)
    printf '%s\n' "$code" >"$PENDING"
    printf 'issued=%s\n' "$(now)" >"$PENDING_META"
    chmod 600 "$PENDING" "$PENDING_META" 2>/dev/null || true
    printf '%s\n' "$code"
    host=$(hostname 2>/dev/null || echo HOST)
    printf 'On the client run: sankasi-pair pair <user@%s> --code %s\n' "$host" "$code"
}

cmd_accept() {
    code="${1:-}"
    if [ $# -ge 1 ]; then
        shift
    fi
    # The key line arrives split on spaces by the remote shell: "ssh-ed25519 AAAA... comment" is three
    # arguments, not one. Rejoin them - that is the authorized_keys line the client meant. Measured on
    # the test machine -> pc6, 18 Dec: the client passed the key as one argv element and sshd re-split it.
    key="$*"
    if [ -z "$code" ] || [ -z "$key" ]; then
        printf 'usage: sankasi-pair-host accept CODE PUBLIC-KEY\n' >&2
        exit 2
    fi
    if [ ! -f "$PENDING" ]; then
        printf 'no pairing code is pending; run sankasi-pair-host show on the host\n' >&2
        exit 1
    fi
    pending=$(tr -d ' \n' <"$PENDING")
    issued=$(sed -n 's/^issued=//p' "$PENDING_META" 2>/dev/null | head -n1)
    age=$TTL
    if [ -n "$issued" ]; then
        age=$(( $(now) - issued ))
    fi
    if [ "$age" -gt "$TTL" ]; then
        rm -f "$PENDING" "$PENDING_META"
        printf 'that code expired; ask for a new one\n' >&2
        exit 1
    fi
    if [ "$pending" != "$code" ]; then
        printf 'that code does not match\n' >&2
        exit 1
    fi
    # Single use: the code is spent whether or not the key line is written.
    rm -f "$PENDING" "$PENDING_META"

    case "$key" in
        "ssh-ed25519 "* | "ssh-rsa "* | "ecdsa-sha2-nistp"*) ;;
        *)
            printf 'that is not a public key\n' >&2
            exit 2
            ;;
    esac

    auth_dir=$(dirname "$AUTH")
    mkdir -p "$auth_dir"
    chmod 700 "$auth_dir" 2>/dev/null || true
    touch "$AUTH"
    chmod 600 "$AUTH" 2>/dev/null || true

    # The tag names the client so unpair can find the line again. It comes from the key comment the client
    # set, and always carries the sankasi-pair@ prefix.
    tag=$(printf '%s' "$key" | awk '{print $3}')
    [ -n "$tag" ] || tag="client"
    case "$tag" in
        sankasi-pair@*) ;;
        *) tag="sankasi-pair@$tag" ;;
    esac
    # BL10091: two clients of one host must not share a key, or their windows and D-Bus sessions are the
    # same client's. A tag already on a line means another machine already took that name: the new key is
    # appended under a numbered name (pc3-2, pc3-3, ...) so unpairing the other still drops exactly one line.
    if [ -f "$AUTH" ] && grep -qE "(^| )${tag}( |$)" "$AUTH"; then
        base="${tag#sankasi-pair@}"
        n=1
        while [ -f "$AUTH" ] && grep -qE "(^| )sankasi-pair@${base}-$((n))( |$)" "$AUTH"; do
            n=$((n + 1))
        done
        tag="sankasi-pair@${base}-${n}"
    fi

    # One line: the restriction options, the forced command, the key, the tag. Never a bare key.
    # No no-port-forwarding here: waypipe's ssh mode needs ssh -R to forward its unix socket, and
    # sshd refuses it under that restriction (measured on the test machine -> pc6, 19 Dec). The forced command is
    # the restriction that matters: the key can run an allowlisted app and nothing else.
    printf 'command="%s",no-X11-forwarding,no-agent-forwarding,no-pty,no-user-rc %s %s\n' \
        "$WRAPPER" "$key" "$tag" >>"$AUTH"

    printf '%s\n' "$tag" >>"$PAIRED"
    printf 'paired %s\n' "$tag"
}

cmd_unpair() {
    name="${1:-}"
    if [ -z "$name" ]; then
        printf 'usage: sankasi-pair-host unpair NAME\n' >&2
        exit 2
    fi
    tag="sankasi-pair@$name"
    if [ -f "$AUTH" ]; then
        # Keep every line that is not this client's, including the host's own keys. The tag is the last
        # field of the line, so match the whole field: a substring match would also drop "client2" when
        # "client" is unpaired. Measured on the test machine -> pc6, 18 Dec.
        awk -v tag="$tag" '$NF != tag' "$AUTH" >"$AUTH.tmp"
        mv "$AUTH.tmp" "$AUTH"
        chmod 600 "$AUTH" 2>/dev/null || true
    fi
    if [ -f "$PAIRED" ]; then
        awk -v tag="$tag" '$0 != tag' "$PAIRED" >"$PAIRED.tmp"
        mv "$PAIRED.tmp" "$PAIRED"
    fi
    printf 'unpaired %s\n' "$tag"
}

# BL10091: what Settings > Paired Computers shows. Read from /proc only, so plain Debian is enough:
# the load averages (loadavg) and the free memory (meminfo). The percentage is the load averaged over a
# minute against the CPU count, which is what "overloaded" means for launching apps.
cmd_load() {
    read -r l1 l5 l15 _ </proc/loadavg || return 1
    nproc=$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 1)
    case "$nproc" in ""|*[!0-9]*|0) nproc=1 ;; esac
    total=$(awk '/^MemTotal:/{print $2}' /proc/meminfo 2>/dev/null)
    avail=$(awk '/^MemAvailable:/{print $2}' /proc/meminfo 2>/dev/null)
    [ -n "$total" ] || total=0
    [ -n "$avail" ] || avail=0
    pct=$(awk -v l="$l1" -v n="$nproc" 'BEGIN { printf "%d", (l / n) * 100 }')
    printf '%s %s %s %s %s %s %s\n' "$l1" "$l5" "$l15" "$nproc" "$total" "$avail" "$pct"
}

cmd_list() {
    # -s, not -f: unpairing leaves an empty file behind, and "no paired clients" is the answer the owner needs.
    if [ -s "$PAIRED" ]; then
        cat "$PAIRED"
    else
        printf 'no paired clients\n'
    fi
}

case "${1:-}" in
    show)
        cmd_show
        ;;
    accept)
        shift
        cmd_accept "$@"
        ;;
    unpair)
        shift
        cmd_unpair "$@"
        ;;
    list)
        cmd_list
        ;;
    load)
        cmd_load
        ;;
    *)
        printf 'usage: sankasi-pair-host <show|accept|unpair|list|load>\n' >&2
        exit 2
        ;;
esac
HELPER

chmod 0755 "$WRAP_DIR/sankasi-pair-run" "$WRAP_DIR/sankasi-pair-host"

# --- what the host has to have ---------------------------------------------------------------
missing=""
command -v waypipe >/dev/null 2>&1 || missing="$missing waypipe"
if ! command -v sshd >/dev/null 2>&1 && [ ! -x /usr/sbin/sshd ]; then
    missing="$missing openssh-server"
fi

printf 'installed %s/sankasi-pair-run and %s/sankasi-pair-host\n' "$PREFIX" "$PREFIX"
if [ -n "$missing" ]; then
    printf 'warning: not found on this host:%s\n' "$missing" >&2
    printf 'a client cannot pair with this host until waypipe and openssh-server are installed\n' >&2
fi

# The owner still has to show a code and run the client command; print exactly what to do next.
printf '\nnext: run %s/sankasi-pair-host show and type the six digits into the client\n' "$WRAP_DIR"