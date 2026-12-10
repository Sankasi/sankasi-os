//! Glyphs: the Fluent icons the design set has (design/fluent/engine-icons.json) and the few it has not (shuffle, repeat all, the
//! drag grip; heart, heart-filled, crop, pause and flip-horizontal are the design team's SVGs in assets/glyphs), drawn here as small SVGs in the same 24 px grid and stroke weight. Rasterised once per (glyph, size, scale, colour).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use sankasi_appui::Rgb;
use sankasi_toolkit::icons::{blit_icon, svg_icon, IconBitmap};
use sankasi_toolkit::render::Renderer;
use std::collections::HashMap;
use std::sync::OnceLock;

static FLUENT_JSON: &str = include_str!("../../../design/fluent/engine-icons.json");

fn table() -> &'static HashMap<String, String> {
    static T: OnceLock<HashMap<String, String>> = OnceLock::new();
    T.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(FLUENT_JSON).expect("engine-icons.json");
        let mut m = HashMap::new();
        if let Some(o) = v["icons"].as_object() {
            for (name, e) in o {
                if let Some(d) = e["24"].as_str() {
                    m.insert(name.clone(), d.to_string());
                }
                if let Some(d) = e["24f"].as_str() {
                    m.insert(format!("{name}-filled"), d.to_string());
                }
            }
        }
        m
    })
}

/// SVG of a glyph by name: `fluent name` from the Fluent set, or one of ours (pause, shuffle, repeat, repeat-one, grip).
pub fn svg(name: &str) -> Option<String> {
    let wrap = |inner: &str| format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" width=\"24\" height=\"24\">{inner}</svg>");
    Some(match name {
        // the design team's 24 px glyphs (docs/design/store-page-camera-mute-glyphs.md section 3): 1.5 px round stroke, currentColor
        "heart" => include_str!("../assets/glyphs/heart.svg").to_string(),
        "heart-filled" => include_str!("../assets/glyphs/heart-filled.svg").to_string(),
        "crop" => include_str!("../assets/glyphs/crop.svg").to_string(),
        // the design team's repeat toggle of the slideshow control bar (docs/design/photos-slideshow-repeat.md section 2)
        "repeat" => include_str!("../assets/glyphs/repeat.svg").to_string(),
        "repeat-off" => include_str!("../assets/glyphs/repeat-off.svg").to_string(),
        "pause" => include_str!("../assets/glyphs/pause.svg").to_string(),
        "flip_horizontal" | "flip-horizontal" => include_str!("../assets/glyphs/flip-horizontal.svg").to_string(),
        other => {
            let d = table().get(other)?;
            wrap(&format!("<path d=\"{d}\" fill=\"currentColor\"/>"))
        }
    })
}

#[derive(Default)]
pub struct Glyphs {
    cache: HashMap<(String, u32, u32, Rgb), Option<IconBitmap>>,
}

impl Glyphs {
    /// Draw glyph `name` as a `size` px square with its top left at (x, y), tinted `c`.
    pub fn draw(&mut self, buf: &mut Renderer, name: &str, size: u32, x: i32, y: i32, c: Rgb) {
        let scale = buf.scale_f().ceil() as u32;
        let icon = self.cache.entry((name.to_string(), size, scale, c)).or_insert_with(|| svg(name).and_then(|s| svg_icon(&s, size, scale, c)));
        if let Some(i) = icon {
            blit_icon(buf, i, x, y);
        }
    }

    /// Centred in a rect.
    pub fn draw_in(&mut self, buf: &mut Renderer, name: &str, size: u32, r: (i32, i32, i32, i32), c: Rgb) {
        self.draw(buf, name, size, r.0 + (r.2 - size as i32) / 2, r.1 + (r.3 - size as i32) / 2, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(name: &str) -> (u32, u32) {
        let i = svg_icon(&svg(name).unwrap_or_else(|| panic!("{name}")), 24, 1, [255, 255, 255]).expect("rasterises");
        (i.width, i.pixels.chunks(4).map(|p| p[3] as u32).sum())
    }

    #[test]
    fn the_five_astra_glyphs_are_the_spec_svgs_and_draw() {
        for n in ["heart", "heart-filled", "crop", "pause", "flip_horizontal"] {
            let s = svg(n).unwrap();
            assert!(s.contains("viewBox=\"0 0 24 24\""), "{n}");
            assert!(s.contains("currentColor"), "{n}");
            assert!(ink(n).1 > 0, "{n} draws");
        }
        assert!(svg("heart").unwrap().contains("stroke-width=\"1.5\""));
        assert!(svg("flip_horizontal").unwrap().contains("stroke-dasharray=\"2 2\""), "the dashed axis");
        assert_eq!(svg("flip-horizontal"), svg("flip_horizontal"));
        assert!(ink("heart-filled").1 > ink("heart").1 * 2, "the filled heart is solid, the outline is a line");
    }
}
