# Sankasi OS — User Guide

Welcome to Sankasi OS, a lightweight Wayland desktop built for NVIDIA systems. This guide covers everything you need to know from first boot to daily use.

## First Boot

When you start your PC for the first time:

1. **Greeter** — the login screen shows the **Sankasi OS** wordmark at the top. Select your user (if more than one account exists), type your password, and press **Enter** or click **Sign In**.
2. **Welcome wizard** — on first login, a six-step setup wizard appears:
   - **Language** — choose from English, Español, Français, Deutsch, Português, 日本語, 中文, 한국어.
   - **Keyboard layout** — US English, UK English, German (QWERTZ), French (AZERTY), Spanish, Portuguese (BR), Japanese.
   - **Wi-Fi** — connect to a wireless network. Secured networks prompt for a password; open networks connect immediately.
   - **User account** — create your username.
   - **Appearance** — choose Dark or Light theme.
   - **All Set!** — review your choices and click **Finish** to start using Sankasi OS.
   
   The wizard runs only once. To reset it, delete `~/.config/sankasi/welcome-done`.
3. **Desktop loads** — after the wizard (or login on subsequent boots) you see the wallpaper, the top bar across every monitor, and an empty workspace ready for apps.
4. **No dock, no widgets** — Sankasi OS is intentionally minimal. Apps live in the launcher and the top bar; there is no dock, no chat sidebar, and no home cards.

If something goes wrong during boot, hold **Escape** to open the recovery menu where you can choose Safe Mode, Previous Kernel, Root Shell, Filesystem Check, or Normal Boot.

## Top Bar

The top bar runs across the top of every display and is always visible, even when windows are maximised.

| Area | What it does |
|---|---|
| **Hub mark** (left) | Opens the launcher showing all installed apps and workspaces. |
| **App menu** (three lines) | Shows the focused app's menu: File, Edit, View, Window, Help, Settings, Recent Apps, Lock, Restart, Shut Down. |
| **Running apps** | Icons for pinned and running apps; click to focus, right-click for options. |
| **Context title** | Shows the focused window's title when space allows. |
| **Notifications** | Bell icon; click to open the notification list showing app name, summary and timestamp. Select and dismiss individual notifications. |
| **Wi-Fi** | Click to open the Wi-Fi menu listing available networks with signal strength. Secured networks prompt for a password; open networks connect immediately. |
| **Volume** | Click to open the volume slider with mute toggle and output device selection. Scroll wheel adjusts volume directly. |
| **Battery / Power** | Shows battery percentage and charging state. Click to open the power menu with Suspend, Restart and Shut Down actions (two-click confirm for safety). |
| **User** | Your avatar or initial; click for session options. |
| **Date and time** | Current date and time; click for calendar (when available). |

### Keyboard shortcuts (top bar)

- **Super** — open the launcher.
- **Super + D** — show the desktop (minimise all windows).
- **Alt + Tab** — switch between open windows.
- **Super + ←/→** — snap the focused window to the left or right half.
- **Super + ↑** — maximise the focused window.
- **Super + ↓** — restore or minimise the focused window.

## Launcher

Press **Super** or click the hub mark to open the launcher. It shows:

- **All applications** — every app installed via `.desktop` files (`/usr/share/applications` and `~/.local/share/applications`). Type to search by name.
- **Workspaces** — switch between virtual desktops or create a new one.
- **Pinned apps** — drag an app to pin it to the top bar for quick access.

Click anywhere outside the launcher or press **Escape** to close it.

## Files

**Files** is the built-in file manager. Open it from the launcher or press **Super + F**.

![Files in dark theme](design/reviews/files-dark.png)

### Browsing and navigation

- **Sidebar** — quick access to Home, Desktop, Documents, Downloads, Music, Pictures, Videos, Trash, and mounted drives.
- **Toolbar** — back/forward/up buttons, path bar, search field, and view toggle (list / grid).
- **Content area** — shows files and folders with name, size, type and modified date columns (list view) or thumbnails (grid view).

### Common operations

| Action | Shortcut | Notes |
|--------|----------|-------|
| New folder | **Ctrl + Shift + N** | Creates an untitled folder in the current directory. |
| Rename | **F2** | Inline rename of the selected item. |
| Copy | **Ctrl + C** | Copies selected items to the clipboard. |
| Cut | **Ctrl + X** | Cuts selected items to the clipboard. |
| Paste | **Ctrl + V** | Pastes items from the clipboard into the current folder. |
| Move to Trash | **Delete** | Moves selected items to Trash. |
| Undo | **Ctrl + Z** | Undoes the last move, rename or trash operation. |
| Show hidden files | **Ctrl + H** | Toggles visibility of dotfiles and dotfolders. |
| Sort by name/date/size/type | Click column header | Sort direction toggles on each click; remembered per folder. |
| Keyboard shortcuts overlay | **Ctrl + ?** | Lists every Files shortcut from one table. |

### Trash

Deleted items move to **Trash** in the sidebar. Right-click an item in Trash to **Restore** it to its original location, or click **Empty Trash** to permanently delete everything.

### Open with

Right-click a file → **Open With** to choose from installed applications that declare support for that MIME type. The default application is used on double-click.

## Terminal

**Terminal** is the built-in terminal emulator. Open it from the launcher or press **Ctrl + Alt + T**.

### Tabs and windows

