#!/usr/bin/env bash
# Builds a tiny local apt repository with a test package `sankasi-test-update` in two versions (1.0 and 2.0) so the Store's Updates tab has a
# known update to list (a Sankasi OS group entry with a size). Run on the test machine:
#   make-test-update-repo.sh            build the repository under /tmp/sankasi-test-repo and print what to do
#   make-test-update-repo.sh --install  also (needs sudo): add it as an apt source, install 1.0, apt update  -> 2.0 is "upgradable"
#   make-test-update-repo.sh --remove   (needs sudo) remove the package, the source and the repository
set -euo pipefail
REPO=/tmp/sankasi-test-repo
LIST=/etc/apt/sources.list.d/sankasi-test-update.list
build() {
    rm -rf "$REPO"; mkdir -p "$REPO"
    for v in 1.0 2.0; do
        d=$(mktemp -d)
        mkdir -p "$d/DEBIAN" "$d/usr/share/sankasi-test-update"
        head -c 40000 /dev/urandom | base64 > "$d/usr/share/sankasi-test-update/data-$v"
        cat > "$d/DEBIAN/control" <<CTL
Package: sankasi-test-update
Version: $v
Architecture: all
Maintainer: Sankasi OS test <test@example.org>
Description: Test package for the Store's Updates tab
 Version $v of a package that exists only to be upgraded in tests.
CTL
        dpkg-deb --build --root-owner-group "$d" "$REPO/sankasi-test-update_${v}_all.deb" >/dev/null
        rm -rf "$d"
    done
    (cd "$REPO" && dpkg-scanpackages . /dev/null > Packages 2>/dev/null && gzip -kf Packages)
}
case "${1:-}" in
    --install)
        command -v dpkg-scanpackages >/dev/null || { echo "FAIL: dpkg-dev (dpkg-scanpackages) is not installed"; exit 1; }
        build
        echo "deb [trusted=yes] file:$REPO ./" | sudo tee "$LIST" >/dev/null
        sudo dpkg -i "$REPO/sankasi-test-update_1.0_all.deb" >/dev/null
        sudo apt-get update -o Dir::Etc::sourcelist="$LIST" -o Dir::Etc::sourceparts=- -o APT::Get::List-Cleanup=0 >/dev/null
        apt list --upgradable 2>/dev/null | grep sankasi-test-update || { echo "FAIL: 2.0 is not upgradable"; exit 1; }
        echo "OK: sankasi-test-update 1.0 is installed and 2.0 is upgradable"
        ;;
    --remove)
        sudo apt-get remove -y sankasi-test-update >/dev/null || true
        sudo rm -f "$LIST"; rm -rf "$REPO"
        echo "removed"
        ;;
    *)
        command -v dpkg-scanpackages >/dev/null || { echo "dpkg-dev (dpkg-scanpackages) is not installed"; exit 1; }
        build; echo "built $REPO (run with --install to use it)"
        ;;
esac
