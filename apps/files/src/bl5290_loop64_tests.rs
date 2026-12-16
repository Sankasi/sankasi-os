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

/// The list body is not the solid appearance slab in either theme: no blank spot inside the list card is the #1e1e1e / #ffffff token.
#[test]
fn bl5290_loop64_the_list_body_is_not_a_solid_slab() {
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        for dark in [true, false] {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let token = if dark { sankasi_toolkit::solid::DARK_CONTENT } else { sankasi_toolkit::solid::LIGHT_CONTENT };
            let frosted = frame(w, h, dark, true);
            // right of the widest name, inside the list card, clear of the metadata columns
            for (x, y) in [(w - 120, h / 2), (w - 60, h - 60), (w / 2 + 300, h / 3)] {
                let a = px(&frosted, w, x, y);
                let _ = theme;
                assert!(a != token, "{w}x{h}: list body at ({x},{y}) still paints the solid {token:?} over the frosted window");
            }
        }
    }
}

/// The dark list card transmits the backdrop: over a bright wallpaper the painted card is the wallpaper's frost under the dark tint —
/// it differs from the wallpaper (the tint dims it) but keeps 42 % of the wallpaper (the tint is translucent, not a slab), and it
/// equals exactly the surface the ink system is tuned against (`glass_surface_over` == `dark_card_reading_surface`).
#[test]
fn bl5290_loop64_the_dark_list_card_transmits_the_backdrop() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("alpha.txt"), "a").unwrap();
    std::fs::write(d.path().join("beta.txt"), "b").unwrap();
    let mut w = crate::batch2_harness::Win::new(d.path());
    let theme = Theme::dark();
    let (bw, bh) = (400u32, 300u32);
    let mut buf = Renderer::new(bw, bh);
    let wall = [235u8, 225, 210];
    // stand in for the compositor's MATERIAL_CARD frost (wallpaper through the dark material tint)
    let material: [u8; 3] = [0, 1, 2].map(|k| (wall[k] as f32 * 0.58 + [18u8, 18, 24][k] as f32 * 0.42).round() as u8);
    for p in buf.pixels_mut().iter_mut() {
        *p = sankasi_toolkit::render::pack(material);
    }
    let entries = w.model.entries().to_vec();
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    crate::view::set_view_frosted(true);
    w.content.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, bw, bh, &entries, "", d.path().to_str().unwrap(), None, None);
    crate::view::set_view_frosted(false);
    let (x, y) = (380u32, 120u32);
    let actual = crate::view::dark_card_reading_surface(&theme, wall);
    let modeled = crate::view::glass_surface_over(&theme, wall);
    assert_eq!(actual, modeled, "the modeled reading surface and the dark-card surface must be one number");
    let painted = px(&buf, bw, x, y);
    let tint = crate::view::list_card_tint_dark(&theme);
    let expected: [u8; 3] = [0, 1, 2].map(|k| (material[k] as f32 * (1.0 - crate::view::LIST_CARD_TINT_ALPHA_DARK)
        + tint[k] as f32 * crate::view::LIST_CARD_TINT_ALPHA_DARK).round() as u8);
    for k in 0..3 {
        assert!((painted[k] as i32 - expected[k] as i32).abs() <= 2,
            "the dark card must be the tint blended over the frost {expected:?}, got {painted:?}");
        // transmission: 42 % of the wallpaper survives the tint, so the card is clearly not the slab (wall dimmed, not replaced)
        assert!(painted[k] < material[k], "the card lost the wallpaper it should transmit at channel {k}");
    }
    // and the surface the ink reads is the dark one the ink is tuned against
    let meta = crate::view::secondary_text(&theme);
    let name = crate::view::primary_text(&theme);
    assert!(sankasi_ui::theme::contrast(meta, expected) >= 4.5,
        "metadata ink {meta:?} on the card {expected:?} = {:.2}", sankasi_ui::theme::contrast(meta, expected));
    assert!(sankasi_ui::theme::contrast(name, expected) >= 4.5,
        "filename ink {name:?} on the card {expected:?} = {:.2}", sankasi_ui::theme::contrast(name, expected));
}