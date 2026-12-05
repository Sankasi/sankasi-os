# Helpers for the opt-in sankasi-files debug log (apps/files/src/debug.rs).
# Source with: test -f "$SCRIPT_DIR/files-debug.sh" && . "$SCRIPT_DIR/files-debug.sh"
FILES_DEBUG_LOG="$HOME/.local/state/sankasi/files-debug.log"
FILES_DEBUG_FLAG="$HOME/.config/sankasi/files-debug"

# Enable logging for Files launched from here (env) and via the launcher
# (flag file), starting from an empty log.
files_debug_on() {
    export SANKASI_FILES_DEBUG=1
    mkdir -p "$(dirname "$FILES_DEBUG_LOG")" "$(dirname "$FILES_DEBUG_FLAG")"
    : > "$FILES_DEBUG_LOG"
    : > "$FILES_DEBUG_FLAG"
}

files_debug_off() {
    rm -f "$FILES_DEBUG_FLAG" 2>/dev/null || true
}

# Print the last 40 log lines to stderr (so the PASS/FAIL stdout line is unchanged).
files_debug_dump() {
    {
        echo "--- last 40 lines of $FILES_DEBUG_LOG ---"
        tail -n 40 "$FILES_DEBUG_LOG" 2>/dev/null || echo "(no log)"
        echo "--- end of Files debug log ---"
    } >&2
}
