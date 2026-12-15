/// BL1408: Show Desktop button must exist at far-right position with
/// 18 × 18 rect-with-arrow icon. Headless tests verify presence, position,
/// and icon dimensions via layout computation and pixel measurement.
use tiny_skia::Pixmap;

/// BL1408: ShowDesktop element is present in the bar layout and positioned
/// as the rightmost element (highest x + width value).
#[test]
fn bl1408_show_desktop_exists_at_far_right_position() {
 let mut layout = crate::bar::BarLayout::default();
 let measure = |s: &str| s.len() as f32 * 7.0;
 layout.compute(
 1920.0, 28.0, &[], "", &measure, 0, "", &[],
 crate::bar::ClockFormat::TwentyFour,
 );

 let show_desk = layout.elements.iter()
 .find(|(e, _, _, _)| matches!(e, crate::bar::Element::ShowDesktop));
 assert!(show_desk.is_some(),
 "BL1408: ShowDesktop element must be present in bar layout");

 let (_, sd_x, _, sd_w) = show_desk.unwrap();
 // ShowDesktop must be the rightmost element: no other element's right
 // edge may exceed ShowDesktop's right edge.
 let sd_right = sd_x + sd_w;
 for (e, x, _, w) in &layout.elements {
 if matches!(e, crate::bar::Element::ShowDesktop) { continue; }
 let right = x + w;
 assert!(right <= sd_right + 0.5,
 "BL1408: {:?} right edge {:.1} exceeds ShowDesktop right edge {:.1}",
 e, right, sd_right);
 }
}

/// BL1408: Show Desktop icon renders visible pixels within an 18×18 bounding
/// box when drawn centred in a 28 px target at scale 1.
#[test]
fn bl1408_show_desktop_icon_is_18px_at_scale1() {
 let fg: [u8; 3] = [200, 200, 200];
 let mut pm = Pixmap::new(28, 28).expect("BL1408: pixmap");
 // Draw centred at (14, 14) — centre of the 28 px target.
 crate::glyphs::draw_show_desktop_icon(&mut pm, 14.0, 14.0, fg, 1.0, 1.0);

 // Collect all non-transparent pixels to measure bounding box.
 let points: Vec<(u32, u32)> = (0..pm.height())
 .flat_map(|y| (0..pm.width()).map(move |x| (x, y)))
 .filter(|&(x, y)| pm.pixel(x, y).unwrap().alpha() > 0)
 .collect();

 assert!(!points.is_empty(), "BL1408: icon must produce visible pixels");

 let minx = points.iter().map(|p| p.0).min().unwrap();
 let maxx = points.iter().map(|p| p.0).max().unwrap();
 let miny = points.iter().map(|p| p.1).min().unwrap();
 let maxy = points.iter().map(|p| p.1).max().unwrap();

 let icon_w = maxx - minx + 1;
 let icon_h = maxy - miny + 1;

 // Spec: 16 × 16 visible artwork (BL9802: the tray's one glyph height; was 18). Allow ±1 px for anti-aliasing.
 assert!(icon_w >= 15 && icon_w <= 17,
 "BL1408: icon width must be ~16 px, got {}", icon_w);
 assert!(icon_h >= 15 && icon_h <= 17,
 "BL1408: icon height must be ~16 px, got {}", icon_h);
}

/// BL1408: Show Desktop icon scales correctly at scale 2, producing a
/// 36×36 physical bounding box (18 logical × 2).
#[test]
fn bl1408_show_desktop_icon_scales_to_36px_at_scale2() {
 let fg: [u8; 3] = [200, 200, 200];
 let scale = 2.0_f32;
 let target = (28.0 * scale).ceil() as u32; // 56
 let mut pm = Pixmap::new(target, target).expect("BL1408: pixmap");
 // Draw centred at logical (14, 14), which is physical (28, 28).
 crate::glyphs::draw_show_desktop_icon(&mut pm, 14.0, 14.0, fg, 1.0, scale);

 let points: Vec<(u32, u32)> = (0..pm.height())
 .flat_map(|y| (0..pm.width()).map(move |x| (x, y)))
 .filter(|&(x, y)| pm.pixel(x, y).unwrap().alpha() > 0)
 .collect();

 assert!(!points.is_empty(), "BL1408: icon must produce visible pixels at scale 2");

 let minx = points.iter().map(|p| p.0).min().unwrap();
 let maxx = points.iter().map(|p| p.0).max().unwrap();
 let miny = points.iter().map(|p| p.1).min().unwrap();
 let maxy = points.iter().map(|p| p.1).max().unwrap();

 let icon_w = maxx - minx + 1;
 let icon_h = maxy - miny + 1;

 // 16 logical × 2 = 32 physical (BL9802). Allow ±2 px for anti-aliasing at scale 2.
 assert!(icon_w >= 30 && icon_w <= 34,
 "BL1408: icon width at scale 2 must be ~32 px, got {}", icon_w);
 assert!(icon_h >= 30 && icon_h <= 34,
 "BL1408: icon height at scale 2 must be ~32 px, got {}", icon_h);
}

/// BL1408: Show Desktop icon contains both the screen rectangle and the
/// down arrow — verified by checking that pixels exist in both the upper
/// half (screen) and lower-centre region (arrow/stand).
#[test]
fn bl1408_show_desktop_icon_has_screen_and_arrow() {
 let fg: [u8; 3] = [200, 200, 200];
 let mut pm = Pixmap::new(28, 28).expect("BL1408: pixmap");
 crate::glyphs::draw_show_desktop_icon(&mut pm, 14.0, 14.0, fg, 1.0, 1.0);

 // Upper region (y < 14): should contain screen rectangle strokes.
 let upper_pixels: Vec<_> = (0..14)
 .flat_map(|y| (0..28u32).map(move |x| (x, y)))
 .filter(|&(x, y)| pm.pixel(x, y).unwrap().alpha() > 0)
 .collect();
 assert!(!upper_pixels.is_empty(),
 "BL1408: icon must have visible pixels in upper half (screen rect)");

 // Lower-centre region (y >= 14, x in 10..18): should contain arrow/stand.
 let lower_pixels: Vec<_> = (14..28)
 .flat_map(|y| (10..18u32).map(move |x| (x, y)))
 .filter(|&(x, y)| pm.pixel(x, y).unwrap().alpha() > 0)
 .collect();
 assert!(!lower_pixels.is_empty(),
 "BL1408: icon must have visible pixels in lower-centre (arrow/stand)");
}