#!/usr/bin/env bash
# BL4456 (the 5/5 loop): design via Reviewer scores one capture folder against each screen's own history, and the run is merged into the history.
#   loop-review.sh review RUN SET DIR BUILD   score DIR's PNGs (SET: apps | core | installer | ...), write DIR/prompt.md and DIR/review.md, merge into the history
#   loop-review.sh report RUN OUTDIR [REPO]   the per-screen deltas of RUN (all its sets) into OUTDIR/deltas.md, with the done-pending rows to re-score
# The prompt is the loop's one prompt (what design is, the owner's goal and rules, the reply format) plus `review-history.py context --dir DIR`: each screen's
# last score, so she scores every screen against its own history and says why it moved. Runs on the build host (Reviewer is a reviewer: read-only sandbox).
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
HIST=${REVIEW_HISTORY:-/srv/sankasi/design-review/score-history.tsv}
NB=${CODEX_NODE_BIN:-/home/robin/.local/share/fnm/node-versions/v22.22.1/installation/bin}
cmd=${1:?usage: loop-review.sh review RUN SET DIR BUILD | report RUN OUTDIR [REPO]}
case "$cmd" in
review)
  RUN=${2:?RUN}; SET=${3:?SET}; DIR=${4:?DIR}; BUILD=${5:-}
  case "$SET" in
    apps) WHAT="every first-party app (and its states) plus Welcome's steps" ;;
    core) WHAT="the Sankasi OS desktop itself: desktop, launcher, overview, top-bar popovers, Files, Terminal, Store, every Settings pane, window switcher, window menu, lock screen" ;;
    installer) WHAT="every screen of the Sankasi OS installer, including the new Time zone screen after the language" ;;
    *) WHAT="the screens named by their file names" ;;
  esac
  {
    cat <<EOF
You are astra, the Sankasi OS design reviewer. Review EVERY attached PNG: 1920x1080 captures from the test PC (build ${BUILD:-unknown}) of ${WHAT}. The owner's goal is every screen at 5/5. Owner rules: calm and simple like macOS; visible glass windows per BL4477 (about 38% wallpaper shows through; text and fine edges behind a window are illegible, shapes and colour may show); flat colourful icons, no gloss except the owner-chosen ribbon-knot logo (design/brand/logo) which is fixed and must not be flagged as glossy; clear hover and focus; nothing truncated or overlapping. Empty states caused by a test PC with no data are fine if the empty state itself is well designed.
Look at every image and quote visible text exactly. Score each screen honestly out of 5 (1 poor, 3 competent, 4 premium, 5 exceptional) from what you SEE in this picture, on its own merits. Below is each screen's score from the last review, for context only: you cannot see that earlier picture, so do not copy its score. Where your score differs from it, say in one clause what is better or worse; where it matches, say so only if the picture still has the same problem. (A first version of this prompt told astra to keep a screen's score unless it moved, and she kept all 65: that anchored the review, so the scores carried no information.)
Reply with the contents of review.md (it will be saved for you):
1. One line: the count of screens (no set average).
2. Per screenshot: "**NN. file — Title — N/5**", then 2-3 lines on what is wrong and the exact fix.
3. "Prioritized fix list": at most 12 items, each "N. **P0|P1|P2 — App/area:** fix with acceptance".

EOF
    python3 "$HERE/review-history.py" context --history "$HIST" --dir "$DIR"
  } > "$DIR/prompt.md"
  imgs=(); for f in "$DIR"/*.png; do imgs+=(-i "$f"); done
  (cd "$DIR" && timeout 2400 env PATH="$NB:$PATH" codex exec -s read-only -C "$DIR" --skip-git-repo-check -o "$DIR/review.md" "${imgs[@]}" < "$DIR/prompt.md" > "$DIR/codex.log" 2>&1)
  [ -s "$DIR/review.md" ] || { echo "loop-review: no review (see $DIR/codex.log)" >&2; exit 1; }
  python3 "$HERE/review-history.py" merge "$DIR/review.md" --run "$RUN" --build "$BUILD" --set "$SET" --history "$HIST"
  echo "loop-review: $DIR/review.md merged as $RUN ($SET)" ;;
report)
  RUN=${2:?RUN}; OUT=${3:?OUTDIR}; REPO=${4:-$(cd "$HERE/../.." && pwd)}
  python3 "$HERE/review-history.py" report --run "$RUN" --history "$HIST" --backlog "$REPO/docs/backlog.md" --repo "$REPO" > "$OUT/deltas.md"
  echo "loop-review: $OUT/deltas.md" ;;
*) echo "usage: loop-review.sh review RUN SET DIR BUILD | report RUN OUTDIR [REPO]" >&2; exit 2 ;;
esac
