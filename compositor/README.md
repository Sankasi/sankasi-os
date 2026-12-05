# Sankasi OS Compositor

Own-shell Wayland compositor built on [Smithay](https://github.com/Smithay/smithay) 0.4.
Replaces KWin/Plasma as the session compositor for Sankasi OS, drawing shell
surfaces (wallpaper, top bar) and managing application windows with Mercury
chrome and tinted stacked shadows.

## Architecture

```
compositor/
├── src/
│   ├── main.rs          # Entry point: backend selection, signal handling
│   ├── lib.rs           # Public API for integration tests
│   ├── backend/         # DRM/KMS + GBM rendering backend
│   ├── shell/           # Layer surfaces (wallpaper, top bar,
│   │                    #   notification banners, Control Centre popover)
│   ├── window/          # XDG toplevel management, focus, stacking
│   └── input/           # Keyboard, pointer, touch event routing
├── Cargo.toml
└── README.md            # This file
```

Key design decisions are documented in [`docs/own-shell-architecture.md`](../docs/own-shell-architecture.md) (row 503).

## NVIDIA-only GPU Support (SC1)

The compositor supports NVIDIA-only systems (e.g. RTX 2060 with nvidia 550+
driver and `modeset=1`) where no Intel/AMD iGPU is present. The DRM/GBM/EGL
backend auto-detects `nvidia-drm` via sysfs and sets the required environment
variable before initializing libgbm:

| Variable | Value | Purpose |
|---|---|---|
| `GBM_BACKEND` | `nvidia-drm` | Tells libgbm to use NVIDIA's GBM backend instead of mesa's default, which cannot handle the proprietary nvidia-drm KMS driver. Set automatically by `init()` when the probed driver is `nvidia-drm`. |

### Prerequisites

- NVIDIA driver 550+ with kernel modesetting enabled (`nvidia-drm.modeset=1`)
- `/dev/dri/cardN` owned by the `nvidia-drm` driver (verified via `/sys/class/drm/cardN/device/driver`)
- `libgbm.so.1` with NVIDIA GBM support (shipped with the proprietary driver package)

### Manual override

If automatic detection does not trigger (e.g. unusual sysfs layout), set
`GBM_BACKEND=nvidia-drm` in the compositor's environment before launch.
The compositor will log `[sankasi-compositor] SC1: GBM_BACKEND=nvidia-drm`
on stdout when the NVIDIA path is selected.

### Backend selection priority

`probe_drm_device()` returns devices in this order:
1. `nvidia-drm` / `nvidia` (proprietary NVIDIA KMS)
2. `virtio_gpu` (VM guest GPU)
3. Other open-source drivers (`i915`, `amdgpu`, `radeon`, `simpledrm`, `vkms`)

Headless tests (`sc1_backend_selection_priority`, `sc1_gbm_backend_env_set_for_nvidia_driver`)
verify the selection logic without requiring physical hardware.

## Shell Surfaces

The compositor manages several layer surfaces that form the own-shell desktop:

| Surface | Module | Layer | Exclusive Zone | Description |
|---------|--------|-------|----------------|-------------|
| Wallpaper | `shell::wallpaper` | 0 | No | Full-output background image |
| TopBar | `shell::topbar` | 10 | Yes (height) | Clock, system tray, Control Centre trigger |
| Dock | `shell::dock` | 10 | Yes (height) | App launcher and running-app indicators |
| NotificationBanner | `shell::notification` | 4 | No | Transient top-right banners, auto-dismiss after 6s, max 5 visible |
| ControlCentre | `shell::control_centre` | 2 | No | Right-edge quick-settings popover (WiFi, BT, DND, brightness, volume) |
| Overview | `shell::overview` | 6 | No | Workspace switcher and window thumbnails |
| SpacesStrip | `shell::spaces_strip` | 6 | No | Horizontal workspace thumbnails at bottom of Overview |

### Notification Daemon (`shell::notification`)

Manages transient notification banners displayed at layer 4. Banners stack
vertically in the top-right corner with 8px gaps, auto-dismiss after 6 seconds,
and queue excess notifications when all 5 visible slots are full. User
interaction prevents auto-dismiss.

```rust
let mut daemon = NotificationDaemon::new();
let id = daemon.post(&mut state, "App".into(), "Hello".into(), None)?;
daemon.tick(&mut state); // auto-dismiss expired banners each frame
```

### Control Centre (`shell::control_centre`)

Right-edge popover at layer 2, anchored below the TopBar and above the Dock.
Provides quick toggles (WiFi, Bluetooth, Do Not Disturb, rotation lock),
brightness/volume sliders, and battery/network status. Dismissed by
click-outside or Escape.

```rust
let mut cc = ControlCentre::new();
cc.toggle(&mut state)?; // open if closed, close if open
cc.set_brightness(70);
cc.cycle_toggle("wifi"); // returns new ToggleState
```

## Prerequisites

- Rust toolchain (stable, ≥ 1.75)
- System libraries: `libdrm`, `libgbm`, `libinput`, `libxkbcommon`, `libwayland-server`
- On Debian/Ubuntu: `apt install libdrm-dev libgbm-dev libinput-dev libxkbcommon-dev libwayland-dev`

## Build

```sh
cd compositor
cargo build --features wayland
```

The `wayland` feature (enabled by default) pulls in Smithay, wayland-server,
wayland-protocols, DRM, GBM, input, and xkbcommon. A headless build without
Wayland is possible for unit tests only:

```sh
cargo build --no-default-features
```

### Build time target

Row 582 requires compositor builds in under 3 minutes with a warm cache.
The CI gate (`make cargo-compositor`) enforces fmt, clippy, and test together.

## Test

```sh
cd compositor
cargo test
```

Tests run without a display server. Integration tests that require a Wayland
socket are gated behind the `integration` feature and skipped in CI.

### CI gates

`make check` runs `cargo-compositor` which executes:

```sh
cd compositor && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Clippy warnings are errors. The gate is also listed in `ci/ci_watch.py`
DEFAULT_STEPS so the post-push daemon catches regressions.

## Run in the lab VM

The compositor session boots inside the Sankasi OS lab VM image. Use the
extended UI harness (row 583) for one-command boot with dual-resolution
screenshots and frame-time reporting:

```sh
python3 vmlab/ui_harness.py run \
  --compositor \
  --resolutions 1280x800,1920x1080 \
  --frame-times \
  --flows first_run,terminal_open,dock_launch
```

Flags:

| Flag | Purpose |
|------|---------|
| `--compositor` | Boot sankasi-compositor instead of Plasma/SDDM |
| `--resolutions WxH,...` | Take screenshots at each resolution |
| `--frame-times` | Measure compositor frame times (5 s sample) |
| `--flows F1,F2,...` | Limit to specific UI flows |
| `--base IMAGE` | Override base qcow2 (default: newest in ~/vmlab-images-w90/) |

Environment variables `VMLAB_BASE_IMAGE`, `VMLAB_DIR`, `VMLAB_SSH_PORT`,
`VMLAB_VNC_DISPLAY`, and `VMLAB_KEEP=1` control VM lifecycle. See
[`vmlab/ui_harness.py`](../vmlab/ui_harness.py) header for full reference.

### Manual VM boot

For ad-hoc debugging outside the harness:

```sh
# Inside the VM after SSH
export WAYLAND_DISPLAY=wayland-1
sankasi-compositor &
```

The compositor listens on `wayland-1` (not `wayland-0`) to avoid collision
with any residual Plasma session during transition.

## Debug

### Logging

Set `RUST_LOG` before launching:

```sh
RUST_LOG=sankasi_compositor=debug,smithay=info sankasi-compositor
```

Key log targets:

- `sankasi_compositor::shell` — layer surface creation and exclusive zones
- `sankasi_compositor::window` — XDG toplevel map/unmap/focus
- `sankasi_compositor::backend` — DRM mode setting and buffer swaps
- `sankasi_compositor::input` — keyboard/pointer routing decisions

### Frame-time profiling

The `--frame-times` flag in the UI harness calls
`sankasi-compositor --frame-times <duration>` over SSH. Output is one
millisecond value per line. When the binary does not support the flag it
prints `UNSUPPORTED` and the harness reports an empty list.

### QMP inspection

The UI harness exposes a QMP socket at `$VMLAB_DIR/qmp.sock`. Connect with:

```sh
socat - UNIX-CONNECT:$VMLAB_DIR/qmp.sock
{"execute": "qmp_capabilities"}
{"execute": "query-status"}
```

Useful for verifying the VM is running when SSH is unresponsive.

### Screenshot comparison

Baseline screenshots live in `docs/qa/w112-baselines/`. After a flow run,
results land in `docs/qa/w112-results/results.json` with SSIM scores.
Regenerate baselines after intentional visual changes:

```sh
python3 vmlab/ui_harness.py run --compositor --update-baseline
```

## Planned features

- Depth-stacked window overview (compositor-level effect rendered by engine)
- Widget columns (left: weather/events/markets/news; right: live resources)
- Floating glass dock with real thickness
- Frosted glass top bar
- Calm hero wallpaper
- Mercury window chrome + tinted stacked shadows
- Frame-time reporting vs Plasma baseline

## Non-goals

- No Windows/Edge/Office/Apple iconography or bar styling
- No blue-violet palette; keep neutral large surfaces and contrast rules
- No garbled text or low-contrast glass-on-bright-wallpaper

## Related rows

| Row | Description | Status |
|-----|-------------|--------|
| 503 | Own-shell architecture doc | done |
| 504 | Compositor spike (this crate) | done |
| 578 | Shell surfaces with exclusive zones | done |
| 581 | Qt/Chromium Wayland smoke test | done |
| 582 | Cargo fmt/clippy/test gates | done |
| 583 | Lab VM harness extension | done |
| 586 | Notification daemon + Control Centre surfaces | unclaimed |
| 588 | Plasma removal inventory | unclaimed |

Update this table after each core row lands.