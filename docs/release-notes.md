# Sankasi OS 0.1.0 — Release Notes

**Date:** 24 November 2026
**Build:** `sankasi-desktop_0.1.0+git*_amd64.deb`

This is a preview release of Sankasi OS, a lightweight Wayland desktop for NVIDIA systems. It boots to a working desktop with a top bar, wallpaper, window management and a greeter. Many features are scaffolded but not yet wired to live system services.

## What works today

### Boot and session
- Boots on the test machine (NVIDIA RTX 2060, driver 550, `nvidia-drm.modeset=1`) through greetd into the Sankasi compositor. Primary plane shows a compositor framebuffer, not fbcon. *(SC1)*
- Greeter with live "Sankasi OS" wordmark, user selector, password field, sign-in button and power actions (suspend, restart, shutdown). *(CA1)*
- Session locks on suspend (`PrepareForSleep(true)`) so resume shows the lock screen. *(CA1)*
- `/etc/os-release` identifies the system as `Sankasi OS` (`ID=sankasi`, `ID_LIKE=debian`).

### Desktop shell
- **Top bar** on every monitor: hub mark, app menu (☰), running/pinned app icons, centre title, notifications, Wi-Fi, volume, battery/power, user, date/time. Native scaffold renders with Obsidian Black theme tokens; dark and light variants confirmed via headless PNG render tests. *(TB1, TB9)*
- **Wallpaper**: 6 procedural SVG wallpapers (Obsidian Dark ×3, Obsidian Light ×3) at 3840×2160, blitted at native resolution. Default wallpaper confirmed on the test machine. *(WP1)*
- **Window management**: server-side title bars (28 px, coral/amber/teal buttons), maximise-on-open, move, resize, edge snap (half and quarter), Alt+Tab switcher, minimise/restore, Super+D show-desktop. All verified by automated tests. *(WN1–WN5)*
- **XWayland**: X11 apps run in composited windows with title bars; full lifecycle (spawn, focus, clipboard, close, resize) covered by unit tests. *(SC6)*
- **Lightweight**: no Ask Sankasi panels, chat sidebar, widgets, Home cards or dock. Enforced by source-scan and binary-symbol lint test. *(LT1)*

### Security and permissions
- Consent dialogs for file access, camera, microphone and network show the requesting app, duration and publisher. Third-party apps display "This app is not from Sankasi OS" warnings. Unsigned installers trigger an additional administrator warning.
- Brand-string lint test prevents any user-visible string from containing the old company name.

### Packaging
- Single `.deb` (`sankasi-desktop`) built by `image/build-deb.sh` containing the compositor, top bar, wallpapers, session scripts, greetd config and systemd drop-in. Maintainer: Sankasi OS.

## Known broken / not yet working

### GPU composition (SC9)
The GPU composition path fails on the test machine's RTX 2060 (`display buffer framebuffer incomplete 0x8cd6`, `GL error 0x502`). The compositor falls back to CPU composition, which works correctly but uses more power. **Fixing GPU composition is the top priority for 0.2.0.**

### Top bar interactions (TB2–TB8)
The top bar renders correctly but several interactive elements are scaffold-only:
- **TB3**: nine-dots app grid popup not implemented.
- **TB5**: running-app icon click-to-focus and pin persistence not wired.
- **TB6**: centre title text not yet composited onto the bar pixmap (layout computed but not rendered).
- **TB8**: show-desktop button click not wired (Super+D keybinding works).
- **TB7**: right-cluster menus open/close by pointer (tested) but D-Bus stubs return default values; real bus wiring pending.

### Input (SC7)
Keyboard layout switching, media keys and volume key handling have no automated test coverage. Volume pop-up rendering unverified.

### Multi-monitor (SC5)
Scale logic and hotplug code exist and pass unit tests, but real multi-monitor behaviour on the test machine (1080p + 4K at scales 1, 1.25, 1.5, 2) has not been demonstrated.

### Performance budgets (SC3, SC4, LT2)
Headless measurements pass all budgets (first frame 17 ms vs 500 ms budget; idle CPU 0.00%; idle RSS 85 MB). the test machine numbers with a display server are pending.

### Crash recovery (SC8)
If the compositor crashes, session recovery to the greeter is not yet implemented. A crash currently results in a black screen.

### Core apps (CA2–CA6)
Files, Settings, Terminal, Installer and the `.desktop`-based launcher are not yet built. The App Store (AS1–AS6) is not started.

### Wallpaper settings (WP2)
Wallpaper cannot be changed from Settings yet; only the default ships.

### Window shortcuts documentation (WN6)
Keyboard shortcut table exists and passes consistency tests, but is not yet surfaced in Settings.

## How to install

### Prerequisites
- NVIDIA GPU with proprietary driver ≥ 550
- Kernel parameter: `nvidia-drm.modeset=1` (add to `GRUB_CMDLINE_LINUX_DEFAULT` in `/etc/default/grub` and run `update-grub`)
- Debian-based system (Debian 13+, Ubuntu 24.04+)

### Install from .deb
```bash
sudo apt install ./sankasi-desktop_0.1.0+git*_amd64.deb
sudo systemctl enable greetd
sudo reboot
```

The package installs the compositor binary, top bar, wallpapers, session `.desktop` file, greetd configuration and a systemd drop-in. On reboot, greetd starts the Sankasi session automatically.

### Build from source
```bash
git clone https://github.com/Sankasi/sankasi-os.git
cd sankasi-os
./image/build-deb.sh
# Output: /data/release/sankasi/sankasi-desktop_0.1.0+git*_amd64.deb
```

Requires Rust stable toolchain and system libraries: `libinput-dev`, `libseat-dev`, `libwayland-dev`, `libxkbcommon-dev`, `libgbm-dev`, `libdrm-dev`, `libegl-dev`, `libgl-dev`.

### Upgrade
Re-install a newer `.deb` over the existing one:
```bash
sudo apt install ./sankasi-desktop_0.1.0+gitNEW_amd64.deb
```

The package upgrades in place; no uninstall needed.

## What's next (0.2.0 priorities)
1. GPU composition on NVIDIA (SC9)
2. Real D-Bus wiring for top bar status menus (TB7)
3. Top bar interaction completion (TB3, TB5, TB6, TB8)
4. Crash recovery to greeter (SC8)
5. Multi-monitor validation on the test machine (SC5)
6. Core apps: Files, Settings, Terminal (CA2–CA4)

---

*Sankasi OS is developed by the Sankasi OS Project. Internal build identifiers may still reference legacy names during the transition; see `docs/rename-plan.md` for details.*