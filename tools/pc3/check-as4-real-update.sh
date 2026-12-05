#!/usr/bin/env bash
# AS4 (real update, end to end): publish a newer version of a tiny test package to a TEMPORARY local apt source, then check that the
# Updates tab lists it, that "Update all" installs it through PackageKit with progress events, and that the temporary source (the apt
# list file, the repository, the package, its cached lists) is gone afterwards. Needs `sudo -n` (the same as the other the test machine checks) and
# dpkg-dev; it never edits the test machine's sudoers. The repository is built by make-test-update-repo.sh (versions 1.0 and 2.0).
# Output: exactly 'PASS as4-real-update <summary>' or 'FAIL as4-real-update <reason>'.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/store-lib.sh"
ROW="as4-real-update"
PKG=sankasi-test-update
REPO=/tmp/sankasi-test-repo
LIST=/etc/apt/sources.list.d/sankasi-test-update.list
cleanup_source() {
    sudo -n apt-get remove -y --purge "$PKG" >/dev/null 2>&1
    sudo -n rm -f "$LIST"; rm -rf "$REPO"
    sudo -n sh -c 'rm -f /var/lib/apt/lists/*sankasi-test-repo*' 2>/dev/null
    true
}
cleanup() { store_cleanup; cleanup_source; }
fail() { echo "FAIL $ROW $*"; cleanup; trap - EXIT; exit 0; }
trap cleanup EXIT
sudo -n true 2>/dev/null || fail "sudo -n is not available for this user"
command -v dpkg-scanpackages >/dev/null || fail "dpkg-dev (dpkg-scanpackages) is not installed"
sudo -n dpkg -s "$PKG" >/dev/null 2>&1 && cleanup_source
bash "$SCRIPT_DIR/make-test-update-repo.sh" >/dev/null || fail "could not build the test repository"
echo "deb [trusted=yes] file:$REPO ./" | sudo -n tee "$LIST" >/dev/null || fail "could not add the temporary apt source"
sudo -n dpkg -i "$REPO/${PKG}_1.0_all.deb" >/dev/null 2>&1 || fail "could not install $PKG 1.0"
sudo -n apt-get update -o Dir::Etc::sourcelist="$LIST" -o Dir::Etc::sourceparts=- -o APT::Get::List-Cleanup=0 >/dev/null 2>&1 || fail "apt-get update of the temporary source failed"
apt list --upgradable 2>/dev/null | grep -q "^$PKG/" || fail "$PKG 2.0 is not upgradable after publishing it"
store_start || fail "$STORE_ERR"
slog_mark
store_click 100 $((52 + 2 * 28 + 10))     # the Updates item of the sidebar
LINE=$(slog_wait '^.*updates: total=' 20) || fail "the Updates tab logged no 'updates: total=' line"
case "$LINE" in *"$PKG=2.0"*) ;; *) fail "the Updates tab does not list $PKG=2.0 (line: ${LINE:0:300})";; esac
CTL=$(slog_wait 'control update-all ' 15) || fail "the Updates page shows no Update all control"
R=$(printf '%s' "$CTL" | sed -n 's/.*control update-all \([0-9-]*\),\([0-9-]*\),\([0-9-]*\),\([0-9-]*\).*/\1 \2 \3 \4/p')
read -r RX RY RW RH <<< "$R"
[ -n "$RX" ] || fail "could not read the Update all rect from: $CTL"
slog_mark
store_click $((RX + RW / 2)) $((RY + RH / 2)) 0.5
SHOT="$HOME/Pictures/Screenshots/as4-real-update-$(date +%s).png"; mkdir -p "$HOME/Pictures/Screenshots"
timeout 10 grim "$SHOT" 2>/dev/null
DONE=$(slog_wait 'tx done UpdateAll' 240) || fail "no 'tx done UpdateAll' within 4 minutes (a polkit prompt may be waiting; log: $(tail -4 "$STORE_LOG" | tr '\n' ' '))"
case "$DONE" in *"Ok"*) ;; *) fail "the update ended with: ${DONE: -200}";; esac
PROG=$(tail -n +"$((_STORE_MARK + 1))" "$STORE_LOG" | grep -a -c "tx progress UpdateAll")
[ "$PROG" -ge 1 ] || fail "Update all logged no progress events"
V=$(dpkg-query -W -f='${Version}' "$PKG" 2>/dev/null)
[ "$V" = "2.0" ] || fail "after Update all $PKG is at '${V:-none}', not 2.0"
store_cleanup
cleanup_source
[ ! -e "$LIST" ] && [ ! -e "$REPO" ] || fail "the temporary source is still there"
dpkg -s "$PKG" >/dev/null 2>&1 && fail "$PKG is still installed after cleanup"
ls /var/lib/apt/lists/ 2>/dev/null | grep -q sankasi-test-repo && fail "the temporary source's cached lists remain"
trap - EXIT
echo "PASS $ROW $PKG 1.0 -> 2.0 listed in the Updates tab, Update all installed it through PackageKit ($PROG progress events), the temporary source, repository, package and lists were removed ($SHOT)"
exit 0
