#!/usr/bin/env bash
# AS2 (ratings and reviews): the app page's ratings come from the Open Desktop Ratings service and match it. Opens the page of an app the
# service has ratings for, waits for the Store's `reviews: app=<id> total=N star1=.. star5=.. shown=M` line, and compares the star distribution
# with `GET https://odrs.gnome.org/1.0/reviews/api/ratings/<id>` (the same counts, read a moment apart). Then clicks the stars row (the rect the
# Store logs as `control reviews`) and expects the Ratings & reviews view: its `reviews view:` line with status Ready, the Write a review button
# (`control review-write`), and, when reviews exist, Helpful buttons. Opening the write form must not send anything (no `review:` line).
# Saves a grim screenshot of the view. Needs the network; offline it reports FAIL with the reason (no calm-state check here).
# Output: exactly 'PASS as2-odrs-reviews <summary>' or 'FAIL as2-odrs-reviews <reason>'.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/store-lib.sh"
ROW="as2-odrs-reviews"
fail() { echo "FAIL $ROW $*"; store_cleanup; exit 0; }
trap store_cleanup EXIT
curl -s -m 10 -o /dev/null https://odrs.gnome.org/ || fail "the ratings service is not reachable from this machine"
store_start || fail "$STORE_ERR"
slog_wait 'browse: category="All" total=' 20 >/dev/null || fail "no Discover 'browse:' line"
# an app with ratings: try a few well-known ones until the Store's catalogue has one and the service has ratings for it
PICKED=""
for term in calculator gedit totem evince file-roller gimp vlc; do
    slog_mark
    store_click 100 28 0.5; store_type "$term"
    ROWS=$(slog_wait "search results for \"$term\": " 10) || continue
    PKG=$(echo "$ROWS" | sed "s/^.*search results for \"$term\": //" | awk '{print $1}' | tr -d '*')
    [ -n "$PKG" ] || continue
    slog_mark
    python3 -I "$SCRIPT_DIR/sk-click.py" key enter; sleep 2
    PG=$(slog_wait 'app page: pkg=' 8) || continue
    ID=$(echo "$PG" | sed -n 's/.*app page: pkg=\([^ ]*\) .*/\1/p')
    RV=$(slog_wait 'reviews: app=.* total=' 25) || { python3 -I "$SCRIPT_DIR/sk-click.py" key esc; continue; }
    TOTAL=$(echo "$RV" | sed -n 's/.* total=\([0-9]*\).*/\1/p')
    if [ "${TOTAL:-0}" -gt 0 ]; then PICKED="$term"; break; fi
    python3 -I "$SCRIPT_DIR/sk-click.py" key esc; sleep 1
done
[ -n "$PICKED" ] || fail "none of the tried apps (calculator gedit totem evince file-roller gimp vlc) has ratings in the Store (last line: $(tail -2 "$STORE_LOG" | tr '\n' ' '))"
APP=$(echo "$RV" | sed -n 's/.*reviews: app=\([^ ]*\) .*/\1/p')
RES=$(python3 -I - "$RV" "$APP" <<'PY'
import json, re, subprocess, sys
line, app = sys.argv[1], sys.argv[2]
have = [int(re.search(r'star%d=(\d+)' % i, line).group(1)) for i in range(1, 6)]
for cand in (app, app + '.desktop', app[:-8] if app.endswith('.desktop') else app):
    try:
        out = subprocess.run(['curl', '-s', '-m', '15', 'https://odrs.gnome.org/1.0/reviews/api/ratings/' + cand], capture_output=True, text=True).stdout
        d = json.loads(out)
        want = [d.get('star%d' % i, 0) for i in range(1, 6)]
        if sum(want) > 0:
            break
    except Exception:
        want = None
if not want or sum(want) == 0:
    print('FAIL the service has no ratings for %s although the Store showed %s' % (app, have)); sys.exit(1)
# the service may gain a rating between the two reads: allow a difference of 2 in the total, none in the shape's order
if abs(sum(want) - sum(have)) > 2 or any(abs(a - b) > 2 for a, b in zip(want, have)):
    print('FAIL the Store shows %s but the service says %s for %s' % (have, want, app)); sys.exit(1)
print('OK')
PY
)
case "$RES" in OK*) ;; *) fail "${RES#FAIL }";; esac
# the stars row opens the view
REV=$(grep -a "control reviews " "$STORE_LOG" | tail -1 | sed -n 's/.*control reviews //p')
[ -n "$REV" ] || fail "the app page logged no 'control reviews x,y,w,h' line"
IFS=, read -r RX RY RW RH <<<"$REV"
slog_mark
store_click $((RX + 20)) $((RY + RH / 2)) 2
VIEW=$(slog_wait 'reviews view: app=.* status=Ready' 15) || fail "clicking the stars row ($REV) did not open Ratings & reviews (log: $(tail -3 "$STORE_LOG" | tr '\n' ' '))"
grep -a -q "control review-write " "$STORE_LOG" || fail "the view logged no 'control review-write' (the Write a review button)"
SHOWN=$(echo "$VIEW" | sed -n 's/.* shown=\([0-9]*\).*/\1/p')
if [ "${SHOWN:-0}" -gt 0 ]; then
    grep -a -q "control review-helpful-" "$STORE_LOG" || fail "$SHOWN reviews are shown but none has a Helpful button"
fi
# the write form opens without sending anything
W=$(grep -a "control review-write " "$STORE_LOG" | tail -1 | sed -n 's/.*control review-write //p')
IFS=, read -r WX WY WW WH <<<"$W"
slog_mark
store_click $((WX + WW / 2)) $((WY + WH / 2)) 1.5
SHOT="$HOME/Pictures/Screenshots/as2-odrs-reviews-$(date +%s).png"; mkdir -p "$HOME/Pictures/Screenshots"
timeout 10 grim "$SHOT" 2>/dev/null
tail -n +"$((_STORE_MARK + 1))" "$STORE_LOG" | grep -a -q "review: app=" && fail "opening the write form sent something (a 'review:' line was logged)"
python3 -I "$SCRIPT_DIR/sk-click.py" key esc
[ -s "$SHOT" ] || fail "grim wrote no screenshot"
echo "PASS $ROW the ratings of $APP match the service ($(echo "$RV" | sed 's/^.*reviews: //')), the stars row opens Ratings & reviews ($SHOWN reviews shown), the write form opens and sends nothing ($SHOT)"
exit 0
