//! BL10045: the picture of the account: the person's initials on a soft grey until they choose an emoji, a Sankasi picture or a photo.
use super::*;
use sankasi_avatars::gallery;
use sankasi_toolkit::login_mac;
use std::sync::Arc;

/// What the picture is of.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Monogram,
    /// `gallery::EMOJI`.
    Emoji(u8),
    /// `gallery::PICTURES`.
    Picture(u8),
    /// A photo, cut to its middle square: pixels a side, and RGB.
    Photo(u32, Arc<Vec<u8>>),
}

/// The picture with the part of it that is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub kind: Kind,
    /// 1 (all of it) to [`ZOOM_MAX`].
    pub zoom: f32,
    /// How far the middle of the part is from the middle of the picture, in pictures.
    pub at: (f32, f32),
}

pub const ZOOM_MAX: f32 = 3.0;
/// The px of the files that are written.
const FILE_PX: u32 = 512;
/// An emoji's side in the disc at zoom 1.
const EMOJI_SIDE: f32 = 0.62;
/// Behind an emoji, by its place in the list.
const TINTS: [[f32; 3]; 6] = [[255.0, 226.0, 163.0], [186.0, 220.0, 255.0], [255.0, 202.0, 214.0], [205.0, 236.0, 196.0], [221.0, 208.0, 255.0], [255.0, 214.0, 186.0]];

impl Default for Choice {
    fn default() -> Self {
        Choice { kind: Kind::Monogram, zoom: 1.0, at: (0.0, 0.0) }
    }
}

impl Choice {
    pub fn of(kind: Kind) -> Self {
        Choice { kind, ..Default::default() }
    }

    /// design review 17 Dec 4:10 PM: an account starts with one of the Suggestions picked at random, as on a Mac, not the initials
    /// (they stay one tab away).
    pub fn suggested(seed: u64) -> Self {
        Choice::of(Kind::Picture((seed % gallery::PICTURES.len() as u64) as u8))
    }

    /// The initials are always whole: there is nothing to cut.
    pub fn can_crop(&self) -> bool {
        self.kind != Kind::Monogram
    }

    /// The slider: 0..1.
    pub fn zoom_at(&self) -> f32 {
        (self.zoom - 1.0) / (ZOOM_MAX - 1.0)
    }

    pub fn set_zoom(&mut self, v: f32) {
        if self.can_crop() {
            self.zoom = 1.0 + v.clamp(0.0, 1.0) * (ZOOM_MAX - 1.0);
            self.keep_inside();
        }
    }

    /// The picture was moved by so many discs.
    pub fn drag(&mut self, dx: f32, dy: f32) {
        if self.can_crop() {
            self.at = (self.at.0 - dx / self.zoom, self.at.1 - dy / self.zoom);
            self.keep_inside();
        }
    }

    /// A photo fills the disc wherever it is moved; an emoji stays in sight.
    fn keep_inside(&mut self) {
        let most = if matches!(self.kind, Kind::Emoji(_)) { 0.3 } else { 0.5 - 0.5 / self.zoom };
        self.at = (self.at.0.clamp(-most, most), self.at.1.clamp(-most, most));
    }

