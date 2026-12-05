#!/usr/bin/env bash
# SB7: no .cpkg anywhere (design review 23 Nov): apps are ordinary .deb packages; the cpkg registry and signing crates (`installed`,
# `signing-core`, `trust`, `secstore`) and Sankasi FS are not in this repo or the image.
#
#   1. no tracked path is named *.cpkg or has a `cpkg` directory component;
#   2. no tracked source/config/packaging file mentions "cpkg" (case-insensitive), except the documentation (docs/, evidence/) and the
#      files whose job is to enforce this (listed below);
#   3. no package in any Cargo.lock is one of the removed crates (installed, signing-core, trust, secstore, sankasi-fs, ...) and no
#      workspace member is;
#   4. the newest built sankasi-*.deb files (DEBS dir, default /srv/sankasi/release/sankasi) contain no *.cpkg path and none of
#      their files mentions cpkg (the unpacked tree is grepped as text, binaries included).
#
# Usage: [DEBS=dir] tools/repo-checks/sb7-no-cpkg.sh [--evidence DIR]
set -uo pipefail
CHECK_NAME=sb7
. "$(dirname "$0")/lib.sh"
cd "$REPO" || exit 1
DEBS="${DEBS:-/srv/sankasi/release/sankasi}"
# files that exist to enforce or explain the rule (they must name it)
ALLOW='^(docs/|evidence/|image/tests/test-sb7-no-cpkg\.sh$|tools/pc3/check-ca6-no-cpkg-registry\.sh$|tools/pc3/check-sb7-no-cpkg-in-source\.sh$|tools/pc3/check-bl362-sb1-build-evidence\.sh$|tools/sb1-build-evidence\.sh$|tools/sb2-lock-guard\.sh$|tools/repo-checks/)'

# 1. paths
P=$(git ls-files | grep -iE '\.cpkg$|(^|/)[^/]*cpkg[^/]*/' || true)
[ -z "$P" ] || fail "tracked paths named cpkg: $(echo "$P" | head -5 | tr '\n' ' ')"
say "1. no tracked *.cpkg file or cpkg directory ($(git ls-files | wc -l) tracked files)"

# 2. mentions
M=$(git grep -Il -i cpkg -- . | grep -vE "$ALLOW" || true)
[ -z "$M" ] || fail "tracked files mention cpkg outside the documentation and the enforcing checks: $(echo "$M" | head -8 | tr '\n' ' ')"
say "2. cpkg appears only in docs/, evidence/ and the $(git grep -Il -i cpkg -- . | grep -E "$ALLOW" | grep -vcE '^(docs|evidence)/') enforcing script(s)"

# 3. crates
REMOVED='^(installed|signing-core|trust|secstore|sankasi-fs|sankasi-installed|sankasi-signing.*|sankasi-trust|sankasi-secstore|sankasi-cpkg.*)$'
LOCKS=$(git ls-files | grep -E '(^|/)Cargo\.lock$')
for l in $LOCKS; do
    h=$(sed -n 's/^name = "\(.*\)"$/\1/p' "$l" | grep -E "$REMOVED" || true)
    [ -z "$h" ] || fail "$l holds removed registry crate(s): $(echo $h)"
done
MEM=$(grep -E '^\s*"[^"]+",?\s*$' Cargo.toml | tr -d ' ",' | grep -E "(^|/)(installed|signing-core|trust|secstore|sankasi-fs)$" || true)
[ -z "$MEM" ] || fail "workspace members that are removed crates: $MEM"
say "3. no removed registry crate (installed, signing-core, trust, secstore, Sankasi FS) in any of $(echo "$LOCKS" | wc -l) Cargo.lock files or the workspace members"

# 4. built debs
N=0
if [ -d "$DEBS" ]; then
    # the newest build of each sankasi-* package
    LIST=$(ls -t "$DEBS"/sankasi-*.deb 2>/dev/null | awk -F/ '{n=$NF; sub(/_.*/, "", n); if (!(n in s)) {s[n]=1; print $0}}')
    for d in $LIST; do
        N=$((N + 1))
        if dpkg-deb -c "$d" | grep -iq 'cpkg'; then fail "$(basename "$d") lists a cpkg path: $(dpkg-deb -c "$d" | grep -i cpkg | head -3 | tr '\n' ' ')"; fi
        X="$WORK/x$N"; mkdir -p "$X"; dpkg-deb -x "$d" "$X" 2>/dev/null
        # the word cpkg, as its own token (a string table that concatenates extensions, like the MIME list in mime_guess,
        # contains "...pic" "pkg..." as picpkg: that is not the format). Text and binaries alike.
        T="(^|[^A-Za-z0-9])cpkg([^A-Za-z0-9]|$)"
        if grep -rlaiE "$T" "$X" >/dev/null 2>&1; then fail "$(basename "$d") has a file naming cpkg: $(grep -rlaiE "$T" "$X" | head -3 | tr '\n' ' ')"; fi
        rm -rf "$X"
    done
    say "4. $N newest sankasi-*.deb package(s) in $DEBS list no .cpkg and no file in them mentions cpkg (binaries included; the word as a token)"
else
    say "4. NOTE no built debs directory at $DEBS: package contents were not checked"
fi
[ "$N" -gt 0 ] || fail "no .deb was checked (set DEBS=dir with the built packages): the row asks for the built debs too"
say "PASS sb7 no .cpkg path, no cpkg mention outside the docs and enforcing checks, no registry crate, and $N built .deb package(s) hold no cpkg"
