//! BL5290 (loop #64, defect/10-files 2/5): "glass stops at the toolbar/sidebar; the large charcoal list and footer block backdrop
//! transmission". BL9812's core-app rule painted the Files list body as the SOLID Appearance token (#1e1e1e in dark) — the charcoal slab
//! the screen review kept failing the window for, 0 % backdrop transmission. The dark list card is now a translucent dark tint blended
//! over the compositor's MATERIAL_CARD frost at LIST_CARD_TINT_ALPHA_DARK, so the wallpaper still reads through the card
//! (`dark_card_reading_surface` is the modeled surface) and the light ink stays tuned to it.
use crate::model::FileModel;
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn frame(w: u32, h: u32, dark: bool, frosted: bool) -> Renderer {
    let theme = if dark { Theme::dark() } else { Theme::light() };
    let mut model = FileModel::new();
    model.load_home();
    let mut buf = Renderer::new(w, h);
    buf.clear(theme.bg);
    crate::view::set_view_frosted(frosted);
    crate::draw_frame(&mut buf, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), &model,
        &Sidebar::new(), &Toolbar::new(), &crate::view::ContentView::new());
    crate::view::set_view_frosted(false);
    buf
}

fn px(buf: &Renderer, w: u32, x: u32, y: u32) -> [u8; 3] {
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y * w + x) as usize])
}

/// BL5290 (loop #64, defect/10-files 2/5) wanted the list body NOT to be the solid appearance slab, so the dark list card
/// was a translucent tint over the compositor's MATERIAL_CARD frost. BL9825 (owner/core-apps-solid-appearance), BL5290 loop
/// #92 (owner rule of 15 Dec) and BL10000 (files/body-not-solid-light-unreadable, P0 — PC5's verify saw the wallpaper through
/// the body) superseded that: the body IS the owner's solid slab, #1e1e1e dark and #ffffff light, in every path. This test is
/// re-pinned to the rule that stands; the old "not a solid slab" assertion is gone with the row that asked for it.
#[test]
fn bl5290_loop64_the_list_body_is_not_a_solid_slab() {
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        for dark in [true, false] {
            let token = if dark { sankasi_toolkit::solid::DARK_CONTENT } else { sankasi_toolkit::solid::LIGHT_CONTENT };
            let frosted = frame(w, h, dark, true);
            // right of the widest name, inside the body, clear of the metadata columns
            for (x, y) in [(w - 120, h / 2), (w - 60, h - 60), (w / 2 + 300, h / 3)] {
                let a = px(&frosted, w, x, y);
                assert_eq!(a, token, "BL10000: {w}x{h} list body at ({x},{y}) is not the owner's solid {token:?}");
            }
        }
    }
}

/// BL5290 loop #96 (review 2026-12-16-2145 item 9, re-derived from the loop #64 transmission pin): the owner's
/// rule of 15 Dec (BL9956) and loop #92 made the window body the ONE solid material — backdrop transmission is
/// prohibited outside the sidebar — so the "transmits the backdrop" requirement is superseded. What remains is
/// pinned here: the painter blends no veil (the frosted flag changes no pixel), and the ink holds >= 4.5:1 on
/// the solid body it now reads against.
#[test]
fn bl5290_loop64_the_dark_list_card_transmits_the_backdrop() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("alpha.txt"), "a").unwrap();
    std::fs::write(d.path().join("beta.txt"), "b").unwrap();
    let mut w = crate::batch2_harness::Win::new(d.path());
    let theme = Theme::dark();
    let (bw, bh) = (400u32, 300u32);
    let body = sankasi_ui::material::Material::window(true).body;
    let entries = w.model.entries().to_vec();
    let paint = |frosted: bool| -> Vec<u32> {
        let mut buf = Renderer::new(bw, bh);
        for p in buf.pixels_mut().iter_mut() {
            *p = sankasi_toolkit::render::pack(body);
        }
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        crate::view::set_view_frosted(frosted);
        w.content.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, bw, bh, &entries, "", d.path().to_str().unwrap(), None, None);
        crate::view::set_view_frosted(false);
        buf.pixels().to_vec()
    };
    assert_eq!(paint(true), paint(false),
        "BL5290 loop #96: the solid body must not depend on the frosted flag (no veil card)");
    // the ink is readable on the solid body, and the modeled reading surface stays the one number the sidebar's
    // frosted ink is tuned against
    let wall = [235u8, 225, 210];
    assert_eq!(crate::view::dark_card_reading_surface(&theme, wall), crate::view::glass_surface_over(&theme, wall),
        "the modeled reading surface and the dark-card surface must be one number");
    let meta = crate::view::secondary_text(&theme);
    let name = crate::view::primary_text(&theme);
    assert!(sankasi_ui::theme::contrast(meta, body) >= 4.5,
        "metadata ink {meta:?} on the solid body {body:?} = {:.2}", sankasi_ui::theme::contrast(meta, body));
    assert!(sankasi_ui::theme::contrast(name, body) >= 4.5,
        "filename ink {name:?} on the solid body {body:?} = {:.2}", sankasi_ui::theme::contrast(name, body));
}