    /// The picture as `n` x `n` RGB, to the corners.
    pub fn pixels(&self, name: &str, n: u32) -> Vec<[u8; 3]> {
        let mix = |a: [f32; 3], b: [f32; 3], v: f32| -> [f32; 3] { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * v) };
        let row = |y: u32| (y as f32 + 0.5) / n as f32;
        let byte = |c: [f32; 3]| c.map(|v| v.round().clamp(0.0, 255.0) as u8);
        match &self.kind {
            Kind::Monogram => match login_mac::monogram(name, n) {
                Some(px) => px.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect(),
                None => (0..n * n).map(|i| byte(mix(login_mac::MONOGRAM.0, login_mac::MONOGRAM.1, row(i / n)))).collect(),
            },
            Kind::Emoji(i) => {
                let i = *i as usize % gallery::EMOJI.len();
                let side = (n as f32 * EMOJI_SIDE * self.zoom).round().max(1.0);
                let pic = gallery::emoji_rgba(gallery::EMOJI[i].0, side as u32);
                let tint = TINTS[i % TINTS.len()];
                let left = n as f32 / 2.0 - side / 2.0 - self.at.0 * self.zoom * n as f32;
                let top = n as f32 / 2.0 - side / 2.0 - self.at.1 * self.zoom * n as f32;
                let (left, top) = (left.round() as i32, top.round() as i32);
                (0..n * n)
                    .map(|k| {
                        let back = mix(mix(tint, [255.0; 3], 0.35), tint, row(k / n));
                        let (x, y) = ((k % n) as i32 - left, (k / n) as i32 - top);
                        let s = side as i32;
                        let p = pic.as_ref().filter(|_| x >= 0 && y >= 0 && x < s && y < s).map(|p| &p[((y * s + x) * 4) as usize..][..4]);
                        byte(p.map_or(back, |p| mix(back, [p[0] as f32, p[1] as f32, p[2] as f32], p[3] as f32 / 255.0)))
                    })
                    .collect()
            }
            Kind::Picture(i) => {
                let i = *i as usize % gallery::PICTURES.len();
                let draw = |side: u32| -> Vec<u8> { gallery::picture_rgba(i, side).unwrap_or_default().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect() };
                // small, or for the file: drawn at the size of the part that shows, sharp at every zoom
                if self.zoom == 1.0 || n >= FILE_PX {
                    let side = (n as f32 * self.zoom).round() as u32;
                    return self.part(&draw(side), side, n);
                }
                // while the slider moves: cut from one large drawing
                thread_local! {
                    static LARGE: RefCell<(usize, Vec<u8>)> = const { RefCell::new((usize::MAX, Vec::new())) };
                }
                LARGE.with(|l| {
                    let mut l = l.borrow_mut();
                    if l.0 != i {
                        *l = (i, draw(1024));
                    }
                    self.part(&l.1, 1024, n)
                })
            }
            Kind::Photo(side, rgb) => self.part(rgb, *side, n),
        }
    }

    /// The part of a `side` px square picture that shows, as `n` x `n`.
    fn part(&self, rgb: &[u8], side: u32, n: u32) -> Vec<[u8; 3]> {
        if side == 0 || rgb.len() != (side * side * 3) as usize {
            return vec![[142, 142, 147]; (n * n) as usize];
        }
        let wide = side as f32 / self.zoom;
        let start = |at: f32| side as f32 * (0.5 + at) - wide / 2.0;
        let (x0, y0) = (start(self.at.0), start(self.at.1));
        let step = wide / n as f32;
        // the mean of the px under each px when the picture is larger than the disc, so a photo does not sparkle
        let taps = (step.ceil() as u32).clamp(1, 8);
        let at = |x: f32, y: f32| -> [f32; 3] {
            let m = side as f32 - 1.0;
            let (x, y) = ((x - 0.5).clamp(0.0, m), (y - 0.5).clamp(0.0, m));
            let (ix, iy) = (x as u32, y as u32);
            let (fx, fy) = (x - ix as f32, y - iy as f32);
            let p = |x: u32, y: u32, c: usize| rgb[((y.min(side - 1) * side + x.min(side - 1)) * 3) as usize + c] as f32;
            std::array::from_fn(|c| (p(ix, iy, c) * (1.0 - fx) + p(ix + 1, iy, c) * fx) * (1.0 - fy) + (p(ix, iy + 1, c) * (1.0 - fx) + p(ix + 1, iy + 1, c) * fx) * fy)
        };
        (0..n * n)
            .map(|k| {
                let mut sum = [0.0f32; 3];
                for j in 0..taps * taps {
                    let sub = |v: u32, t: u32| (v as f32 + (t as f32 + 0.5) / taps as f32) * step;
                    let c = at(x0 + sub(k % n, j % taps), y0 + sub(k / n, j / taps));
                    (0..3).for_each(|i| sum[i] += c[i]);
                }
                sum.map(|v| (v / (taps * taps) as f32).round() as u8)
            })
            .collect()
    }
}

