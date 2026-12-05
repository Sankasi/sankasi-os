//! BL3501: the Custom tile source: a URL template such as `https://tile.example.org/{z}/{x}/{y}.png` (docs/design/maps-greeter-lockcard.md
//! Part 1). `{z}`, `{x}` and `{y}` are required, `{s}` (a subdomain, a, b or c, by tile) and `{r}` (`@2x` on a retina screen, else nothing)
//! are optional, nothing else in braces is allowed, and the template is at most 512 characters. A tile is a PNG, fetched over HTTP.
use crate::model::*;
use std::io::Read;
use std::sync::Arc;

pub const MAX_TEMPLATE: usize = 512;
pub const PLACEHOLDER: &str = "{z}/{x}/{y}.png";
pub const HELPER: &str = "Use {z} zoom, {x} column, {y} row. Optional: {s} subdomain, {r} retina suffix.";
pub const ERROR: &str = "Template must include {z}, {x} and {y} tokens.";
const MAX_TILE_BYTES: u64 = 4 << 20;
const MAX_SIDE: u32 = 1024;

/// Whether `t` is a usable template: at most 512 characters, `{z}`, `{x}` and `{y}` each there (lower case, as written), and no other token.
pub fn validate(t: &str) -> Result<(), &'static str> {
    if t.chars().count() > MAX_TEMPLATE {
        return Err(ERROR);
    }
    for need in ["{z}", "{x}", "{y}"] {
        if !t.contains(need) {
            return Err(ERROR);
        }
    }
    let mut rest = t;
    while let Some(i) = rest.find(['{', '}']) {
        if rest.as_bytes()[i] == b'}' {
            return Err(ERROR);
        }
        let Some(j) = rest[i..].find('}') else { return Err(ERROR) };
        if !["{z}", "{x}", "{y}", "{s}", "{r}"].contains(&&rest[i..i + j + 1]) {
            return Err(ERROR);
        }
        rest = &rest[i + j + 1..];
    }
    Ok(())
}

/// The address of tile `id`: `{s}` rotates through a, b and c by the tile, `{r}` is `@2x` when `retina`.
pub fn expand(t: &str, id: TileId, retina: bool) -> String {
    let s = ["a", "b", "c"][((id.x + id.y) % 3) as usize];
    t.replace("{z}", &id.z.to_string()).replace("{x}", &id.x.to_string()).replace("{y}", &id.y.to_string()).replace("{s}", s).replace("{r}", if retina { "@2x" } else { "" })
}

/// A PNG as RGBA.
pub fn decode_png(bytes: &[u8]) -> Result<Raster, String> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    if info.width == 0 || info.height == 0 || info.width > MAX_SIDE || info.height > MAX_SIDE {
        return Err("tile size".into());
    }
    let n = (info.width * info.height) as usize;
    let data = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => data.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|g| [*g, *g, *g, 255]).collect(),
        png::ColorType::Indexed => return Err("indexed tile".into()),
    };
    if rgba.len() != n * 4 {
        return Err("tile data".into());
    }
    Ok(Raster { w: info.width, h: info.height, rgba })
}

/// Tiles from a template over HTTP (a short timeout: the frame waits on a tile, so a dead server must not hold the window).
pub struct CustomSource {
    pub template: String,
    pub retina: bool,
    agent: ureq::Agent,
}

impl CustomSource {
    pub fn new(template: &str) -> CustomSource {
        let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_millis(1500)).user_agent("sankasi-maps/0.1").build();
        CustomSource { template: template.to_string(), retina: false, agent }
    }
}

impl TileSource for CustomSource {
    fn fetch(&mut self, id: TileId) -> Result<Tile, String> {
        let url = expand(&self.template, id, self.retina);
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err("the template is not an http or https address".into());
        }
        let resp = self.agent.get(&url).call().map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        resp.into_reader().take(MAX_TILE_BYTES).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        let r = decode_png(&bytes)?;
        Ok(Tile { features: vec![], raster: Some(Arc::new(r)) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_template_needs_z_x_and_y_and_allows_s_and_r_and_nothing_else() {
        assert!(validate("https://tile.example.org/{z}/{x}/{y}.png").is_ok());
        assert!(validate("https://{s}.tile.example.org/{z}/{x}/{y}{r}.png").is_ok());
        assert!(validate("{z}/{x}/{y}.png").is_ok(), "the placeholder itself is a valid shape");
        for bad in ["https://tile.example.org/{x}/{y}.png", "https://t/{z}/{y}.png", "https://t/{z}/{x}.png", "https://t/{Z}/{x}/{y}.png", "https://t/{z}/{x}/{y}/{w}.png", "https://t/{z}/{x}/{y}/{", "https://t/{z}/{x}/{y}}", ""] {
            assert_eq!(validate(bad), Err(ERROR), "{bad}");
        }
        let long = format!("https://t/{{z}}/{{x}}/{{y}}/{}", "a".repeat(600));
        assert!(validate(&long).is_err(), "more than 512 characters");
        let ok512 = format!("{{z}}/{{x}}/{{y}}{}", "a".repeat(512 - 11));
        assert_eq!(ok512.chars().count(), 512);
        assert!(validate(&ok512).is_ok());
    }

    #[test]
    fn expansion_rotates_the_subdomain_and_adds_the_retina_suffix() {
        let t = "https://{s}.t.example/{z}/{x}/{y}{r}.png";
        assert_eq!(expand(t, TileId { z: 5, x: 3, y: 4 }, false), "https://b.t.example/5/3/4.png");
        assert_eq!(expand(t, TileId { z: 5, x: 3, y: 5 }, true), "https://c.t.example/5/3/5@2x.png");
        assert_eq!(expand(t, TileId { z: 5, x: 0, y: 0 }, false), "https://a.t.example/5/0/0.png");
    }
}

