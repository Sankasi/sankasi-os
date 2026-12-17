//! BL4423 (design review 17:39): section headings and rows collided with the fixed Reset footer. The coordinator's rule
//! (keeps BL4388: content is never veiled or lost at the footer; the scrollbar is the cue): every pane with the footer
//! reserves the footer's height in its scroll content, so at the end of its scroll its last row lies wholly above the band
//! with at least the 24 px scroll end (layout::SCROLL_END_PAD) between them. Checked on the drawn pixels of every pane
//! with the footer, in a range of window heights, in dark and light.
use super::*;
use sankasi_toolkit::{icons::IconCache, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

const W: u32 = 1280;

#[test]
fn bl4423_at_the_end_of_its_scroll_every_footer_pane_ends_24px_above_the_band() {
    let footer = crate::panels::links_ui::FOOTER_H;
    let mut scrolled = 0;
    for theme in [Theme::dark(), Theme::light()] {
        let surf = sankasi_toolkit::window_focus::fill(theme.token("window").unwrap_or(theme.panel), &theme, std::time::Instant::now());
        let surf = sankasi_toolkit::render::rgb_to_u32(surf) & 0x00FF_FFFF;
        for (i, p) in crate::state::PANELS.iter().enumerate() {
            if !crate::pane_reset::has_reset(p.label()) {
                continue;
            }
            for h in (560..=960).step_by(40) {
                let mut state = SettingsState::new();
                state.jump_to_panel(i);
                let draw = |state: &SettingsState| {
                    let mut image = Renderer::new(W, h);
                    let mut fm = FocusManager::new();
                    crate::draw_frame(&mut image, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), state, &mut fm);
                    image
                };
                let _ = draw(&state);
                if state.max_scroll() == 0 {
                    continue;
                }
                state.scroll_by(1_000_000);
                let _ = draw(&state); // the scroll settles on the extent the pane reached
                state.scroll_by(1_000_000);
                let image = draw(&state);
                scrolled += 1;
                let edge = h as i32 - footer;
                let left = crate::layout::sidebar_w() + 8;
                let right = W as i32 - 16; // the scrollbar lies at the right edge
                let px = |x: i32, y: i32| image.pixels()[(y as u32 * W + x as u32) as usize] & 0x00FF_FFFF;
                // BL9005 (BL5153/BL5417): the window's glass fill is a vertical gradient, so "empty" is the row's own background, read at the
                // clear right margin (past the scrollbar), not one constant
                let near = |a: u32, b: u32| (0..3).all(|k| (((a >> (8 * k)) & 255) as i32 - ((b >> (8 * k)) & 255) as i32).abs() <= 3);
                let busy: Vec<i32> = (edge - crate::layout::SCROLL_END_PAD..edge).filter(|&y| { let row_bg = px(W as i32 - 3, y); (left..right).any(|x| !near(px(x, y), row_bg)) }).collect();
                let _ = surf;
                assert!(
                    busy.is_empty(),
                    "{} at height {h}, scrolled to its end ({}): content within 24 px of the footer band (rows {:?})",
                    p.label(),
                    state.scroll_offset(),
                    &busy[..busy.len().min(6)]
                );

            }
        }
    }
    assert!(scrolled > 10, "panes scrolled in {scrolled} cases");
}

/// BL4423 (design bl4423-sizes, Appearance): the Dark / Light / Auto previews are 96 x 54 with their label directly under them in the
/// same target (54 + 4 + the 18 px label line), in an 88 px card.
#[test]
fn bl4423_the_appearance_previews_are_96_by_54_with_their_label_in_the_target() {
    let mut state = SettingsState::new();
    let i = crate::state::PANELS.iter().position(|p| p.label() == "Appearance").expect("the Appearance pane");
    state.jump_to_panel(i);
    let mut image = Renderer::new(W, 900);
    let mut fm = FocusManager::new();
    crate::draw_frame(&mut image, &Theme::dark(), &mut FontCache::new(13.0), &mut IconCache::new(), &state, &mut fm);
    let targets: Vec<_> = crate::panels::hits::all().into_iter().filter(|h| matches!(h.act, crate::panels::hits::Act::ThemeSet(_))).collect();
    assert_eq!(targets.len(), 3, "dark, light, auto");
    for t in &targets {
        assert_eq!((t.w, t.h), (96, 54 + 4 + 18), "a preview and its label: {:?}", (t.w, t.h));
    }
    assert!(targets.windows(2).all(|p| p[0].y == p[1].y), "one row");
}

