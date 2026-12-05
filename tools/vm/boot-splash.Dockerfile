FROM debian:13
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends linux-image-amd64 initramfs-tools plymouth plymouth-label cryptsetup cryptsetup-initramfs busybox kmod librsvg2-bin python3 python3-pil fonts-dejavu-core fonts-inter grub-common grub-efi-amd64-bin mtools dosfstools libdrm-tests 2>&1 | tail -3
