<p align="center">
  <img src="design/brand/logo/sankasi-logo-128.png" width="128" height="128" alt="Sankasi OS logo">
</p>

<h1 align="center">Sankasi OS</h1>

<p align="center"><strong>A calm, simple desktop operating system. Open source.</strong></p>

<p align="center"><a href="https://github.com/Sankasi/sankasi-os/releases"><img src="https://img.shields.io/github/downloads/Sankasi/sankasi-os/total?label=downloads" alt="downloads"></a></p>

<p align="center">
  <a href="https://sankasi.com/download">Download (sankasi.com)</a> ·
  <a href="https://github.com/Sankasi/sankasi-os/releases">GitHub releases</a> ·
  <a href="#building">Build from source</a>
</p>

<p align="center">
  <a href="https://discord.gg/kv3cA8s4N">Discord</a> ·
  <a href="https://x.com/sankasihq">X</a> ·
  <a href="https://bsky.app/profile/sankasi.com">Bluesky</a> ·
  <a href="https://mastodon.social/@sankasi">Mastodon</a> ·
  <a href="https://www.youtube.com/@sankasihq">YouTube</a> ·
  <a href="https://www.reddit.com/user/sankasihq/">Reddit</a> ·
  <a href="mailto:hello@sankasi.com">hello@sankasi.com</a>
</p>

<p align="center">
  <a href="docs/screenshots/launcher.webp"><img src="docs/screenshots/launcher.webp" width="900" alt="The Sankasi OS desktop with the app launcher open"></a>
</p>

> [!WARNING]
> **Early alpha: expect bugs; try it in a VM or on a spare machine.** Not for daily use.

Sankasi OS is a desktop operating system built on Debian with its own Wayland compositor, shell and core apps,
all written in Rust. It aims to be quiet and easy: one top bar, plain settings, and apps that look like they belong
together.

## Download

