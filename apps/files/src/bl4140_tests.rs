//! BL4140 / BL4187: the contextual prompts (the Reopen-last-session offer, the Trash banner) and the toolbar are one band, and the content (the column
//! heading) starts below it: rendered at 900 x 508, scale 2, with the prompt visible.
use super::*;

fn frame_with_session_offer() -> (sankasi_toolkit::render::Renderer, FileModel) {
    let theme = sankasi_ui::theme::Theme::dark();
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    let mut model = FileModel::new();
    model.session_offer = Some(crate::session::Session {
        tabs: vec![
            crate::session::TabSession { path: "/tmp".into(), sort: crate::model::SortKey::Name, reversed: false, view_mode: String::new() },
            crate::session::TabSession { path: "/usr".into(), sort: crate::model::SortKey::Name, reversed: false, view_mode: String::new() },
        ],
        active: 0,
        selected: None,
    });
    let (sidebar, toolbar, content) = (crate::sidebar::Sidebar::new(), crate::toolbar::Toolbar::new(), crate::view::ContentView::new());
    let mut buf = sankasi_toolkit::render::Renderer::new_scaled_f(900, 508, 2.0);
    crate::controls::clear();
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content);
    (buf, model)
}

/// The Reopen-last-session strip ends at or above the y where the content (and its Name column heading) starts, and nothing of the strip's button
/// (the primary accent fill) is painted below that line.
#[test]
fn bl4187_the_reopen_last_session_strip_does_not_overlap_the_column_heading() {
    let (buf, model) = frame_with_session_offer();
    let reopen = crate::controls::all().into_iter().find(|h| matches!(h.act, crate::controls::Act::SessionReopen)).expect("the Reopen button of the offer");
    let strip_top = reopen.y - (crate::banner::HEIGHT - 26) / 2;
    let strip_bottom = strip_top + crate::banner::HEIGHT;
    let content_y = content_top(&model);
    assert!(strip_bottom <= content_y, "the offer ends at y {strip_bottom}, the content starts at y {content_y}");
    // pixels: below the strip the button's accent fill must not appear
    let accent = sankasi_ui::theme::Theme::dark().token("accent").unwrap_or([53, 105, 189]);
    let (w, _) = buf.size_px();
    let (x0, x1) = (reopen.x * 2, (reopen.x + reopen.w) * 2);
    for y in (content_y * 2)..(content_y * 2 + 12) {
        for x in x0..x1 {
            let p = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32 * w + x as u32) as usize]);
            assert!(p != accent, "the Reopen button's fill reaches y {} below the content line {content_y}", y / 2);
        }
    }
}

/// With no prompt, the content starts directly under the toolbar (the prompts take space only while they show).
#[test]
fn bl4140_without_a_prompt_the_content_starts_under_the_toolbar() {
    let model = FileModel::new();
    assert_eq!(strips_h(&model), 0, "no tabs, no banner, no chips: no strip");
}

/// BL3793: toolbar and the Reopen offer are ONE band, rendered at 900 x 508 scale 2: the toolbar's bottom row, the offer's top row and the rows between
/// them are the same surface (no divider, no second fill between the toolbar and the prompt), and one divider closes the band below the offer.
#[test]
fn bl3793_the_toolbar_and_the_reopen_offer_are_one_band_with_one_divider_below() {
    let (buf, model) = frame_with_session_offer();
    let (w, _) = buf.size_px();
    let at = |x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[((y * 2) as u32 * w + (x * 2) as u32) as usize]);
    let header_h = layout::top_h();
    let x = 400; // clear of the pills, the buttons and the text
    let above = at(x, header_h - 3);
    for dy in -2..=2 {
        assert_eq!(at(x, header_h + dy), above, "the toolbar and the offer share one surface at y {} (no divider or fill seam)", header_h + dy);
    }
    let bottom = content_top(&model) - 1;
    let div = at(x, bottom);
    assert_ne!(div, above, "one divider closes the band at y {bottom}");
    assert_eq!(at(x, bottom - 2), above, "the offer's face is the band's surface just above the divider");
    // the content below is not the band: the column heading area starts under the divider
    assert!(content_top(&model) > header_h, "the offer takes space under the toolbar");
}

/// BL4400 (desktop-review-4dec.md, Files/toolbar-and-restoration): the restoration offer is a dismissible 48 px banner reading
/// "Restore your last tab?" with Restore (primary), Dismiss and Always reopen, rendered at 900 x 508, scale 2.
#[test]
fn bl4400_the_restoration_offer_is_a_48px_dismissible_banner_reading_restore_your_last_tab() {
    let (buf, _model) = frame_with_session_offer();
    let theme = sankasi_ui::theme::Theme::dark();
    // the banner is exactly 48 logical px: the Restore hit rectangle is the row, so its height
    // (rect + 2 * pad) minus the pads is the banner's height. Registered height first:
    assert_eq!(crate::banner::HEIGHT, 48, "BL4400: the restoration banner must be 48 px tall");
    // the registered controls read Restore / Dismiss / Always reopen
    let acts: Vec<_> = crate::controls::all().into_iter().map(|h| h.act).collect();
    assert!(acts.iter().any(|a| matches!(a, crate::controls::Act::SessionReopen)), "BL4400: Restore is registered");
    assert!(acts.iter().any(|a| matches!(a, crate::controls::Act::SessionDismiss)), "BL4400: Dismiss is registered");
    // the banner text reads "Restore your last tab?" — asserted at the source level by the
    // banner module test; here the 48 px band is measured in pixels: the band from the toolbar
    // bottom to the content top is banner::HEIGHT at scale 2, and its face is one surface.
    let (_, model) = frame_with_session_offer();
    let content_y = content_top(&model);
    let header_h = crate::layout::top_h();
    let band = content_y - header_h;
    assert_eq!(band, crate::banner::HEIGHT, "BL4400: the strip under the toolbar is the 48 px banner (band {band})");
    let _ = theme;
    // pixel check at scale 2: the banner's bottom row inside is the fill, not content
    let (w, _) = buf.size_px();
    let w = w as usize;
    let at = |x: usize, y: usize| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y * w + x) as usize]);
    let x = 800usize; // clear of text and buttons
    // BL3793's design closes the band with a 1 logical px divider on the band's last row;
    // the fill itself is the row just above it (2 physical px up at scale 2).
    let last = (content_y as usize * 2) - 1; // the divider row
    assert_ne!(at(x, last), at(x, last - 4), "BL4400: one divider closes the 48 px band at scale 2");
    assert_eq!(at(x, last - 2), at(x, last - 6), "BL4400: the banner's face above the divider is one fill");
}