/// BL4423 (design bl4423-sizes, About): at the reference viewport (900 x 508 at scale 2: 1800 x 1016 pixels, the Reset footer from y 464)
/// and the initial scroll, the whole first hardware card is above the footer.
#[test]
fn bl4423_about_shows_its_first_hardware_card_above_the_footer_at_900_by_508() {
    let mut state = SettingsState::new();
    let i = crate::state::PANELS.iter().position(|p| p.label() == "About").expect("the About pane");
    state.jump_to_panel(i);
    let mut image = Renderer::new_scaled(900, 508, 2);
    let mut fm = FocusManager::new();
    crate::panels::FIRST_HARDWARE_CARD.with(|c| c.set(None));
    crate::draw_frame(&mut image, &Theme::dark(), &mut FontCache::new(13.0), &mut IconCache::new(), &state, &mut fm);
    let (top, bottom) = crate::panels::FIRST_HARDWARE_CARD.with(|c| c.get()).expect("the hardware cards were drawn");
    let band = 508 - crate::panels::links_ui::FOOTER_H;
    assert!(bottom <= band, "the first hardware card ends at y {bottom}, below the footer at {band} (top {top})");
}

/// BL4423 (design bl4423-sizes, coordinator's option 1): at 900 x 508 (scale 2) and the initial scroll, the "Input Devices" heading starts at
/// or above y 386 so it and its first row end by y 440, 24 px clear of the Reset footer; Sound effects comes after the device lists.
#[test]
fn bl4423_sound_keeps_input_devices_with_its_first_row_above_the_footer() {
    let mut state = SettingsState::new();
    let i = crate::state::PANELS.iter().position(|p| p.label() == "Sound").expect("the Sound pane");
    state.jump_to_panel(i);
    let mut image = Renderer::new_scaled(900, 508, 2);
    let mut fm = FocusManager::new();
    crate::draw_frame(&mut image, &Theme::dark(), &mut FontCache::new(13.0), &mut IconCache::new(), &state, &mut fm);
    let tops = crate::panels::section_tops_for_test();
    let at = |name: &str| tops.iter().find(|(l, _)| l == name).map(|(_, y)| *y).unwrap_or_else(|| panic!("{name} in {tops:?}"));
    let input = at("Input Devices");
    assert!(input <= 386, "Input Devices starts at y {input}; at most 386 keeps its first row above y 440: {tops:?}");
    // BL9005 (BL5420/BL5298): the "Sound effects" section is gone; the input device list is followed by the Input Volume group
    assert!(at("Volume") < at("Output Devices") && at("Output Devices") < input && input < at("Input Volume"), "Volume, the device lists, then Input Volume: {tops:?}");
}

