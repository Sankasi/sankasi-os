# Sankasi OS Architecture

A short reference for builders: what the crates do, how the processes and sockets fit together, which protocols extend Wayland, where configuration lives, and how a frame reaches the screen.

## Crates

| Crate | Role |
|---|---|
| `compositor` | The Wayland compositor: input, window management, SSD, rendering, DRM/KMS output. The single long-lived process that owns the display. |
| `compositor/decode` | Out-of-process JSON/a11y-tree parser (CG6 sandbox). The compositor never parses untrusted JSON in its own address space. |
| `compositor/desktop-actions` | D-Bus service for desktop actions (show-desktop, workspace switch) consumed by shell surfaces. |
| `apps/*` | First-party applications: `files`, `greeter`, `hub`, `installer`, `launcher`, `notifications`, `settings`, `store`, `terminal`, `welcome`. Each is a separate binary launched by the launcher or greeter. |
| `crates/motion` | Motion registry and transition planner. Reads `design/tokens.json` motion events; produces duration/curve plans consumed by the compositor's window animation system. |
| `crates/pane` | Tiling/snap zone geometry and tile picker layout. Pure computation, no rendering. |
| `crates/sankasi-ui` | Theme tokens, icon atlas, font loading, shared UI primitives used by apps and the compositor's shell surfaces. |
| `crates/sankasi-toolkit` | App SDK: window chrome helpers, toolbar protocol bindings, theme access for first-party apps. |
| `crates/caller-identity` | Identifies the calling process (PID → app_id) for permission and trust decisions. |
| `crates/permissions` | Permission store: consent questions, grant/revoke logic, D-Bus interface. |
| `crates/prewarm` | App prewarm daemon: keeps specified apps warm in memory per `desktop.json` `prewarm.apps`. |
| `crates/system-objects` | Shared system object definitions (display modes, accessibility state) passed between compositor and shell via D-Bus. |
| `crates/tessera` | Tiling engine: split layouts, seam legality, workspace overview geometry. |
| `crates/theme-service` | D-Bus theme service: live theme switching, accent colour, font size propagation to running apps. |
| `shell/top-bar-native` | The top bar shell surface: clock, status indicators, bell popover, running-app icons. Runs as a layer-shell client of the compositor. |

## Processes and Sockets

```
┌─────────────────────────────────────────────────────────┐
│ sankasi-compositor │
│ (single process: event loop, input, render, DRM/KMS) │
│ │
│ ┌──────────────┐ ┌──────────────┐ ┌───────────────┐ │
│ │ launch.sock │ │inspect.sock │ │ ai-control │ │
│ │ (app launch) │ │(test/diag) │ │ .sock (AI) │ │
│ └──────┬───────┘ └──────┬───────┘ └───────┬───────┘ │
│ │ │ │ │
│ ┌──────▼─────────────────▼───────────────────▼───────┐ │
│ │ Wayland display socket │ │
│ │ $XDG_RUNTIME_DIR/wayland-0 │ │
│ └──────┬──────────────────┬──────────────────┬───────┘ │
└─────────┼──────────────────┼──────────────────┼──────────┘
 │ │ │
 ┌──────▼──────┐ ┌──────▼──────┐ ┌──────▼──────┐
 │ top-bar │ │ apps/* │ │ greeter / │
 │ (layer-sh) │ │ (xdg-tl) │ │ lock-screen │
 └─────────────┘ └─────────────┘ └─────────────┘
```

| Socket | Path | Purpose |
|---|---|---|
| Wayland display | `$XDG_RUNTIME_DIR/wayland-0` | All client connections: xdg-shell, layer-shell, wlr-layer-shell. |
| Launch socket | `$XDG_RUNTIME_DIR/sankasi/launch.sock` | `sankasi-open --run` sends app launch requests; compositor tracks timing and startup feedback. Mode 0600. |
| Inspect socket | `$XDG_RUNTIME_DIR/sankasi/compositor.sock` | Test/diagnostic JSON report of all windows, bands, focus state. Only created when `/etc/sankasi/test-input` exists. Mode 0600. |
| AI control socket | `$XDG_RUNTIME_DIR/sankasi-ai-*.sock` | Engine ↔ compositor bridge for AI pointer, window queries. Timestamp-named; mapped via sidecar JSON. |
| Picker door | `$XDG_RUNTIME_DIR/sankasi/picker.sock` | Colour/region picker IPC for screenshot and accessibility tools. |
| D-Bus session bus | Standard session bus | Theme service, permissions, desktop actions, system objects. |

