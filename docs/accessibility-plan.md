# Accessibility plan (BL860)

## What works today
- One focus ring for every app: `sankasi_toolkit::focus::draw_focus_ring_rect` (2 px, rounded, inset in the control, `focus_ring` token, sharp at any scale). `FocusManager` gives Tab / Shift+Tab / arrows / Enter / Space / Esc (`Moved`, `Activated`, `Dismissed`). Settings uses it; Files, Store, Terminal and the bar popovers do not yet.
- Settings > Accessibility switches (`~/.config/sankasi/desktop.json`: `reduce_motion`, `reduce_transparency`, `increased_contrast`, `large_text`) reach every toolkit app live through `sankasi_ui::theme::current_theme()` (`Theme::with_a11y`): instant hover, solid surfaces, hc_dark / hc_light palettes (text 7:1, tested), UI text scale 1.5.
- Text contrast: `crates/sankasi-ui/tests/text_contrast_audit.rs` holds every atlas theme to 4.5:1 for text tokens on every surface and 3:1 for accent and focus ring.

## Keyboard semantics (all apps)
Tab / Shift+Tab move through enabled controls in tab order and wrap; arrows move like Tab inside lists; Enter and Space activate; Esc closes the innermost popover or dialog, and with none open does nothing (an app never quits on Esc). The ring shows only after a key was used, never after a mouse click.

## AT-SPI export
Built: `crates/sankasi-a11y` makes the tree (step 1) and serves it as the AT-SPI provider (step 2: `provider.rs`, Files and Store), verified against `atspi-constants.h` and a python3-gi client in a private session. Not built: the shell's own tree (step 3), `ChildrenChanged`/text/value interfaces, Settings, Terminal, a the test machine check with Orca.

### Plan
1. Each toolkit app keeps a semantic tree beside the pixels: `AccessibleNode { id, role, name, description, state (focused, checked, disabled, expanded), rect, children }`, filled by the same code that registers a `FocusManager` target (a target gets a role and a name when registered, so a control without an accessible name fails a test).
2. A `sankasi-a11y` crate serves it on the session bus as `org.a11y.atspi.Accessible` / `Component` / `Action` objects (zbus), registered with the AT-SPI registry (`org.a11y.atspi.Registry`) at app start, with `Object:StateChanged:focused` events when `FocusManager` moves.
3. The compositor's top bar and popovers publish the same tree for the shell; the compositor already holds focus-domain state in `compositor/src/accessibility`.
4. Verification: a test app reads the tree over D-Bus (`busctl`/zbus client) and checks every focus target has a role and a non-empty name; the test machine check with Orca once the tree exists.
Order of work: names on focus targets (cheap, also drives a lint), then the crate and D-Bus objects for Settings as the pilot, then Files / Store / Terminal.
