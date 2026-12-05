#!/usr/bin/env bash
# SB2: Cargo.lock has no `sankasi-engine`, `code-*` or `ai-control` package (and none of the other platform crates).
# Reads every tracked Cargo.lock; the package names are the `name = "..."` lines. Also confirms the in-repo test that enforces it
# still names the same set.
#
# Usage: tools/repo-checks/sb2-cargo-lock.sh [--evidence DIR]
set -uo pipefail
CHECK_NAME=sb2
. "$(dirname "$0")/lib.sh"

cd "$REPO" || exit 1
LOCKS=$(git ls-files | grep -E '(^|/)Cargo\.lock$')
[ -n "$LOCKS" ] || fail "no Cargo.lock is tracked"
BAD=""
TOTAL=0
for l in $LOCKS; do
    n=$(grep -c '^name = ' "$l"); TOTAL=$((TOTAL + n))
    say "$l: $n packages"
    hits=$(sed -n 's/^name = "\(.*\)"$/\1/p' "$l" | grep -E '^(sankasi-engine|sankasi-ui|sankasi-code-.*|sankasi-ai.*|.*ai-control.*|sankasi-workflow-engine|sankasi-metadata-registry|command-plan|code-.*)$' || true)
    [ -n "$hits" ] && BAD="$BAD $l:[$(echo $hits)]"
done
[ -z "$BAD" ] || fail "platform packages in the lock file(s):$BAD"
# the enforcing test is still there and still bans the three named families
T=compositor/tests/no_platform_deps_sb2.rs
[ -f "$T" ] || fail "the enforcing test $T is missing"
for k in sankasi-engine 'sankasi-code-' ai-control; do grep -q -- "$k" "$T" || fail "$T no longer bans $k"; done
say "PASS sb2 $(echo "$LOCKS" | wc -l) Cargo.lock file(s), $TOTAL packages, none is sankasi-engine, code-* or ai-control (also none of sankasi-ui, workflow, metadata-registry, command-plan); the enforcing test $T names all three"
