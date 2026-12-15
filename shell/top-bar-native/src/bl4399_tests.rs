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

/// BL5144: the bar clock defaults to TimeOnly mode — just the time, no date or weekday.
/// DayAndTime mode adds the weekday abbreviation ("%a") but still omits the full date.
#[test]
fn bl4399_bar_date_omits_the_weekday_abbreviation() {
    let src = include_str!("bar.rs");
    // BL5144: TimeOnly mode is the default; find the TimeOnly arm's TwentyFour/Twelve formats
    let time_only = src.find("TopBarClockMode::TimeOnly =>").expect("TimeOnly arm");
    let day_and_time = src.find("TopBarClockMode::DayAndTime =>").expect("DayAndTime arm");
    let time_only_block = &src[time_only..day_and_time];
    // TimeOnly TwentyFour format is "%-H:%M" (no date, no weekday)
    assert!(
        time_only_block.contains("%-H:%M"),
        "BL5144: TimeOnly TwentyFour format must be '%-H:%M'"
    );
    // TimeOnly Twelve format is "%-I:%M %p" (no date, no weekday)
    assert!(
        time_only_block.contains("%-I:%M %p"),
        "BL5144: TimeOnly Twelve format must be '%-I:%M %p'"
    );
    // TimeOnly block must NOT contain weekday abbreviation
    assert!(
        !time_only_block.contains("%a"),
        "BL5144: TimeOnly format must not contain weekday abbreviation"
    );
    // DayAndTime DOES include weekday abbreviation
    let after_day = &src[day_and_time..day_and_time + 300];
    assert!(
        after_day.contains("%a"),
        "BL5144: DayAndTime format must include weekday abbreviation"
    );
}

/// BL4399: the volume popover ends with a Sound Settings… footer.
/// BL9859: Tahoe's Sound menu: the footer row sits after an inset separator, below the Output section.
#[test]
fn bl4399_volume_popover_has_a_sound_settings_footer() {
    let src = include_str!("draw.rs");
    let vol = src.find("PopupKind::VolumeMenu =>").expect("VolumeMenu arm");
    let notif = src[vol..].find("PopupKind::Notifications =>").expect("Notifications follows VolumeMenu");
    assert!(src[vol..vol + notif].contains("draw_sound_menu("), "the arm paints the Sound menu");
    assert_eq!(crate::sound_menu::FOOTER, "Sound Settings\u{2026}");
    for n in 0..4 {
        let lay = crate::sound_menu::layout(n);
        assert_eq!(*lay.seps.last().unwrap() + crate::sound_menu::SEP_H, lay.footer.top, "a separator above the footer");
        assert!(lay.footer.top > lay.devices.last().unwrap().top, "after the Output section");
    }
}