**Sankasi OS 0.1.0 Alpha 1** ([release notes](https://github.com/Sankasi/sankasi-os/releases/tag/v0.1.0-alpha.1)), released 5 December 2026:

| File | Size |
| --- | --- |
| [`sankasi-os-0.1.0-alpha.1-amd64.iso`](https://github.com/Sankasi/sankasi-os/releases/download/v0.1.0-alpha.1/sankasi-os-0.1.0-alpha.1-amd64.iso) | 924 MiB (968,437,760 bytes) |
| [`SHA256SUMS`](https://github.com/Sankasi/sankasi-os/releases/download/v0.1.0-alpha.1/SHA256SUMS) and [`SHA256SUMS.asc`](https://github.com/Sankasi/sankasi-os/releases/download/v0.1.0-alpha.1/SHA256SUMS.asc) | checksums and their signature |

SHA256 of the ISO: `52be7454fb87049a61857f127c26d402b9b44cbf6e3ba4a08fa69517b5aff39f`

**Check it** before you use it. The checksums are signed with the Sankasi OS Archive Signing Key, fingerprint
`239F 60F8 91F1 D094 3F8D  4119 3FF8 7004 080E 7061`:

```bash
curl -fsSLO https://sankasi.com/keys/sankasi-archive-keyring.asc
gpg --import sankasi-archive-keyring.asc
gpg --verify SHA256SUMS.asc SHA256SUMS      # must say: Good signature from "Sankasi OS Archive Signing Key"
sha256sum -c SHA256SUMS --ignore-missing    # must say: sankasi-os-0.1.0-alpha.1-amd64.iso: OK
```

Boot it in a virtual machine with UEFI firmware, or write it to a USB stick for a spare machine; the installer starts
on its own. See [sankasi.com/download](https://sankasi.com/download) and the
[install guide](https://sankasi.com/docs/install). Questions and reports: [Discord](https://discord.gg/kv3cA8s4N) or
[GitHub issues](https://github.com/Sankasi/sankasi-os/issues).

## Features

Click any preview to see it at full size.

| Feature | Preview |
| --- | --- |
| **Launcher**<br>Search and open apps from the top bar; recent apps are one click away. | <a href="docs/screenshots/launcher-detail.webp"><img src="docs/screenshots/launcher-detail-thumb.webp" width="240" alt="Launcher screenshot"></a> |
| **Calendar**<br>Click the clock for a month view with your events. | <a href="docs/screenshots/calendar.webp"><img src="docs/screenshots/calendar-thumb.webp" width="240" alt="Calendar screenshot"></a> |
| **Notifications**<br>Notifications collect in one centre and stay out of your way. | <a href="docs/screenshots/notifications.webp"><img src="docs/screenshots/notifications-thumb.webp" width="240" alt="Notifications screenshot"></a> |
| **Appearance**<br>Light, dark and your own accent colour, with frosted glass. | <a href="docs/screenshots/settings-appearance.webp"><img src="docs/screenshots/settings-appearance-thumb.webp" width="240" alt="Appearance screenshot"></a> |
| **Wallpapers**<br>Choose from the built-in wallpapers or your own pictures. | <a href="docs/screenshots/settings-wallpaper.webp"><img src="docs/screenshots/settings-wallpaper-thumb.webp" width="240" alt="Wallpapers screenshot"></a> |
| **Displays**<br>Resolution, scale and arrangement for every screen. | <a href="docs/screenshots/settings-display.webp"><img src="docs/screenshots/settings-display-thumb.webp" width="240" alt="Displays screenshot"></a> |
| **Sound**<br>Outputs, inputs and per-app volume in one pane. | <a href="docs/screenshots/settings-sound.webp"><img src="docs/screenshots/settings-sound-thumb.webp" width="240" alt="Sound screenshot"></a> |
| **Power**<br>Battery and power settings. | <a href="docs/screenshots/settings-power.webp"><img src="docs/screenshots/settings-power-thumb.webp" width="240" alt="Power screenshot"></a> |
| **App Store**<br>Browse and install apps from Debian repositories. | <a href="docs/screenshots/store.webp"><img src="docs/screenshots/store-thumb.webp" width="240" alt="App Store screenshot"></a> |
| **Login screen**<br>A calm greeter with your picture and session choice. | <a href="docs/screenshots/greeter.webp"><img src="docs/screenshots/greeter-thumb.webp" width="240" alt="Login screen screenshot"></a> |
| **Installer**<br>Install alongside another OS or on the whole disk, with encryption. | <a href="docs/screenshots/installer-type.webp"><img src="docs/screenshots/installer-type-thumb.webp" width="240" alt="Installer screenshot"></a> |
| **First account**<br>Set up your user during installation. | <a href="docs/screenshots/installer-account.webp"><img src="docs/screenshots/installer-account-thumb.webp" width="240" alt="First account screenshot"></a> |

## Tested hardware

| Hardware | Status |
| --- | --- |
| Dell Latitude 7300 (Intel UHD 620) | Installs and runs |
| Desktop PC with an NVIDIA RTX 2060 | Installs and runs; the compositor may fall back to CPU drawing |

Other hardware has not been tested yet. Reports from more machines are very welcome: open an issue with your
hardware and what happened.

## How it's built

- **Compositor:** a Wayland compositor in Rust on [Smithay](https://github.com/Smithay/smithay), with its own
  window management, frosted-glass materials and animations (`compositor/`).
- **Shell:** the top bar, launcher, notifications, lock screen and greeter (`shell/`, `apps/greeter`).
- **Apps:** Files, Settings, Terminal, App Store, Installer, Calendar, Clock, Music, Photos and more (`apps/`),
  drawn with a shared Rust UI toolkit (`crates/sankasi-toolkit`).
- **System:** a Debian base, packaged as `.deb` files with a live image and installer (`image/`).

## Building

### Local build

You need a recent stable Rust toolchain ([rustup](https://rustup.rs)) and the
development headers of the system libraries the compositor links. On Debian 13
(trixie) or Ubuntu 24.04:

    sudo apt-get install build-essential pkg-config clang libclang-dev \
        libwayland-dev libxkbcommon-dev libinput-dev libudev-dev libgbm-dev \
        libdrm-dev libseat-dev libpam0g-dev libpipewire-0.3-dev

Build and test the workspace:

    cargo build --workspace
    cargo nextest run --workspace     # or: cargo test --workspace

Some tests need a real GPU, uinput or a D-Bus session and fail on headless
machines; `.github/known-test-failures.txt` lists the ones CI skips.

The Debian packages and the installer ISO are built on Debian 13 (trixie):

    sudo apt-get install dpkg-dev apt-utils gnupg gpgv sqv appstream librsvg2-bin \
        imagemagick libglib2.0-bin
    SANKASI_RELEASE_DIR=$PWD/out/debs image/build-deb.sh        # all .debs
    sudo SANKASI_RELEASE_DIR=$PWD/out/debs image/build-live.sh --iso --skip-test   # the ISO

`build-deb.sh` also adds the packages to a local apt repository in
`/srv/sankasi/apt`, signed with the keyring in `/srv/sankasi/apt-key`;
`sudo .github/ci/setup-apt-key.sh` creates both, with a throw-away key, for
local test builds. The ISO step needs root, `mmdebstrap`, `grub-efi-amd64-bin`,
`grub-pc-bin`, `xorriso`, `squashfs-tools`, `qemu-system-x86` and `ovmf`.

### Continuous integration

`.github/workflows/ci.yml` runs on every push to `main` and every pull request,
on a GitHub-hosted `ubuntu-latest` runner: it builds the workspace and runs the
tests with cargo-nextest (a test that runs longer than 3 minutes is stopped and
reported as a timeout; failing tests get one retry). Tests listed in
`.github/known-test-failures.txt` are skipped; the "Test report" step prints
any new failures in the same format.

### Releases

Pushing a tag `v*` (or running the **Release** workflow by hand) runs
`.github/workflows/release.yml`. Inside a `debian:trixie` container it builds
every `.deb` with `image/build-deb.sh` and the hybrid UEFI/BIOS installer ISO
with `image/build-live.sh --iso`, then uploads the debs, the ISO and
`SHA256SUMS` to a **draft** GitHub Release. A maintainer checks the draft and
publishes it.

Signing is optional and comes from repository secrets:

| Secret / variable | Effect |
|---|---|
| `APT_SIGNING_KEY` (secret) | ASCII-armoured private signing key. Its public half is shipped in `sankasi-core`, and `SHA256SUMS.asc` is signed with it. Without it the build uses a throw-away key and the result is a test build only. |
| `APT_SIGNING_KEY_PASSPHRASE` (secret) | Passphrase of that key, if it has one. |
| `APT_REPO_URL` (variable) | The apt repository URL baked into the image. |
| `APT_PUBLISH` = `true` (variable) | Also publish the release's debs as a signed apt repository on GitHub Pages (tag builds only; needs `APT_SIGNING_KEY`). |

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) (every commit needs a DCO sign-off) and the
[Code of Conduct](CODE_OF_CONDUCT.md). Please report security issues privately as described in
[SECURITY.md](SECURITY.md).

## License

Sankasi OS is licensed under the [Apache License 2.0](LICENSE). Third-party components keep their own licences;
see [NOTICE](NOTICE).

The Sankasi name and logo are trademarks and are not covered by the licence. Forks must use a different name and
logo; see [TRADEMARKS.md](TRADEMARKS.md).
