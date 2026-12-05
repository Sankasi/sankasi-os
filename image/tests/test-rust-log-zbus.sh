#!/usr/bin/env bash
# zbus logs every message it reads and writes at INFO (the top bar's log reached 29.9 GB on the test machine, 26 Nov). Every RUST_LOG the image
# sets must keep zbus (and tracing) at warn; every Rust program that uses zbus must set that itself; every daemon log the session
# script writes must be in a capped list.
set -euo pipefail
R="$(cd "$(dirname "$0")/../.." && pwd)"
fail=0
bad() { echo "FAIL $1" >&2; fail=1; }

# 1. every RUST_LOG= / Environment=RUST_LOG in a script or unit that sets info (or more) names zbus=warn
while IFS= read -r line; do
    case "$line" in *'${RUST_LOG:-'*zbus=warn*|*'case "$RUST_LOG"'*) continue ;; esac
    case "$line" in *zbus=warn*) ;; *) bad "RUST_LOG without zbus=warn: $line" ;; esac
done < <(grep -rn "RUST_LOG" "$R/image/start-session.sh" "$R/image/greetd" "$R/apps"/*/data/*.service "$R/apps"/*/*.service "$R/crates"/*/*.service 2>/dev/null | grep -v "^[^:]*:[0-9]*:[[:space:]]*#")

# 2. every app that depends on zbus initialises its logger with zbus kept at warn (or is the compositor, which does it in main.rs)
for toml in "$R"/apps/*/Cargo.toml; do
    a=$(dirname "$toml")
    grep -q '^zbus' "$toml" || continue
    main="$a/src/main.rs"
    [ -f "$main" ] || continue
    if grep -q 'env_logger::init()' "$main"; then bad "$main calls env_logger::init() and uses zbus (no zbus=warn)"; fi
    if grep -q 'env_logger' "$main" && ! grep -q 'zbus=warn' "$main"; then bad "$main: logger without zbus=warn"; fi
done
grep -q 'zbus=warn' "$R/compositor/src/main.rs" || bad "the compositor's log filter does not keep zbus at warn"
grep -q 'zbus' "$R/shell/top-bar-native/src/main.rs" || bad "the top bar's logger does not mention zbus"

# 3. every daemon log start-session.sh writes (LOG_DIR/*.log other than session.log) is in the capped list
caps=$(grep -n 'for f in ' "$R/image/start-session.sh" | head -1)
for f in $(grep -o 'LOG_DIR/[a-z-]*\.log' "$R/image/start-session.sh" | sed 's#LOG_DIR/##' | sort -u); do
    [ "$f" = session.log ] && continue
    case "$caps" in *"$f"*) ;; *) bad "$f is written by start-session.sh but is not in the capped list ($caps)" ;; esac
done
[ "$fail" = 0 ] && echo "PASS RUST_LOG keeps zbus at warn everywhere; every daemon log is capped" || exit 1
