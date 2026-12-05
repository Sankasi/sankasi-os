use super::*;
use crate::interact::{Hit, Outcome};
use sankasi_toolkit::render::rgb_to_u32;

fn frame(state: &InstallerState, theme: &Theme, width: u32, scale: f32) -> Renderer {
    let mut r = Renderer::new_scaled_f(width, 900, scale);
    draw_frame(&mut r, theme, &mut FontCache::new(13.0), state);
    r
}
fn field(index: usize) -> (i32, i32, i32, i32) {
    let dump: serde_json::Value =
        serde_json::from_str(&interact::dump_json("UserSetup", (0.0, 0.0))).unwrap();
    let hit = dump["hits"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["hit"] == format!("Focus({index})"))
        .unwrap();
    (
        hit["x"].as_i64().unwrap() as i32,
        hit["y"].as_i64().unwrap() as i32,
        hit["w"].as_i64().unwrap() as i32,
        hit["h"].as_i64().unwrap() as i32,
    )
}
fn click(state: &mut InstallerState, index: usize) {
    let (x, y, w, h) = field(index);
    let hit = interact::hit_at(x + w / 2, y + h / 2).unwrap();
    assert!(matches!(hit,Hit::Focus(i) if i==index));
    assert_eq!(state.apply_hit(hit), Outcome::Changed);
}
fn assert_meter(r: &Renderer, active: usize, color: [u8; 3]) {
    // BL2544 (installer spec 2.3): three 4 px segments 8 px under the password field, equal thirds of the field less the word's room
    // and 8 px, 4 px apart; sampled at each segment's centre
    let (x, y, w, h) = field(2);
    let stride = r.size_px().0 as usize;
    let label_w = look::with_fonts(|f| look::widest(&mut f.small, &["Weak", "Fair", "Strong"]));
    let meter_w = w - label_w - 8;
    let seg = ((meter_w - 8) / 3).max(1);
    let py = r.px(y + h + 8 + 2);
    for i in 0..3 {
        let px = r.px(x + i * (seg + 4) + seg / 2);
        let actual = r.pixels()[py as usize * stride + px as usize];
        if (i as usize) < active {
            assert_eq!(actual, rgb_to_u32(color), "visible strength segment {i} at width {}", r.size().0);
        } else {
            assert_ne!(actual, rgb_to_u32(color), "inactive segment {i}");
        }
    }
}
#[test]
fn bl1158_narrow_account_form_paints_all_three_strong_segments() {
    let theme = Theme::dark();
    let mut s = InstallerState::new(true);
    s.step = Step::UserSetup;
    let _ = frame(&s, &theme, 900, 1.0);
    click(&mut s, 2);
    assert_eq!(s.type_text("Abcdefgh1234"), Outcome::Changed);
    let r = frame(&s, &theme, 900, 1.0);
    assert_meter(&r, 3, theme.ok);
}

fn assert_label(r: &Renderer, label: &str, color: [u8; 3]) {
    // BL2544: the word sits 8 px to the right of the three segments, in the caption role and the level's colour
    let (x, y, w, h) = field(2);
    let stride = r.size_px().0 as usize;
    let mut ink = 0;
    for py in r.px(y + h + 8 - 8)..r.px(y + h + 8 + 14) {
        for px in r.px(x + w / 2)..r.px(x + w) {
            let p = sankasi_toolkit::render::u32_to_rgb(r.pixels()[py as usize * stride + px as usize]);
            if (0..3).all(|c| (p[c] as i32 - color[c] as i32).abs() <= 24) {
                ink += 1;
            }
        }
    }
    assert!(ink > 6, "the {label} word is drawn in the level's colour beside the meter: {ink} px");
}
fn save(r: &Renderer, name: &str) {
    let dir = std::env::temp_dir().join("dev-bl1158");
    std::fs::create_dir_all(&dir).unwrap();
    let (w, h) = r.size_px();
    let mut e = png::Encoder::new(
        std::fs::File::create(dir.join(format!("{name}.png"))).unwrap(),
        w,
        h,
    );
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let data: Vec<u8> = r
        .pixels()
        .iter()
        .flat_map(|&p| sankasi_toolkit::render::u32_to_rgb(p))
        .collect();
    e.write_header().unwrap().write_image_data(&data).unwrap();
}
#[test]
fn bl1158_real_user_fields_and_strength_follow_typing_and_backspace() {
    for (mode, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        for width in [900, 1280, 1920] {
            for scale in [1.0, 1.25, 2.0] {
                let mut s = InstallerState::new(true);
                s.step = Step::UserSetup;
                let _ = frame(&s, &theme, width, scale);
                click(&mut s, 0);
                s.type_text("Ann Example");
                assert_eq!(s.user.username, "ann");
                click(&mut s, 1);
                s.type_text("_2!");
                // BL2544: the mark is typed (and reported by the inline error); backspace removes it
                assert_eq!(s.user.username, "ann_2!");
                s.backspace();
                assert_eq!(s.user.username, "ann_2");
                let r = frame(&s, &theme, width, scale);
                // BL4331: an empty password shows no word beside the meter
                assert_meter(&r, 0, theme.ok);
                click(&mut s, 2);
                assert_eq!(s.try_advance(), Outcome::Changed);
                assert_eq!(
                    s.step,
                    Step::UserSetup,
                    "empty account password cannot continue"
                );
                for (typed, label, count, color) in [
                    ("abc", "Weak", 1, theme.danger),
                    ("defg1", "Fair", 2, theme.warn),
                    ("Hijk", "Strong", 3, theme.ok),
                ] {
                    assert_eq!(s.type_text(typed), Outcome::Changed);
                    let r = frame(&s, &theme, width, scale);
                    assert_meter(&r, count, color);
                    assert_label(&r, label, color);
                    if width == 1280 && scale == 1.0 {
                        save(&r, &format!("{mode}-{label}"));
                    }
                    if width == 900 && scale == 1.0 && label == "Strong" {
                        save(&r, &format!("{mode}-narrow-Strong"));
                    }
                }
                // Same-length edits must leave the password field's pixels
                // identical: only bullets are painted, never the raw secret.
                let before = frame(&s, &theme, width, scale);
                let rect = field(2);
                s.backspace();
                s.type_text("Z");
                let after = frame(&s, &theme, width, scale);
                let stride = after.size_px().0 as usize;
                for py in after.px(rect.1 + 1)..after.px(rect.1 + rect.3 - 1) {
                    for px in after.px(rect.0 + 1)..after.px(rect.0 + rect.2 - 1) {
                        let i = py as usize * stride + px as usize;
                        assert_eq!(
                            before.pixels()[i],
                            after.pixels()[i],
                            "password field must stay masked"
                        );
                    }
                }
                for _ in 0..4 {
                    s.backspace();
                }
                let r = frame(&s, &theme, width, scale);
                assert_meter(&r, 2, theme.warn);
                assert_label(&r, "Fair", theme.warn);
                for _ in 0..8 {
                    s.backspace();
                }
                let r = frame(&s, &theme, width, scale);
                assert_meter(&r, 0, theme.ok);
                // BL4331: an empty password shows no word beside the meter
            }
        }
    }
}
