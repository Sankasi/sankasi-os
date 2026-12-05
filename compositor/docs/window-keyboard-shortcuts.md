# Window keyboard shortcuts (WN6)

Every window keyboard shortcut the compositor handles, with its evdev keycode, required modifiers, and the action it performs. These are dispatched in `src/input/mod.rs` before any key reaches the focused client.

| Shortcut | Evdev keycode | Modifiers | Action | State field / function |
|---|---|---|---|---|
| Super+Left | 105 (`KEY_LEFT`) | Super only | Snap focused window to left half | `pending_snap → SnapRequest::Left` |
| Super+Right | 106 (`KEY_RIGHT`) | Super only | Snap focused window to right half | `pending_snap → SnapRequest::Right` |
| Super+Up | 103 (`KEY_UP`) | Super only | Maximize focused window | `pending_snap → SnapRequest::Maximize` |
| Super+Down | 108 (`KEY_DOWN`) | Super only | Restore focused window (un-maximize) | `pending_snap → SnapRequest::Restore` |
| Super+D | 32 (`KEY_D`) | Super only | Toggle show desktop (minimise all / restore) | `windows::show_desktop_toggle` |
| Alt+F4 | 62 (`KEY_F4`) | Alt only | Close focused window (no confirmation) | `pending_close_windows` |

## Constraints

- **Super+arrows require a focused window.** Without one the key is dropped (`KeyAction::NoFocus`).
- **Super+arrows are refused while the Overview package surface is open** (TS12): maximizing or tiling during overview transit leaves the compositor unresponsive because the focused window is in an invalid state for layout changes.
- **Alt+F4 requires a focused window.** Without one the key returns `KeyAction::NoFocus`.
- **All shortcuts consume the key** (`KeyAction::Dispatched`) so it never reaches the focused client.
- **Super alone (any other key)** opens Home for the bottom Ask Sankasi composer (owner priority 20 Nov).
- **Super+A/N/Tab** toggle Control Centre / Notification Centre / Overview package surfaces respectively; these are not window shortcuts and are documented separately.

## Test coverage

Each shortcut has a dedicated test in `tests/window_keyboard_shortcuts_wn6.rs`:

| Test | Shortcut verified |
|---|---|
| `super_left_snaps_focused_window` | Super+Left → `SnapRequest::Left` |
| `super_right_snaps_focused_window` | Super+Right → `SnapRequest::Right` |
| `super_up_maximizes_focused_window` | Super+Up → `SnapRequest::Maximize` |
| `super_down_restores_focused_window` | Super+Down → `SnapRequest::Restore` |
| `super_d_toggles_show_desktop` | Super+D → `show_desktop` toggled |
| `alt_f4_closes_focused_window` | Alt+F4 → `pending_close_windows` |
| `super_arrow_without_focus_is_noop` | Super+arrow with no focus → no snap queued |
| `alt_f4_without_focus_is_noop` | Alt+F4 with no focus → no close queued |
| *(overview refusal)* | Super+arrow while Overview open → no snap queued (TS12; e2e/the test machine only — `package_surfaces::is_open` reads PID files from `$XDG_RUNTIME_DIR` and verifies `/proc/{pid}/cmdline`, which cannot be simulated in unit tests) |