# Installing Sankasi OS from a USB Stick

This guide covers flashing the Sankasi OS hybrid ISO to a USB stick and
booting it on real hardware. The hybrid ISO boots on both UEFI and legacy
BIOS systems.

## Prerequisites

- A USB stick (4 GB minimum, 8 GB recommended)
- The Sankasi OS hybrid ISO (`sankasi-os-live.iso`)
- A computer to flash from (Linux, macOS, or Windows)

> **Warning:** Flashing will erase all data on the target USB stick.
> Double-check the device path before writing.

## Download and Verify

```bash
# Verify the SHA256 checksum matches the published value.
sha256sum -c sankasi-os-live.iso.sha256
```

## Flashing on Linux / macOS

### Option A: `dd` (recommended)

Identify your USB device (e.g., `/dev/sdb` on Linux, `/dev/disk4` on macOS):

```bash
lsblk          # Linux
diskutil list  # macOS
```

Write the ISO to the USB stick:

```bash
sudo dd if=sankasi-os-live.iso of=/dev/sdX bs=4M status=progress conv=fsync
sync
```

Replace `/dev/sdX` with your actual USB device. **Do not use a partition**
(e.g., `/dev/sdb1`) — write to the whole disk.

### Option B: `balenaEtcher`

A GUI alternative that handles device detection and verification automatically.
Download from <https://etcher.balena.io/>.

## Flashing on Windows

### Option A: Rufus (recommended)

1. Download Rufus from <https://rufus.ie/>
2. Select your USB device under "Device"
3. Click "SELECT" and choose `sankasi-os-live.iso`
4. Leave partition scheme as "GPT" for UEFI or "MBR" for legacy BIOS
5. Click "START"

### Option B: balenaEtcher

Same as above — works on Windows too.

## Booting on Real Hardware

### UEFI Systems (most modern PCs)

1. Insert the USB stick
2. Power on and press the boot menu key (usually F12, F9, Esc, or Del)
3. Select the USB device from the UEFI boot menu
4. The GRUB menu appears with "Sankasi OS Live" and a safe-graphics fallback

If Secure Boot blocks the USB, disable it in firmware settings. The Sankasi
OS bootloader is not yet signed with a Microsoft-trusted key.

### Legacy BIOS Systems

The hybrid ISO includes an MBR boot sector for BIOS compatibility. Select
the USB device from the BIOS boot menu as you would any bootable drive.

## Troubleshooting

| Symptom | Fix |
|---|---|
| USB not listed in boot menu | Re-flash; ensure you wrote to the whole disk, not a partition |
| Secure Boot error | Disable Secure Boot in firmware settings |
| Black screen after GRUB | Select "safe graphics" from the GRUB menu |
| Stuck at splash | Wait up to 60 seconds; some hardware takes longer to enumerate USB |
| Installer doesn't start | The live session autostarts the installer in dry-run mode; close it and relaunch from the terminal if needed |

## Nightly ISO Builds

Nightly hybrid ISOs are built automatically into `/srv/sankasi/release/iso/`:

```bash
# Build a nightly ISO (includes QEMU boot test by default)
sudo ./tools/nightly-iso.sh

# Skip the QEMU boot test for faster builds
sudo ./tools/nightly-iso.sh --skip-test
```

Each nightly produces:
- `sankasi-os-nightly-YYYYMMDDHHMM-gHASH.iso` — hybrid ISO (UEFI + BIOS)
- `sankasi-os-nightly-YYYYMMDDHHMM-gHASH.iso.sha256` — SHA256 checksum

Old nightlies are automatically pruned to keep only the 7 most recent.

## Building Your Own ISO

From the repository root:

```bash
sudo ./image/build-live.sh --iso --skip-test
```

The output is `sankasi-os-live.iso` in the repository root. Omit `--skip-test`
to run the QEMU usb-storage boot verification automatically.

See also: `image/tests/test-usb-boot-qemu.sh` for automated USB-boot testing.