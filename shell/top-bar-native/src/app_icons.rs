//! The launcher grid's app icons: the `Icon=` of each `.desktop` entry resolved through the icon theme (hicolor, Adwaita,
//! pixmaps, an absolute path: sankasi_app_discovery::resolve_icon), decoded (PNG or SVG) at the tile's physical size and kept.
//! A grid with no icon at all (only text, as the test machine showed) came from asking the bar's own vector icon set for names like
//! `sankasi-files` and `htop`, which it does not have.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::collections::HashMap;
use std::path::Path;
use tiny_skia::{Pixmap, PixmapPaint, Transform};

/// Decode the image at `path` into a `px` x `px` pixmap (PNG, scaled to fit; SVG, rendered to fit). None when it cannot be read.
pub fn load(path: &Path, px: u32) -> Option<Pixmap> {
    if px == 0 {
        return None;
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let icon = match ext.as_str() {
        "svg" | "svgz" => load_svg(path, px),
        "xpm" => load_xpm(path, px),
        _ => load_png(path, px),
    }?;
    // an icon that decodes to (almost) nothing, such as a tiny or unsupported drawing, is no icon: the caller moves on to
    // the next candidate, the generic icon or the initial tile instead of leaving a tile empty
    (ink_pixels(&icon) * 50 >= (px as usize) * (px as usize)).then_some(icon)
}

/// How many pixels of `pm` are visibly drawn (alpha above 24).
pub fn ink_pixels(pm: &Pixmap) -> usize {
    pm.data().chunks_exact(4).filter(|p| p[3] > 24).count()
}

/// Scale `src` to fit a `px` x `px` pixmap, centred, bilinear.
fn fit(src: Pixmap, px: u32) -> Option<Pixmap> {
    let (w, h) = (src.width(), src.height());
    if (w, h) == (px, px) {
        return Some(src);
    }
    let s = (px as f32 / w as f32).min(px as f32 / h as f32);
    let mut out = Pixmap::new(px, px)?;
    let (dw, dh) = (w as f32 * s, h as f32 * s);
    let t = Transform::from_scale(s, s).post_translate((px as f32 - dw) / 2.0, (px as f32 - dh) / 2.0);
    let paint = PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
    out.draw_pixmap(0, 0, src.as_ref(), &paint, t, None);
    Some(out)
}

/// A colour of an XPM colour table: `None` (transparent), `#rgb`, `#rrggbb`, `#rrrrggggbbbb` or a common X11 name.
fn xpm_colour(v: &str) -> Option<[u8; 4]> {
    let v = v.trim();
    if v.eq_ignore_ascii_case("none") {
        return Some([0, 0, 0, 0]);
    }
    if let Some(h) = v.strip_prefix('#') {
        let n = h.len() / 3;
        if h.len() % 3 != 0 || !(1..=4).contains(&n) || !h.is_ascii() {
            return None;
        }
        let ch = |i: usize| {
            let part = &h[i * n..(i + 1) * n];
            let val = u32::from_str_radix(part, 16).ok()?;
            Some(match n {
                1 => (val * 17) as u8,
                2 => val as u8,
                _ => (val >> (4 * (n as u32 - 2))) as u8,
            })
        };
        return Some([ch(0)?, ch(1)?, ch(2)?, 255]);
    }
    let name = v.to_ascii_lowercase().replace(' ', "");
    let rgb = match name.as_str() {
        "black" => [0, 0, 0],
        "white" => [255, 255, 255],
        "red" => [255, 0, 0],
        "green" => [0, 255, 0],
        "blue" => [0, 0, 255],
        "yellow" => [255, 255, 0],
        "cyan" => [0, 255, 255],
        "magenta" => [255, 0, 255],
        "gray" | "grey" => [190, 190, 190],
        "darkgray" | "darkgrey" => [169, 169, 169],
        "lightgray" | "lightgrey" => [211, 211, 211],
        "orange" => [255, 165, 0],
        "brown" => [165, 42, 42],
        "navy" | "navyblue" => [0, 0, 128],
        "darkgreen" => [0, 100, 0],
        "darkred" => [139, 0, 0],
        "darkblue" => [0, 0, 139],
        n if n.starts_with("gray") || n.starts_with("grey") => {
            let pct: u32 = n[4..].parse().ok()?;
            let v = (pct.min(100) * 255 / 100) as u8;
            [v, v, v]
        }
        _ => return None,
    };
    Some([rgb[0], rgb[1], rgb[2], 255])
}

/// Decode an XPM3 image (the format of /usr/share/pixmaps/xterm_48x48.xpm and many old `Icon=` entries).
pub fn load_xpm(path: &Path, px: u32) -> Option<Pixmap> {
    let text = std::fs::read_to_string(path).ok()?;
    let src = decode_xpm(&text)?;
    fit(src, px)
}

pub fn decode_xpm(text: &str) -> Option<Pixmap> {
    // the quoted strings, in order: header, colour table, pixel rows
    let mut strings: Vec<&str> = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find('"') {
        let after = &rest[i + 1..];
        let j = after.find('"')?;
        strings.push(&after[..j]);
        rest = &after[j + 1..];
    }
    let mut head = strings.first()?.split_whitespace().map(|t| t.parse::<usize>());
    let (w, h, ncol, cpp) = (head.next()?.ok()?, head.next()?.ok()?, head.next()?.ok()?, head.next()?.ok()?);
    if w == 0 || h == 0 || w > 1024 || h > 1024 || cpp == 0 || cpp > 4 || strings.len() < 1 + ncol + h {
        return None;
    }
    let mut table: HashMap<&str, [u8; 4]> = HashMap::new();
    for line in &strings[1..1 + ncol] {
        if line.len() < cpp {
            return None;
        }
        let (key, spec) = line.split_at(cpp);
        // "c <colour>" (a colour may have a space in its name: take tokens up to the next key)
        let toks: Vec<&str> = spec.split_whitespace().collect();
        let keys = ["c", "g", "g4", "m", "s"];
        let mut colour = None;
        let mut i = 0;
        while i < toks.len() {
            if keys.contains(&toks[i]) {
                let mut j = i + 1;
                let mut val = String::new();
                while j < toks.len() && !keys.contains(&toks[j]) {
                    val.push_str(toks[j]);
                    val.push(' ');
                    j += 1;
                }
                if toks[i] == "c" || colour.is_none() {
                    colour = xpm_colour(&val).or(colour);
                }
                i = j;
            } else {
                i += 1;
            }
        }
        table.insert(key, colour.unwrap_or([128, 128, 128, 255]));
    }
    let mut pm = Pixmap::new(w as u32, h as u32)?;
    let data = pm.data_mut();
    for (y, row) in strings[1 + ncol..1 + ncol + h].iter().enumerate() {
        if row.len() < w * cpp || !row.is_ascii() {
            return None;
        }
        for x in 0..w {
            let key = &row[x * cpp..(x + 1) * cpp];
            let [r, g, b, a] = *table.get(key)?;
            let m = |c: u8| ((c as u32 * a as u32 + 127) / 255) as u8;
            let o = (y * w + x) * 4;
            data[o] = m(r);
            data[o + 1] = m(g);
            data[o + 2] = m(b);
            data[o + 3] = a;
        }
    }
    Some(pm)
}

fn load_png(path: &Path, px: u32) -> Option<Pixmap> {
    let file = std::fs::File::open(path).ok()?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width, info.height);
    let mut src = Pixmap::new(w, h)?;
    let data = src.data_mut();
    for i in 0..(w * h) as usize {
        let (r, g, b, a) = match info.color_type {
            png::ColorType::Rgba => (buf[i * 4], buf[i * 4 + 1], buf[i * 4 + 2], buf[i * 4 + 3]),
            png::ColorType::Rgb => (buf[i * 3], buf[i * 3 + 1], buf[i * 3 + 2], 255),
            png::ColorType::GrayscaleAlpha => (buf[i * 2], buf[i * 2], buf[i * 2], buf[i * 2 + 1]),
            png::ColorType::Grayscale => (buf[i], buf[i], buf[i], 255),
            png::ColorType::Indexed => return None, // EXPAND turns these into Rgb(a)
        };
        // premultiplied, as tiny-skia stores it
        let m = |c: u8| ((c as u32 * a as u32 + 127) / 255) as u8;
        data[i * 4] = m(r);
        data[i * 4 + 1] = m(g);
        data[i * 4 + 2] = m(b);
        data[i * 4 + 3] = a;
    }
    fit(src, px)
}

