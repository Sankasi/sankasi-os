# BL4408: a Debian 13 root file system for the greeter Wi-Fi acceptance check: real systemd, greetd, NetworkManager, polkit, and a
# simulated Wi-Fi (mac80211_hwsim) with hostapd as the access point.
FROM debian:13
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends systemd systemd-sysv dbus libpam-systemd libpam-modules greetd network-manager wpasupplicant polkitd hostapd dnsmasq-base iw wireless-regdb linux-image-amd64 initramfs-tools kmod util-linux e2fsprogs procps iproute2 libxkbcommon0 2>&1 | tail -2