## Protocols

Sankasi extends standard Wayland with four custom protocols (XML in `compositor/protocols/`):

| Protocol | Purpose |
|---|---|
| `sankasi-toolbar-v1` | App-declared toolbar actions rendered in the compositor's title bar. |
| `sankasi-workspace-v1` | Workspace enumeration, switch requests, virtual desktop create/destroy. |
| `sankasi-motion-v1` | Client declares motion preferences; compositor returns resolved duration/curve for consistent animation timing. |
| `sankasi-a11y-v1` | Accessibility tree submission (DG15/DG16), inspector binding for trusted clients only. |

Standard protocols used: `xdg-shell` (toplevels, popups), `wlr-layer-shell` (top bar, dock, overlays), `xdg-decoration` (SSD/CSD negotiation), `fractional-scale-v1`, `viewporter`, `linux-dmabuf`, `presentation-time`, `xdg-activation`.

## Configuration Files

| File | Read by | Purpose |
|---|---|---|
| `~/.config/sankasi/desktop.json` | Compositor (live, polled every 1–5 s) | Theme, accent, font size, reduce-motion, reduce-transparency, increased-contrast, night-light schedule, prewarm apps, window button side. |
| `~/.config/sankasi/terminal.json` | `sankasi-terminal` | Font family/size, scrollback lines, cursor style, colour scheme. |
| `~/.config/sankasi/compositor.env` | Compositor (at startup) | `KEY=VALUE` environment overrides (`RUST_LOG`, `SANKASI_IDLE_WAIT_MS`, etc.). |
| `/etc/sankasi/test-input` | Compositor (at startup) | Gate file: when present, enables inspect socket and test input injection. |
| `design/tokens.json` | Build-time + runtime | Single source of truth for colours, spacing, radii, motion events, chrome geometry. Apps read via `sankasi-ui`; compositor reads directly. |
| App manifests (`manifest.json`) | Compositor (per app_id) | Per-app chrome toggle, default window size, activation policy, category. Bundled in each app's install. |

## How a Frame Is Made

1. **Event dispatch.** The calloop event loop drains libinput events, Wayland client requests, D-Bus messages, and timer ticks. Input events are collected into `CollectedEvent` vecs and routed through `InputSeat::route()`.

2. **State mutation.** Window geometry changes (snap, maximize, drag), motion tick (`windows::motion::tick_at`), retained shell surface enter/exit animations, and consent dialog fade are all advanced. `wayland_dirty` is set when any visible state changed.

3. **Composition decision.** If nothing changed and no frame callback is pending, the compositor skips rendering (idle frame). Otherwise it proceeds to render.

4. **Render pass.** For each output:
 - Shell surfaces (top bar, dock) are drawn first via their layer-shell buffers.
 - Windows are drawn back-to-front: shadow → border/ring → title bar (SSD via `ssd_paint::draw_ssd_at`) → client buffer (shm copy or dmabuf blit).
 - Overlays (switcher, tile picker, consent dialog, snap preview) are drawn on top.
 - Motion snapshots are composited for animating windows at their interpolated pose.

5. **Present.** The composed buffer is submitted to DRM/KMS via atomic commit (GPU path) or written to the DRM dumb buffer (CPU fallback path). On success, `frame_done` callbacks are sent to all client surfaces that contributed to the presented frame.

6. **Frame feedback.** Clients receive `wl_callback.done` with the presentation timestamp, driving their next buffer commit. The cycle repeats at the output's refresh rate (typically 60 Hz).

The CPU composition path is the reference implementation; the GPU path (EGL/GLES) accelerates the same pipeline and falls back to CPU on failure. Both paths produce identical pixel output, verified by render tests in `compositor/tests/`.