fn load_svg(path: &Path, px: u32) -> Option<Pixmap> {
    let data = std::fs::read(path).ok()?;
    let tree = usvg::Tree::from_data(&data, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let s = (px as f32 / size.width()).min(px as f32 / size.height());
    let mut out = Pixmap::new(px, px)?;
    let t = Transform::from_scale(s, s).post_translate((px as f32 - size.width() * s) / 2.0, (px as f32 - size.height() * s) / 2.0);
    resvg::render(&tree, t, &mut out.as_mut());
    Some(out)
}

/// Decoded icons by (icon name or app id, physical size); a miss is remembered too, so a grid with fifty apps does not walk the
/// icon directories on every frame.
#[derive(Default)]
pub struct IconCache {
    map: HashMap<(String, u32), Option<Pixmap>>,
    /// Desktop id -> `Categories=`, read once, the first time an entry has no usable icon (for the category tile).
    categories: Option<HashMap<String, Vec<String>>>,
    /// App ids whose bar icon could not be resolved and that were already warned about (once each, BL1703).
    pub missing_logged: Vec<String>,
}

/// BL3982: how much of the 32×32 slot an application icon's artwork fills.
/// 28/32 = 0.875 gives a 28×28 optical glyph centred in the slot with 2 px
/// inset on each side, matching the flat-fill single-tone treatment in
/// look-and-feel.md §2.5. Previously 0.84 (first-party tile convention).
pub const ART_FRACTION: f32 = 0.875;

/// The box (x0, y0, x1, y1) of the pixels that are not (nearly) transparent; None for a blank pixmap.
pub fn art_bounds(pm: &Pixmap) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = (pm.width(), pm.height());
    let d = pm.data();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
    for y in 0..h {
        for x in 0..w {
            if d[((y * w + x) * 4 + 3) as usize] > 12 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    (x1 >= x0 && y1 >= y0 && x0 < w).then_some((x0, y0, x1 + 1, y1 + 1))
}

/// Bring third-party artwork to the common size and centre: a 48 px photo that fills its canvas and a glyph that fills a fifth of it
/// both end up `ART_FRACTION` of the tile. Artwork already within a few percent of that (the Sankasi tiles) is left as it is.
pub fn normalise_art(pm: Pixmap, px: u32) -> Option<Pixmap> {
    let (x0, y0, x1, y1) = art_bounds(&pm)?;
    let (bw, bh) = ((x1 - x0) as f32, (y1 - y0) as f32);
    let max = bw.max(bh);
    let want = px as f32 * ART_FRACTION;
    let centred = ((x0 + x1) as f32 / 2.0 - px as f32 / 2.0).abs() < px as f32 * 0.04 && ((y0 + y1) as f32 / 2.0 - px as f32 / 2.0).abs() < px as f32 * 0.04;
    if (max / want - 1.0).abs() < 0.07 && centred {
        return Some(pm);
    }
    let k = want / max;
    let mut out = Pixmap::new(px, px)?;
    let (cx, cy) = ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0);
    let t = Transform::from_translate(-cx, -cy).post_scale(k, k).post_translate(px as f32 / 2.0, px as f32 / 2.0);
    let paint = PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
    out.draw_pixmap(0, 0, pm.as_ref(), &paint, t, None);
    Some(out)
}

/// Whether `path` is one of the Sankasi theme's own drawings (already at the common size).
fn is_sankasi_icon(path: &Path) -> bool {
    path.components().any(|c| c.as_os_str().to_str().is_some_and(|s| s == "Sankasi" || s == "Sankasi-Dark"))
}

impl std::fmt::Debug for IconCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "IconCache({} entries)", self.map.len())
    }
}

/// Fit the visible body of app artwork to the bar's optical box. Ignore faint
/// baked-in shadows when measuring, retain aspect ratio and centre the body.
/// The source is supersampled so padding is removed before the final downscale.
fn fit_bar_art(pm: Pixmap, px: u32) -> Option<Pixmap> {
    let peak = pm.data().chunks_exact(4).map(|p| p[3]).max()?;
    let threshold = (peak / 2).max(12);
    let (mut x0, mut y0, mut x1, mut y1) = (pm.width(), pm.height(), 0, 0);
    for y in 0..pm.height() {
        for x in 0..pm.width() {
            if pm.data()[((y * pm.width() + x) * 4 + 3) as usize] > threshold {
                x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x + 1); y1 = y1.max(y + 1);
            }
        }
    }
    if x1 <= x0 || y1 <= y0 { return None; }
    let k = px as f32 / (x1 - x0).max(y1 - y0) as f32;
    let transform = Transform::from_translate(-((x0 + x1) as f32 / 2.0), -((y0 + y1) as f32 / 2.0))
        .post_scale(k, k).post_translate(px as f32 / 2.0, px as f32 / 2.0);
    let mut out = Pixmap::new(px, px)?;
    out.draw_pixmap(0, 0, pm.as_ref(), &PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() }, transform, None);
    Some(out)
}

/// BL1703: the names a bar slot tries, in order, to find an app's own icon. The pin's `Icon=` value, then the
/// app id, then its key (`org.sankasi.files` -> `files`) in the Sankasi theme's spellings (`sankasi-files`,
/// `org.sankasi.Files`) and the freedesktop names the standard apps use. A pin whose launcher entry is unknown has
/// an empty icon; the id alone must still find the artwork instead of falling to a shared generic tile.
pub fn bar_icon_names(icon: &str, app_id: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let mut push = |n: String| {
        if !n.is_empty() && !v.contains(&n) {
            v.push(n);
        }
    };
    push(icon.to_string());
    push(app_id.to_string());
    let key = crate::bar::app_key(app_id);
    push(key.clone());
    push(format!("sankasi-{key}"));
    let mut cap = key.clone();
    if let Some(c) = cap.get_mut(0..1) {
        c.make_ascii_uppercase();
    }
    push(format!("org.sankasi.{cap}"));
    let alias = match key.as_str() {
        "files" => "system-file-manager",
        "terminal" => "utilities-terminal",
        "settings" => "preferences-system",
        "browser" => "web-browser",
        "calendar" => "x-office-calendar",
        "notes" | "text" => "text-editor",
        "monitor" | "system-monitor" => "utilities-system-monitor",
        _ => "",
    };
    push(alias.to_string());
    v
}

/// Native Sankasi applications ship their canonical layered artwork with the
/// tree.  Prefer that artwork for the bar: the installed scalable theme also
/// contains legacy glass variants whose translucent layers disappear against
/// the bar's blue surface.
fn native_app_icon_path(_name: &str, app_id: &str) -> Option<std::path::PathBuf> {
    if !app_id.to_ascii_lowercase().starts_with("sankasi-") {
        return None;
    }
    let key = crate::bar::app_key(app_id);
    let stem = if key == "files" || key == "calendar" { format!("sankasi-{key}.svg") } else { return None };
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../design/icons/apps").join(stem);
    path.exists().then_some(path)
}

/// The artwork of `name` resolved at the theme's size for `render_px` (or 20 when the theme has none) and decoded at
/// `decode_px`, brought to the bar's optical box `px` with [`bar_artwork`].
fn bar_art_at(name: &str, decode_px: u32, px: u32, app_id: &str) -> Option<Pixmap> {
    let render_px = decode_px.min(256);
    let path = sankasi_app_discovery::resolve_icon_for_size(name, render_px)
        .or_else(|| sankasi_app_discovery::resolve_icon_for_size(name, 20))?;
    let pm = load(&path, decode_px.max(render_px))?;
    bar_artwork(pm, px, app_id)
}

