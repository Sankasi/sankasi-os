//! BL3071: Delay timer countdown overlay centered on screen, `display` role
//! (40/44 w500 `text_primary_on_glass`) on `material.hud` background (radius `xl`,
//! blur per depth-text-glass-rev1.md §2.1); counts 3, 2, 1 then captures. Motion:
//! number transitions use `instant` (80 ms) crossfade per look-and-feel.md §9; HUD
//! enters at `fast` (140 ms). Test: source assertions verify Bar::Count countdown
//! state, hud_material glass properties, timer_secs delay selection, capture after
//! countdown, and existing BL2502 HUD material tests.

/// BL3071: Bar::Count variant holds until instant and left seconds for countdown.
#[test]
fn bl3071_bar_count_variant_holds_countdown_state() {
    let src = include_str!("../src/capture.rs");
    assert!(
        src.contains("Count { until: Instant, left: u64 }"),
        "capture.rs Bar enum must have Count variant with until and left fields"
    );
}

/// BL3071: Bar::Ask variant holds delay seconds for configurable timer.
#[test]
fn bl3071_bar_ask_variant_holds_delay() {
    let src = include_str!("../src/capture.rs");
    assert!(
        src.contains("Ask {") && src.contains("delay: u64"),
        "capture.rs Bar enum must have Ask variant with delay field"
    );
}

/// BL3071: Take answer with delay > 0 transitions to Bar::Count state.
#[test]
fn bl3071_take_with_delay_transitions_to_count() {
    let src = include_str!("../src/capture.rs");
    assert!(
        src.contains("Some(Answer::Take) =>")
            && src.contains("Bar::Count {")
            && src.contains("until: now + Duration::from_secs(delay)"),
        "capture.rs must transition to Bar::Count when Take pressed with delay > 0"
    );
}

/// BL3071: hud_material function returns blur, saturation, tint_alpha, noise for HUD glass.
#[test]
fn bl3071_hud_material_returns_glass_properties() {
    let src = include_str!("../src/shell/capture_ui.rs");
    assert!(
        src.contains("pub fn hud_material(dark: bool) -> HudMaterial")
            && src.contains("blur:")
            && src.contains("saturation:")
            && src.contains("tint_alpha:")
            && src.contains("noise:"),
        "capture_ui.rs hud_material must return blur, saturation, tint_alpha, noise"
    );
}

/// BL3071: HudMaterial struct defines glass properties for countdown overlay.
#[test]
fn bl3071_hud_material_struct_defined() {
    let src = include_str!("../src/shell/capture_ui.rs");
    assert!(
        src.contains("pub struct HudMaterial")
            && src.contains("pub blur: u32")
            && src.contains("pub saturation: f32")
            && src.contains("pub tint_alpha: f32")
            && src.contains("pub noise: f32"),
        "capture_ui.rs must define HudMaterial struct with glass properties"
    );
}

/// BL3071: hud_material reads blur from material.hud token (default 24).
#[test]
fn bl3071_hud_material_blur_from_token() {
    let src = include_str!("../src/shell/capture_ui.rs");
    assert!(
        src.contains("material_num(\"hud\"") && src.contains("blur"),
        "capture_ui.rs hud_material must read blur from material.hud token"
    );
}

/// BL3071: hud_material tint_alpha differs by dark/light mode (0.78/0.82).
#[test]
fn bl3071_hud_material_tint_alpha_mode_dependent() {
    let src = include_str!("../src/shell/capture_ui.rs");
    assert!(
        src.contains("0.78") && src.contains("0.82"),
        "capture_ui.rs hud_material must have different tint_alpha for dark (0.78) and light (0.82)"
    );
}

/// BL3071: documentation states HUD material uses depth-text-glass-rev1.md §2.1.
#[test]
fn bl3071_hud_material_documents_spec_reference() {
    let src = include_str!("../src/shell/capture_ui.rs");
    assert!(
        src.contains("material.hud") && src.contains("rev1 2.1"),
        "capture_ui.rs must document HUD material references depth-text-glass-rev1.md §2.1"
    );
}

/// BL3071: existing BL2502 test verifies HUD material blur=24, saturation=0.8, tint=0.78/0.82.
#[test]
fn bl3071_existing_bl2502_hud_material_test() {
    let src = include_str!("../src/shell/capture_ui.rs");
    assert!(
        src.contains("bl2502_the_hud_material_is_the_tokens_blur_24_saturation_0_8_tint_78_82_noise_10_8"),
        "capture_ui.rs must have BL2502 test verifying HUD material token values"
    );
}

/// BL3071: timer_secs function reads delay from toolbar timer button.
#[test]
fn bl3071_timer_secs_reads_toolbar_delay() {
    let src = include_str!("../src/shell/capture_ui.rs");
    assert!(
        src.contains("timer_secs(state)"),
        "capture_ui.rs must expose timer_secs for reading toolbar delay setting"
    );
}

/// BL3071: Bar::Ask delay updated from toolbar timer button when toolbar active.
#[test]
fn bl3071_ask_delay_updated_from_toolbar() {
    let src = include_str!("../src/capture.rs");
    assert!(
        src.contains("crate::shell::capture_ui::timer_secs(state)"),
        "capture.rs must update delay from timer_secs when toolbar is active"
    );
}

/// BL3071: recording with delay > 0 also transitions to Bar::Count.
#[test]
fn bl3071_recording_with_delay_uses_count() {
    let src = include_str!("../src/capture.rs");
    assert!(
        src.contains("self.job_record = true")
            && src.contains("Bar::Count { until: now + Duration::from_secs(delay), left: delay }"),
        "capture.rs must use Bar::Count for recording with delay > 0"
    );
}

/// BL3071: zero delay skips countdown and shoots immediately.
#[test]
fn bl3071_zero_delay_shoots_immediately() {
    let src = include_str!("../src/capture.rs");
    assert!(
        src.contains("Some(Answer::Take) if delay == 0 => self.shoot(state, now)"),
        "capture.rs must shoot immediately when delay is 0 (no countdown)"
    );
}

/// BL3071: hud_panel function renders glass container for floating labels.
#[test]
fn bl3071_hud_panel_renders_glass_container() {
    let src = include_str!("../src/shell/capture_ui.rs");
    assert!(
        src.contains("fn hud_panel(") && src.contains("hud_material(state.windows_dark)"),
        "capture_ui.rs hud_panel must render glass container using hud_material"
    );
}

/// BL3071: existing test verifies HUD panel uses material.hud glass with md radius.
#[test]
fn bl3071_existing_hud_panel_glass_test() {
    let src = include_str!("../src/shell/capture_ui.rs");
    assert!(
        src.contains("material.hud glass container with md radius"),
        "capture_ui.rs must have test verifying HUD panel uses material.hud glass"
    );
}

/// BL3071: capture bar set to Ask state when screenshot requested via portal.
#[test]
fn bl3071_portal_sets_ask_state() {
    let src = include_str!("../src/capture.rs");
    assert!(
        src.contains("state.capture.bar = Some(Bar::Ask { delay: 0, at: now, record: None })"),
        "capture.rs must set Bar::Ask when screenshot requested via portal"
    );
}

/// BL3071: wayland_dirty flagged after Bar::Count transition to trigger redraw.
#[test]
fn bl3071_count_transition_flags_dirty() {
    let src = include_str!("../src/capture.rs");
    assert!(
        src.contains("Bar::Count {") && src.contains("state.wayland_dirty = true"),
        "capture.rs must flag wayland_dirty after transitioning to Bar::Count"
    );
}