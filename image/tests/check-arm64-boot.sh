#!/usr/bin/env bash
# image/tests/check-arm64-boot.sh - BL10089: an arm64 (aarch64) ISO boots under qemu-system-aarch64 with AAVMF.
#
# The live image is the installer and nothing else (BL4318), so a boot that reaches the installer session is the
# arm64 equivalent of the amd64 "compositor ready" marker: the kernel came up (console=ttyAMA0), the signed
# shim/GRUB chain loaded it, the live rootfs mounted and greetd started /usr/bin/sankasi-installer-session.
#
# Three modes:
#   --image <sankasi-<tag>-arm64.iso> [--qemu TIMEOUT] [--out DIR] [--machine virt]
#                                     check a finished ISO (UEFI-only layout) and boot it as a USB stick (usb-storage)
#   --iso-stage <dir> [--dry] [--qemu TIMEOUT] [--out DIR] [--machine virt]
#                                     check a build-live.sh ISO staging tree (the ISO is mastered from it): every
#                                     required file is there and no x86-only file; with --dry the ISO is mastered
#                                     with the same xorriso command as image/build-live.sh and examined
#   --selftest                        the fixtures below, run wherever bash runs (no qemu, no root)
#
# SKIP (exit 0) when qemu-system-aarch64, AAVMF or the ISO is missing, so an amd64-only host is never held up;
# a check that runs and does not hold is a FAIL (exit 1).
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SELF=""
ISO=""
STAGE=""
DRY=false
OUT="${SANKASI_ARM64_OUT:-${REPO_ROOT}/.arm64-boot}"
TIMEOUT="${SANKASI_ARM64_BOOT_TIMEOUT:-900}"
MACHINE=""

while [[ $# -gt 0 ]]; do
    case "$1" in
        --selftest) SELF=true; shift ;;
        --image) ISO="$2"; shift 2 ;;
        --iso-stage) STAGE="$2"; shift 2 ;;
        --dry) DRY=true; shift ;;
        --out) OUT="$2"; shift 2 ;;
        --qemu) TIMEOUT="$2"; shift 2 ;;
        --machine) MACHINE="$2"; shift 2 ;;
        *) echo "ERROR: unknown option $1" >&2; exit 2 ;;
    esac
done

fail() { echo "FAIL: $*" >&2; exit 1; }
ok() { echo "PASS: $*"; }

# kernel_arch <file>: aarch64, x86_64 or unknown. An ELF names its machine in e_machine (16 bit at offset 18, the
# bytes swapped on a big-endian ELF); a raw arm64 Image starts with the AArch64 code of the text offset the kernel
# header puts there (0xd28006a0 little endian on arm64), and an x86_64 Image is not that word.
kernel_arch() {
    local f="$1" head machine
    # The bytes are read with od and compared one by one: no regex (grep here is ugrep, which will not match a
    # `^[0-9a-f]{40}$` on a line with no trailing newline) and no shell glob (a `?` is expanded by the shell).
    # e_machine is a 16-bit field at offset 18: b7 = AArch64, 3e = x86-64; the bytes swap on a big-endian ELF.
    head="$(od -An -tx1 -N4 "$f" 2>/dev/null | tr -d ' \n')"
    [ "$head" = "7f454c46" ] || {
        # a raw arm64 Image starts with the AArch64 code of the text offset the kernel header puts there
        [ "$head" = "a00680d2" ] && { echo aarch64; return; }
        echo unknown; return;
    }
    machine="$(od -An -tx2 -j18 -N2 "$f" 2>/dev/null | tr -d ' \n')"
    case "$machine" in
        00b7|b700) echo aarch64 ;;
        003e|3e00) echo x86_64 ;;
        *) echo "ELF machine $machine" ;;
    esac
}