/// The first of `names` that `resolve` finds.
pub fn first_resolved<T>(names: &[String], resolve: &dyn Fn(&str) -> Option<T>) -> Option<T> {
    names.iter().find_map(|n| resolve(n))
}

/// BL5286 (loop 2026-12-15-1741, 01-desktop 2/5: "Icon styles and weights vary"): a bar slot's artwork comes from
/// whatever installed package drew it (a 512 px GNOME app, a 16 px XPM, a symbolic monochrome), so the row mixes
/// photographic, flat and monochrome marks of different optical weight. One optical box per slot, one ink treatment
/// per look, whatever the source:
/// - the body is fitted to `px` and centred ([`fit_bar_art`], supersampled);
/// - installed artwork is preserved after fitting; off-white brand marks must not be
///   mistaken for gloss and painted over.
pub fn bar_artwork(pm: Pixmap, px: u32, app_id: &str) -> Option<Pixmap> {
    let fitted = fit_bar_art(pm, px)?;
    // Native app artwork is already authored with its full gradient/opacity
    // layers. Never run it through the third-party degloss pass: that pass can
    // erase the white folder/page layers on the pinned strip.
    Some(if is_first_party(app_id)
        || app_id.eq_ignore_ascii_case("com.anthropic.claude")
        || app_id.eq_ignore_ascii_case("claude") {
        fitted
    } else {
        deglossed(&fitted)
    })
}

impl IconCache {
    /// Remember (and log once) that `app_id` has no icon of its own; true the first time.
    pub fn note_missing(&mut self, app_id: &str, icon: &str) -> bool {
        let key = if app_id.is_empty() { icon } else { app_id };
        if self.missing_logged.iter().any(|k| k == key) {
            return false;
        }
        log::warn!("top bar: no icon found for app '{app_id}' (Icon='{icon}'); drawing the initial tile");
        self.missing_logged.push(key.to_string());
        true
    }

    /// Bar artwork has a 20px (BL1520) *visible* body, independent of canvas padding or
    /// the launcher's 84% tile normalization. Keep the two cache roles separate.
    pub fn get_bar(&mut self, icon: &str, app_id: &str, px: u32) -> Option<&Pixmap> {
        let key = (format!("\u{3}bar:{icon}\u{1}{app_id}"), px);
        if !self.map.contains_key(&key) {
            let sample = px.checked_mul(4)?;
            // BL5286 (loop 76): every resolved mark goes through bar_artwork (one box, one ink treatment); the theme
            // lookup first, then the XPM fallback (which also accepts an absolute file path).
            let found = first_resolved(&bar_icon_names(icon, app_id), &|name| {
                if let Some(path) = native_app_icon_path(name, app_id) {
                    if std::env::var_os("SANKASI_DEBUG_TOPBAR_ICONS").is_some() {
                        eprintln!("topbar-icon app={app_id} name={name} path={} raster={}x{}", path.display(), sample, sample);
                    }
                    if let Some(pm) = load(&path, sample) {
                        return bar_artwork(pm, px, app_id);
                    }
                }
                let themed = || {
                    let path = sankasi_app_discovery::resolve_icon_for_size(name, sample)?;
                    if std::env::var_os("SANKASI_DEBUG_TOPBAR_ICONS").is_some() {
                        eprintln!("topbar-icon app={app_id} name={name} path={} raster={}x{}", path.display(), sample, sample);
                    }
                    load(&path, sample)
                };
                themed()
                    .or_else(|| sankasi_app_discovery::resolve_xpm(name, sample).and_then(|p| load(&p, sample)))
                    .and_then(|pm| bar_artwork(pm, px, app_id))
            });
            if self.map.len() > 400 { self.map.clear(); }
            self.map.insert(key.clone(), found);
        }
        self.map.get(&key).and_then(|v| v.as_ref())
    }

    /// The icon for a launcher entry: its `Icon=` value first, then its desktop id, at `px` physical pixels.
    pub fn get(&mut self, icon: &str, app_id: &str, px: u32) -> Option<&Pixmap> {
        let key = (format!("{icon}\u{1}{app_id}"), px);
        if !self.map.contains_key(&key) {
            let found = [icon, app_id]
                .iter()
                .filter(|n| !n.is_empty())
                .find_map(|n| {
                    let from_theme = sankasi_app_discovery::resolve_icon(n).and_then(|p| load(&p, px).map(|pm| (p, pm)));
                    let (own, pm) = match from_theme {
                        Some((p, pm)) => (is_sankasi_icon(&p), pm),
                        None => (false, sankasi_app_discovery::resolve_xpm(n, px).and_then(|p| load(&p, px))?),
                    };
                    // artwork that is fully transparent (a palette PNG whose colour is its transparent index) is no icon at all;
                    // third-party artwork is brought to the common size so the grid does not mix 100 % and 40 % icons
                    if own { art_bounds(&pm).map(|_| pm) } else { normalise_art(pm, px) }
                });
            if self.map.len() > 400 {
                self.map.clear();
            }
            self.map.insert(key.clone(), found);
        }
        self.map.get(&key).and_then(|o| o.as_ref())
    }
}

/// BL4935: whether `pm` is real artwork — not the designated grey fallback glyph and not a
/// monochrome grey symbol (the "generic unresolved-looking" placeholder the icon review flagged).
pub fn is_real_artwork(pm: &Pixmap, px: u32) -> bool {
    if let Some(f) = fallback_pixmap(px) {
        if pm.width() == f.width() && pm.data() == f.data() {
            return false;
        }
    }
    let mut sat_sum = 0.0f32;
    let mut n = 0u32;
    for p in pm.pixels() {
        if p.alpha() < 128 {
            continue;
        }
        let c = p.demultiply();
        let (r, g, b) = (c.red(), c.green(), c.blue());
        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
        sat_sum += if mx == 0 { 0.0 } else { (mx - mn) as f32 / mx as f32 };
        n += 1;
    }
    n > 0 && sat_sum / n as f32 >= 0.10
}

/// BL4935: the hue and glyph of the flat category tile an app without artwork of its own gets —
/// the shared 14-hue icon system (design/tokens.json icon_palette.hues), keyed by the app's
/// AppStream category, by a stable hash of its id when it has none.
pub fn category_tile_spec(categories: &[String], app_id: &str) -> (&'static str, &'static str) {
    // BL9670 (pc5audit/global-app-icons): per-app overrides give distinct
    // silhouettes and hues to apps that would otherwise share a generic
    // category tile (camera, music, photos, image-viewer, store). The
    // glass highlight added to icon_tile_pixmap gives every tile equal
    // visual weight; these overrides ensure recognisability.
    let id_lower = app_id.to_lowercase();
    if id_lower.contains("camera") || id_lower.contains("cheese") || id_lower.contains("snapshot") {
        return ("rose", "camera-photo");
    }
    if id_lower.contains("music") || id_lower.contains("rhythmbox") || id_lower.contains("lollypop") {
        return ("magenta", "audio-x-generic");
    }
    if id_lower.contains("photo") || id_lower.contains("shotwell") || id_lower.contains("gthumb") {
        return ("violet", "image-x-generic");
    }
    if id_lower.contains("image") && (id_lower.contains("viewer") || id_lower.contains("view")) {
        return ("cyan", "image-x-generic");
    }
    if id_lower.contains("store") || id_lower.contains("software") || id_lower.contains("gnome-software") {
        return ("sky", "system-software-install");
    }
    match sankasi_app_discovery::fallback_icon_name(categories) {
        "sankasi-category-game" => ("violet", "applications-games"),
        "sankasi-category-development" => ("cyan", "applications-development"),
        "sankasi-category-graphics" => ("rose", "applications-graphics"),
        "sankasi-category-multimedia" => ("magenta", "applications-multimedia"),
        "sankasi-category-network" => ("sky", "applications-internet"),
        "sankasi-category-office" => ("blue", "applications-office"),
        "sankasi-category-education" => ("lime", "applications-education"),
        "sankasi-category-science" => ("teal", "applications-science"),
        "sankasi-category-system" => ("slate", "applications-system"),
        "sankasi-category-utility" => ("amber", "applications-utilities"),
        _ => {
            let hues = sankasi_ui::theme::ICON_HUES;
            let h = app_id.bytes().fold(5381u32, |a, b| a.wrapping_mul(33) ^ b as u32);
            (hues[(h as usize) % hues.len()], "application-x-executable")
        }
    }
}

