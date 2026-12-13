# Motion audit (26 Nov)

Sources: `docs/design/look-and-feel.md` section 9 (tokens instant 80, fast 140, base 220, slow 360 ms; standard curve
cubic-bezier(0.2, 0.8, 0.2, 1); Reduce motion makes every duration 0 ms) and the owner's motion document
`$HOME/sankasi/motion` (the atlas and recipes). Code: the shell registry `crates/motion/data/motion.json`
(copied into `design/tokens.json` `motion.sankasi.events`), read by the compositor (`windows/motion.rs`, `shell/*`), the
top bar (`shell/top-bar-native/src/motion.rs`) and the notifications app. **Precedence (owner rule 26 Nov: "follow the design doc, never ask which wins"):** `docs/design/look-and-feel.md` is the spec
over any other document, the motion PDF included. Where it names a value, that value is the one in force. For close
(instant 80), minimize and restore (base 220) and focus (fast 140) the registry already holds look-and-feel's values, so
nothing changed in code and those rows are marked **l&f wins** (the PDF's 155 / 260 / 230 / 130 ms are not used).
Look-and-feel also named three things the registry had from the PDF: workspace switch (base 220, was 280), dialog enter (slow
360, was 180) and Reduce motion (all durations 0 ms, was 90 to 110 ms fades). All three are now flipped (see Open for how
Reduce motion maps) and the motion crate's expectations were corrected to the spec values.

The "Registry" column is checked against `design/tokens.json` by the test
`the_motion_audit_table_matches_the_registry` (compositor, `windows/motion_tests.rs`): a row that drifts from the registry
fails.

| Event | Transition | Doc | Registry | Code | Test | Status |
|---|---|---|---|---|---|---|
| `window.open` | Window open | PDF 220 ms emphasized (scale 0.975, +12 px, alpha); l&f base 220; 26 Nov request: scale 0.94 and a soft spring | 220 ms | `windows/motion.rs` Kind::Open | `window_motion_reads_the_motion_document_tokens`, `a_window_opens_with_its_first_buffer_...` | OK |
| `window.close` | Window close | PDF 155 ms; l&f instant 80 ms | 80 ms | Kind::Close | `window_motion_reads_the_motion_document_tokens` | **l&f wins** (80 ms; PDF 155 not used) |
| `window.minimize` | Minimize to the bar icon | PDF 260 ms; l&f base 220 | 220 ms | Kind::Minimize, tether to the icon rect | motion_tests (minimize) | **l&f wins** (220 ms; PDF 260/230 not used) |
| `window.restore` | Restore from the icon | PDF 230 ms; l&f base 220 | 220 ms | Kind::Restore | motion_tests (restore) | **l&f wins** (220 ms; PDF 260/230 not used) |
| `window.maximize` | Maximize / unmaximize | PDF 230 ms | 230 ms | Kind::Morph | `window_motion_reads_the_motion_document_tokens` | OK |
| `window.snap` | Snap / tile settle | BL1275 owner assignment: 220 ms standard; BL5322 (defect/44-snap-preview-settled): 400 ms so captures show the settle | 400 ms | Kind::Snap (direct tile + Wayland snap dispatcher) | `a_snap_uses_the_snap_event_not_the_maximise_one`, `bl1275_real_snap_restore_is_220ms_standard_and_retarget_continuous` | **fixed**: input dispatcher no longer overwrites snap with the 230 ms maximize event; geometry restore has its own 220 ms path |
| `window.snap_preview` | Drop-zone preview grows | PDF 125 ms; BL1367 look-and-feel section 9: fast 140 | 140 ms | `shell/mod.rs` preview block, `motion::snap_preview_progress` (grows from 92 % and transparent; frame-pixel coordinates fixed) | `the_snap_preview_grows_in_over_its_event_and_is_instant_when_reduced` | **fixed** |
| `window.focus` | Focus ring and border, shadow depth | PDF 130 ms; l&f fast 140 | 140 ms | `windows/mod.rs` set_focus, `ssd::focus_progress`; shadow eases with it (`shadow_focus_mix`) | `the_shadow_eases_between_unfocused_and_focused_depth_over_the_focus_fade` | **l&f wins** (140; PDF 130 not used); shadow ease added |
| `workspace.switch` | Workspace switch | PDF 280 ms, 12 % travel; l&f base 220 | 220 ms | `windows/mod.rs` workspace_switch_progress | workspace tests in `windows` | **l&f wins** (220 ms; PDF 280 not used) |
| `overview.enter` | Overview enter | PDF 230 ms | 230 ms | `windows::start_overview_motion` | overview motion tests | OK |
| `overview.exit` | Overview exit | PDF 220 ms | 220 ms | same | same | OK |
| `switcher.select` | Alt+Tab pill | PDF 120 ms | 120 ms | `shell/switcher.rs` pill_progress | switcher tests (`pill_progress`) | OK |
| `shell.popover.open` | Popover open | l&f fast 140 ms (fade + 4 px) | 140 ms | top bar `motion.rs`, `draw::apply_popover_motion` | `bl711_popover_motion_fades_and_shifts_the_drawn_popup`, motion.rs registry test | OK |
| `shell.popover.close` | Popover close | l&f instant 80 ms | 80 ms | same | same | OK |
| `dialog.enter` | Permission dialog enter | PDF 180 ms, 8 px, 0.985; l&f slow 360 | 360 ms | `shell/system_dialog.rs`, `consent.rs` | system_dialog tests | **l&f wins** (360 ms; PDF 180 not used) |
| `dialog.exit` | Permission dialog exit | PDF 135 ms | 135 ms | same | same | OK |
| `toast.enter` | Notification toast in | PDF 180 ms, fade + 8 px from the edge, no sliding across the desktop | 180 ms | `apps/notifications` `toast_slide_x`, `toast_fade`, `card_alphas` | `toast_enter_is_180ms_8px_and_a_fade_per_the_motion_document`, `toast_card_starts_8px_right_and_transparent_and_settles_in_180ms` | **fixed**: BL687 slid the whole card (380 px) in 200 ms |
| `toast.exit` | Notification toast out | PDF 135 ms fade, then collapse | 135 ms | `apps/notifications` `NotificationStore::display_toasts` (a closed toast stays in its slot, fading), `toast_exit_alpha`, `card_alphas_with_exit` | `a_closed_toast_fades_out_in_its_slot_for_135ms`, `toast_exit_fades_135ms_and_is_instant_when_reduced` | **fixed** |
| `overlay.level` | Volume / brightness / workspace OSD | PDF: overlay opacity changes smoothly | 120 ms | `shell/mod.rs` draw_level_osd, `state::osd_opacity`; keeps frames coming (`osd_fading`) | `the_osd_fades_in_and_out_over_overlay_level_and_is_instant_when_reduced`, `volume_and_brightness_osd_pills_are_drawn_and_fade` | **fixed**: the pills switched on and off; the brightness OSD was never drawn at all |
| `session.lock` | Lock screen in | PDF 120 ms, privacy overlay first | 120 ms | `windows/motion.rs` draw_windows opaque privacy overlay (MO39), immediate by design | motion tests of the session lock | OK (the overlay is up at once, within the 120 ms budget) |
| `session.login` | Lock screen out (login success) | PDF 250 ms (BL3570, 1 Dec: the base token, 220 ms, is what the compositor and the registry use), windows visible at once | 220 ms | `state::session_fade_alpha`, `shell::draw_session_fade`, started by `motion::tick_at` | `the_session_overlay_fades_for_login_sleep_and_wake`, `a_finished_lock_starts_the_unlock_fade_and_draws_the_black_overlay` | **fixed**: the lock vanished at once |
| `session.sleep` | Sleep fade out | PDF 150 ms after the session is protected | 150 ms | `SleepWakeState::FadingOut` now drawn as the black overlay | `the_session_overlay_fades_for_login_sleep_and_wake` | **fixed**: the state machine ran but nothing was drawn |
| `session.wake` | Wake fade in | PDF 200 ms | 200 ms | `SleepWakeState::WakingUp` drawn the same way | same | **fixed** |
| `quick_settings` | Quick settings reveal | PDF 180 ms, 8 px | 180 ms | `shell/retained.rs` | retained tests | OK |
| `menu.context` | Context menu (the title bar toolbar menu) | PDF 115 ms, scale 0.985 + alpha | 115 ms | `shell/toolbar_menu.rs` fade, `motion::menu_progress` | `the_toolbar_menu_fades_in_over_menu_context` | **fixed** (alpha only; the 0.985 scale is not applied) |
| `window.tab_group` | Tab indicator slide | PDF 140 ms | 140 ms | Terminal `TabManager::indicator_pos` (the active pill slides) | `the_tab_indicator_slides_between_tabs_over_140ms` | **fixed** for the Terminal (Files tabs not done) |
| `workspace.create` | New virtual desktop tile | PDF 170 ms | 170 ms | `windows/motion.rs` Kind::VirtualDesktopCreate | motion tests | OK |
| `monitor.handoff` | Multi-monitor handoff | PDF 180 ms | 180 ms | Kind::MonitorHandoff | motion tests | OK |
| `workspace.move_app` | Move app to workspace | PDF 250 ms | 250 ms | Kind::WorkspaceMove | motion tests | OK |

## Reduced motion

`reduced_motion_is_instant_or_a_short_fade_for_every_event` checks every registry event: under Reduce motion no plan lasts
more than 110 ms, and an event whose reduced mode is `instant` or `static` lasts 0 ms. Added in this audit: the OSD is on or
off with no fade, the unlock overlay fades for 90 ms (the registry's reduced form), sleep and wake have no overlay fade, a
toast appears in place at full opacity.

## Open

- Flipped to the look-and-feel values (26 Nov): `workspace.switch` 220 ms and `dialog.enter` 360 ms in the registry and
  `design/tokens.json`; Reduce motion (the OS switch) is 0 ms for every event (`crates/motion/src/lib.rs` plan(): os_reduce is
  instant; the registry's `reduced` fades stay as the Minimal preset's, battery saver and weak GPUs); `css.reduced_fade_ms` 0.
  The motion crate's tests were corrected to those values (and each keeps a Minimal-preset fade assertion).
- `dialog.exit` (135 ms) and `window.close` (80 ms) are dismissals; the documents make a dismiss shorter than its appearance
  (close 80 ms vs open 220 ms, look-and-feel §9). MO49's consistency check therefore compares dismissals (close, exit,
  collapse; 80-220 ms, median 135) with each other and appearances with theirs; no duration was changed (27 Nov, BL827).
  The look-and-feel document still sets no dialog exit value; 135 ms stays the PDF value.
- `menu.context` has no scale step; `window.tab_group` is done in the Terminal only; the toast collapse after its fade is a
  jump, not an animation.