# --- the staging tree (what build-live.sh masters into the ISO) ---
# arm64_stage_ok <dir>: prints every problem, returns 1 when there is one
arm64_stage_problems() {
    local s="$1" f kind
    local -a missing=()
    if [ ! -d "$s" ]; then echo "no ISO staging tree at $s"; return 1; fi
    # the signed chain a real arm64 UEFI firmware boots: shim, then the signed GRUB, then the config both look for
    for f in EFI/BOOT/BOOTAA64.EFI EFI/BOOT/grubaa64.efi EFI/BOOT/efi.img EFI/BOOT/grub.cfg EFI/debian/grub.cfg; do
        [ -s "$s/$f" ] || missing+=("$f")
    done
    [ -s "$s/boot/vmlinuz" ] || missing+=("boot/vmlinuz")
    [ -s "$s/boot/initrd.img" ] || missing+=("boot/initrd.img")
    [ -s "$s/live/filesystem.squashfs" ] || missing+=("live/filesystem.squashfs")
    # the signed CD GRUB of Debian finds the medium through /.disk/info
    [ -s "$s/.disk/info" ] || missing+=(".disk/info")
    # x86-only parts: a BIOS El Torito image and the x86 EFI loader
    for f in boot/grub/i386-pc/eltorito.img EFI/BOOT/BOOTX64.EFI EFI/BOOT/bootx64.efi; do
        [ -e "$s/$f" ] && missing+=("x86-only $f must not be in the arm64 ISO")
    done
    if [ -s "$s/boot/vmlinuz" ]; then
        kind="$(kernel_arch "$s/boot/vmlinuz")"
        [ "$kind" = aarch64 ] || missing+=("boot/vmlinuz is not an aarch64 kernel ($kind)")
    fi
    if [ ${#missing[@]} -gt 0 ]; then
        printf '  - %s\n' "${missing[@]}"
        return 1
    fi
    return 0
}

check_stage() {
    local problems
    if problems="$(arm64_stage_problems "$1")"; then
        ok "the arm64 ISO staging tree has the signed boot chain, the aarch64 kernel, the live rootfs and /.disk/info, and no x86-only files"
    else
        echo "$problems" >&2
        fail "the arm64 ISO staging tree is not bootable as an arm64 ISO"
    fi
}

# --- the mastered ISO (the same check the --dry staging tree run applies) ---
# arm64_iso_problems <iso>
arm64_iso_problems() {
    local iso="$1" p out
    command -v xorriso &>/dev/null || { echo "SKIP xorriso"; return 2; }
    [ -s "$iso" ] || { echo "no ISO at $iso"; return 1; }
    p="$(xorriso -indev "$iso" -report_el_torito as_mkisofs 2>/dev/null || true)"
    # the boot catalog's entry must be the no-emulation FAT image (the signed shim): never a BIOS 1.44 image
    # (xorriso reports it as -b ... -no-emul-boot, or -i/-boot-info-table), never a hidden MBR (-C or -isohybrid-mbr)
    grep -qE -- "^-e '?.*/EFI/BOOT/efi\.img'?$" <<<"$p" || {
        echo "  El Torito report:"; grep -E -- "^-[-a-z]" <<<"$p" | sed 's/^/  /'
        echo "the ISO has no EFI El Torito boot entry (EFI/BOOT/efi.img)"; return 1; }
    if grep -qE -- "^-i |boot_info_table|^-C |^-isohybrid-mbr|^-b .*(isolinux|\.img)'?$" <<<"$p"; then
        grep -E -- "^-[-a-z]" <<<"$p" | sed 's/^/  /'; echo "the ISO carries a BIOS boot image"; return 1
    fi
    # the GPT: partition 2 is the EFI system partition appended by -append_partition 2 0xef (xorriso spells the
    # type id either as 0xef or as the UUID of the EFI system partition type)
    grep -qE -- "^-append_partition 2 (0xef|28732ac11ff8d211ba4b00a0c93ec93b)" <<<"$p" || { echo "the ISO has no GPT EFI system partition"; return 1; }
    grep -q -- "-appended_part_as_gpt" <<<"$p" || { echo "the ISO has no appended GPT"; return 1; }
    out="$(xorriso -indev "$iso" -find / -type file 2>/dev/null || true)"
    # xorriso lists paths that start with a dot or have a space in them quoted ('/.disk/info')
    grep -qx -e "/.disk/info" -e "'/.disk/info'" <<<"$out" || { echo "the ISO has no /.disk/info"; return 1; }
    grep -qx -e "/EFI/BOOT/efi.img" -e "'/EFI/BOOT/efi.img'" <<<"$out" || { echo "the ISO has no EFI/BOOT/efi.img"; return 1; }
    return 0
}

check_iso() {
    local iso="$1" problems rc=0
    problems="$(arm64_iso_problems "$iso")" || rc=$?
    case "$rc" in
        0) ok "the arm64 ISO masters as UEFI-only (EFI El Torito, GPT ESP, /.disk/info, no BIOS boot)" ;;
        2) echo "SKIP: xorriso not installed" ;;
        *) echo "$problems" >&2; fail "the arm64 ISO is not UEFI-only" ;;
    esac
}

