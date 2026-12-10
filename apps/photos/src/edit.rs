//! The edit pipeline (docs/design/photos-edit-slideshow.md section 1, BL2880): crop, flips, 90 degree and free rotation, the six adjustments,
//! the luminance histogram, the sidecar file and the written output. Pure functions over `image` buffers and the `sankasi_photos` parameters, so
//! a test renders a picture and reads its pixels.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use image::{Rgba, RgbaImage};
use sankasi_photos::basic_edits::{Adjust, Adjustments, EditParams};
use std::path::{Path, PathBuf};

pub const HIST_BINS: usize = 64;
/// More than this share of the pixels in the first or last bin counts as clipped.
pub const CLIP_SHARE: f32 = 0.005;

/// Mirror, then turn by the 90 degree steps (clockwise).
pub fn flip_rot(img: &RgbaImage, p: &EditParams) -> RgbaImage {
    let mut cur = img.clone();
    if p.flip_h {
        cur = image::imageops::flip_horizontal(&cur);
    }
    if p.flip_v {
        cur = image::imageops::flip_vertical(&cur);
    }
    for _ in 0..(p.rotation_90 % 4) {
        cur = image::imageops::rotate90(&cur);
    }
    cur
}

/// Rotate by `deg` about the centre; the canvas grows to hold the whole picture, the corners are transparent.
pub fn rotate_free(img: &RgbaImage, deg: i32) -> RgbaImage {
    if deg == 0 {
        return img.clone();
    }
    let rad = (deg as f64).to_radians();
    let (c, s) = (rad.cos(), rad.sin());
    let (w, h) = (img.width() as f64, img.height() as f64);
    let nw = (w * c.abs() + h * s.abs()).ceil().max(1.0) as u32;
    let nh = (w * s.abs() + h * c.abs()).ceil().max(1.0) as u32;
    let mut out = RgbaImage::from_pixel(nw, nh, Rgba([0, 0, 0, 0]));
    let (cx, cy, ncx, ncy) = (w / 2.0, h / 2.0, nw as f64 / 2.0, nh as f64 / 2.0);
    for y in 0..nh {
        for x in 0..nw {
            // back into the source: rotate by -deg
            let (dx, dy) = (x as f64 + 0.5 - ncx, y as f64 + 0.5 - ncy);
            let (sx, sy) = (dx * c + dy * s + cx, -dx * s + dy * c + cy);
            if sx < 0.0 || sy < 0.0 || sx >= w || sy >= h {
                continue;
            }
            // bilinear
            let (fx, fy) = ((sx - 0.5).max(0.0), (sy - 0.5).max(0.0));
            let (x0, y0) = (fx.floor() as u32, fy.floor() as u32);
            let (x1, y1) = ((x0 + 1).min(img.width() - 1), (y0 + 1).min(img.height() - 1));
            let (tx, ty) = ((fx - x0 as f64) as f32, (fy - y0 as f64) as f32);
            let mut px = [0u8; 4];
            for k in 0..4 {
                let top = img.get_pixel(x0, y0)[k] as f32 * (1.0 - tx) + img.get_pixel(x1, y0)[k] as f32 * tx;
                let bot = img.get_pixel(x0, y1)[k] as f32 * (1.0 - tx) + img.get_pixel(x1, y1)[k] as f32 * tx;
                px[k] = (top * (1.0 - ty) + bot * ty).round() as u8;
            }
            out.put_pixel(x, y, Rgba(px));
        }
    }
    out
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The six adjustments, per pixel (transparent pixels are left).
pub fn adjust_pixels(img: &mut RgbaImage, a: &Adjustments) {
    if a.is_none() {
        return;
    }
    let gain = 2f32.powf(a.exposure as f32 / 50.0);
    let contrast = 1.0 + a.contrast as f32 / 100.0;
    let (hl, sh) = (a.highlights as f32 / 100.0 * 0.3, a.shadows as f32 / 100.0 * 0.3);
    let sat = 1.0 + a.saturation as f32 / 100.0;
    let warm = a.warmth as f32 / 100.0 * 0.12;
    for p in img.pixels_mut() {
        if p[3] == 0 {
            continue;
        }
        let mut v = [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0];
        for c in &mut v {
            *c = (*c * gain - 0.5) * contrast + 0.5;
        }
        let l = 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
        let add = hl * smooth(0.5, 1.0, l) + sh * (1.0 - smooth(0.0, 0.5, l));
        for c in &mut v {
            *c += add;
        }
        let l = 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
        for c in &mut v {
            *c = l + (*c - l) * sat;
        }
        v[0] += warm;
        v[2] -= warm;
        for k in 0..3 {
            p[k] = (v[k].clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
}

/// `p` for a picture `scale` of the size the crop was made on (the crop is in the full picture's pixels).
pub fn scaled_params(p: &EditParams, sx: f32, sy: f32) -> EditParams {
    let mut q = p.clone();
    q.crop = p.crop.map(|(x, y, w, h)| ((x as f32 * sx).round() as u32, (y as f32 * sy).round() as u32, ((w as f32 * sx).round() as u32).max(1), ((h as f32 * sy).round() as u32).max(1)));
    q
}

/// The whole pipeline: crop, flips, 90 degree turns, free rotation, adjustments.
pub fn render(img: &RgbaImage, p: &EditParams) -> RgbaImage {
    let mut cur = match p.crop {
        Some((x, y, w, h)) => {
            let x = x.min(img.width().saturating_sub(1));
            let y = y.min(img.height().saturating_sub(1));
            let (w, h) = (w.min(img.width() - x).max(1), h.min(img.height() - y).max(1));
            image::imageops::crop_imm(img, x, y, w, h).to_image()
        }
        None => img.clone(),
    };
    cur = flip_rot(&cur, p);
    cur = rotate_free(&cur, p.free_rotation_deg);
    adjust_pixels(&mut cur, &p.adjust);
    cur
}

/// What the crop tool shows: the picture mirrored and turned, with the adjustments, uncropped and not freely rotated.
pub fn render_for_crop(img: &RgbaImage, p: &EditParams) -> RgbaImage {
    let q = EditParams { crop: None, free_rotation_deg: 0, ..p.clone() };
    render(img, &q)
}

/// 64 luminance bins of the opaque pixels.
pub fn histogram(img: &RgbaImage) -> [u32; HIST_BINS] {
    let mut h = [0u32; HIST_BINS];
    for p in img.pixels() {
        if p[3] == 0 {
            continue;
        }
        let l = 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32;
        h[((l / 256.0 * HIST_BINS as f32) as usize).min(HIST_BINS - 1)] += 1;
    }
    h
}

/// (shadows clipped, highlights clipped).
pub fn clipping(h: &[u32; HIST_BINS]) -> (bool, bool) {
    let total: u32 = h.iter().sum();
    if total == 0 {
        return (false, false);
    }
    let t = total as f32 * CLIP_SHARE;
    (h[0] as f32 > t, h[HIST_BINS - 1] as f32 > t)
}

// ---- the crop rectangle between the original picture and the tool's view of it ----

type Pt = (f32, f32);
pub type NRect = (f32, f32, f32, f32);

fn fwd(p: Pt, e: &EditParams) -> Pt {
    let (mut u, mut v) = p;
    if e.flip_h {
        u = 1.0 - u;
    }
    if e.flip_v {
        v = 1.0 - v;
    }
    for _ in 0..(e.rotation_90 % 4) {
        (u, v) = (1.0 - v, u);
    }
    (u, v)
}

fn inv(p: Pt, e: &EditParams) -> Pt {
    let (mut u, mut v) = p;
    for _ in 0..(e.rotation_90 % 4) {
        (u, v) = (v, 1.0 - u);
    }
    if e.flip_v {
        v = 1.0 - v;
    }
    if e.flip_h {
        u = 1.0 - u;
    }
    (u, v)
}

fn map_rect(r: NRect, f: impl Fn(Pt) -> Pt) -> NRect {
    let a = f((r.0, r.1));
    let b = f((r.0 + r.2, r.1 + r.3));
    (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
}

/// A rectangle (0..1) in the tool's view -> in the original picture.
pub fn rect_to_original(r: NRect, e: &EditParams) -> NRect {
    map_rect(r, |p| inv(p, e))
}

/// A rectangle (0..1) in the original picture -> in the tool's view.
pub fn rect_from_original(r: NRect, e: &EditParams) -> NRect {
    map_rect(r, |p| fwd(p, e))
}

// ---- the files ----

/// `<file>.edit.json` is the sidecar of `<file>`.
pub fn sidecar_for(src: &Path) -> PathBuf {
    crate::model::sidecar_path(src)
}

pub fn read_sidecar(src: &Path) -> Option<EditParams> {
    std::fs::read_to_string(sidecar_for(src)).ok().and_then(|t| EditParams::from_sidecar_json(&t).ok())
}

pub fn write_sidecar(src: &Path, p: &EditParams) -> Result<(), String> {
    let json = p.to_sidecar_json()?;
    let path = sidecar_for(src);
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// Where the edited picture is written: `<name> (edited).<ext>`, numbered when taken. The original is never touched.
pub fn output_path(src: &Path) -> PathBuf {
    let stem = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "picture".into());
    let ext = src.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_else(|| "png".into());
    let dir = src.parent().map(Path::to_path_buf).unwrap_or_default();
    (1..)
        .map(|n| if n == 1 { dir.join(format!("{stem} (edited).{ext}")) } else { dir.join(format!("{stem} (edited {n}).{ext}")) })
        .find(|c| !c.exists())
        .unwrap()
}

/// Write `img` (JPEG: flattened onto black, it has no alpha).
pub fn save_output(img: &RgbaImage, path: &Path) -> Result<(), String> {
    let is_jpeg = path.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_lowercase().as_str(), "jpg" | "jpeg"));
    if is_jpeg {
        let mut rgb = image::RgbImage::new(img.width(), img.height());
        for (x, y, p) in img.enumerate_pixels() {
            let a = p[3] as u32;
            rgb.put_pixel(x, y, image::Rgb([(p[0] as u32 * a / 255) as u8, (p[1] as u32 * a / 255) as u8, (p[2] as u32 * a / 255) as u8]));
        }
        rgb.save(path).map_err(|e| e.to_string())
    } else {
        img.save(path).map_err(|e| e.to_string())
    }
}

/// Apply the edit to the picture at `src` at full size, write the result beside it and keep the sidecar. Returns the new file.
pub fn apply_to_file(src: &Path, p: &EditParams) -> Result<PathBuf, String> {
    let img = image::open(src).map_err(|e| format!("Could not read {} ({e})", src.display()))?.to_rgba8();
    let out = render(&img, p);
    let path = output_path(src);
    save_output(&out, &path)?;
    write_sidecar(src, p)?;
    Ok(path)
}

pub fn adjust_default_label(a: Adjust, v: i32) -> String {
    let _ = a;
    if v > 0 { format!("+{v}") } else { v.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_photos::basic_edits::{CropRatio, PhotoEditor};

    fn img(w: u32, h: u32) -> RgbaImage {
        // left half red, right half blue, top row white
        let mut i = RgbaImage::from_fn(w, h, |x, _| if x < w / 2 { Rgba([200, 40, 40, 255]) } else { Rgba([40, 60, 200, 255]) });
        for x in 0..w {
            i.put_pixel(x, 0, Rgba([255, 255, 255, 255]));
        }
        i
    }

    #[test]
    fn crop_flip_and_turn_in_the_documented_order() {
        let i = img(40, 20);
        let mut p = EditParams { crop: Some((0, 0, 20, 20)), ..Default::default() };
        let r = render(&i, &p);
        assert_eq!((r.width(), r.height()), (20, 20));
        assert_eq!(*r.get_pixel(5, 10), Rgba([200, 40, 40, 255]), "the red half");
        p.flip_h = true;
        // flipping a crop of the red half still shows the red half
        assert_eq!(*render(&i, &p).get_pixel(5, 10), Rgba([200, 40, 40, 255]));
        let q = EditParams { flip_h: true, ..Default::default() };
        assert_eq!(*render(&i, &q).get_pixel(5, 10), Rgba([40, 60, 200, 255]), "mirrored: blue on the left");
        let t = EditParams { rotation_90: 1, ..Default::default() };
        let r = render(&i, &t);
        assert_eq!((r.width(), r.height()), (20, 40), "a quarter turn swaps the sides");
        assert_eq!(*r.get_pixel(10, 5), Rgba([200, 40, 40, 255]), "red half is now on top");
        assert_eq!(*r.get_pixel(19, 10), Rgba([255, 255, 255, 255]), "the white top row is on the right");
    }

    #[test]
    fn free_rotation_grows_the_canvas_to_fit_the_whole_picture() {
        let i = RgbaImage::from_pixel(160, 90, Rgba([10, 200, 10, 255]));
        let r = rotate_free(&i, 15);
        let (w, h) = (r.width(), r.height());
        assert_eq!((w, h), (EditParams { free_rotation_deg: 15, ..Default::default() }.output_dimensions(160, 90)));
        // the middle is picture, the corners are empty, and nothing of the picture is clipped (the corners of the old frame are inside)
        assert_eq!(r.get_pixel(w / 2, h / 2)[3], 255);
        assert_eq!(r.get_pixel(0, 0)[3], 0);
        let opaque = r.pixels().filter(|p| p[3] > 250).count() as f32;
        assert!((opaque / (160.0 * 90.0) - 1.0).abs() < 0.03, "same area of picture: {opaque}");
    }

    #[test]
    fn crop_to_16_9_rotate_15_apply_dimensions_match_the_model() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.png");
        img(400, 300).save(&src).unwrap();
        let mut ed = PhotoEditor::new(400, 300);
        ed.crop(0, 20, 400, 225, CropRatio::SixteenNine);
        ed.set_free_rotation(15);
        let out = apply_to_file(&src, &ed.params).unwrap();
        assert_eq!(out, dir.path().join("a (edited).png"));
        let o = image::open(&out).unwrap();
        let (w, h) = ed.output_dimensions();
        assert_eq!((o.width(), o.height()), (w, h));
        // the original is untouched and the sidecar kept
        assert_eq!(image::open(&src).unwrap().width(), 400);
        let back = read_sidecar(&src).unwrap();
        assert_eq!(back, ed.params);
        // a second apply never overwrites the first
        assert_eq!(apply_to_file(&src, &ed.params).unwrap(), dir.path().join("a (edited 2).png"));
    }

    #[test]
    fn adjustments_move_the_pixels_the_way_their_names_say() {
        let grey = RgbaImage::from_pixel(4, 4, Rgba([128, 128, 128, 255]));
        let adj = |f: &dyn Fn(&mut Adjustments)| {
            let mut a = Adjustments::default();
            f(&mut a);
            let mut i = grey.clone();
            adjust_pixels(&mut i, &a);
            *i.get_pixel(0, 0)
        };
        assert!(adj(&|a| a.exposure = 50)[0] > 128 && adj(&|a| a.exposure = -50)[0] < 128);
        let (w, c) = (adj(&|a| a.warmth = 80), adj(&|a| a.warmth = -80));
        assert!(w[0] > w[2] && c[2] > c[0], "warm: red over blue; cool: blue over red");
        let red = RgbaImage::from_pixel(2, 2, Rgba([200, 60, 60, 255]));
        let mut lo = red.clone();
        adjust_pixels(&mut lo, &Adjustments { saturation: -100, ..Default::default() });
        let p = lo.get_pixel(0, 0);
        assert!((p[0] as i32 - p[1] as i32).abs() <= 1, "desaturated to grey: {p:?}");
        // highlights pull bright pixels down, shadows lift dark ones
        let bright = RgbaImage::from_pixel(2, 2, Rgba([240, 240, 240, 255]));
        let mut b = bright.clone();
        adjust_pixels(&mut b, &Adjustments { highlights: -100, ..Default::default() });
        assert!(b.get_pixel(0, 0)[0] < 240);
        let dark = RgbaImage::from_pixel(2, 2, Rgba([20, 20, 20, 255]));
        let mut d = dark.clone();
        adjust_pixels(&mut d, &Adjustments { shadows: 100, ..Default::default() });
        assert!(d.get_pixel(0, 0)[0] > 20);
        // no adjustment changes nothing, and transparent pixels are left alone
        let mut t = RgbaImage::from_pixel(2, 2, Rgba([5, 6, 7, 0]));
        adjust_pixels(&mut t, &Adjustments { exposure: 100, ..Default::default() });
        assert_eq!(*t.get_pixel(0, 0), Rgba([5, 6, 7, 0]));
    }

    #[test]
    fn the_histogram_has_64_bins_and_flags_clipping() {
        let mut i = RgbaImage::from_pixel(10, 10, Rgba([128, 128, 128, 255]));
        let h = histogram(&i);
        assert_eq!(h.iter().sum::<u32>(), 100);
        assert_eq!(h[32], 100);
        assert_eq!(clipping(&h), (false, false));
        for x in 0..10 {
            i.put_pixel(x, 0, Rgba([0, 0, 0, 255]));
            i.put_pixel(x, 1, Rgba([255, 255, 255, 255]));
        }
        assert_eq!(clipping(&histogram(&i)), (true, true));
        assert_eq!(histogram(&i)[0], 10);
        assert_eq!(histogram(&i)[63], 10);
    }

    #[test]
    fn the_crop_rectangle_maps_between_the_original_and_the_tools_view() {
        let r: NRect = (0.1, 0.2, 0.5, 0.3);
        for (fh, fv, rot) in [(false, false, 0u8), (true, false, 0), (false, true, 1), (true, true, 3), (false, false, 2)] {
            let e = EditParams { flip_h: fh, flip_v: fv, rotation_90: rot, ..Default::default() };
            let there = rect_from_original(r, &e);
            let back = rect_to_original(there, &e);
            for (a, b) in [(back.0, r.0), (back.1, r.1), (back.2, r.2), (back.3, r.3)] {
                assert!((a - b).abs() < 1e-5, "{fh} {fv} {rot}: {back:?}");
            }
        }
        // a quarter turn swaps width and height
        let e = EditParams { rotation_90: 1, ..Default::default() };
        let v = rect_from_original(r, &e);
        assert!((v.2 - 0.3).abs() < 1e-5 && (v.3 - 0.5).abs() < 1e-5);
    }

    #[test]
    fn jpeg_output_is_flattened_and_names_never_collide() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("x.jpg");
        save_output(&RgbaImage::from_pixel(8, 8, Rgba([200, 100, 50, 0])), &out).unwrap();
        let back = image::open(&out).unwrap().to_rgb8();
        assert!(back.get_pixel(0, 0)[0] < 10, "transparent became black");
        assert_eq!(output_path(&dir.path().join("x.jpg")), dir.path().join("x (edited).jpg"));
    }
}
