//! BL1251: exact duration copy and the actual Power pane's row/card/action geometry.
use super::*;

struct PowerFixture;
impl PowerFixture {
    fn new(battery: bool, history: bool) -> Self {
        let pm = crate::power::FakePowerManager::new().with_battery(crate::power::BatteryState {
            present: battery,
            percent: 72,
            charging: false,
            time_remaining: None,
        });
        crate::power::install_fake_power(pm);
        crate::power::remove_fake_battery_history();
        let mut charge = crate::power::ChargeHistory::default();
        if history {
            crate::power::install_fake_battery_history(crate::power::BatteryHistory::synthetic(
                90, 72, 8, 3600,
            ));
            for (i, percent) in [90, 85, 80, 75, 72].into_iter().enumerate() {
                charge.push(crate::power::ChargeSample {
                    timestamp: 1000 + i as u64,
                    percent,
                    charging: false,
                });
            }
        }
        crate::power::save_charge_history(&charge).unwrap();
        crate::tenv::set_var(
            "SANKASI_TEST_SERVICE_POWERPROFILESCTL",
            "/nonexistent/bl1251",
        );
        crate::desktop_config::update(|cfg| {
            // The live ladder's minimum gaps create exactly the review's 120/125 case.
            cfg.dim_timeout_secs = 120;
            cfg.dpms_timeout_secs = 125;
            cfg.idle_lock_timeout_secs = 130;
            cfg.suspend_timeout_secs = 135;
        })
        .unwrap();
        Self
    }
}
impl Drop for PowerFixture {
    fn drop(&mut self) {
        crate::power::remove_fake_power();
        crate::power::remove_fake_battery_history();
        crate::tenv::remove_var("SANKASI_TEST_SERVICE_POWERPROFILESCTL");
    }
}

#[test]
fn bl1251_duration_labels_keep_precision_and_use_largest_units() {
    for (seconds, expected) in [
        (0, "Never"),
        (1, "1 second"),
        (59, "59 seconds"),
        (60, "1 minute"),
        (61, "1 minute 1 second"),
        (120, "2 minutes"),
        (125, "2 minutes 5 seconds"),
        (3599, "59 minutes 59 seconds"),
        (3600, "1 hour"),
        (3601, "1 hour 1 second"),
        (3660, "1 hour 1 minute"),
        (3725, "1 hour 2 minutes 5 seconds"),
        (7200, "2 hours"),
        (86400, "24 hours"),
        (u64::MAX, "5124095576030431 hours 15 seconds"),
    ] {
        assert_eq!(
            hits::idle_lock_label(seconds),
            expected,
            "{seconds} seconds"
        );
    }
}

fn hit(action: Act) -> hits::Hit {
    hits::all()
        .into_iter()
        .find(|h| h.act == action)
        .expect("real Power control")
}

/// BL2597: the Power pane card holds every row it draws, including Wake on USB
/// mouse (BL2484). Before this fix the card was one row short on laptop, which
/// drew the USB mouse toggle below the card boundary and pushed Restore session
/// 36 px too low. This test asserts the card height equals 11 rows on laptop
/// (9 base + dual lid + USB mouse wake) and that Restore session starts at the
/// expected offset from the card bottom.
#[test]
fn bl2597_power_card_includes_usb_mouse_wake_row() {
    let _fixture = PowerFixture::new(true, false); // laptop, no history
    hits::clear();
    reset_animations();
    reset_content_bottom();
    SPACING_LOG.with(|l| *l.borrow_mut() = Default::default());
    let mut font = FontCache::new(13.0);
    let mut frame = Renderer::new_scaled_f(720, 1300, 1.0);
    let theme = Theme::dark();
    frame.clear(theme.bg);
    draw_power(&mut frame, &theme, &mut font, 20, 20, 680);
    let (_, cards) = SPACING_LOG.with(|l| l.borrow().clone());
    // BL3960 (follows BL2597): the profile rows have a card of their own and the idle controls another, 12 px under it. The idle card holds the
    // four idle rows, the power button (BL3708), the two lid rows (BL2565), the battery warnings and Wake on USB mouse (BL2484): nine rows.
    let dim = hit(Act::DimCycle);
    let (card_y, card_bottom) = cards.iter().copied().find(|(a, b)| dim.y >= *a && dim.y < *b).expect("the idle card");
    // BL4198: note height is dynamic from wrapped line count; BL4614: each idle row
    // carries a BL4515 subtitle, one extra line height per row inside the card.
    let subtitle_extra = font.line_height().ceil() as i32;
    assert_eq!(
        card_bottom - card_y,
        // BL9005 (BL5302, BL5198): the subtitle shares the row (line height minus 4 px) and the bottom padding is 24 px
        (9 * ROOMY_ROW_HEIGHT) as i32 + 9 * (subtitle_extra - 4) + 24 + super::wrap_guidance_text(super::IDLE_NOTE, super::IDLE_NOTE_MAX_CHARS).len() as i32 * super::IDLE_NOTE_LINE_H as i32,
        "BL2597, BL3943, BL4046, BL4614: the idle card holds all nine laptop rows, each row's subtitle, the 12 px of bottom padding BL3943 added and the guidance line under Lock after idle"
    );
    // The USB mouse wake toggle must be inside the card boundary.
    let usb_wake = hit(Act::UsbMouseWakeToggle);
    assert!(
        usb_wake.y >= card_y && usb_wake.y + usb_wake.h as i32 <= card_bottom,
        "BL2597: Wake on USB mouse row must be inside the card (y={} h={} card={}:{})",
        usb_wake.y, usb_wake.h, card_y, card_bottom
    );
    // BL2597: Restore session comes after the idle card (the cards of the battery and of the chart sit between on a laptop).
    let restore = hit(Act::SessionRestore);
    assert!(restore.y >= card_bottom, "BL2597: Restore session y={} is under the idle card (bottom {})", restore.y, card_bottom);
}

