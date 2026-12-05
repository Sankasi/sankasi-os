**Sankasi OS is a lightweight Debian-based desktop with its own Wayland compositor and apps, written in Rust.**

> [!WARNING]
> ## Early {{STAGE}}: not for daily use
> Things will break, and an update may need a reinstall. **Try it in a virtual machine or on a spare laptop**, never on a computer whose data you need.

## Downloads

| File | What it is |
|---|---|
| [`{{ISO}}`]({{DOWNLOAD_URL}}/{{ISO}}) | Installer ISO for 64-bit PCs (UEFI and legacy BIOS), {{ISO_MIB}} MiB. Write it to a USB stick or boot it in a VM. |
| [`SHA256SUMS`]({{DOWNLOAD_URL}}/SHA256SUMS) | Checksums of every file here. Check with `sha256sum -c SHA256SUMS --ignore-missing`. |
| [`{{DEBS}}`]({{DOWNLOAD_URL}}/{{DEBS}}) | All `.deb` packages of this release (amd64, Debian 13 "trixie"), for installing on an existing Debian system. |

## How to install

Follow the guide at **https://sankasi.com/docs/install**: write the ISO to a USB stick (or attach it to a VM with UEFI firmware), boot it, and the installer starts on its own.

## What works

- Installs on real laptops
- A graphical installer with disk, time zone and Wi-Fi setup
- A login screen with Wi-Fi
- Its own Rust Wayland compositor, with frosted-glass windows, animations and hover effects
- A top bar with launcher, notifications, calendar and quick settings
- Apps: Settings, Files, Terminal, Text, Store (Debian + Flathub), Calendar, Clock, Weather, Music, Photos, Maps, Camera, Image Viewer, System Monitor and Logs

## Known issues

- This is an early {{STAGE}}, not for daily use.
- UI polish is ongoing.
- On NVIDIA GPUs the compositor may fall back to CPU drawing.
- Automatic updates arrive in a later alpha.

Report problems at https://github.com/Sankasi/sankasi-os/issues (include your hardware and the output of `sankasi-logs`).

## Tested hardware

- Dell Latitude 7300 (Intel UHD 620)
- A desktop PC with an NVIDIA RTX 2060

Tell us how it runs on yours.

## Changes since {{PREVIOUS}}

{{CHANGES}}

## Build from source

```sh
git clone https://github.com/Sankasi/sankasi-os && cd sankasi-os
git checkout {{TAG}}
cargo build --workspace
```

The packages and this ISO were built by the [Release workflow]({{RUN_URL}}) from commit `{{COMMIT}}`; the README's "Building" section explains how to build them yourself.
