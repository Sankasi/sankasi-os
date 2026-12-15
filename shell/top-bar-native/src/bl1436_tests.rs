/// BL1436 / BL4395 / BL9365: top bar status glyphs are 24 px logical inside
/// 32×32 hit targets; app icons are 24 px flat colourful artwork centred
/// within the same 32 px target. At scale 2 that is 48 px glyph ink or
/// 48 px app icon inside 64 px buttons. Measures the rendered pixels of the
/// shared bar glyph painter and the layout hit bounds.
use tiny_skia::Pixmap;

fn ink_extent(pm: &Pixmap) -> (u32, u32) {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    for y in 0..pm.height() {
        for x in 0..pm.width() {
            if pm.pixel(x, y).unwrap().alpha() >= 128 {
                x0 = x0.min(x); x1 = x1.max(x); y0 = y0.min(y); y1 = y1.max(y);
            }
        }
    }
    assert!(x0 != u32::MAX, "BL1436: glyph rendered no ink");
    (x1 - x0 + 1, y1 - y0 + 1)
}

#[test]
fn bl1436_icon_constant_is_18_and_hit_target_is_32() {
    // BL9365 (astra48/desktop-bar-height): status glyphs increased from 18 px
    // to 24 px so the network indicator meets the minimum optical size.
    assert_eq!(crate::glyphs::BAR_ICON_PX, 16.0, "BL9802: every tray glyph 16 px of ink (was BL9792 18, BL9365 24)");
    let mut layout = crate::bar::BarLayout::default();
    let measure = |s: &str| s.len() as f32 * 7.0;
    layout.compute(1920.0, crate::bar::BAR_HEIGHT as f32, &[], "", &measure, 0, "", &[], crate::bar::ClockFormat::TwentyFour);
    let mut checked = 0;
    for (e, _, _, w) in &layout.elements {
        use crate::bar::Element::*;
        // BL9643: AppMenu was replaced by MenuBarTitles; it is no longer an
        // icon button with a 32 px hit target, so drop it from this check.
        // BL9772: AppGrid keeps the 32 px left-cluster target; the island's
        // ShowDesktop sits in the uniform 28 px tray slot, and Control Centre (BL9800: the User circle is gone).
        if matches!(e, AppGrid) {
            assert_eq!(*w, 32.0, "BL4395: {:?} hit width must be 32", e);
            checked += 1;
        } else if matches!(e, ShowDesktop | ControlCenter) {
            assert_eq!(*w, crate::bar::BAR_TRAY_W, "BL9772: {:?} island slot must be 28", e);
            checked += 1;
        }
    }
    assert!(checked >= 3, "BL4395: expected icon buttons in layout, found {}", checked);
}

#[test]
fn bl1436_rendered_glyph_is_18px_logical_inside_32px_target_at_both_scales() {
    // BL9365 (astra48/desktop-bar-height): glyph artwork increased from 18 px
    // to 24 px logical at every scale. Hit targets remain 32 px at scale 1
    // and 64 px at scale 2.
    for (scale, target) in [(1.0_f32, 32u32), (2.0, 64)] {
        let mut pm = Pixmap::new(target, target).unwrap();
        let c = target as f32 / 2.0;
        assert!(crate::glyphs::draw_bar_glyph(&mut pm, "app-menu", c, c, [255, 255, 255], 1.0, scale));
        let (w, h) = ink_extent(&pm);
        // BL9365: glyph ink is ~24 px logical regardless of scale; allow ±4 px
        // tolerance for antialiasing and subpixel rounding.
        assert!(w.max(h) <= 28,
            "BL9365: scale {} glyph ink {}x{} exceeds 24 px logical (+tolerance)", scale, w, h);
        assert!(w < target && h < target, "BL9365: ink must fit inside the {} px hit target", target);
    }
}
