#!/bin/bash
# BL9998: scan origin/main for commits that put other builders' recent work back to an older state.
#
# clobber-check.py already answers this question correctly - verified against a46a19bb68 (BL9967), which
# was committed from a tree based on b801309f47 and so returned 33 files to that older state: both the
# per-commit audit mode and the --push mode flag it (1926 and 1863 recent lines removed). What let it reach
# main is that the check only ever runs inside tools/sk-push.sh. The repository's git pre-push hook does not
# cover it: core.hooksPath is set to /dev/null, so no hook fires on a plain `git push`, and any automation
# that pushes or merges a branch straight onto main carries a stale-tree commit with no check at all.
#
# This script is the detection half of that closure. It runs the audit mode over the last N commits of
# origin/main, so a clobber that landed by any route is found after the fact and can be reverted the same
# way BL9998's was - by landing the three-way merge that keeps the work, not by redoing it by hand.
#
# Reading the output: the defect-tracker and backlog commits on main rewrite docs/backlog.md rows every
# loop, so they are flagged for "backlog item ... description changed" and that noise is expected. The
# signal to act on is a CODE file losing another commit's recent lines - which is what a46a19bb68 did, in
# 22 files under apps/, shell/ and compositor/. Run it with a small N first; blame over a large range is slow.
#
# Usage: tools/clobber-scan-main.sh [N]     (N defaults to 60; exit 1 when anything is flagged)
set -euo pipefail
top=$(git rev-parse --show-toplevel) || exit 1
cd "$top"
n=${1:-60}
git fetch -q origin main
# `git rev-parse --verify` only accepts a single rev, so verify the boundary COMMIT, not the range: a range
# always fails --verify and would send every scan to the "all of main" fallback.
if git rev-parse --verify --quiet "origin/main~${n}^{commit}" >/dev/null; then
    range="origin/main~${n}..origin/main"
else
    # a shallow or young main: fall back to everything reachable
    range="origin/main"
fi
echo "clobber-scan-main: auditing $range" >&2
# shellcheck disable=SC2086
exec python3 tools/clobber-check.py $range
