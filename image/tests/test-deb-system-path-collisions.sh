#!/usr/bin/env bash
# BL10109: Sankasi packages must not overwrite files owned by Debian packages.
# Usage: test-deb-system-path-collisions.sh sankasi-*.deb
set -u
fail=0
for deb in "$@"; do
    [ -f "$deb" ] || continue
    pkg=$(dpkg-deb -f "$deb" Package)
    while IFS= read -r path; do
        case "$path" in
            etc/*|usr/*) ;;
            *) continue ;;
        esac
        [ -d "/$path" ] && continue
        owners=$(dpkg-query -S "/$path" 2>/dev/null | cut -d: -f1 | sort -u || true)
        for owner in $owners; do
            case "$owner" in sankasi-*|"$pkg") ;; *)
                echo "FAIL: $pkg ships /$path owned by $owner" >&2; fail=1 ;;
            esac
        done
    done < <(dpkg-deb -c "$deb" | awk '$1 !~ /^d/ {print $6}')
done
[ "$fail" -eq 0 ] && echo "PASS: no Sankasi package path collides with installed Debian ownership"
exit "$fail"
