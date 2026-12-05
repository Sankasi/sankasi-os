#!/bin/sh
# QEMU fixture only: the host masks serial-getty on this one boot so it cannot
# vhangup the collector's tty. No real machine or production unit is changed.
export SYSTEMD_PAGER=cat SYSTEMD_COLORS=0 TERM=dumb
log=/home/bl108/.local/state/sankasi/session.log
n=0
while ! grep 'SC4 first_frame_boottime_ms=' "$log" >/dev/null 2>&1; do
    n=$((n + 1))
    [ "$n" -lt 300 ] || break
    sleep 0.1
done
printf '\nBL108_LOGIN_MS='
cat /home/bl108/bl108-login-ms
grep 'SC4 ' "$log"
echo BL108_ANALYZE_BEGIN
systemd-analyze --no-pager time
systemd-analyze --no-pager blame
systemd-analyze --no-pager critical-chain graphical.target
echo BL108_ANALYZE_END
echo BL108_BL66_BEGIN
# Run the existing BL66 measurement unchanged, inside this disposable VM only.
HOME=/home/bl108 bash /usr/local/bin/bl108-check-bl66
cat /home/bl108/Pictures/Screenshots/bl66_boot_to_desktop_*.txt
echo BL108_BL66_END
for unit in systemd-binfmt.service NetworkManager.service dbus.service systemd-logind.service greetd.service; do
    printf 'BL108_UNIT %s ' "$unit"
    systemctl show "$unit" -p LoadState -p ActiveState --value | tr '\n' ' '
    echo
done
echo BL108_REPORT_COMPLETE
exec sleep infinity
