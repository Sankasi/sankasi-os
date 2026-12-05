//! BL4399 (Shell/calendar-audio-network, P2): hide default week numbers, simplify the
//! bar date format, and add a Sound settings footer to the volume popover. Source:
//! docs/design/desktop-review-4dec.md rows 11, 16, 17.

/// BL4399: the calendar panel skips the "Wk" header and the ISO week gutter unless
/// SANKASI_CALENDAR_WEEK_NUMBERS=1 is set.
#[test]
fn bl4399_week_numbers_are_gated_by_an_env_var() {
    let src = include_str!("calendar_panel.rs");
    // The env-var gate must appear at least twice: once for the "Wk" header and once
    // for the week-number loop itself.
    let gate_count = src.matches("SANKASI_CALENDAR_WEEK_NUMBERS").count();
    assert!(
        gate_count >= 2,
        "BL4399: expected at least 2 SANKASI_CALENDAR_WEEK_NUMBERS gates (header + loop), found {gate_count}"
    );
    // The actual centred() call that draws "Wk" (not the comment mentioning it) must
    // appear after a SANKASI_CALENDAR_WEEK_NUMBERS gate with no closing brace between.
    let wk_draw = src.find("centred(text, pixmap, pd::PAD, y, pd::CAL_WEEK_GUTTER_W, 18.0, \"Wk\"")
        .expect("BL4399: the Wk centred() draw call must exist");
    let last_gate_before_wk = src[..wk_draw].rfind("SANKASI_CALENDAR_WEEK_NUMBERS")
        .expect("BL4399: a gate must precede the Wk draw call");
    let between = &src[last_gate_before_wk..wk_draw];
    assert!(
        !between.contains("\n    }") || between.rfind('{').unwrap_or(0) > between.rfind("\n    }").unwrap_or(0),
        "BL4399: the Wk draw call must sit inside the env-var gate, not after its closing brace"
    );
}

/// BL4399: the bar clock uses "%B %-d" (no weekday abbreviation) in both 24 h and
/// 12 h formats, matching the review's "Friday, December 04, 2026 repeats the
/// calendar context" finding.
#[test]
fn bl4399_bar_date_omits_the_weekday_abbreviation() {
    let src = include_str!("bar.rs");
    let twenty_four = src.find("ClockFormat::TwentyFour =>").expect("TwentyFour arm");
    let twelve = src.find("ClockFormat::Twelve =>").expect("Twelve arm");
    let tf_line = &src[twenty_four..twenty_four + 120];
    let tw_line = &src[twelve..twelve + 120];
    assert!(
        tf_line.contains("%B %-d %H:%M"),
        "BL4399: TwentyFour format must be '%B %-d %H:%M', got: {tf_line}"
    );
    assert!(
        tw_line.contains("%B %-d %-I:%M %p"),
        "BL4399: Twelve format must be '%B %-d %-I:%M %p', got: {tw_line}"
    );
    assert!(
        !tf_line.contains("%a") && !tw_line.contains("%a"),
        "BL4399: neither format may contain the weekday abbreviation"
    );
}

/// BL4399: the volume popover draws a "Sound settings…" footer after the media
/// controls block, matching the network popover's footer treatment.
#[test]
fn bl4399_volume_popover_has_a_sound_settings_footer() {
    let src = include_str!("draw.rs");
    let vol = src.find("PopupKind::VolumeMenu =>").expect("VolumeMenu arm");
    let notif = src[vol..].find("PopupKind::Notifications =>").expect("Notifications follows VolumeMenu");
    let vol_block = &src[vol..vol + notif];
    assert!(
        vol_block.contains("Sound settings…"),
        "BL4399: VolumeMenu must render a 'Sound settings…' footer"
    );
    assert!(
        vol_block.contains("draw_status_section_gap") && vol_block.rfind("draw_status_section_gap").unwrap() > vol_block.find("⏭").unwrap(),
        "BL4399: the footer must follow a section gap after the media controls"
    );
}