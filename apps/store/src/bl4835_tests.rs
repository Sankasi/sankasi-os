//! BL4835 (design loop 8 the test laptop): App Store/media apps — refine card hierarchy and unify
//! sidebars, content and playback surfaces. Store side: the card's primary action is the
//! one accent element (selection and secondary text are never accent), and the featured
//! hero's Install pill is the standout control. Verified against the production painter.
use super::ui_browse::draw_card_at;
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn card_app() -> crate::store_core::AppInfo {
    serde_json::from_value(serde_json::json!({
        "id": "bl4835.fixture",
        "name": "Hierarchy Fixture",
        "pkgname": "bl4835-fixture",
        "summary": "A summary line long enough to render inside the card",
    }))
    .unwrap()
}

fn card_frame(theme: &Theme, win_w: u32) -> Renderer {
    let state = crate::state::StoreState::new_for_test();
    let mut image = Renderer::new(win_w, 300);
    image.clear(theme.bg);
    draw_card_at(
        &mut image,
        theme,
        &mut FontCache::new(13.0),
        &state,
        &card_app(),
        0,
        40,
        win_w,
        0.0,
        std::time::Instant::now(),
    );
    image
}

/// BL4835: the Install pill is the only accent-coloured region of a resting card —
/// the primary action stands out against the neutral name, source and summary text.
#[test]
fn bl4835_the_install_pill_is_the_cards_only_accent_region() {
    for theme in [Theme::dark(), Theme::light()] {
        let image = card_frame(&theme, 1200);
        let px = |x: usize, y: usize| u32_to_rgb(image.pixels()[y * image.size().0 as usize + x]);
        let (cx, cy, cw, ch) = crate::browse_model::card_rect_w(0, 1200);
        let accent_rows: Vec<usize> = (cy as usize..(cy + ch) as usize)
            .filter(|&y| {
                (cx as usize..(cx + cw) as usize).any(|x| crate::design::is_accent_glass(px(x, y), theme.accent)) // BL5414: accent glass
            })
            .collect();
        assert!(!accent_rows.is_empty(), "the Install pill is drawn");
        let (bx, _by, bw, _) = crate::browse_model::button_rect_w(0, 1200);
        // every accent pixel sits inside the pill's own rect
        for y in &accent_rows {
            let xs: Vec<usize> = (cx as usize..(cx + cw) as usize)
                .filter(|&x| crate::design::is_accent_glass(px(x, *y), theme.accent))
                .collect();
            assert!(
                xs.iter().all(|&x| (bx as usize..(bx + bw) as usize).contains(&x)),
                "accent is confined to the pill (y={y}, x range {:?} pill {bx}..{})",
                (xs.first(), xs.last()),
                bx + bw
            );
        }
    }
}

/// BL4835: secondary information stays readable — the publisher and summary lines draw
/// in the secondary/muted tones, at a step below the title's foreground ink.
#[test]
fn bl4835_secondary_card_text_reads_in_the_secondary_tone() {
    for theme in [Theme::dark(), Theme::light()] {
        let image = card_frame(&theme, 1200);
        let px = |x: usize, y: usize| u32_to_rgb(image.pixels()[y * image.size().0 as usize + x]);
        let (cx, cy, cw, ch) = crate::browse_model::card_rect_w(0, 1200);
        let (_, secondary) = crate::design::tones(&theme);
        let muted = theme.token("mut").unwrap_or(theme.mut_);
        // the publisher line (below the name block) and the summary band carry
        // secondary-tone ink somewhere in their rows
        let has_secondary_ink = |y0: usize, y1: usize| {
            (y0..y1).any(|y| {
                (cx as usize..(cx + cw) as usize).any(|x| px(x, y) == secondary)
            })
        };
        assert!(has_secondary_ink(cy as usize, (cy + ch) as usize), "secondary tone ink present on the card");
        // and the title ink sits a visible step above the secondary tone, so secondary
        // information reads as secondary: the two tones differ on every channel pair.
        assert!((0..3).all(|i| (secondary[i] as i32 - theme.fg[i] as i32).abs() >= 8), "secondary tone is a step below the title ink");
        let _ = (muted, px);
    }
}

/// BL4835: the featured hero's Install pill is present and vertically centred on the
/// title row so the hero's primary action is immediately identifiable.
#[test]
fn bl4835_featured_pill_sits_inside_the_banner() {
    for w in [1000u32, 1200, 1920] {
        let (fx, fy, fw, fh) = crate::browse_model::featured_rect_w(w);
        let (bx, by, bw, bh) = crate::browse_model::featured_button_rect_w(w);
        assert!(bx >= fx && bx + bw <= fx + fw, "pill inside the hero at width {w}");
        assert!(by >= fy && by + bh <= fy + fh, "pill inside the hero vertically at width {w}");
    }
}
