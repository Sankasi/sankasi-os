#!/bin/sh
# initramfs init-premount hook of the splash test (tools/vm/check-frosted-prism.sh): sends the text of sankasi.splash_msg=<text> (an
# underscore is a space) to Plymouth as a status message, so a headless render can check the status line's truncation.
PREREQ="plymouth"
prereqs() { echo "$PREREQ"; }
case "$1" in
    prereqs) prereqs; exit 0 ;;
esac
msg=$(sed -n 's/.*sankasi\.splash_msg=\([^ ]*\).*/\1/p' /proc/cmdline | tr '_' ' ')
[ -n "$msg" ] || exit 0
( sleep 2; plymouth message --text="$msg" ) >/dev/null 2>&1 &
exit 0
