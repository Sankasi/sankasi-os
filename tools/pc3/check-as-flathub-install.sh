#!/usr/bin/env bash
# AS (Flathub): a small Flathub app goes through the whole Store flow with real clicks: search -> open its page -> Install (flatpak
# user installation, no password; progress logged) -> Open (flatpak run: the app shows up in `flatpak ps`) -> Installed tab ->
# Remove + confirm -> gone from `flatpak list`. Every control is clicked at the rect the Store itself logs ("control ...").
# Facts come from flatpak, not from the Store: `flatpak list --user --app`, `flatpak ps`.
# Override the app with FLATHUB_APP=<id> FLATHUB_QUERY=<search word>. The first run downloads the runtime (several minutes).
# Coordinator runs this on the test machine one at a time (shared input lock).
# Outputs exactly: PASS AS-FLATHUB <summary> or FAIL AS-FLATHUB <reason>

set -uo pipefail
ROW="AS-FLATHUB"
APP="${FLATHUB_APP:-codes.nora.gDiceRoller}"
QUERY="${FLATHUB_QUERY:-dice}"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/store-lib.sh"
cleanup() { flatpak kill "$APP" 2>/dev/null; store_cleanup; }
trap cleanup EXIT
fail() { echo "FAIL $ROW $1"; [ -f "$STORE_LOG" ] && tail -5 "$STORE_LOG" | sed 's/^/  store.log: /' >&2; exit 1; }
installed() { flatpak list --user --app --columns=application 2>/dev/null | grep -qx "$APP"; }
click_rect() { local x y w h; IFS=, read -r x y w h <<<"$1"; store_click $(( x + w / 2 )) $(( y + h / 2 )) "${2:-1.5}"; }

[ -n "${WAYLAND_DISPLAY:-}" ] || fail "WAYLAND_DISPLAY not set"
command -v flatpak >/dev/null || fail "flatpak is not installed"
flatpak kill "$APP" 2>/dev/null
installed && { flatpak uninstall --user -y --noninteractive "$APP" >/dev/null 2>&1; installed && fail "$APP was installed and could not be removed first"; }

# ---- 1. the Flathub catalogue is in the Store
store_start || fail "$STORE_ERR"
CAT=$(slog_wait 'catalog: dep11=' 15) || fail "store.log has no 'catalog:' line"
FH=$(echo "$CAT" | sed -n 's/.*flathub=\([0-9]*\).*/\1/p')
[ "${FH:-0}" -gt 100 ] || fail "the Store loaded ${FH:-0} Flathub apps (the Flathub catalogue is empty or unreadable): $CAT"

# ---- 2. search and open the page
slog_mark
store_click 100 28 0.5
store_type "$QUERY"
SR=$(slog_wait "search results for \"$QUERY\":" 15) || fail "typing '$QUERY' produced no 'search results' line"
IDX=$(echo "$SR" | sed "s/^[^:]*search results for \"$QUERY\": //" | tr ' ' '\n' | tr -d '*' | grep -n -x -F "$APP" | head -1 | cut -d: -f1)
[ -n "$IDX" ] || fail "the search for '$QUERY' does not list $APP: $SR"
RECT=$(slog_wait "control result-$((IDX - 1)) " 10 | sed 's/.*control result-[0-9]* //') || fail "no 'control result-$((IDX - 1))' rect logged"
slog_mark
click_rect "$RECT"
slog_wait "app page: pkg=$APP " 10 >/dev/null || fail "clicking the result row did not open the page of $APP"

# ---- 3. Install
PB=$(slog_wait 'control page-button ' 10 | sed 's/.*control page-button //') || fail "the app page logged no 'control page-button' rect"
slog_mark
click_rect "$PB"
slog_wait "tx start Install $APP \(flatpak\)" 15 >/dev/null || fail "clicking Install did not start a Flathub transaction"
DONE=$(slog_wait "tx done Install $APP -> " 900) || fail "the install did not finish in 15 minutes"
echo "$DONE" | grep -q "Ok" || fail "the install failed: $DONE"
installed || fail "the Store said the install is done but flatpak does not list $APP"
PROG=$(tail -n +"$((_STORE_MARK + 1))" "$STORE_LOG" | grep -a -c "tx progress Install $APP ")
[ "$PROG" -ge 1 ] || fail "the install logged no progress events"

# ---- 4. Open (the button on the page now says Open)
sleep 2
slog_mark
click_rect "$PB"
slog_wait "launch flatpak run $APP" 10 >/dev/null || fail "clicking Open did not launch 'flatpak run $APP'"
RUN=""
for i in $(seq 1 40); do flatpak ps --columns=application 2>/dev/null | grep -qx "$APP" && { RUN=1; break; }; sleep 0.5; done
[ -n "$RUN" ] || fail "$APP did not start: it is not in 'flatpak ps' 20 s after Open"
SHOT="$HOME/Pictures/Screenshots/as-flathub-running-$(date +%s).png"; mkdir -p "$HOME/Pictures/Screenshots"
timeout 10 grim "$SHOT" 2>/dev/null
flatpak kill "$APP" 2>/dev/null; sleep 1

# ---- 5. Remove from the Installed tab
store_cleanup; sleep 1
slog_mark
SANKASI_STORE_INITIAL_TAB=installed store_start || fail "$STORE_ERR (Installed tab)"
RM=$(slog_wait "control installed-remove $APP " 15 | sed 's/.*control installed-remove [^ ]* //') || fail "the Installed tab lists no row for $APP"
slog_mark
click_rect "$RM"
CF=$(slog_wait 'control confirm-remove ' 10 | sed 's/.*control confirm-remove //') || fail "clicking Remove did not open the confirmation card"
slog_mark
click_rect "$CF"
slog_wait "tx start Remove $APP \(flatpak\)" 10 >/dev/null || fail "confirming did not start a Flathub removal"
DONE=$(slog_wait "tx done Remove $APP -> " 120) || fail "the removal did not finish in 2 minutes"
echo "$DONE" | grep -q "Ok" || fail "the removal failed: $DONE"
installed && fail "the Store said the removal is done but flatpak still lists $APP"
echo "PASS $ROW $APP searched ('$QUERY'), installed from Flathub through the Store ($PROG progress events), opened (in flatpak ps), removed and gone; Flathub catalogue $FH apps; screenshot $SHOT"
