# Helpers for the opt-in debug logs of sankasi-terminal (apps/terminal/src/debug.rs) and the top bar
# (shell/top-bar-native/src/debug.rs). Source with: test -f "$SCRIPT_DIR/app-debug.sh" && . "$SCRIPT_DIR/app-debug.sh"
#
#   app_debug_on terminal|topbar ...   enable (env for programs started from here + flag file for ones already
#                                      running, e.g. the bar) from an empty log
#   app_debug_off                      remove the flag files
#   app_debug_dump                     print the last 40 lines of each enabled log to stderr
#   app_debug_dump_on_fail             make every later `echo FAIL ...` also dump the logs
APP_DEBUG_NAMES=""

app_debug_on() {
    local n
    for n in "$@"; do
        local log="$HOME/.local/state/sankasi/${n}-debug.log" flag="$HOME/.config/sankasi/${n}-debug"
        mkdir -p "$(dirname "$log")" "$(dirname "$flag")"
        : > "$log"
        : > "$flag"
        case "$n" in
            terminal) export SANKASI_TERMINAL_DEBUG=1 ;;
            topbar) export SANKASI_TOPBAR_DEBUG=1 ;;
        esac
        APP_DEBUG_NAMES="$APP_DEBUG_NAMES $n"
    done
}

app_debug_off() {
    local n
    for n in $APP_DEBUG_NAMES; do
        rm -f "$HOME/.config/sankasi/${n}-debug" 2>/dev/null || true
    done
}

app_debug_dump() {
    local n
    # a check can name the compositor log lines that matter to it (session.log): APP_DEBUG_COMPOSITOR_RE
    if [ -n "${APP_DEBUG_COMPOSITOR_RE:-}" ]; then
        {
            echo "--- compositor session.log lines matching /${APP_DEBUG_COMPOSITOR_RE}/ (last 20) ---"
            grep -a -E "$APP_DEBUG_COMPOSITOR_RE" "$HOME/.local/state/sankasi/session.log" 2>/dev/null | tail -n 20 || echo "(no session.log)"
            echo "--- end of compositor lines ---"
        } >&2
    fi
    # the compositor's own side of a pointer click: which surface the point resolved to and the button it sent
    case " $APP_DEBUG_NAMES " in
        *" topbar "*)
            {
                echo "--- compositor: last pointer routing lines (session.log) ---"
                grep -a -E "pointer button to layer surface|pointer_surface_at result|pointer button to client" "$HOME/.local/state/sankasi/session.log" 2>/dev/null | tail -n 20 || echo "(no session.log)"
                echo "--- end of compositor pointer lines ---"
            } >&2
            ;;
    esac
    for n in $APP_DEBUG_NAMES; do
        {
            echo "--- last 40 lines of $HOME/.local/state/sankasi/${n}-debug.log ---"
            tail -n 40 "$HOME/.local/state/sankasi/${n}-debug.log" 2>/dev/null || echo "(no log)"
            echo "--- end of ${n} debug log ---"
        } >&2
    done
}

# Override echo so the check's own `echo "FAIL <row> <reason>"` also prints the logs (to stderr; stdout unchanged).
app_debug_dump_on_fail() {
    echo() {
        builtin echo "$@"
        case "${1:-}" in
            FAIL*) app_debug_dump ;;
        esac
    }
}