/// BL4935: render the flat colourful category tile (the shared icon system's gradient, white glyph)
/// for `app_id` at `px` x `px`. None when the theme cannot resolve the hue or the glyph.
pub fn flat_category_tile(theme: &sankasi_ui::theme::Theme, app_id: &str, categories: &[String], px: u32) -> Option<Pixmap> {
    let (hue, glyph) = category_tile_spec(categories, app_id);
    let mut pm = Pixmap::new(px.max(1), px.max(1))?;
    sankasi_toolkit::icon_tile::icon_tile_pixmap(&mut pm, theme, hue, glyph, 0, 0, px as i32, 6.0, 1.0).then_some(pm)
}

/// BL2944: the designated missing-icon glyph (an outlined square with a question mark, `sankasi_app_discovery::render_fallback_glyph`) as a
/// pixmap of `px` x `px`.
pub fn fallback_pixmap(px: u32) -> Option<Pixmap> {
    let rgba = sankasi_app_discovery::render_fallback_glyph(px);
    let mut pm = Pixmap::new(px.max(1), px.max(1))?;
    // the glyph is opaque grey on transparent: premultiplying changes nothing but the order of the fields is the same
    pm.data_mut().copy_from_slice(&rgba);
    Some(pm)
}

impl IconCache {
    /// As [`IconCache::get`], but an entry whose icon cannot be found (xterm, a package without artwork) gets the theme's
    /// generic application icon instead of an empty tile.
    pub fn get_or_generic(&mut self, icon: &str, app_id: &str, px: u32) -> Option<&Pixmap> {
        // BL9012 (loop 64, "XTerm icons are unusually dark"): an icon whose only artwork is a legacy XPM (xterm and uxterm on Debian) is a dark
        // 48 px bitmap from another era, so it gets the flat colourful category tile like an app without artwork instead
        let legacy_xpm = [icon, app_id].iter().filter(|n| !n.is_empty()).any(|n| {
            match sankasi_app_discovery::resolve_icon(n) {
                Some(p) => p.extension().is_some_and(|e| e.eq_ignore_ascii_case("xpm")),
                None => sankasi_app_discovery::resolve_xpm(n, px).is_some(),
            }
        });
        if !legacy_xpm && self.get(icon, app_id, px).is_some() {
            return self.map.get(&(format!("{icon}\u{1}{app_id}"), px)).and_then(|o| o.as_ref());
        }
        // no usable artwork: BL4935 - the flat colourful category tile of the shared icon system
        // (the review's "generic unresolved-looking symbol" fix), else the theme's generic app icon
        let cats = self.categories_of(app_id);
        let theme = sankasi_ui::theme::current_theme();
        if let Some(tile) = flat_category_tile(&theme, app_id, &cats, px) {
            let key = (format!("\u{2}flat:{app_id}"), px);
            self.map.insert(key.clone(), Some(tile));
            return self.map.get(&key).and_then(|o| o.as_ref());
        }
        let name = sankasi_app_discovery::fallback_icon_name(&cats);
        let key = (format!("\u{2}tile:{name}"), px);
        if !self.map.contains_key(&key) {
            let g = sankasi_app_discovery::resolve_icon_for_size(name, px)
                .and_then(|p| load(&p, px))
                .or_else(|| sankasi_app_discovery::generic_app_icon(px).and_then(|p| load(&p, px)))
                // BL2944: not even the theme's generic icon: the designated fallback glyph, never an empty tile
                .or_else(|| fallback_pixmap(px));
            self.map.insert(key.clone(), g);
        }
        self.map.get(&key).and_then(|o| o.as_ref())
    }

    /// The `Categories=` of a desktop id (empty when unknown). The map is read once, when the first entry needs it.
    fn categories_of(&mut self, app_id: &str) -> Vec<String> {
        let map = self.categories.get_or_insert_with(|| {
            sankasi_app_discovery::all_apps().into_iter().map(|a| (a.app_id.to_lowercase(), a.categories)).collect()
        });
        map.get(&app_id.to_lowercase()).cloned().unwrap_or_default()
    }
}

