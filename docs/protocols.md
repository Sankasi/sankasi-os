# Protocol Coverage Table (BL65)

Globals advertised by the Sankasi OS compositor vs what major toolkits bind.
Source: `wayland_socket.rs` global creation + smithay delegate macros.

## Advertised Globals

| Global | Version | Source | Notes |
|--------|---------|--------|-------|
| wl_compositor | 4+ | smithay CompositorState | Core surface/buffer management |
| wl_shm | 1+ | smithay ShmState | Shared memory buffers |
| wl_seat | 7+ | smithay SeatState | Keyboard, pointer, touch |
| zwp_tablet_manager_v2 | 1 | smithay TabletManagerState + wayland_tablet.rs | Native pen/eraser proximity, tip/buttons, pressure, tilt and supported axes (BL553) |
| wl_output | 4+ | smithay Output | Display mode/scale info |
| xdg_wm_base | 1+ | smithay XdgShellState | Toplevel/popup windows |
| xdg_activation_v1 | 1 | smithay XdgActivationState | Window activation tokens |
| zxdg_decoration_manager_v1 | 1 | smithay XdgDecorationState | Server-side decorations |
| wp_presentation | 1 | smithay PresentationState | Frame timing feedback |
| zwp_linux_dmabuf_v1 | 4 | smithay DmabufState | GPU buffer import (dev scope) |
| wp_linux_drm_syncobj_manager_v1 | 1 | smithay DrmSyncobjState | Explicit sync (conditional on /dev/dri) |
| ext_idle_notifier_v1 | 1 | direct create_global | Idle notification |
| zwp_idle_inhibit_manager_v1 | 1 | direct create_global | Prevent screen sleep |
| zwp_text_input_manager_v3 | 1 | smithay TextInputManagerState | IME text input |
| zwp_input_method_manager_v2 | 1 | smithay InputMethodManagerState | Input method (trusted only) |
| zwlr_layer_shell_v1 | 4 | smithay WlrLayerShellState | Shell surfaces (trusted filter) |
| ext_foreign_toplevel_list_v1 | 1 | smithay ForeignToplevelListState | Window list (trusted filter) |
| zwlr_foreign_toplevel_manager_v1 | 3 | toplevel_mgmt::create_global | Window states/requests (trusted filter) |
| sankasi_workspace_manager_v1 | 2 | workspace_mgmt::create_global | Workspace switching (trusted filter) |
| sankasi_toolbar_manager_v1 | 1 | toolbar_mgmt::create_global | Toolbar protocol (trusted filter) |
| sankasi_vibrancy_manager_v1 | 1 | vibrancy_mgmt::create_global | Frosted regions of a window (sidebars): the compositor draws the material under the app's pixels |
| sankasi_motion_manager_v1 | 1 | direct create_global | Animation control |
| sankasi_transition_manager_v1 | 1 | direct create_global | Sheaf transitions: the client declares, the compositor plays (BL1778) |
| sankasi_a11y_manager_v1 | 1 | direct create_global | Accessibility tree |
| sankasi_inspector_v1 | 1 | direct create_global | Debug inspection (trusted filter) |
| wl_data_device_manager | 1 | smithay DataDeviceState | Clipboard/drag-and-drop |

## Missing Globals (Required by Toolkits)

These globals are **not** currently advertised but are required by major toolkits:

| Global | Required By | Impact | Owner |
|--------|-------------|--------|-------|
| wp_viewporter | GTK4, Firefox | Viewport scaling; apps render at wrong size without it | **UNASSIGNED** |
| wp_fractional_scale_v1 | GTK4, Qt6 | Fractional DPI scaling; blurry output without it | BL62 (pc1-greeter) |
| zxdg_output_manager_v1 | GTK3, GTK4, Qt6 | Logical output geometry; wrong window positioning | BL62 (pc1-greeter) |
| wl_subcompositor | GTK3, Qt6, Firefox | Sub-surface composition; complex widgets fail | dev (scope note) |

## Toolkit Requirements Matrix

| Global | GTK3 | GTK4 | Qt6 | Firefox | Status |
|--------|------|------|-----|---------|--------|
| wl_compositor | ✅ | ✅ | ✅ | ✅ | Advertised |
| wl_shm | ✅ | ✅ | ✅ | ✅ | Advertised |
| wl_seat | ✅ | ✅ | ✅ | ✅ | Advertised |
| wl_output | ✅ | ✅ | ✅ | ✅ | Advertised |
| xdg_wm_base | ✅ | ✅ | ✅ | ✅ | Advertised |
| wl_subcompositor | ✅ | ⚠️ | ✅ | ✅ | **MISSING** (dev) |
| zxdg_output_manager_v1 | ✅ | ✅ | ✅ | ⚠️ | **MISSING** (BL62) |
| wp_viewporter | ❌ | ✅ | ⚠️ | ✅ | **MISSING** |
| wp_fractional_scale_v1 | ❌ | ✅ | ✅ | ⚠️ | **MISSING** (BL62) |
| xdg_activation_v1 | ❌ | ✅ | ✅ | ❌ | Advertised |
| zxdg_decoration_manager_v1 | ✅ | ✅ | ✅ | ❌ | Advertised |
| zwp_linux_dmabuf_v1 | ⚠️ | ✅ | ✅ | ✅ | Advertised (dev) |
| wp_presentation | ❌ | ✅ | ⚠️ | ✅ | Advertised |
| zwp_text_input_manager_v3 | ✅ | ✅ | ✅ | ❌ | Advertised |

Legend: ✅ = binds and works, ⚠️ = optional/degraded, ❌ = does not use

## Test

`compositor/tests/bl65_protocol_coverage.rs` connects as a real Wayland client,
enumerates all advertised globals via `wl_registry`, and asserts that every
global marked "Advertised" above is present. When a required global is missing,
the test fails with a message naming the toolkit that needs it.