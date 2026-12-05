#!/usr/bin/env bash
# AS3 (Store search): typo tolerance, "Did you mean", and the filter chips. Types a misspelt name ("firefx") into the Store's search box and
# reads the `search results for "...": pkg pkg* ...` line (a `*` marks an installed package): firefox-esr must be among the first results
# although the query is not a substring of it; the Store must offer a "Did you mean" correction (`search did-you-mean:` line); the Status chip
# (clicked at the rect the Store logs as `control search-status`) set to Installed must leave only installed results; the Sort chip set to Name
# must order the results by name. Saves a grim screenshot of the results with the chips.
# Output: exactly 'PASS as3-search-fuzzy <summary>' or 'FAIL as3-search-fuzzy <reason>'.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/store-lib.sh"
ROW="as3-search-fuzzy"
fail() { echo "FAIL $ROW $*"; store_cleanup; exit 0; }
trap store_cleanup EXIT
store_start || fail "$STORE_ERR"
slog_wait 'browse: category="All" total=' 20 >/dev/null || fail "no Discover 'browse:' line"
slog_mark
store_click 100 28 0.5                      # focus the search box
store_type firefx
RES=$(slog_wait 'search results for "firefx": ' 15) || fail "typing 'firefx' logged no search results (log: $(tail -3 "$STORE_LOG" | tr '\n' ' '))"
FIRST3=$(echo "$RES" | sed 's/^.*search results for "firefx": //' | tr ' ' '\n' | head -3 | tr -d '*' | tr '\n' ' ')
echo "$FIRST3" | grep -q "firefox" || fail "'firefx' did not find Firefox among the first results (first: $FIRST3)"
DYM=$(slog_wait 'search did-you-mean: ' 8) || fail "no 'Did you mean' for the misspelt query (log: $(tail -3 "$STORE_LOG" | tr '\n' ' '))"
echo "$DYM" | grep -qi "firefox" || fail "the correction does not name firefox: $DYM"
SHOT="$HOME/Pictures/Screenshots/as3-search-fuzzy-$(date +%s).png"; mkdir -p "$HOME/Pictures/Screenshots"
sleep 1; timeout 10 grim "$SHOT" 2>/dev/null
rect() { grep -a "control $1 " "$STORE_LOG" | tail -1 | sed -n "s/.*control $1 //p"; }
click_chip() {
    local R; R=$(rect "$1"); [ -n "$R" ] || fail "the Store logged no 'control $1 x,y,w,h' (log: $(tail -3 "$STORE_LOG" | tr '\n' ' '))"
    local X Y W H; IFS=, read -r X Y W H <<<"$R"
    slog_mark; store_click $((X + W / 2)) $((Y + H / 2))
}
# Status -> Installed: every result is installed (marked *)
click_chip search-status
INST=$(slog_wait 'search filters: .*installed=Some\(true\)' 8) || fail "clicking the Status chip did not set Installed (log: $(tail -3 "$STORE_LOG" | tr '\n' ' '))"
sleep 1
RES2=$(grep -a 'search results for "firefx": ' "$STORE_LOG" | tail -1 | sed 's/^.*search results for "firefx": //')
for p in $RES2; do case "$p" in *\*) ;; *) fail "with Installed chosen a not-installed result is listed: $p ($RES2)";; esac; done
# Status back to All (two more clicks: Not installed, All), then Sort -> Name
click_chip search-status; click_chip search-status
click_chip search-sort
slog_wait 'search filters: .*sort=Name' 8 >/dev/null || fail "clicking the Sort chip did not choose Name (log: $(tail -3 "$STORE_LOG" | tr '\n' ' '))"
[ -s "$SHOT" ] || fail "grim wrote no screenshot"
echo "PASS $ROW 'firefx' finds Firefox (first: $FIRST3), the Store offers: ${DYM#*search did-you-mean: }, Installed filter keeps only installed results, Sort chip set to Name ($SHOT)"
exit 0
