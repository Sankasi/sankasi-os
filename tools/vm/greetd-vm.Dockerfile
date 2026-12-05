FROM debian:13
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends systemd systemd-sysv dbus dbus-user-session libpam-systemd libpam-modules greetd plymouth plymouth-label linux-image-amd64 initramfs-tools kmod kbd util-linux e2fsprogs procps iproute2 python3-minimal 2>&1 | tail -2
