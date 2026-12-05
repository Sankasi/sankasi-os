//! Glyphs: the Fluent icons the design set has (design/fluent/engine-icons.json) and the few it has not (pause, shuffle, repeat all, the
//! drag grip), drawn here as small SVGs in the same 24 px grid and stroke weight. Rasterised once per (glyph, size, scale, colour).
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
        // the design team's media glyphs (docs: design-review/design-icons2/spec.md 1): stroke 1.5, round caps, currentColor
        "pause" => include_str!("../icons/pause.svg").to_string(),
        "shuffle" => include_str!("../icons/shuffle.svg").to_string(),
        "repeat" => include_str!("../icons/repeat-all.svg").to_string(),
        "repeat-one" => include_str!("../icons/repeat-one.svg").to_string(),
        "grip" => include_str!("../icons/drag-grip.svg").to_string(),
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