#[test]
fn bl1251_power_rows_render_normalized_copy_and_roomy_hit_targets() {
    for (battery, history) in [(false, false), (true, false), (true, true)] {
        let _fixture = PowerFixture::new(battery, history);
        for (name, mut theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
            theme.reduce_motion = true;
            for scale in [1.0, 1.25, 2.0] {
                hits::clear();
                reset_animations();
                reset_content_bottom();
                SPACING_LOG.with(|l| *l.borrow_mut() = Default::default());
                let mut font = FontCache::new(13.0);
                let mut frame = Renderer::new_scaled_f(720, 1300, scale);
                frame.clear(theme.bg);
                draw_power(&mut frame, &theme, &mut font, 20, 20, 680);
                let (_, cards) = SPACING_LOG.with(|l| l.borrow().clone());
                // BL3960: the profiles are one card and the idle controls another; the idle card holds the four idle rows and the power button
                // (BL3708), on a laptop also the two lid rows (BL2565), the battery warnings and Wake on USB mouse (BL2484)
                let dim = hit(Act::DimCycle);
                let (card_y, card_bottom) = cards.iter().copied().find(|(a, b)| dim.y >= *a && dim.y < *b).expect("the idle card");
                // BL3943: 12 px of bottom padding under the last idle row
                // BL4198: note height is now dynamic from wrapped line count.
                let bl4198_note_h = super::wrap_guidance_text(super::IDLE_NOTE, super::IDLE_NOTE_MAX_CHARS).len() as i32 * super::IDLE_NOTE_LINE_H as i32;
                // BL4614: each idle row carries a BL4515 subtitle: one extra line height per row.
                let subtitle_extra = font.line_height().ceil() as i32;
                let rows_n = if battery { 9 } else { 5 };
                assert_eq!(card_bottom - card_y, rows_n * (36 + subtitle_extra - 4) + 24 + bl4198_note_h, /* BL9005 (BL5302, BL5198) */ "BL4046, BL4614: the card holds the guidance line and each row's subtitle under Lock after idle");
                assert_eq!(
                    crate::desktop_config::idle_ladder(&crate::desktop_config::load()),
                    [120, 125, 130, 135],
                    "formatting must preserve the stored precision"
                );
                let restore = hit(Act::SessionRestore);
                // BL2597: the Power card's recorded bottom now includes the note area on laptop
                // (the USB mouse wake row filled the previous gap). On desktop the geometry is
                // unchanged. The chart offset applies when history is present.
                // BL3960: on a desktop Restore session is 36 px under the idle card (24 note and 12 gap); on a laptop the battery cards sit between
                assert!(restore.y >= card_bottom, "restore follows the idle card");
                if !battery {
                    // BL4891: the Inactivity-timeline card (12 gap, a section header and a 64 px card)
                    // sits between the idle card and Restore session; BL1251's original 12 + 12 grew
                    // by exactly 12 + section_h() + 64.
                    assert_eq!(restore.y, card_bottom + 12 + 12 + super::section_h() + 64, "restore position under the idle card on a desktop (BL4046 guidance + BL4891 timeline card)");
                }
                // BL1700: with its one-line description, Restore session is a row and a half
                assert_eq!(restore.h, 56, "restore carries its description");
                let rows = [
                    (Act::DimCycle, "Dim screen", "2 minutes"),
                    // BL1700 supersedes the BL1251 exact-seconds copy: stored 125 / 130 / 135 s read as round minutes
                    // BL4393: label renamed from "Screen blank" to "Blank screen after".
                    (Act::ScreenBlankCycle, "Blank screen after", "2 minutes"),
                    (
                        Act::IdleLockCycle,
                        // BL4393: label renamed from "Lock after idle" to "Lock after inactivity".
                        "Lock after inactivity",
                        "2 minutes",
                    ),
                    (
                        Act::SuspendCycle,
                        "Suspend when idle",
                        "2 minutes",
                    ),
                ];
                let mut previous_y = None;
                let mut previous_label = "";
                for (act, label, value) in rows {
                    let row = hit(act.clone());
                    assert_eq!(row.h, 36, "usable vertical padding for {label}");
                    if let Some(y) = previous_y {
                        // BL4046: the guidance line sits between Lock after idle and the row after it
                        // BL4198: note height is now dynamic from wrapped line count.
                        let bl4198_row_note_h = super::wrap_guidance_text(super::IDLE_NOTE, super::IDLE_NOTE_MAX_CHARS).len() as i32 * super::IDLE_NOTE_LINE_H as i32;
                        // BL4614: each row advances by its height plus the BL4515 subtitle line.
                        let subtitle_extra = font.line_height().ceil() as i32;
                        // BL4393: label renamed from "Lock after idle" to "Lock after inactivity".
                        assert_eq!(row.y - y, 36 + subtitle_extra - 4 + if previous_label == "Lock after inactivity" { bl4198_row_note_h } else { 0 });
                    }
                    previous_y = Some(row.y);
                    previous_label = label;
                    for y in [row.y + 1, row.y + row.h - 2] {
                        assert_eq!(
                            hits::at(row.x + row.w / 2, y).unwrap(),
                            act,
                            "the painted row owns its full hit target"
                        );
                    }
                    let mut expected = Renderer::new_scaled_f(720, 1300, scale);
                    expected.clear(theme.bg);
                    draw_card(
                        &mut expected,
                        &theme,
                        20,
                        card_y,
                        680,
                        (card_bottom - card_y) as u32,
                    );
                    // BL5094: the timing value sits beside its label (16 px after the
                    // label's width), not at the card's far right edge; the chevron
                    // stays at x + w - 24.
                    {
                        let pad = sankasi_toolkit::spacing::CARD_PAD as i32;
                        let ty = super::row_text_y(&font, row.y, 36);
                        draw_text(&mut expected, &mut font, 20 + pad, ty, label, theme.fg);
                        let lw = font.measure(label).ceil() as i32;
                        let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
                        // BL9005 (BL5302, later than BL1251): the value is right-aligned at the card's right minus 36 px (one aligned column),
                        // the chevron sits 12 px in from the card's right edge
                        let _ = lw;
                        let vw = font.measure(value).ceil() as i32;
                        draw_text(&mut expected, &mut font, 20 + 680 - 36 - vw, ty, value, muted);
                        super::draw_chevron_icon(&mut expected, 20 + 680 - 36 + 8, row.y + 36 / 2 - 4, muted); // BL9039 (BL5302 loop 16): the chevron follows the value anchor + 8
                    }
                    let (stride, _) = frame.size_px();
                    // Compare actual value text + chevron, including anti-aliasing at fractional scale.
                    // Literal reference strings catch raw-seconds and rounded-away seconds.
                    for y in frame.px(row.y)..frame.px(row.y + 36) {
                        for x in frame.px(360)..frame.px(688) {
                            let i = (y as u32 * stride + x as u32) as usize;
                            assert_eq!(
                                frame.pixels()[i],
                                expected.pixels()[i],
                                "{name} {scale} battery={battery}: {label} must show {value}"
                            );
                        }
                    }
                }
                // Card sizing, toggles and action separation must agree with the new row height.
                if battery {
                    assert_eq!(hit(Act::LidBatOpen).h, 36); // BL2565: dual lid rows
                    assert_eq!(hit(Act::LowBatteryToggle).h, 36);
                }
                let suspend = hit(Act::Session("suspend"));
                assert_eq!(suspend.h, 88);
                assert_eq!(suspend.y, restore.y + 56 + 24 + section_h() + 8, "BL1700: Restore session is 56 px with its description");
                assert!(content_bottom() >= suspend.y + suspend.h);
                let mut reference = Renderer::new_scaled_f(720, 1300, scale);
                reference.clear(theme.bg);
                // BL1700: the row is 56 px: its label, one description line, the switch centred on the whole row
                draw_card(&mut reference, &theme, 20, restore.y, 680, 56);
                draw_text(&mut reference, &mut font, 32, restore.y + 8, "Restore session", theme.fg);
                let describe = fit_row_text(&mut font, "Reopen the apps you had open when you last signed out", 680 - 96);
                draw_text(&mut reference, &mut font, 32, restore.y + 8 + 18, &describe, theme.token("muted").unwrap_or([146, 156, 168]));
                let (tx, ty) = toggle_slot(20, 680, restore.y, 56);
                draw_toggle(
                    &mut reference,
                    tx,
                    ty,
                    crate::desktop_config::load().session_restore,
                    &theme,
                );
                let (stride, _) = frame.size_px();
                // BL2597: start one pixel below restore.y to avoid the main card's
                // bottom-edge anti-aliasing bleeding into the comparison region.
                for y in frame.px(restore.y) + 1..frame.px(restore.y + 56) {
                    for x in frame.px(20)..frame.px(700) {
                        let i = (y as u32 * stride + x as u32) as usize;
                        assert_eq!(
                            frame.pixels()[i],
                            reference.pixels()[i],
                            "centered restore switch"
                        );
                    }
                }
                if scale == 1.25 && (!battery || history) {
                    let bytes: Vec<_> = frame
                        .pixels()
                        .iter()
                        .flat_map(|p| sankasi_toolkit::render::u32_to_rgb(*p))
                        .collect();
                    let (w, h) = frame.size_px();
                    image::save_buffer(
                        format!(
                            "/tmp/bl1251-dev-{name}-{}.png",
                            if battery { "laptop" } else { "desktop" }
                        ),
                        &bytes,
                        w,
                        h,
                        image::ColorType::Rgb8,
                    )
                    .unwrap();
                }
            }
        }
    }
}

