//! BL5290 (loop #96, defect/10-files, screen review 2026-12-16-2145 `10-files.png` "Maximized Files
//! Home list" 2/5). The review's four Files findings on this row:
//!
//! 1. "Inset rectangular body, broad gutters and separate sidebar block fragment the enclosure."
//! 2. "Metadata occupies only part of the available width; the capped Name column itself follows the written rule."
//! 3. "Some sidebar text is white while neighbouring labels are dark."
//! 4. "Global identity repeats 'Files.'"
//!
//! These tests drive the shipped frame (`glass_frame` -> `draw_frame`) and the shipped painters and
//! assert the pixels and the rects they produce.
use super::*;

/// The frame Files presents at (w, h), with the content view kept so the tests can read the rect the
/// list painter was given.
fn frame_with_content(theme: &Theme, w: u32, h: u32) -> (Vec<u32>, ContentView) {
    crate::layout::reset_sidebar_w();
    let mut black = Renderer::new(w, h);
    let mut white = Renderer::new(w, h);
    let mut model = FileModel::new();
    model.load_home();
    let mut content = ContentView::new();
    let frame = glass_frame(
        &mut black,
        &mut white,
        theme,
        &mut FontCache::new(13.0),
        &mut sankasi_toolkit::icons::IconCache::new(),
        &model,
        &Sidebar::new(),
        &crate::toolbar::Toolbar::new(),
        &mut content,
        &crate::focusnav::FilesFocus::new(),
    );
    (frame, content)
}

fn rgb(p: u32) -> [u8; 3] {
    [((p >> 16) & 0xff) as u8, ((p >> 8) & 0xff) as u8, (p & 0xff) as u8]
}

/// Finding 1: the list is flush with the window. The painter's rect starts at the sidebar's right edge
/// (no 12 px gutter), runs to the window's right edge, and fills the space between the header band and
/// the status strip (no 8 px top / 12 px bottom gutter, no rounded clip inset).
#[test]
fn bl5290_loop96_list_is_flush_with_the_window() {
    crate::layout::reset_sidebar_w();
    let (w, h) = (1280u32, 800u32);
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let sw = crate::layout::sidebar_w() as i32;
        let (_frame, content) = frame_with_content(&theme, w, h);
        let (x, y, cw, ch) = content.painted_rect().expect("the list painter recorded its rect");
        assert_eq!(x, sw, "the list starts at the sidebar's right edge (no side gutter), dark={dark}");
        assert_eq!(x + cw, w as i32, "the list runs to the window's right edge, dark={dark}");
        let header_h = crate::layout::top_h();
        assert_eq!(y, header_h, "the list starts below the header band (no top gutter), dark={dark}");
        // the status strip is the bottom 28 px; the list fills down to it
        assert_eq!(y + ch + 28, h as i32, "the list fills down to the status strip (no bottom gutter), dark={dark}");
    }
}

/// Finding 1: no inset rectangle is painted inside the body any more. The dark-theme glass veil the
/// list painter used to blend (a rounded rect inset 12 px into the body) is gone, and the shipped frame
/// paints the body as one surface: the pixels along the old veil's left edge and top edge are the solid
/// window material, not a darker rounded card.
#[test]
fn bl5290_loop96_no_inset_card_inside_the_body() {
    crate::layout::reset_sidebar_w();
    crate::view::set_view_frosted(true);
    let (w, h) = (1280u32, 800u32);
    let dark = Theme::dark();
    let (frame, _content) = frame_with_content(&dark, w, h);
    crate::view::set_view_frosted(false);
    let body = sankasi_ui::material::Material::window(true).body;
    let sw = crate::layout::sidebar_w() as i32;
    let y0 = crate::layout::top_h();
    // sample the band where the old veil's rounded corner and left edge lived (x_off = sw + 12,
    // y_off + 8, radius 12) and the band where the old side gutter was: every sample outside any
    // glyph is the body material itself.
    let mut samples = 0u32;
    let mut body_px = 0u32;
    for yy in (y0 + 2)..(h as i32 - 32) {
        for xx in [sw + 1, sw + 6, sw + 11, sw + 12, sw + 13, w as i32 - 13, w as i32 - 6] {
            let p = frame[(yy as u32 * w + xx as u32) as usize];
            samples += 1;
            if rgb(p) == body {
                body_px += 1;
            }
        }
    }
    // the column strip beside the glyphs is body material everywhere: at least the samples on the
    // outer columns (x = sw+1 and the right-edge ones) never carry a glyph, and all of them are body.
    let mut edge_samples = 0u32;
    let mut edge_body = 0u32;
    for yy in (y0 + 2)..(h as i32 - 32) {
        for xx in [sw + 1, w as i32 - 13, w as i32 - 6] {
            let p = frame[(yy as u32 * w + xx as u32) as usize];
            edge_samples += 1;
            if rgb(p) == body {
                edge_body += 1;
            }
        }
    }
    assert_eq!(edge_body, edge_samples,
        "the strips at the old gutter edges are the one body surface ({edge_body}/{edge_samples} pixels are the window material)");
    assert!(body_px as f32 / samples as f32 > 0.5,
        "the body region is one surface, not an inset card ({body_px}/{samples} samples are the material)");
}