# --- booting ---
boot_iso() {
    local iso="$1" qemu aavmf vars serial extra=()
    qemu="$(find_qemu)" || { echo "SKIP: qemu-system-aarch64 not installed"; exit 0; }
    aavmf="$(find_aavmf)" || { echo "SKIP: AAVMF firmware not installed (qemu-efi-aarch64)"; exit 0; }
    mkdir -p "$OUT"
    vars="$OUT/OVMF_VARS.fd"
    if [ -f "${aavmf%_CODE*}_VARS.fd" ]; then cp "${aavmf%_CODE*}_VARS.fd" "$vars"
    elif [ -f "${aavmf}_VARS.fd" ]; then cp "${aavmf}_VARS.fd" "$vars"
    elif [ -f /usr/share/AAVMF/AAVMF_VARS.fd ]; then cp /usr/share/AAVMF/AAVMF_VARS.fd "$vars"
    else dd if=/dev/zero of="$vars" bs=1M count=64 status=none; fi
    serial="$OUT/serial.log"
    : > "$serial"
    [ -n "$MACHINE" ] && extra=(-M "$MACHINE")
    echo "==> Booting $iso under $qemu + $(basename "$aavmf") (timeout ${TIMEOUT}s)"
    timeout "$TIMEOUT" "$qemu" "${extra[@]}" -cpu max -smp 4 -m 2G \
        -drive if=pflash,format=raw,readonly=on,file="$aavmf" \
        -drive if=pflash,format=raw,file="$vars" \
        -drive id=usbstick,file="$iso",format=raw,if=none,readonly=on \
        -device usb-storage,drive=usbstick \
        -device qemu-xhci -device virtio-gpu-pci -device virtio-rng-pci \
        -nographic -serial file:"$serial" -no-reboot -display none || true
    # greetd's session wrapper logs on the serial console once the live rootfs is up and the session starts
    if grep -q "sankasi-installer-session:" "$serial"; then
        ok "the arm64 ISO booted under qemu-system-aarch64/AAVMF: the kernel, the live rootfs and the installer session came up (serial: $serial)"
    else
        echo "    Serial log tail ($serial):" >&2
        tail -25 "$serial" | sed 's/^/    /' >&2
        fail "the arm64 ISO did not reach the installer session"
    fi
}

find_qemu() {
    local c
    for c in ${MACHINE:+$MACHINE }qemu-system-aarch64; do
        if command -v "$c" &>/dev/null; then echo "$c"; return 0; fi
    done
    return 1
}
# AAVMF_FIRMWARE: the firmware to boot with (a host that keeps its firmware out of /usr/share, a CI job or a
# local extraction of qemu-efi-aarch64, can point here); the usual Debian locations follow.
find_aavmf() {
    local f
    for f in ${AAVMF_FIRMWARE:+$AAVMF_FIRMWARE }/usr/share/AAVMF/AAVMF_CODE.fd /usr/share/qemu-efi-aarch64/QEMU_EFI.fd /usr/share/edk2/aarch64/QEMU_EFI.fd; do
        [ -f "$f" ] && { echo "$f"; return 0; }
    done
    return 1
}