/// The disc of `choice` in `r`, its edge smooth. An account without a name yet shows a person.
pub fn disc(buf: &mut Renderer, r: Rect, choice: &Choice, name: &str) {
    type Key = (Choice, String, u32);
    thread_local! {
        static DRAWN: RefCell<Vec<(Key, Vec<[u8; 3]>)>> = const { RefCell::new(Vec::new()) };
    }
    let k = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let n = (r.2 as f32 * k).round() as u32;
    let (x0, y0) = ((r.0 as f32 * k).round() as i32, (r.1 as f32 * k).round() as i32);
    let key = (choice.clone(), if choice.kind == Kind::Monogram { login_mac::initials(name) } else { String::new() }, n);
    DRAWN.with(|d| {
        let mut d = d.borrow_mut();
        if !d.iter().any(|(k, _)| *k == key) {
            if d.len() >= 64 {
                d.remove(0);
            }
            let px = choice.pixels(name, n);
            d.push((key.clone(), px));
        }
        let Some((_, px)) = d.iter().find(|(k, _)| *k == key) else { return };
        let rad = n as f32 / 2.0;
        for (i, c) in px.iter().enumerate() {
            let (dx, dy) = ((i as u32 % n) as i32, (i as u32 / n) as i32);
            let cover = (rad - (dx as f32 + 0.5 - rad).hypot(dy as f32 + 0.5 - rad) + 0.5).clamp(0.0, 1.0);
            let (x, y) = (x0 + dx, y0 + dy);
            if cover <= 0.0 || x < 0 || y < 0 || x >= bw as i32 || y >= bh as i32 {
                continue;
            }
            let p = &mut buf.pixels_mut()[(y as u32 * bw + x as u32) as usize];
            let ch = |c: u8, s: u32| ((((*p >> s) & 0xFF) as f32 * (1.0 - cover) + c as f32 * cover).round() as u32) << s;
            *p = ch(c[0], 16) | ch(c[1], 8) | ch(c[2], 0);
        }
    });
    if choice.kind == Kind::Monogram && login_mac::initials(name).is_empty() {
        icon(buf, icon_svg!("categories/user"), r.0 + r.2 / 4, r.1 + r.3 / 4, r.2 / 2, [255, 255, 255]);
    }
}

/// The account's picture as a square PNG (whoever shows it cuts the disc). Empty for initials without a name: the install draws one then.
pub fn picture(s: &InstallerState) -> Vec<u8> {
    if s.avatar.kind == Kind::Monogram && login_mac::initials(&s.user.full_name).is_empty() {
        return Vec::new();
    }
    let rgb = s.avatar.pixels(&s.user.full_name, FILE_PX).concat();
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, FILE_PX, FILE_PX);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    match enc.write_header().and_then(|mut w| w.write_image_data(&rgb)) {
        Ok(()) => out,
        Err(_) => Vec::new(),
    }
}

/// A photo of the person's own: cut to its middle square, 1024 px at most.
pub fn photo(path: &std::path::Path) -> Option<Kind> {
    if std::fs::metadata(path).ok()?.len() > 40 << 20 {
        return None;
    }
    let mut reader = image::io::Reader::open(path).ok()?.with_guessed_format().ok()?;
    let mut limits = image::io::Limits::default();
    limits.max_image_width = Some(16_000);
    limits.max_image_height = Some(16_000);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    let side = img.width().min(img.height());
    let square = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side);
    let square = if side > 1024 { square.thumbnail_exact(1024, 1024) } else { square };
    let rgb = square.to_rgb8();
    Some(Kind::Photo(rgb.width(), Arc::new(rgb.into_raw())))
}