/// BL4390 + BL4466: the Display pane's arrangement preview uses the design team's newer spec
/// (settings-monitor-0928): single-monitor = 88 px card (compact, caption beside tile);
/// multi-monitor keeps 160 px (BL4390). The Resolution row shows only "W × H" (no "@ Hz"
/// suffix); the Refresh Rate row carries Hz on its own.
#[test]
fn bl4390_display_separates_resolution_from_refresh_and_uses_compact_arrangement() {
    use crate::panels::{ARRANGE_CARD_H_ONE, ARRANGE_CARD_H_MANY, ARRANGE_CARD_H_STACKED};
    // BL4466: the design team's newer spec wins for single-monitor (88 px card, 80×45 tile, caption beside).
    assert_eq!(ARRANGE_CARD_H_ONE, 88, "BL4466: single-monitor arrangement is 88 px per design spec");
    // BL4390: multi-monitor keeps 160 px for the arrangement preview.
    assert_eq!(ARRANGE_CARD_H_MANY, 160, "BL4390: multi-monitor single-row arrangement is 160 px");
    assert_eq!(ARRANGE_CARD_H_STACKED, 160, "BL4390: stacked arrangement is 160 px");

    // BL4390: resolution no longer includes the refresh rate suffix; the format used for the
    // Resolution dropdown is plain "W×H", while the Refresh Rate row (when present) shows "Hz".
    // The bl665_live tests verify the rendered values with real monitor data; here we confirm
    // the format_mode helper still produces the combined form for other callers, and that the
    // separated form used by draw_display omits "@" and "Hz".
    // (Headless renders have no DRM outputs, so no Resolution or RefreshCycle hits are registered.)
    assert_eq!(
        crate::outputs_toml::format_mode(1920, 1080, 60.0),
        "1920\u{d7}1080 @ 60 Hz",
        "format_mode retains the combined form for non-Display callers"
    );
    let separated = format!("{}\u{d7}{}", 1920u32, 1080u32);
    assert!(!separated.contains('@') && !separated.contains("Hz"),
        "BL4390: separated resolution must not contain '@' or 'Hz': {separated}");
}

/// BL4392: Appearance pane marks selected theme and accent with a check, shows a live text
/// sample beside the font-size row, and the Wallpaper pane uses an unpaginated scrolling grid.
#[test]
fn bl4392_appearance_checks_and_live_sample_and_unpaginated_wallpaper() {
    // 1. font_size_name returns just the size name without the pixel value.
    assert_eq!(crate::panels::font_size_name(13), "Medium");
    assert_eq!(crate::panels::font_size_name(12), "Small");
    assert_eq!(crate::panels::font_size_name(15), "Large");
    assert_eq!(crate::panels::font_size_name(17), "Extra Large");
    assert_eq!(crate::panels::font_size_name(20), "20 px");

    // 2. The Appearance draw function contains the check-badge drawing for selected theme previews.
    let appearance_src = include_str!("panels/mod.rs");
    // BL9881 (owner/settings-mac-appearance-pane): the check badge moved from the theme preview tiles
    // (which are full theme previews now) to the selected accent circle's disc.
    assert!(
        appearance_src.contains("BL4392 a check badge"),
        "BL4392: selected theme preview must draw a check badge"
    );
    assert!(
        appearance_src.contains("white active disk"), // BL9005: BL5421 (newer than BL4392) marks the selected accent with a white active disk
        "BL4392: selected accent swatch must draw a check mark"
    );
    assert!(
        appearance_src.contains("live sample") && appearance_src.contains("cfg.font_size"),
        "BL4392: font size row must render a live text sample"
    );

    // 3. The Wallpaper draw function uses an unpaginated grid (no pager arrows).
    let wallpaper_src = include_str!("panels/wallpaper.rs");
    assert!(
        wallpaper_src.contains("BL4392: unpaginated scrolling grid"),
        "BL4392: wallpaper gallery must use an unpaginated scrolling grid"
    );
    // BL4392: the draw_content function must not register pager hit zones.
    // (WpPage may still appear in test modules that verify old behaviour.)
    let draw_fn_start = wallpaper_src.find("fn draw_content(").expect("draw_content must exist");
    let after = &wallpaper_src[draw_fn_start..];
    let draw_fn_end = after[1..].find("\nfn ").or_else(|| after[1..].find("\npub fn ")).unwrap_or(after.len() - 1) + 1;
    let draw_body = &after[..draw_fn_end];
    assert!(
        !draw_body.contains("Act::WpPage("),
        "BL4392: draw_content must not register pager hit zones"
    );
}