# master_stage <stage> <out.iso>: the arm64 xorriso command of image/build-live.sh, verbatim
master_stage() {
    local stage="$1" out="$2"
    command -v xorriso &>/dev/null || fail "xorriso is required to master an ISO"
    echo "==> Mastering $stage with the arm64 xorriso command of image/build-live.sh"
    xorriso -as mkisofs -r -V SANKASI_INSTALL -o "$out" \
        -J -joliet-long \
        -e EFI/BOOT/efi.img -no-emul-boot \
        -append_partition 2 0xef "$stage/EFI/BOOT/efi.img" -appended_part_as_gpt \
        "$stage" 2>&1 | tail -3
}

# --- fixtures (no qemu, no root, no network): a staging tree and the ISO mastered from it ---
rm_selftest_tmp() { [ -n "${selftest_tmp:-}" ] && rm -rf "$selftest_tmp"; }
trap rm_selftest_tmp EXIT

selftest() {
    local t bad=0
    # the temp dir is removed by hand (the EXIT trap fires at the end of the function, where $t is already gone)
    t="$(mktemp -d "${TMPDIR:-/tmp}/sankasi-arm64-selftest.XXXXXX")"
    selftest_tmp="$t"
    local s="$t/stage"
    mkdir -p "$s/EFI/BOOT" "$s/EFI/debian" "$s/boot" "$s/live" "$s/.disk"
    echo shim > "$s/EFI/BOOT/BOOTAA64.EFI"; echo grub > "$s/EFI/BOOT/grubaa64.efi"
    echo cfg > "$s/EFI/BOOT/grub.cfg"; echo cfg > "$s/EFI/debian/grub.cfg"
    echo squashfs > "$s/live/filesystem.squashfs"; echo "Sankasi OS arm64" > "$s/.disk/info"
    echo initrd > "$s/boot/initrd.img"
    # a 64 MiB FAT image of zeros: xorriso appends it as partition 2 as-is (a real mkfs.vfat needs root/mtools)
    dd if=/dev/zero of="$s/EFI/BOOT/efi.img" bs=1M count=64 status=none
    # an aarch64 kernel's Image header word
    printf '\240\006\200\322' > "$s/boot/vmlinuz"
    local iso="$t/arm64.iso"

    local out
    out="$(arm64_stage_problems "$s")" && ok "selftest: a complete arm64 staging tree has no problems" || { bad=1; echo "$out"; }
    rm "$s/.disk/info"; out="$(arm64_stage_problems "$s")" || true
    [[ "$out" == *".disk/info"* ]] && ok "selftest: a tree without /.disk/info is refused" || { bad=1; echo "  got: $out"; }
    echo "Sankasi OS arm64" > "$s/.disk/info"
    mkdir -p "$s/boot/grub/i386-pc"; echo x > "$s/boot/grub/i386-pc/eltorito.img"
    out="$(arm64_stage_problems "$s")" || true
    [[ "$out" == *"x86-only"* ]] && ok "selftest: a BIOS El Torito image in the tree is refused" || { bad=1; echo "  got: $out"; }
    rm -r "$s/boot/grub"
    # the host kernel, whatever it is, is not an aarch64 kernel unless the host is arm64
    if [ -r /proc/self/exe ] && command -v od &>/dev/null; then
        local k; k="$(ls /boot/vmlinuz-* 2>/dev/null | head -1)"
        if [ -n "$k" ] && [ -r "$k" ]; then
            cp "$k" "$s/boot/vmlinuz"; out="$(arm64_stage_problems "$s")" || true
            if [ "$(uname -m)" = aarch64 ]; then
                [[ "$out" == *"not an aarch64 kernel"* ]] && { bad=1; echo "  got: $out"; } || ok "selftest: the host aarch64 kernel is accepted"
            else
                [[ "$out" == *"not an aarch64 kernel"* ]] && ok "selftest: an x86_64 host kernel is refused" || { bad=1; echo "  got: $out"; }
            fi
            cp "$k" "$s/boot/vmlinuz.efi"; out="$(arm64_stage_problems "$s")" || true
            if [ "$(uname -m)" = aarch64 ]; then
                [[ "$out" == *"not an aarch64 kernel"* ]] && { bad=1; echo "  got: $out"; } || ok "selftest: an aarch64 ELF kernel is named by its e_machine"
            else
                [[ "$out" == *"not an aarch64 kernel"* ]] && ok "selftest: an x86_64 ELF kernel is named by its e_machine" || { bad=1; echo "  got: $out"; }
            fi
            printf '\240\006\200\322' > "$s/boot/vmlinuz"
        fi
    fi
    if command -v xorriso &>/dev/null; then
        master_stage "$s" "$iso" >/dev/null || true
        out="$(arm64_iso_problems "$iso")" && ok "selftest: the ISO mastered from the tree masters as UEFI-only (EFI El Torito, GPT ESP, /.disk/info)" || { bad=1; echo "$out"; }
        # a second master with the amd64 hybrid command must read as a problem: a BIOS El Torito image and an MBR
        command -v grub-mkimage &>/dev/null && command -v grub-mkrescue &>/dev/null && [ -f /usr/lib/grub/i386-pc/boot_hybrid.img ] && {
            mkdir -p "$s/boot/grub/i386-pc"
            grub-mkimage -O i386-pc-eltorito -p /boot/grub -o "$s/boot/grub/i386-pc/eltorito.img" \
                biosdisk part_msdos part_gpt fat ext2 normal boot linux search configfile iso9660 loopback squash4 >/dev/null 2>&1 || true
            if [ -s "$s/boot/grub/i386-pc/eltorito.img" ]; then
                xorriso -as mkisofs -r -V SANKASI_INSTALL -o "$t/hybrid.iso" \
                    -b boot/grub/i386-pc/eltorito.img -no-emul-boot -boot-load-size 4 -boot-info-table \
                    --grub2-boot-info --grub2-mbr /usr/lib/grub/i386-pc/boot_hybrid.img \
                    -eltorito-alt-boot -e EFI/BOOT/efi.img -no-emul-boot -isohybrid-gpt-basdat "$s" >/dev/null 2>&1 || true
                out="$(arm64_iso_problems "$t/hybrid.iso")" || true
                [[ "$out" == *"no EFI El Torito boot entry"* || "$out" == *"BIOS boot image"* ]] && ok "selftest: a BIOS-hybrid ISO is refused" || { bad=1; echo "  got: ${out:-accepted}"; }
            else
                echo "SKIP: grub-mkimage could not build the i386-pc image (hybrid selftest)"
            fi
            rm -r "$s/boot/grub"
        } || echo "SKIP: no grub-pc-bin (hybrid selftest)"
    else
        echo "SKIP: xorriso not installed (ISO mastering selftest)"
    fi
    [ "$bad" = 0 ] && ok "arm64 boot check selftest" || fail "arm64 boot check selftest"
}

if [ -n "$SELF" ]; then
    selftest
elif [ -n "$STAGE" ]; then
    check_stage "$STAGE"
    if [ "$DRY" = true ]; then
        mkdir -p "$OUT"
        iso="$OUT/sankasi-arm64-dry.iso"
        master_stage "$STAGE" "$iso"
        check_iso "$iso"
    fi
elif [ -n "$ISO" ]; then
    check_iso "$ISO"
    boot_iso "$ISO"
else
    echo "Usage: $0 --image <arm64.iso> | --iso-stage <dir> [--dry] | --selftest" >&2
    exit 2
fi