/// Verification batch 51 (BL1251): the labels the Power pane's idle rows show for every step of the ladder use one unit system: seconds only
/// below a minute, whole minutes (then hours) above, never a raw "125 seconds" beside "2 minutes".
#[test]
fn bl1251_every_idle_ladder_value_shows_whole_minutes_or_hours_never_raw_seconds_above_a_minute() {
    for secs in [30u64, 60, 90, 120, 125, 150, 180, 300, 600, 900, 1800, 3600, 7200] {
        let l = crate::panels::hits::rounded_idle_label(secs);
        if secs >= 60 {
            assert!(!l.contains("second"), "{secs} s shows {l:?}: seconds above a minute");
            assert!(l.contains("minute") || l.contains("hour"), "{secs} s shows {l:?}");
        }
    }
    assert_eq!(crate::panels::hits::rounded_idle_label(125), crate::panels::hits::rounded_idle_label(120), "125 s rounds to 2 minutes");
}

/// BL5000: the Mouse & Touchpad pane draws section descriptions under the headers
/// and registers its content bottom so the footer clears the last card.
#[test]
fn bl5000_mouse_touchpad_descriptions_and_footer_clearance() {
    let theme = Theme::dark();
    let mut font = FontCache::new(16.0);
    let mut buf = Renderer::new(960, 1200);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.clear(bg);
    super::reset_content_bottom();
    let y0 = 48;
    super::draw_mouse_touchpad(&mut buf, &theme, &mut font, 272, y0, 640);
    let bottom = super::content_bottom();
    assert!(bottom > y0 + 300, "BL5000: the pane registers its content bottom, got {bottom}");
    // the section descriptions are drawn: the pane emitted the header labels plus captions
    assert!(super::section_top("Mouse").is_some() && super::section_top("Touchpad").is_some(), "the pane registered its section headings");
}

/// BL5000: the slider track adapts to the card width - in a narrow pane the bar
/// still fits inside the card's insets (>= the 48 px minimum), so nothing clips.
#[test]
fn bl5000_slider_bar_fits_a_narrow_pane() {
    use super::fit_slider_bar_w;
    // 640 px pane, "Pointer speed" label ~90 px, value ~20 px: the bar is the remainder
    let wide = fit_slider_bar_w(640, 90, 20);
    assert!(wide > 200, "BL5000: a wide pane keeps a long track, got {wide}");
    // a 260 px card still holds its track without overlapping label or value: 260 - 2*12 - 90 - 2*16 - 20 = 94
    let narrow = fit_slider_bar_w(260, 90, 20);
    assert_eq!(narrow, 94, "BL5000: the narrow card shrinks the track to what its insets hold");
    // the fitted geometry never crosses the card's right inset
    let bar_x = 12i32 + 90 + 16 + narrow as i32 + 16 + 20;
    assert!(bar_x <= 260 - 12, "BL5000: label+track+value fit inside the card insets");
}
