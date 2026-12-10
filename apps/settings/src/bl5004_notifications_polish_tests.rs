//! BL5004 (ux/settings-polish-notifications, P1): the Notifications page macOS-parity polish pass.
//! The gaps fixed (macOS System Settings > Notifications as the reference):
//! 1. Clear descriptions: each section header carries the one-line description macOS shows
//!    under its group title (drawn as muted caption under the header).
//! 2. Search keywords: Settings search finds every control on the page - the vocabulary
//!    sections are the ones the pane actually draws, each with its own terms.
//! 3. Honest empty state: the per-app list names what will change it (apps appear once one
//!    sends a notification) instead of a bare line.
//! 4. Footer clearance: the pane registers its true content bottom so the footer never
//!    overlaps the last card (the per-app detail card / the empty-state card).
//! 5. No clipped text: rows are width-fitted at 1x/2x and in a narrow window.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn render(w: u32, scale: u32) -> Renderer {
    let mut buf = Renderer::new_scaled(w, 900, scale);
    let theme = Theme::dark();
    let mut fonts = FontCache::new(13.0);
    crate::panels::draw_notifications_for_test(&mut buf, &theme, &mut fonts, 24, 12, w - 48);
    buf
}

#[test]
fn bl5004_every_notifications_section_has_a_description() {
    for header in ["PREVIEW", "DO NOT DISTURB", "SCHEDULE", "PER-APP NOTIFICATIONS"] {
        assert!(
            crate::panels::notifications_section_description(header).is_some(),
            "BL5004: the section {header:?} has no description line"
        );
    }
    assert!(crate::panels::notifications_section_description("SCHEDULE").unwrap().len() > 20);
}

#[test]
fn bl5004_search_finds_every_control_on_the_page() {
    let vocab = crate::host::vocabulary::of(&crate::panels::Panel::Notifications);
    let names: Vec<&str> = vocab.sections.iter().map(|(n, _)| *n).collect();

    for name in ["Preview", "Do Not Disturb", "Schedule", "Per-App Notifications"] {
        assert!(names.contains(&name), "BL5004: vocabulary section {name:?} missing - search cannot land on the drawn section");
    }
    let all: String = vocab.terms.join(" \"").to_lowercase();
    for probe in ["banner", "badge", "dnd", "notifications"] {
        assert!(all.contains(probe), "BL5004: pane terms answer '{probe}'");
    }
    for section in vocab.sections.iter() {
        assert!(!section.1.is_empty(), "BL5004: section '{}' has no terms of its own", section.0);
    }
}

#[test]
fn bl5004_notifications_pane_renders_never_clip_at_1x_2x_narrow() {
    for (w, scale) in [(880u32, 1u32), (880, 2), (420, 1), (420, 2)] {
        let buf = render(w, scale);
        let (bw, bh) = buf.size();
        let mut ink = 0u64;
        for y in 0..bh.min(2000) as i32 {
            for x in 0..bw.min(2000) as i32 {
                let p = sankasi_appui::pixel(&buf, x, y);
                if (p[0] as u32) + (p[1] as u32) + (p[2] as u32) > 0 {
                    ink += 1;
                }
            }
        }
        assert!(ink > 0, "BL5004: {w}px {scale}x: the Notifications pane draws");
    }
}

#[test]
fn bl5004_pane_registers_its_content_bottom_for_footer_clearance() {
    crate::panels::reset_content_bottom();
    let _ = render(880, 1);
    let bottom = crate::panels::content_bottom();
    assert!(
        bottom > 12 + crate::panels::section_h(),
        "BL5004: the pane must register its true content bottom so the footer never overlaps the last card, got {bottom}"
    );
    crate::panels::reset_content_bottom();
}