- **New tab** — **Ctrl + Shift + T**. Opens in the same working directory as the current tab (via OSC 7).
- **Close tab** — **Ctrl + Shift + W** or click the × on the tab.
- **Switch tab** — **Ctrl + Tab** (next) or **Ctrl + Shift + Tab** (previous). Also **Alt + 1–9** to jump to a specific tab.
- **New window** — **Ctrl + Shift + N**.

### Editing and selection

- **Copy** — **Ctrl + Shift + C** or select text (auto-copies on mouse release).
- **Paste** — **Ctrl + Shift + V**.
- **Find in scrollback** — **Ctrl + Shift + F**. Type to search; **Enter** / **Shift + Enter** for next / previous match. Matches are highlighted in the scrollback buffer.
- **Font size** — **Ctrl + +** / **Ctrl + -** to increase / decrease; **Ctrl + 0** to reset to default.
- **Keyboard control navigation** — **F6** enters the tab strip and session rail. **Tab** / **Shift + Tab** move through tabs, close buttons, rail entries and terminal panes in reading order, with a visible focus ring. **Enter** / **Space** activates the control; **Esc** or **F6** returns to typing in the shell. Selecting a terminal pane also returns to shell input. Ordinary **Tab** in the shell completes commands.

### Working directory tracking

Terminal emits OSC 7 escape sequences so new tabs inherit the current directory. If your shell does not emit OSC 7, new tabs open in `$HOME`.

## Settings

Open **Settings** from the launcher or the app menu.

![Settings in dark theme](design/reviews/settings-20261124-dark.png)

Panels include:

- **Display** — resolution, scale (1×, 1.25×, 1.5×, 2×), multi-monitor arrangement.
- **Network** — Wi-Fi networks, connect to hidden SSIDs.
- **Sound** — output device, volume, alert sounds.
- **Power** — screen blank timeout, suspend behaviour, lock-after delay.
- **Users** — add or remove accounts, change passwords.
- **Wallpaper** — choose from the built-in Obsidian collection (6 procedural SVGs at 3840×2160); changes persist across reboots.
- **Keyboard** — layout selection, input method.
- **About** — system information including the Sankasi OS version, kernel, and hardware summary.

## App Store

The **App Store** lists every application available from your configured apt repositories using AppStream metadata.

### Browse and install

1. Open **App Store** from the launcher.
2. Browse by category or use the search bar.
3. On an app page you see the description, screenshots, size, version, and source repository.
4. Click **Install**. A polkit prompt asks for your password; progress is shown inline. Errors are displayed clearly.

To install a local `.deb`, double-click it in **Files**. The App Store shows its
name, version, and installed size before you choose **Install**. An **Unverified
local package** warning appears unless the archive matches a package from a
configured repository. Installation uses PackageKit, with progress and errors
shown in the preview; **Close** leaves the package uninstalled.

### Updates

- Switch to the **Updates** tab to see available app and OS updates.
- Click **Update all** to apply everything at once, or update individual apps.
- Optional automatic security updates keep your system patched without manual intervention.

### Installed apps

- The **Installed** tab lists every app on your system with **Launch** and **Remove** actions.
- Removing an app uninstalls the `.deb` package through PackageKit/apt.

### Our repository

Sankasi OS ships its own signed apt repository (`sankasi.com`) added by default. OS and desktop updates reach every PC through the store automatically.

## Security and Permissions

When an app requests access to sensitive resources (files, camera, microphone, network), a consent dialog appears:

- **"Store, from Sankasi OS, wants to…"** — the app is from the official store and signed by the Sankasi OS Project.
- **"This app is not from Sankasi OS"** — the app was installed from a third-party source. Read the warning carefully before allowing.
- **Unsigned installers** trigger an additional warning: *"This program is not from Sankasi OS. Its installer can change system files."*

You can revoke permissions at any time in **Settings → Privacy** (when available).

## Remote Sharing

When someone is viewing or controlling your screen remotely, a persistent banner reads:

> **Sankasi Reach: someone is viewing this screen. Super+Escape ends it.**

Press **Super + Escape** to disconnect immediately.

## Shut Down and Restart

- Click the **app menu** (three lines) → **Shut Down…** or **Restart…**.
- Or use the power buttons on the greeter/login screen.
- Shutdown and restart screens show progress until the system powers off or reboots.

## Installing Sankasi OS from USB

To install Sankasi OS on a new machine, flash the hybrid ISO to a USB stick and boot from it. The installer walks you through disk selection, partitioning, user creation and optional LUKS encryption.

### Quick start

1. Download `sankasi-os-live.iso` and verify its SHA256 checksum against `sankasi-os-live.iso.sha256`.
2. Flash to a USB stick (4 GB minimum):
   ```bash
   sudo dd if=sankasi-os-live.iso of=/dev/sdX bs=4M status=progress conv=fsync
   sync
   ```
3. Boot the target machine from the USB stick (UEFI or legacy BIOS).
4. Follow the installer prompts. On first login the Welcome wizard runs once.

For full flashing instructions (Linux, macOS, Windows), verification steps and troubleshooting, see [docs/install-usb.md](install-usb.md).

## Getting Help

- **Website**: [https://sankasi.com](https://sankasi.com)
- **Bug reports**: [https://github.com/Sankasi/sankasi-os/issues](https://github.com/Sankasi/sankasi-os/issues)
- **In-app help**: open the app menu → **Help** for context-sensitive documentation.

---

*Sankasi OS is developed by the Sankasi OS Project. Internal build identifiers may still reference legacy names during the transition; see `docs/rename-plan.md` for details.*