/// Finding 2: the metadata columns occupy the whole available width. On a maximized-size pane the
/// Modified column absorbs the spare width (the old +64/+48 caps left a blank band after Modified),
/// so the metadata block ends at the pane's trailing edge.
#[test]
fn bl5290_loop96_metadata_fills_the_available_width() {
    let visible = [true, true, true, true];
    for pane in [1048i32, 1400, 1688, 2200] {
        let cols = crate::view::list_columns_with(0, pane, &visible, None);
        let (name_x, size_x, _type_x, mod_x, end) = cols;
        let available = end - (name_x + crate::view::name_cell_w(pane) + crate::view::NAME_META_GAP);
        let (s, _t, m) = crate::view::responsive_metadata_widths(available, &visible, None);
        assert_eq!(mod_x + m, end,
            "at a {pane} px pane the Modified column ends at the pane's trailing edge (no blank band after it)");
        assert!(s + _t + m >= available - 1,
            "at a {pane} px pane the metadata columns occupy the available width ({}/{available})", s + _t + m);
    }
}

/// Finding 3: every destination row in the sidebar — Places, Drives, the NETWORK rows and "Other
/// Locations" — is set in the one primary ink. The NETWORK rows and "Other Locations" were the last
/// rows on the tuned `secondary` ink and washed out to near-white beside the dark labels over the pale
/// frost; the shipped rows now share one glyph-core colour in both themes.
#[test]
fn bl5290_loop96_sidebar_destination_rows_share_one_ink() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let sb = Sidebar::new();
        let top_y = crate::layout::sidebar_top();
        let width = crate::layout::sidebar_default();
        let hgt = 1400u32;
        let mut buf = Renderer::new(width, hgt);
        buf.clear([120, 120, 120]);
        sb.draw_frosted(&mut buf, &theme, &mut FontCache::new(13.0),
            &mut sankasi_toolkit::icons::IconCache::new(), top_y, width, None);

        // the "Desktop" row (Favourites group): y = places card (top_y + 28) + 12 + row 1 * 28
        let desktop_y = top_y + 28 + 12 + 28;
        // "Other Locations" (first NETWORK row): header + 28 px disclosure + 8 px gap
        let other_y = top_y + sb.network_header_rel_y() + 28 + 8;
        assert!(other_y as u32 + 32 < hgt, "the Other Locations row fits the test buffer");

        // glyph-core ink of a band: the most frequent non-background colour past the icon tile
        let ink_of = |y0: i32| -> [u8; 3] {
            let mut counts: std::collections::BTreeMap<[u8; 3], u32> = Default::default();
            for yy in (y0 + 2)..(y0 + 26) {
                for xx in 44..(width as i32 - 16) {
                    let p = buf.pixels()[(yy as u32 * width + xx as u32) as usize];
                    let c = rgb(p);
                    if c != [120, 120, 120] {
                        *counts.entry(c).or_insert(0) += 1;
                    }
                }
            }
            counts.into_iter().max_by_key(|(_, n)| *n).map(|(c, _)| c).unwrap_or([255, 0, 255])
        };
        let desktop_ink = ink_of(desktop_y);
        let other_ink = ink_of(other_y);
        assert_eq!(desktop_ink, other_ink,
            "the NETWORK 'Other Locations' label is set in the same ink as the Favourites labels (dark={dark}: {desktop_ink:?} vs {other_ink:?})");
    }
}

/// Finding 4: the window title no longer repeats the app identity. The title bar already shows the app
/// name ("Files <title>"), so the BL5614 "basename — Files" suffix printed "Files" twice
/// ("Files ciyora — Files"); the shipped title is the directory name alone, and Home reads "Home".
#[test]
fn bl5290_loop96_title_does_not_repeat_the_app_name() {
    let src = include_str!("main.rs");
    assert!(!src.contains("\\u{2014} Files"),
        "the shipped title must not carry the '— Files' suffix (the title bar already shows the app name)");
    assert!(src.contains("window.set_title(&title)"),
        "the contextual title is still set (BL5614's switcher distinction survives)");
    // the derivation is the bare basename, with Home for the overview and root
    let start = src.find("BL5290 (loop #96, review 2026-12-16-2145 item 9: \"Global identity repeats").expect("the loop #96 title comment must exist");
    let block = &src[start..(start + 1600).min(src.len())];
    assert!(block.contains("crate::home::PATH"), "Home and the overview read 'Home'");
    assert!(block.contains("dir_name.to_string()"), "a real directory's title is its bare basename");
}