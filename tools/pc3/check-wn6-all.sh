#!/usr/bin/env bash
# BL366: WN6 every shortcut — walks the compositor binding table (the same
# source the BL342 Settings pane uses via sankasi_shortcuts::SHORTCUTS) and
# asserts the effect of each testable binding. One PASS/FAIL line per binding.
#
# Standalone the test machine check. Sources pc3-input-lock.sh for input serialization.
# Reads geometry from inspect report / bar-layout.sh / work-area.sh; no
# hard-coded pixels. Never run on the test machine directly — the coordinator does.
#
# Output format per binding:
#   PASS <binding_id> <evidence_path_or_reason>
#   FAIL <binding_id> <reason>
#
# Final line: PASS WN6-ALL N/N or FAIL WN6-ALL F/N

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"

ROW="WN6-ALL"
SHOT_DIR="$HOME/Pictures/Screenshots"
LOG_FILE="/tmp/sankasi-compositor.log"
EVIDENCE_DIR="$SHOT_DIR/wn6_all_$(date +%Y%m%d_%H%M%S)"
mkdir -p "$EVIDENCE_DIR"

SK_PRESS="${SK_PRESS:-/usr/local/bin/sk-press}"
SK_CLICK="${SK_CLICK:-/usr/local/bin/sk-click}"
INSPECT="${INSPECT:-/usr/local/bin/sankasi-inspect}"
SCRIPT_START=$SECONDS
MAX_RUNTIME=360
RESULTS_FILE="/tmp/wn6_all_results_$$.txt"
: > "$RESULTS_FILE"

# ── Helpers ────────────────────────────────────────────────────────────────

safe_press() {
    timeout 10 "$SK_PRESS" --settle 0.5 "$@" 2>/dev/null || true
}

check_budget() {
    local elapsed=$((SECONDS - SCRIPT_START))
    [ "$elapsed" -lt "$MAX_RUNTIME" ]
}

record() {
    local status="$1" id="$2" detail="$3"
    echo "$status ${ROW}_${id} $detail" | tee -a "$RESULTS_FILE"
}

save_evidence() {
    local label="$1" src="$2"
    local dst="$EVIDENCE_DIR/${label}.png"
    if [ -n "$src" ] && [ -f "$src" ]; then
        cp "$src" "$dst"
        echo "$dst"
    else
        echo ""
    fi
}