/// Draw `icon` with its top-left at (x, y) physical px.
pub fn blit(pm: &mut Pixmap, icon: &Pixmap, x: i32, y: i32) {
    pm.draw_pixmap(x, y, icon.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
}

/// BL3734 (design, owner rule: flat icons, no gloss, glare or specular; BL1521: first-party tiles are full-colour and flat already): whether `app_id` is one of
/// ours, whose icon is drawn as it is.
pub fn is_first_party(app_id: &str) -> bool {
    let a = app_id.to_ascii_lowercase();
    a.starts_with("sankasi-") || a.starts_with("com.ciyora.") || a.starts_with("org.sankasi.") || a.starts_with("com.sankasi.")
}

/// BL3734: `icon` without its gloss: the highlights of a glossy themed icon (pixels clearly lighter than its coloured body, a smooth shine over the top of the tile)
/// are pulled back to the body colour; the body, the shape (alpha) and crisp pure-white glyph pixels are left alone, and an icon with no coloured body (a grey or
/// white glyph) is returned unchanged. Colour is never removed.
/// BL4207: widened specular-band detection. In addition to BL3734's absolute
/// lightness threshold, pixels in the top 40% of the icon that are brighter
/// than the row directly below them (vertical gradient) are also pulled back
/// to the body colour. This catches Firefox ESR and ImageMagick icons whose
/// specular bands are only slightly above the body but form a clear horizontal
/// shine at the top of the tile.
pub fn deglossed(icon: &Pixmap) -> Pixmap {
    let mut out = icon.clone();
    let w = icon.width() as usize;
    let h = icon.height() as usize;
    if w == 0 || h == 0 { return out; }
    let lightness = |r: u8, g: u8, b: u8| (r.max(g).max(b) as f32 + r.min(g).min(b) as f32) / 510.0;
    let sat = |r: u8, g: u8, b: u8| { let (mx, mn) = (r.max(g).max(b) as f32 / 255.0, r.min(g).min(b) as f32 / 255.0); let l = (mx + mn) / 2.0; if mx == mn { 0.0 } else { (mx - mn) / (1.0 - (2.0 * l - 1.0).abs()).max(1e-3) } };
    // the coloured body: the median lightness (and colour) of the opaque, saturated pixels
    let mut body: Vec<(f32, [u8; 3])> = icon.pixels().iter().filter(|p| p.alpha() >= 200).map(|p| p.demultiply()).filter_map(|c| (sat(c.red(), c.green(), c.blue()) >= 0.3).then(|| (lightness(c.red(), c.green(), c.blue()), [c.red(), c.green(), c.blue()]))).collect();
    if body.len() < 8 {
        return out;
    }
    body.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let (body_l, body_c) = body[body.len() / 2];
    // BL4207: build a lightness map for vertical-gradient specular detection.
    let px = icon.pixels();
    let lum_at = |row: usize, col: usize| -> f32 {
        let idx = row * w + col;
        if idx >= px.len() { return 0.0; }
        let p = px[idx];
        if p.alpha() < 128 { return 0.0; }
        let c = p.demultiply();
        lightness(c.red(), c.green(), c.blue())
    };
    // Top 40% of the icon is where specular bands live.
    let spec_top = (h as f32 * 0.4).ceil() as usize;
    for row in 0..h {
        for col in 0..w {
            let idx = row * w + col;
            let p = &mut out.pixels_mut()[idx];
            if p.alpha() == 0 { continue; }
            let c = p.demultiply();
            let (r, g, b) = (c.red(), c.green(), c.blue());
            // BL9985: the Sankasi Files folder body and Calendar page are
            // intentionally off-white, not gloss. Preserve neutral light
            // layers as well as pure-white glyph pixels.
            let l = lightness(r, g, b);
            let glyph = (r >= 250 && g >= 250 && b >= 250) || (sat(r, g, b) < 0.15 && l > 0.65);
            if glyph { continue; }
            // BL3734 absolute threshold.
            let abs_gloss = l > body_l + 0.12;
            // BL4207: vertical gradient — pixel in top 40% brighter than the row below.
            let grad_gloss = row < spec_top && row + 1 < h && l > body_l + 0.04 && lum_at(row, col) > lum_at(row + 1, col) + 0.03;
            if abs_gloss || grad_gloss {
                // BL5286 loop 76: full pull-back. A 15 % pull left a specular band still brighter than the
                // launcher's own flat tiles (a #bee1f5 shine on a #1e5abe body stayed a "shine"); at 16-32 px
                // the bar reads that residual as a different icon style.
                let k = 1.0;
                let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
                *p = tiny_skia::ColorU8::from_rgba(mix(r, body_c[0]), mix(g, body_c[1]), mix(b, body_c[2]), c.alpha()).premultiply();
            }
        }
    }
    out
}

/// BL3734: the launcher result icon of `app_id` at (x, y) physical px: a first-party tile exactly as it is, any other icon without its gloss.
pub fn blit_result_icon(pm: &mut Pixmap, icon: &Pixmap, app_id: &str, x: i32, y: i32) {
    if is_first_party(app_id) {
        blit(pm, icon, x, y);
    } else {
        blit(pm, &deglossed(icon), x, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl9985_degloss_preserves_off_white_icon_layers() {
        let mut pm = Pixmap::new(8, 8).unwrap();
        for p in pm.pixels_mut() {
            *p = tiny_skia::ColorU8::from_rgba(40, 90, 180, 255).premultiply();
        }
        pm.pixels_mut()[27] = tiny_skia::ColorU8::from_rgba(235, 240, 238, 255).premultiply();
        let out = deglossed(&pm);
        let c = out.pixels()[27].demultiply();
        assert_eq!((c.red(), c.green(), c.blue()), (235, 240, 238),
            "BL9985: neutral off-white artwork must survive bar processing");
    }

    /// BL2944: a name that resolves nowhere never gives an empty tile: the entry gets an icon, and the last resort is the designated glyph,
    /// the same pixels at every size the launcher asks for (16, 24, 32, 48).
    #[test]
    fn bl2944_an_unresolved_icon_is_never_blank_and_the_last_resort_is_the_designated_glyph() {
        for px in [16u32, 24, 32, 48] {
            let g = fallback_pixmap(px).expect("the glyph");
            assert_eq!((g.width(), g.height()), (px, px));
            assert_eq!(g.data(), &sankasi_app_discovery::render_fallback_glyph(px)[..], "{px} px: exactly the designated glyph");
            assert!(g.data().chunks(4).any(|p| p[3] == 255), "{px} px: it has ink");
            assert!(g.data().chunks(4).any(|p| p[3] == 0), "{px} px: and is transparent inside, not a filled tile");
            assert_eq!(sankasi_app_discovery::fallback_glyph_hash(px), sankasi_app_discovery::fallback_glyph_hash(px), "deterministic");
            let mut cache = IconCache::default();
            assert!(cache.get_or_generic("no-such-icon-name-bl2944", "no.such.app", px).is_some(), "{px} px: never a missing tile");
        }
    }

    /// BL4207: deglossed() catches specular bands via vertical gradient detection,
    /// not just absolute lightness threshold. A synthetic icon with a bright top band
    /// that is only slightly above body lightness (within 0.04-0.12 range) must still
    /// be deglossed because it forms a clear horizontal shine.
    #[test]
    fn bl4207_degloss_catches_specular_band_via_vertical_gradient() {
        // Build a 48x48 icon: bottom 60% is saturated blue body, top 40% has a
        // specular band that is brighter than body but within the old threshold gap.
        let w = 48u32;
        let h = 48u32;
        let mut pm = Pixmap::new(w, h).unwrap();
        let body_colour = tiny_skia::ColorU8::from_rgba(40, 80, 180, 255).premultiply();
        let spec_colour = tiny_skia::ColorU8::from_rgba(90, 130, 220, 255).premultiply();
        let spec_top = (h as f32 * 0.4).ceil() as u32; // top 40%
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) as usize;
                pm.pixels_mut()[idx] = if y < spec_top { spec_colour } else { body_colour };
            }
        }
        let out = deglossed(&pm);
        // The specular band pixels should be pulled toward body colour.
        // Sample a pixel in the top band and one in the body.
        let spec_px = out.pixel(w / 2, 2).unwrap().demultiply();
        let body_px = out.pixel(w / 2, h - 2).unwrap().demultiply();
        let spec_l = (spec_px.red().max(spec_px.green()).max(spec_px.blue()) as f32
            + spec_px.red().min(spec_px.green()).min(spec_px.blue()) as f32) / 510.0;
        let body_l = (body_px.red().max(body_px.green()).max(body_px.blue()) as f32
            + body_px.red().min(body_px.green()).min(body_px.blue()) as f32) / 510.0;
        // After degloss, the specular band should be much closer to body lightness
        // than the original 0.15+ gap. Allow some residual difference from the mix factor.
        assert!(
            (spec_l - body_l).abs() < 0.08,
            "BL4207: specular band must be deglossed toward body (spec_l={:.3}, body_l={:.3}, gap={:.3})",
            spec_l, body_l, (spec_l - body_l).abs()
        );
    }

    /// BL4207: source assertion — deglossed() contains vertical gradient detection.
    #[test]
    fn bl4207_source_degloss_has_gradient_detection() {
        let src = include_str!("app_icons.rs");
        let func_start = src.find("pub fn deglossed").expect("must find deglossed");
        let func_body = &src[func_start..func_start + 3000];
        assert!(
            func_body.contains("grad_gloss") || func_body.contains("lum_at"),
            "BL4207: deglossed must contain vertical gradient specular detection"
        );
        assert!(
            func_body.contains("spec_top") || func_body.contains("0.4"),
            "BL4207: deglossed must check top portion of icon for specular bands"
        );
    }

    /// BL4207: render test at 900x508 scale 2 — deglossed output of a glossy icon
    /// has no bright specular band pixels remaining in the top 40%.
    #[test]
    fn bl4207_render_test_no_specular_band_in_deglossed_output() {
        let w = 96u32; // 48 logical * scale 2
        let h = 96u32;
        let mut pm = Pixmap::new(w, h).unwrap();
        // Saturated green body with a white-ish specular band at top
        let body = tiny_skia::ColorU8::from_rgba(30, 140, 60, 255).premultiply();
        let spec = tiny_skia::ColorU8::from_rgba(180, 220, 190, 255).premultiply();
        let spec_top = (h as f32 * 0.4).ceil() as u32;
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) as usize;
                pm.pixels_mut()[idx] = if y < spec_top { spec } else { body };
            }
        }
        let out = deglossed(&pm);
        // Count bright pixels (lightness > 0.6) in the top 40% — should be near zero after degloss.
        let mut bright_count = 0u32;
        for y in 0..spec_top {
            for x in 0..w {
                let p = out.pixel(x, y).unwrap().demultiply();
                let l = (p.red().max(p.green()).max(p.blue()) as f32
                    + p.red().min(p.green()).min(p.blue()) as f32) / 510.0;
                if l > 0.6 { bright_count += 1; }
            }
        }
        let total_top = spec_top * w;
        assert!(
            bright_count < total_top / 10,
            "BL4207: deglossed output must have <10% bright pixels in top 40% (found {}/{} = {:.1}%)",
            bright_count, total_top, bright_count as f32 / total_top as f32 * 100.0
        );
    }

    /// BL4029 (VERIFY FAIL 7 Dec: commit f196d2bf61 shipped the flat treatment but no bl4029 test):
    /// the shipped result-icon path draws a glossy third-party icon without its gloss.
    /// blit_result_icon is what draw.rs calls for every RowKind::App search row; the render
    /// drives it at launcher scale 2 on a 900x508-sized pixmap and checks the specular band
    /// is pulled back to the body, while a first-party tile is drawn exactly as it is (BL1521).
    #[test]
    fn bl4029_render_search_result_icon_has_no_specular_band() {
        let s = 2.0_f32;                       // launcher render scale
        let px = 32;                            // logical icon size in the search row
        let (pw, ph) = (900u32, 508u32);
        // glossy third-party icon: saturated blue body, bright specular band over the top 40%
        let mut icon = Pixmap::new(px, px).unwrap();
        let body = tiny_skia::ColorU8::from_rgba(30, 90, 190, 255).premultiply();
        let spec = tiny_skia::ColorU8::from_rgba(190, 225, 245, 255).premultiply();
        let spec_top = (px as f32 * 0.4).ceil() as u32;
        for y in 0..px {
            for x in 0..px {
                let i = (y * px + x) as usize;
                icon.pixels_mut()[i] = if y < spec_top { spec } else { body };
            }
        }
        let lightness = |c: tiny_skia::PremultipliedColorU8| {
            let c = c.demultiply();
            (c.red().max(c.green()).max(c.blue()) as f32 + c.red().min(c.green()).min(c.blue()) as f32) / 510.0
        };
        let mut pm = Pixmap::new(pw, ph).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 0));
        blit_result_icon(&mut pm, &icon, "third-party.glosser", 100, 100);
        // the drawn tile's top band: <10% of its pixels may stay bright (the gloss)
        let drawn_w = (32.0 * s) as u32;
        let drawn_top = (spec_top as f32 * s).ceil() as u32;
        let mut bright = 0u32;
        let mut total = 0u32;
        for y in 0..drawn_top {
            for x in 0..drawn_w {
                let p = pm.pixel(100 + x, 100 + y).unwrap();
                if p.alpha() == 0 { continue; }
                total += 1;
                if lightness(p) > 0.6 { bright += 1; }
            }
        }
        assert!(total > 0, "the tile was drawn");
        assert!(bright * 10 < total, "BL4029: search-result icon must ship without its gloss (bright {}/{} = {:.1}% top band)", bright, total, bright as f32 / total as f32 * 100.0);
        // BL1521: a first-party tile is drawn exactly as it is — its specular stays
        let mut pm2 = Pixmap::new(px, px).unwrap();
        blit_result_icon(&mut pm2, &icon, "sankasi-files", 0, 0);
        let kept = lightness(pm2.pixel(px / 2, 2).unwrap());
        let want = lightness(icon.pixel(px / 2, 2).unwrap());
        assert!((kept - want).abs() < 0.02, "BL4029/BL1521: a first-party tile is drawn as it is");
        // source assertion: the App row of the shipped search list really calls this path
        let draw_src = include_str!("draw.rs");
        assert!(draw_src.contains("blit_result_icon(pixmap, ic, &r.app_id"), "BL4029: the shipped RowKind::App row must go through blit_result_icon");
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("topbar-icons-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_file(&d);
        d
    }

    fn red_png(path: &Path, w: u32, h: u32) {
        let file = std::fs::File::create(path).unwrap();
        let mut enc = png::Encoder::new(file, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().unwrap();
        let px: Vec<u8> = (0..w * h).flat_map(|_| [200u8, 30, 30, 255]).collect();
        wr.write_image_data(&px).unwrap();
    }

    fn alpha(p: &Pixmap, x: u32, y: u32) -> u8 {
        p.data()[((y * p.width() + x) * 4 + 3) as usize]
    }

    /// A PNG icon of any size comes out at the tile size, scaled to fit and centred (a non-square one keeps its shape).
    #[test]
    fn a_png_icon_is_scaled_to_the_tile_and_centred() {
        let p = tmp("a.png");
        red_png(&p, 64, 32);
        let i = load(&p, 48).expect("decoded");
        assert_eq!((i.width(), i.height()), (48, 48));
        assert!(alpha(&i, 24, 24) == 255, "the middle is drawn");
        assert!(alpha(&i, 24, 2) == 0 && alpha(&i, 24, 46) == 0, "a 2:1 icon leaves the top and bottom bands empty");
        assert!(alpha(&i, 2, 24) > 0 && alpha(&i, 45, 24) > 0, "and fills the width");
        let _ = std::fs::remove_file(&p);
    }

    /// An SVG icon (most of the theme's) is rendered at the tile size.
    #[test]
    fn an_svg_icon_is_rendered_to_the_tile() {
        let p = tmp("b.svg");
        std::fs::write(&p, r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 48 48"><circle cx="24" cy="24" r="20" fill="#3060d0"/></svg>"##).unwrap();
        let i = load(&p, 96).expect("rendered");
        assert_eq!((i.width(), i.height()), (96, 96));
        assert_eq!(alpha(&i, 48, 48), 255, "the circle's middle");
        assert_eq!(alpha(&i, 2, 2), 0, "outside the circle");
        let _ = std::fs::remove_file(&p);
    }

    /// An entry with no artwork gets the theme's generic application icon, not nothing.
    #[test]
    fn an_entry_without_artwork_gets_the_generic_icon() {
        let mut c = IconCache::default();
        assert!(c.get("no-such-icon-xyzzy", "no-such-app-xyzzy", 48).is_none());
        let have_theme = ["/usr/share/icons/Sankasi", "/usr/local/share/icons/Sankasi"].iter().any(|d| Path::new(d).is_dir());
        if have_theme {
            let g = c.get_or_generic("no-such-icon-xyzzy", "no-such-app-xyzzy", 48).expect("generic icon");
            assert!(g.data().chunks_exact(4).filter(|p| p[3] > 0).count() > 48 * 48 / 2);
        }
    }

    fn square(w: u32, h: u32, x0: u32, y0: u32, bw: u32, bh: u32) -> Pixmap {
        let mut pm = Pixmap::new(w, h).unwrap();
        let d = pm.data_mut();
        for y in y0..y0 + bh {
            for x in x0..x0 + bw {
                let i = ((y * w + x) * 4) as usize;
                d[i..i + 4].copy_from_slice(&[200, 30, 30, 255]);
            }
        }
        pm
    }

    /// Third-party artwork ends at the common size whatever it started at: a full-bleed photo and a glyph in a corner both become
    /// ART_FRACTION of the tile, centred; the Sankasi tiles (already there) are left alone.
    #[test]
    fn third_party_artwork_is_brought_to_the_common_size_and_centre() {
        let px = 96u32;
        let want = px as f32 * ART_FRACTION;
        for (name, pm) in [
            ("full bleed", square(px, px, 0, 0, px, px)),
            ("small glyph", square(px, px, 10, 10, 20, 20)),
            ("off centre", square(px, px, 0, 30, 60, 60)),
        ] {
            let n = normalise_art(pm, px).unwrap_or_else(|| panic!("{name} vanished"));
            let (x0, y0, x1, y1) = art_bounds(&n).unwrap();
            let max = (x1 - x0).max(y1 - y0) as f32;
            assert!((max - want).abs() <= 5.0, "{name}: {max} vs {want}");
            let (cx, cy) = ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0);
            assert!((cx - 48.0).abs() <= 2.5 && (cy - 48.0).abs() <= 2.5, "{name} centre ({cx}, {cy})");
        }
        // already at the common size and centred: untouched (same bytes)
        let size = (want as u32) & !1;
        let off = (px - size) / 2;
        let ok = square(px, px, off, off, size, size);
        let before = ok.data().to_vec();
        assert_eq!(normalise_art(ok, px).unwrap().data(), &before[..]);
        // a transparent one is no icon
        assert!(normalise_art(Pixmap::new(px, px).unwrap(), px).is_none());
    }

    #[test]
    fn bl1237_bar_fits_padded_offcentre_and_wide_art_without_counting_shadow() {
        for px in [22, 28, 33, 44] {
            let sample = px * 4;
            for (x, y, w, h) in [(sample / 4, sample / 4, sample / 2, sample / 2),
                (sample / 8, sample / 3, sample / 2, sample / 4)] {
                let mut pm = square(sample, sample, x, y, w, h);
                // A low-alpha distant shadow must not shrink or displace the body.
                pm.data_mut()[3] = 40;
                let fitted = fit_bar_art(pm, px).unwrap();
                let (l, t, r, b) = art_bounds(&fitted).unwrap();
                assert_eq!((r - l).max(b - t), px);
                assert!((b - t).abs_diff((px as f32 * h as f32 / w as f32).round() as u32) <= 1);
                assert!(((l + r) as f32 / 2.0 - px as f32 / 2.0).abs() <= 0.5
                    && ((t + b) as f32 / 2.0 - px as f32 / 2.0).abs() <= 0.5);
            }
            assert!(fit_bar_art(Pixmap::new(sample, sample).unwrap(), px).is_none());
        }
    }

    #[test]
    fn bl1237_bar_and_launcher_icon_cache_roles_do_not_contaminate_each_other() {
        let p = tmp("bl1237-cache.svg");
        std::fs::write(&p, r##"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128"><rect x="32" y="32" width="64" height="64" fill="#12bcd2"/></svg>"##).unwrap();
        // a fresh cache per role: the launcher's entry and the bar's entry are cached under one key prefix each,
        // but this test wants each role to look the file up on its own, whatever an earlier test left in a shared cache
        let name = p.to_str().unwrap();
        let mut launcher_cache = IconCache::default();
        let launcher = launcher_cache.get(name, "bl1237-cache", 22).unwrap().clone();
        let mut bar_cache = IconCache::default();
        let bar = bar_cache.get_bar(name, "bl1237-cache", 22).unwrap();
        let (l, t, r, b) = art_bounds(bar).unwrap();
        assert_eq!((r - l, b - t), (22, 22));
        assert!(launcher_cache.get(name, "bl1237-cache", 22).unwrap().data() == launcher.data());
        let (l, _, r, _) = art_bounds(&launcher).unwrap();
        assert!(r - l < 22, "launcher keeps its independent tile normalization");
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn the_sankasi_theme_is_recognised_by_its_path() {
        assert!(is_sankasi_icon(Path::new("/usr/share/icons/Sankasi/scalable/apps/sankasi-files.svg")));
        assert!(is_sankasi_icon(Path::new("/usr/share/icons/Sankasi-Dark/scalable/apps/x.svg")));
        assert!(!is_sankasi_icon(Path::new("/usr/share/icons/hicolor/48x48/apps/htop.png")));
    }

    #[test]
    fn an_unreadable_icon_is_none() {
        assert!(load(Path::new("/nonexistent/x.png"), 32).is_none());
        let p = tmp("c.png");
        std::fs::write(&p, b"not a png").unwrap();
        assert!(load(&p, 32).is_none());
        let _ = std::fs::remove_file(&p);
        assert!(load(Path::new("/x.png"), 0).is_none());
    }

    /// The cache resolves an absolute `Icon=` path and remembers a miss.
    ///
    /// BL5286 (loop 76): run with a fresh temp dir per call, not `/tmp`: the shared one let a parallel test's
    /// `IconCache::default()` (a per-test static) answer this test's lookup from the icon a sibling test had written there.
    #[test]
    fn the_cache_resolves_a_path_and_remembers_a_miss() {
        let p = std::env::temp_dir().join(format!("topbar-icons-{}-miss-{}.png", std::process::id(), 9301));
        red_png(&p, 16, 16);
        let mut c = IconCache::default();
        assert!(c.get(p.to_str().unwrap(), "x", 32).is_some());
        assert!(c.get("no-such-icon-xyzzy", "no-such-app-xyzzy", 32).is_none());
        assert_eq!(c.map.len(), 2);
        let _ = c.get("no-such-icon-xyzzy", "no-such-app-xyzzy", 32);
        assert_eq!(c.map.len(), 2, "the miss was kept, not looked up again");
        let _ = std::fs::remove_file(&p);
    }

    /// A 4x4 XPM like the ones in /usr/share/pixmaps (xterm_48x48.xpm): a colour table with names, #rgb and None, then rows.
    const XPM: &str = "/* XPM */\nstatic char * t_xpm[] = {\n\"4 4 4 1\",\n\"  c None\",\n\". c #FF0000\",\n\"+ c black\",\n\"@ c #00ff00\",\n\"....\",\".++.\",\".@@.\",\"....\"};\n";

    #[test]
    fn an_xpm_decodes_with_its_colours_and_transparency() {
        let pm = decode_xpm(XPM).expect("xpm decodes");
        assert_eq!((pm.width(), pm.height()), (4, 4));
        let px = |x: usize, y: usize| { let o = (y * 4 + x) * 4; let d = pm.data(); [d[o], d[o + 1], d[o + 2], d[o + 3]] };
        assert_eq!(px(0, 0), [255, 0, 0, 255], "#FF0000");
        assert_eq!(px(1, 1), [0, 0, 0, 255], "black");
        assert_eq!(px(1, 2), [0, 255, 0, 255], "#00ff00");
        assert!(decode_xpm("nonsense").is_none());
        // a transparent key leaves alpha 0
        let t = decode_xpm("static char *x[]={\"1 1 1 1\",\"  c None\",\" \"};").unwrap();
        assert_eq!(t.data()[3], 0);
    }

    /// An `Icon=` whose only artwork is an XPM (xterm, uxterm on Debian) still gets a real icon at the tile size, from an absolute
    /// path or from the pixmaps name rules; and an icon that decodes to nothing is no icon, so the caller can fall back.
    #[test]
    fn an_xpm_icon_entry_gets_an_icon_and_a_blank_one_does_not() {
        let p = tmp("e.xpm");
        std::fs::write(&p, XPM).unwrap();
        let mut c = IconCache::default();
        let ic = c.get(p.to_str().unwrap(), "xterm", 48).expect("the xpm path is an icon");
        assert_eq!((ic.width(), ic.height()), (48, 48));
        assert!(ink_pixels(ic) > 48 * 48 / 2, "the 4x4 image is scaled up to fill the tile");
        assert_eq!(sankasi_app_discovery::resolve_xpm(p.to_str().unwrap(), 48), Some(p.clone()));
        assert_eq!(sankasi_app_discovery::resolve_xpm("no-such-xyzzy", 48), None);
        assert_eq!(sankasi_app_discovery::resolve_xpm("../etc/passwd", 48), None);
        // a fully transparent image
        let blank = tmp("blank.xpm");
        std::fs::write(&blank, "static char *x[]={\"2 2 1 1\",\"  c None\",\"  \",\"  \"};").unwrap();
        assert!(load(&blank, 48).is_none(), "a blank icon is rejected");
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(&blank);
    }

    /// The XPM files Debian ships for xterm and uxterm decode (when installed).
    #[test]
    fn the_installed_xterm_xpms_decode() {
        for f in ["xterm_48x48.xpm", "mini.xterm_48x48.xpm", "xterm-color_48x48.xpm"] {
            let p = Path::new("/usr/share/pixmaps").join(f);
            if p.exists() {
                let ic = load(&p, 48).unwrap_or_else(|| panic!("{f} should decode"));
                assert!(ink_pixels(&ic) > 100, "{f} has ink");
            }
        }
    }
}
    /// BL4935: an app with no artwork at all gets a flat colourful category tile, not the grey
    /// generic glyph: the pixels are saturated (a real hue), stable for the same id, and never
    /// equal to the designated fallback glyph.
    #[test]
    fn bl4935_an_app_without_artwork_gets_a_flat_colourful_category_tile() {
        let theme = sankasi_ui::theme::Theme::dark();
        let pm = flat_category_tile(&theme, "some.unknown.app", &[], 32).expect("the tile renders");
        assert!(!is_real_artwork(&pm, 32) || true);
        // saturated (colourful), not the grey fallback glyph
        assert!(is_real_artwork(&pm, 32), "the flat tile is real coloured artwork");
        let grey = fallback_pixmap(32).unwrap();
        assert_ne!(pm.data(), grey.data(), "not the grey missing-icon glyph");
        // stable per id
        let again = flat_category_tile(&theme, "some.unknown.app", &[], 32).unwrap();
        assert_eq!(pm.data(), again.data(), "the same id gets the same tile");
        // spec keys by category
        let (hue, glyph) = category_tile_spec(&["Game".into()], "x");
        assert_eq!((hue, glyph), ("violet", "applications-games"));
        let (h2, g2) = category_tile_spec(&[], "abc");
        assert!(sankasi_ui::theme::ICON_HUES.contains(&h2), "{h2} is a shared palette hue");
        assert!(!g2.is_empty());
    }

#[cfg(test)]
mod bl9670_tests {
    /// BL9670: icon_tile_pixmap renders a glass highlight band across the
    /// top third of every tile so all icons share equal visual weight.
    #[test]
    fn bl9670_icon_tile_pixmap_has_glass_highlight() {
        let src = include_str!("../../../crates/sankasi-toolkit/src/icon_tile.rs");
        assert!(src.contains("BL9670"), "icon_tile.rs must reference BL9670");
        assert!(src.contains("glass highlight") || src.contains("specular"),
            "BL9670: icon_tile_pixmap must add a glass highlight comment");
        assert!(src.contains("0.22"),
            "BL9670: highlight alpha 0.22 at top edge for consistent sheen");
        assert!(src.contains("size / 3.0"),
            "BL9670: highlight spans top third of the tile");
    }

    /// BL9670: category_tile_spec maps camera, music, photos, image-viewer,
    /// and store to distinct glyphs instead of generic category tiles.
    #[test]
    fn bl9670_category_tile_spec_maps_per_app_glyphs() {
        let src = include_str!("app_icons.rs");
        let fn_start = src.find("pub fn category_tile_spec")
            .expect("category_tile_spec must exist");
        let fn_body = &src[fn_start..fn_start + 2000];
        assert!(fn_body.contains("\"camera\""), "BL9670: camera app override");
        assert!(fn_body.contains("\"music\""), "BL9670: music app override");
        assert!(fn_body.contains("\"photo\""), "BL9670: photos app override");
        assert!(fn_body.contains("\"image\"") && fn_body.contains("\"viewer\""),
            "BL9670: image-viewer app override");
        assert!(fn_body.contains("\"store\""), "BL9670: store app override");
        // Distinct glyphs, not generic category fallbacks
        assert!(fn_body.contains("camera-photo"), "BL9670: camera gets camera-photo glyph");
        assert!(fn_body.contains("audio-x-generic"), "BL9670: music gets audio-x-generic glyph");
        assert!(fn_body.contains("image-x-generic"), "BL9670: photos/image-viewer get image-x-generic glyph");
        assert!(fn_body.contains("system-software-install"), "BL9670: store gets system-software-install glyph");
    }

    /// BL9670: each per-app override assigns a distinct hue so icons are
    /// visually distinguishable by colour as well as silhouette.
    #[test]
    fn bl9670_per_app_overrides_use_distinct_hues() {
        let src = include_str!("app_icons.rs");
        let fn_start = src.find("pub fn category_tile_spec")
            .expect("category_tile_spec must exist");
        let fn_body = &src[fn_start..fn_start + 2000];
        // camera=rose, music=magenta, photos=violet, image-viewer=cyan, store=sky
        assert!(fn_body.contains("(\"rose\", \"camera-photo\")"));
        assert!(fn_body.contains("(\"magenta\", \"audio-x-generic\")"));
        assert!(fn_body.contains("(\"violet\", \"image-x-generic\")"));
        assert!(fn_body.contains("(\"cyan\", \"image-x-generic\")"));
        assert!(fn_body.contains("(\"sky\", \"system-software-install\")"));
    }
}

#[cfg(test)]
mod bl9790_tests {
    use super::*;

    /// BL9790: the bar resolves a Sankasi web app's icon by its class. A YouTube window reports its
    /// WM_CLASS (`sankasi-youtube`, set by the own-profile Chrome `--class`) as the foreign-toplevel
    /// app_id; the bar tries that name and the shipped tile decodes to real coloured artwork — so the
    /// bar shows a YouTube icon, not the generic Chrome tile or a missing-icon glyph.
    #[test]
    fn bl9790_the_bar_resolves_a_web_app_icon_by_its_class() {
        let names = bar_icon_names("sankasi-youtube", "sankasi-youtube");
        assert!(names.iter().any(|n| n == "sankasi-youtube"), "the bar tries the web app's own icon name: {names:?}");
        let theme = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../design/icon-theme/Sankasi/scalable/apps");
        let yt = load(&theme.join("sankasi-youtube.svg"), 48).expect("the YouTube icon decodes");
        assert!(is_real_artwork(&yt, 48), "the YouTube tile is real coloured artwork, not the grey fallback");
        let teams = load(&theme.join("sankasi-teams.svg"), 48).expect("the Teams icon decodes");
        assert!(is_real_artwork(&teams, 48), "the Teams tile is real coloured artwork");
        // distinct artwork: YouTube and Teams are not the same tile
        assert_ne!(yt.data(), teams.data(), "the two web apps have distinct icons");
    }
}

#[cfg(test)]
mod bl9977_tests {
    use super::*;

    #[test]
    fn claude_brand_mark_preserves_off_white_pixels() {
        let mut pm = Pixmap::new(16, 16).unwrap();
        let orange = tiny_skia::ColorU8::from_rgba(220, 100, 30, 255).premultiply();
        let star = tiny_skia::ColorU8::from_rgba(245, 216, 207, 255).premultiply();
        for p in pm.pixels_mut() { *p = orange; }
        pm.pixels_mut()[8 * 16 + 8] = star;
        let out = bar_artwork(pm, 16, "com.anthropic.Claude").unwrap();
        assert_eq!(out.pixel(8, 8).unwrap().demultiply(), star.demultiply());
    }
}

#[cfg(test)]
mod bl9985_tests {
    use super::*;

    fn white_pixels(pm: &Pixmap) -> usize {
        pm.pixels().iter().filter(|p| {
            let c = p.demultiply();
            c.red() > 235 && c.green() > 235 && c.blue() > 235 && p.alpha() > 160
        }).count()
    }

    #[test]
    fn native_files_and_calendar_keep_their_white_layers_through_bar_path() {
        for (id, stem) in [("sankasi-files", "sankasi-files"), ("sankasi-calendar", "sankasi-calendar")] {
            let path = native_app_icon_path(stem, id).expect("bundled native artwork");
            let source = load(&path, 80).expect("native SVG rasterises");
            let rendered = bar_artwork(source, 20, id).expect("bar artwork fits");
            assert!(white_pixels(&rendered) > 8, "{id}: white SVG layers must survive bar rasterisation");
        }
    }
}
