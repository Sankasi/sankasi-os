<p align="center">
  <img src="design/brand/logo/sankasi-logo-128.png" width="128" height="128" alt="Sankasi OS logo">
</p>

<h1 align="center">Sankasi OS</h1>

<p align="center"><strong>A calm, simple desktop operating system.</strong></p>

<p align="center">
  <a href="https://sankasi.com/download">Download</a> ·
  <a href="https://github.com/Sankasi/sankasi-os/releases">Releases</a> ·
  <a href="https://sankasi.com/docs/intro">Help</a> ·
  <a href="https://github.com/Sankasi/sankasi-os/issues">Report a problem</a>
</p>

<p align="center">
  <a href="docs/screenshots/launcher.webp"><img src="docs/screenshots/launcher.webp" width="900" alt="The Sankasi OS desktop with the app launcher open"></a>
</p>

> [!WARNING]
> **Early alpha: expect bugs.** Try it in a virtual machine or on a spare machine. It is not ready for daily use.

This repository holds the **releases** of Sankasi OS: installer images, packages and release notes. The source code is
developed privately and is not published here.

## Install

1. Get the newest installer image from [sankasi.com/download](https://sankasi.com/download) or the
   [releases page](https://github.com/Sankasi/sankasi-os/releases).
2. Check it against `SHA256SUMS`; the download page shows how.
3. Start it in a virtual machine with UEFI, or write it to a USB stick for a spare machine.
   See the [install guide](https://sankasi.com/docs/install).

## Report a problem

Open an [issue](https://github.com/Sankasi/sankasi-os/issues) with your machine's model and the version, or ask on
[Discord](https://discord.gg/kv3cA8s4N). For security problems see [SECURITY.md](SECURITY.md).

## Licences

- `third-party/` holds our changes to other projects whose licences ask for them to be published: patches for the
  Linux `xe` graphics driver (GPL-2.0) and two KDE protocol files (LGPL-2.1-or-later).
- `NOTICE` lists other software and assets used in Sankasi OS. Debian packages in the image keep their own licences;
  their source is available from [Debian](https://www.debian.org/distrib/packages).
- Releases up to 0.1.0 Alpha 13 were published with source code under the Apache License 2.0 (`LICENSE`).
- "Sankasi", "Sankasi OS" and the Sankasi logo are trademarks of Qiaben Healthcare Solutions Pvt. Ltd.; see
  [TRADEMARKS.md](TRADEMARKS.md).

© 2026 Qiaben Healthcare Solutions Pvt. Ltd., Coimbatore, India · [sankasi.com/company](https://sankasi.com/company)
