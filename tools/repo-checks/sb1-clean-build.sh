#!/usr/bin/env bash
# SB1: the compositor builds on its own in this repo, with no `engine` or `platform/*` crate.
#
# 1. Clones the committed HEAD of this repository into a scratch directory on /data (a clean clone: no untracked files, no build
#    products, no shared target), builds `sankasi-compositor` in release mode with a FRESH target directory there, and saves the
#    build log.
# 2. From that clone's `cargo metadata`: every package the compositor links is either on crates.io/git or a path package INSIDE the
#    clone, none is named sankasi-engine, sankasi-ui, code/ai-control/workflow/metadata-registry crates, and no manifest points at a
#    path outside the clone (`../platform`, `../engine`).
# 3. The scratch directory is removed on exit (KEEP=1 keeps it).
#
# Usage: tools/repo-checks/sb1-clean-build.sh [--evidence DIR]
set -uo pipefail
CHECK_NAME=sb1
. "$(dirname "$0")/lib.sh"

SRC="$WORK/src"; TARGET="$WORK/target"
git clone --quiet --no-hardlinks "$REPO" "$SRC" || fail "git clone of $REPO failed"
HEAD_SHA=$(git -C "$SRC" rev-parse --short HEAD)
say "clean clone of $HEAD_SHA in $SRC (fresh target $TARGET)"
[ -f "$SRC/Cargo.lock" ] || fail "the clone has no Cargo.lock"

START=$(date +%s)
LOG="$WORK/build.log"
( cd "$SRC" && CARGO_TARGET_DIR="$TARGET" cargo build --release -p sankasi-compositor ) > "$LOG" 2>&1
RC=$?
END=$(date +%s)
[ -n "$OUT" ] && cp "$LOG" "$OUT/sb1-build.log"
tail -3 "$LOG" | sed 's/^/  | /'
[ "$RC" -eq 0 ] || fail "cargo build --release -p sankasi-compositor failed in the clean clone (exit $RC; log: ${OUT:-$LOG})"
BIN="$TARGET/release/sankasi-compositor"
[ -x "$BIN" ] || fail "the build left no $BIN"
say "built $(basename "$BIN") ($(stat -c %s "$BIN") bytes) in $((END - START)) s from a fresh target"

( cd "$SRC" && cargo metadata --format-version 1 --locked > "$WORK/meta.json" 2>"$WORK/meta.err" ) || fail "cargo metadata failed: $(tail -2 "$WORK/meta.err")"
python3 -I - "$WORK/meta.json" "$SRC" <<'PY' || fail "the dependency graph is not self-contained (see above)"
import json, re, sys
meta = json.load(open(sys.argv[1])); root = sys.argv[2].rstrip('/') + '/'
pk = {p['id']: p for p in meta['packages']}
nodes = {n['id']: n for n in meta['resolve']['nodes']}
comp = next(i for i, p in pk.items() if p['name'] == 'sankasi-compositor')
seen, todo = set(), [comp]
while todo:
    i = todo.pop()
    if i in seen: continue
    seen.add(i); todo += [d['pkg'] for d in nodes[i]['deps']]
banned = re.compile(r'^(sankasi-engine|sankasi-ui|sankasi-code-.*|sankasi-ai.*|.*ai-control.*|sankasi-workflow-engine|sankasi-metadata-registry|command-plan|code-.*)$')
bad, outside = [], []
for i in sorted(seen):
    p = pk[i]
    if banned.match(p['name']): bad.append(p['name'])
    if p['source'] is None and not p['manifest_path'].startswith(root): outside.append((p['name'], p['manifest_path']))
paths = [pk[i]['name'] for i in seen if pk[i]['source'] is None]
print('the compositor links %d packages, %d of them path packages inside the clone: %s' % (len(seen), len(paths), ', '.join(sorted(paths))))
if bad: print('FAIL platform/engine packages in the graph: %s' % bad)
if outside: print('FAIL path packages outside the clone: %s' % outside)
sys.exit(1 if bad or outside else 0)
PY
say "PASS sb1 the compositor builds from a clean clone of $HEAD_SHA with a fresh target and its dependency graph holds no engine, platform, code or ai-control package"