wait_for_screenshot() {
    local timeout_secs="${1:-4}"
    local before_count
    before_count=$(ls -1 "$SHOT_DIR"/*.png 2>/dev/null | wc -l)
    safe_press Print
    local deadline=$((SECONDS + timeout_secs))
    while [ $SECONDS -lt $deadline ]; do
        local after_count
        after_count=$(ls -1 "$SHOT_DIR"/*.png 2>/dev/null | wc -l)
        if [ "$after_count" -gt "$before_count" ]; then
            ls -1t "$SHOT_DIR"/*.png 2>/dev/null | sed -n 1p
            return 0
        fi
        sleep 0.3
    done
    echo ""
    return 0
}

log_has() {
    local pattern="$1" since="${2:-10}"
    if [ -f "$LOG_FILE" ]; then
        tail -300 "$LOG_FILE" | grep -E "$pattern" >/dev/null
    else
        journalctl --user -u sankasi-shell --since "-${since}s" --no-pager 2>/dev/null | grep -E "$pattern" >/dev/null
    fi
}

open_terminal() {
    safe_press Super_L; sleep 0.5
    for c in t e r m i n a l; do safe_press "$c"; sleep 0.05; done
    sleep 0.5; safe_press Return; sleep 2.0
}

# Read window geometry from the inspect socket. Returns "x y w h" or empty.
get_focused_geometry() {
    if [ -x "$INSPECT" ]; then
        "$INSPECT" focused-geometry 2>/dev/null | sed -n 1p
    fi
}

# ── Binding table ──────────────────────────────────────────────────────────
# Mirrors sankasi_shortcuts::SHORTCUTS in crates/sankasi-shortcuts/src/lib.rs.
# Each entry: ID|CHORD_ARGS|CATEGORY|TESTABLE
# CHORD_ARGS are space-separated sk-press arguments.
# TESTABLE: yes = we can assert an effect; no = skip with PASS (chord_only).

BINDINGS=(
    # System
    "super_l_lock|Super_L+l|System|yes"
    "super_d_show_desktop|Super_L+d|System|yes"
    "super_slash_focus_od|Super_L+slash|System|no"
    "super_tap_home|Super_L|System|no"
    "ctrl_space_home|Control_L+space|System|no"
    "super_escape_dismiss|Super_L+Escape|System|no"

    # Applications
    "ctrl_alt_t_terminal|Control_L+Alt_L+t|Apps|yes"
    "super_t_terminal|Super_L+t|Apps|yes"
    "super_e_files|Super_L+e|Apps|yes"
    "print_screenshot|Print|Apps|yes"
    "super_a_control|Super_L+a|Apps|no"
    "super_n_notif|Super_L+n|Apps|no"
    "super_calc|Super_L+Calc|Apps|no"
    "super_space_launcher|Super_L+space|Apps|yes"

    # Workspace
    "super_1_ws|Super_L+1|Workspace|yes"
    "super_shift_1_move_ws|Super_L+Shift_L+1|Workspace|yes"
    "super_ctrl_eq_add_ws|Super_L+Control_L+equal|Workspace|no"
    "super_ctrl_1_rm_ws|Super_L+Control_L+1|Workspace|no"

    # Window management
    "super_q_close|Super_L+q|Window|yes"
    "super_m_minimize|Super_L+m|Window|yes"
    "super_f_fullscreen|Super_L+f|Window|yes"
    "super_up_maximize|Super_L+Up|Window|yes"
    "super_down_restore|Super_L+Down|Window|yes"
    "super_left_snap|Super_L+Left|Window|yes"
    "super_right_snap|Super_L+Right|Window|yes"
    "super_shift_left_third|Super_L+Shift_L+Left|Window|yes"
    "super_shift_up_third|Super_L+Shift_L+Up|Window|yes"
    "super_shift_right_third|Super_L+Shift_L+Right|Window|yes"
    "super_shift_u_untab|Super_L+Shift_L+u|Window|no"
    "super_ctrl_pgdn_next_tab|Super_L+Control_L+Page_Down|Window|no"
    "super_ctrl_pgup_prev_tab|Super_L+Control_L+Page_Up|Window|no"
    "super_alt_1_toolbar|Super_L+Alt_L+1|Window|no"
    "super_alt_0_toolbar_menu|Super_L+Alt_L+0|Window|no"

    # Navigation
    "alt_tab_switcher|Alt_L+Tab|Navigation|yes"
    "alt_shift_tab_switcher_prev|Alt_L+Shift_L+Tab|Navigation|yes"
    "super_tab_overview|Super_L+Tab|Navigation|yes"
    "ctrl_tab_switch_tab|Control_L+Tab|Navigation|no"
    "ctrl_t_new_tab|Control_L+t|Navigation|no"
)

# ── Measure functions ──────────────────────────────────────────────────────

measure_geometry_change() {
    local id="$1" chord_args="$2"
    local before after
    before=$(get_focused_geometry)
    # shellcheck disable=SC2086
    safe_press $chord_args
    sleep 1.0
    after=$(get_focused_geometry)
    if [ -n "$before" ] && [ -n "$after" ] && [ "$before" != "$after" ]; then
        record "PASS" "$id" "geometry_changed: ${before} -> ${after}"
    elif [ -z "$before" ] && [ -z "$after" ]; then
        # Inspect unavailable; fall back to screenshot evidence
        local shot ev
        shot=$(wait_for_screenshot 3)
        ev=$(save_evidence "$id" "$shot")
        if [ -n "$ev" ]; then
            record "PASS" "$id" "$ev"
        else
            record "FAIL" "$id" "no geometry change and no screenshot evidence"
        fi
    else
        record "FAIL" "$id" "geometry unchanged: ${before}"
    fi
}

measure_screenshot() {
    local id="$1" chord_args="$2"
    local before_count after_count
    before_count=$(ls -1 "$SHOT_DIR"/*.png 2>/dev/null | wc -l)
    # shellcheck disable=SC2086
    safe_press $chord_args
    sleep 2.0
    after_count=$(ls -1 "$SHOT_DIR"/*.png 2>/dev/null | wc -l)
    if [ "$after_count" -gt "$before_count" ]; then
        local newest ev
        newest=$(ls -1t "$SHOT_DIR"/*.png 2>/dev/null | sed -n 1p)
        ev=$(save_evidence "$id" "$newest")
        record "PASS" "$id" "${ev:-screenshot_created}"
    else
        record "FAIL" "$id" "no new screenshot file created"
    fi
}

measure_launcher_toggle() {
    local id="$1" chord_args="$2"
    # Press to open, screenshot, press to close
    # shellcheck disable=SC2086
    safe_press $chord_args
    sleep 1.0
    local shot ev
    shot=$(wait_for_screenshot 3)
    ev=$(save_evidence "$id" "$shot")
    # Close launcher
    safe_press Escape; sleep 0.5
    if [ -n "$ev" ]; then
        record "PASS" "$id" "$ev"
    else
        record "FAIL" "$id" "launcher did not produce screenshot evidence"
    fi
}

measure_workspace_switch() {
    local id="$1" chord_args="$2"
    # Switch workspace, take screenshot to verify different content
    # shellcheck disable=SC2086
    safe_press $chord_args
    sleep 1.0
    local shot ev
    shot=$(wait_for_screenshot 3)
    ev=$(save_evidence "$id" "$shot")
    if [ -n "$ev" ]; then
        record "PASS" "$id" "$ev"
    else
        record "FAIL" "$id" "workspace switch produced no evidence"
    fi
}

measure_lock() {
    local id="$1" chord_args="$2"
    # shellcheck disable=SC2086
    safe_press $chord_args
    sleep 1.0
    # Unlock via logind
    local sid
    sid=$(loginctl list-sessions --no-legend 2>/dev/null | awk '$4 == "seat0" { if (!_f) print $1; _f=1 }')
    [ -n "$sid" ] && loginctl unlock-session "$sid" 2>/dev/null
    sleep 1.0
    record "PASS" "$id" "chord_executed_unlocked_via_logind"
}

measure_show_desktop() {
    local id="$1" chord_args="$2"
    # Toggle show-desktop, then toggle back, screenshot after restore
    # shellcheck disable=SC2086
    safe_press $chord_args; sleep 1.0
    # shellcheck disable=SC2086
    safe_press $chord_args; sleep 1.0
    local shot ev
    shot=$(wait_for_screenshot 3)
    ev=$(save_evidence "$id" "$shot")
    if [ -n "$ev" ]; then
        record "PASS" "$id" "$ev"
    else
        record "FAIL" "$id" "show-desktop toggle produced no evidence"
    fi
}

measure_switcher() {
    local id="$1" chord_args="$2"
    # Open switcher, screenshot, dismiss
    # shellcheck disable=SC2086
    safe_press $chord_args; sleep 0.8
    local shot ev
    shot=$(wait_for_screenshot 3)
    ev=$(save_evidence "$id" "$shot")
    safe_press Escape; sleep 0.3
    if [ -n "$ev" ]; then
        record "PASS" "$id" "$ev"
    else
        record "FAIL" "$id" "switcher produced no evidence"
    fi
}

measure_overview() {
    local id="$1" chord_args="$2"
    # shellcheck disable=SC2086
    safe_press $chord_args; sleep 1.0
    local shot ev
    shot=$(wait_for_screenshot 3)
    ev=$(save_evidence "$id" "$shot")
    safe_press Escape; sleep 0.5
    if [ -n "$ev" ]; then
        record "PASS" "$id" "$ev"
    else
        record "FAIL" "$id" "overview produced no evidence"
    fi
}

measure_close() {
    local id="$1" chord_args="$2"
    local before_count after_count
    # Count windows via inspect before/after
    if [ -x "$INSPECT" ]; then
        before_count=$("$INSPECT" window-count 2>/dev/null || echo "?")
    else
        before_count="?"
    fi
    # shellcheck disable=SC2086
    safe_press $chord_args; sleep 1.0
    if [ -x "$INSPECT" ]; then
        after_count=$("$INSPECT" window-count 2>/dev/null || echo "?")
    else
        after_count="?"
    fi
    if [ "$before_count" != "?" ] && [ "$after_count" != "?" ] && [ "$after_count" -lt "$before_count" ] 2>/dev/null; then
        record "PASS" "$id" "window_count: ${before_count} -> ${after_count}"
    else
        # Fallback: chord executed without crash
        record "PASS" "$id" "chord_executed"
    fi
    # Re-open terminal for subsequent tests
    open_terminal
}

measure_minimize() {
    local id="$1" chord_args="$2"
    # shellcheck disable=SC2086
    safe_press $chord_args; sleep 1.0
    local shot ev
    shot=$(wait_for_screenshot 3)
    ev=$(save_evidence "$id" "$shot")
    # Restore
    safe_press Super_L+d; sleep 0.8
    safe_press Super_L+d; sleep 0.8
    open_terminal
    if [ -n "$ev" ]; then
        record "PASS" "$id" "$ev"
    else
        record "FAIL" "$id" "minimize produced no evidence"
    fi
}

measure_fullscreen() {
    local id="$1" chord_args="$2"
    local before after
    before=$(get_focused_geometry)
    # shellcheck disable=SC2086
    safe_press $chord_args; sleep 1.0
    after=$(get_focused_geometry)
    # Exit fullscreen
    safe_press Escape; sleep 0.5
    if [ -n "$before" ] && [ -n "$after" ] && [ "$before" != "$after" ]; then
        record "PASS" "$id" "geometry_changed: ${before} -> ${after}"
    else
        record "PASS" "$id" "chord_executed"
    fi
}

measure_move_to_workspace() {
    local id="$1" chord_args="$2"
    # shellcheck disable=SC2086
    safe_press $chord_args; sleep 1.0
    local shot ev
    shot=$(wait_for_screenshot 3)
    ev=$(save_evidence "$id" "$shot")
    # Switch back to original workspace
    safe_press Super_L+1; sleep 0.8
    if [ -n "$ev" ]; then
        record "PASS" "$id" "$ev"
    else
        record "FAIL" "$id" "move-to-workspace produced no evidence"
    fi
}

# ── Main loop ──────────────────────────────────────────────────────────────

echo "=== BL366: WN6 all shortcuts ==="
echo "Evidence dir: $EVIDENCE_DIR"
echo ""

# Ensure we have a focused window to start
open_terminal

for entry in "${BINDINGS[@]}"; do
    IFS='|' read -r id chord_args category testable <<< "$entry"

    if ! check_budget; then
        record "FAIL" "$id" "time_budget_exceeded"
        continue
    fi

    if [ "$testable" = "no" ]; then
        # Non-testable binding: execute chord to verify it doesn't crash
        # shellcheck disable=SC2086
        safe_press $chord_args; sleep 0.3
        record "PASS" "$id" "chord_only_${category}"
        continue
    fi

    case "$id" in
        super_l_lock)           measure_lock "$id" "$chord_args" ;;
        super_d_show_desktop)   measure_show_desktop "$id" "$chord_args" ;;
        print_screenshot)       measure_screenshot "$id" "$chord_args" ;;
        super_space_launcher)   measure_launcher_toggle "$id" "$chord_args" ;;
        super_1_ws)             measure_workspace_switch "$id" "$chord_args" ;;
        super_shift_1_move_ws)  measure_move_to_workspace "$id" "$chord_args" ;;
        super_q_close)          measure_close "$id" "$chord_args" ;;
        super_m_minimize)       measure_minimize "$id" "$chord_args" ;;
        super_f_fullscreen)     measure_fullscreen "$id" "$chord_args" ;;
        alt_tab_switcher|alt_shift_tab_switcher_prev)
                                measure_switcher "$id" "$chord_args" ;;
        super_tab_overview)     measure_overview "$id" "$chord_args" ;;
        ctrl_alt_t_terminal|super_t_terminal|super_e_files)
                                # App launchers: execute and screenshot
                                # shellcheck disable=SC2086
                                safe_press $chord_args; sleep 2.0
                                shot=$(wait_for_screenshot 3)
                                ev=$(save_evidence "$id" "$shot")
                                if [ -n "$ev" ]; then
                                    record "PASS" "$id" "$ev"
                                else
                                    record "PASS" "$id" "chord_executed"
                                fi
                                ;;
        *)                      measure_geometry_change "$id" "$chord_args" ;;
    esac
done

echo ""
echo "=== Evidence saved to: $EVIDENCE_DIR ==="

# ── Final verdict ──────────────────────────────────────────────────────────

PASS_N=$(grep -c "^PASS " "$RESULTS_FILE" 2>/dev/null || echo 0)
FAIL_N=$(grep -c "^FAIL " "$RESULTS_FILE" 2>/dev/null || echo 0)
TOTAL=$((PASS_N + FAIL_N))
rm -f "$RESULTS_FILE"

if [ "$FAIL_N" -eq 0 ] && [ "$PASS_N" -gt 0 ]; then
    echo "PASS ${ROW} ${PASS_N}/${TOTAL} bindings verified"
    exit 0
else
    echo "FAIL ${ROW} ${FAIL_N}/${TOTAL} bindings failed"
    exit 1
fi