//! The wallpaper image scaled to the output without banding (moved from compositor/src/shell/wallpaper.rs, CG6).
//!
//! Seen on the owner PC at 3840x2160 (6 Nov): the sky and water of the photo showed colour bands. The display path
//! is XRGB8888 and changes no colour; the bands came from scaling. The image was cover-scaled with nearest neighbour,
//! so a smooth sky whose 8-bit value steps once every few rows became flat bands with hard edges, doubled at
//! scale 2. Here the image is cropped to the output's aspect, resampled with a triangle (bilinear) filter at 16 bits
//! per channel, and brought back to 8 bits with a 4x4 ordered dither, so the in-between values the filter computes
//! survive as a fine pattern instead of being rounded into bands. An image already at the output size is copied
//! unchanged.

use image::imageops::{self, FilterType};
use image::DynamicImage;

/// 4x4 Bayer matrix, thresholds (n + 0.5) / 16 in [0, 1).
const BAYER4: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// 16-bit channel value to 8 bits with the ordered dither of pixel (x, y).
#[inline]
pub fn dither16(v: u16, x: u32, y: u32) -> u8 {
    let t = (BAYER4[(y & 3) as usize][(x & 3) as usize] as f32 + 0.5) / 16.0;
    (v as f32 / 257.0 + t).floor().min(255.0) as u8
}

/// The part of an `iw` x `ih` image that covers a `w` x `h` output when scaled to fill it: (x, y, width, height),
/// centred.
pub fn cover_crop(iw: u32, ih: u32, w: u32, h: u32) -> (u32, u32, u32, u32) {
    let scale = (w as f64 / iw as f64).max(h as f64 / ih as f64);
    let cw = ((w as f64 / scale).round() as u32).clamp(1, iw);
    let ch = ((h as f64 / scale).round() as u32).clamp(1, ih);
    ((iw - cw) / 2, (ih - ch) / 2, cw, ch)
}

/// `img` cover-scaled to `w` x `h`: RGBA, opaque, `w * h * 4` bytes.
pub fn cover_scale(img: &DynamicImage, w: u32, h: u32) -> Vec<u8> {
    let (w, h) = (w.max(1), h.max(1));
    let (x, y, cw, ch) = cover_crop(img.width(), img.height(), w, h);
    let mut out = vec![255u8; w as usize * h as usize * 4];
    if (cw, ch) == (w, h) {
        // the output size: no resampling, the pixels as they are
        let rgb = img.crop_imm(x, y, cw, ch).to_rgb8();
        for (i, p) in rgb.pixels().enumerate() {
            out[i * 4..i * 4 + 3].copy_from_slice(&p.0);
        }
        return out;
    }
    let src = img.crop_imm(x, y, cw, ch).to_rgb16();
    let scaled = imageops::resize(&src, w, h, FilterType::Triangle);
    for (px, py, p) in scaled.enumerate_pixels() {
        let o = (py as usize * w as usize + px as usize) * 4;
        for c in 0..3 {
            out[o + c] = dither16(p.0[c], px, py);
        }
    }
    out
}

/// The image limits the decoder works within: no side over 16384 pixels, at most 1 GiB allocated.
fn limits() -> image::Limits {
    let mut l = image::Limits::default();
    l.max_image_width = Some(16384);
    l.max_image_height = Some(16384);
    l.max_alloc = Some(1 << 30);
    l
}

/// [`crate::Op::ImageCover`]: a PNG or JPEG file's bytes cover-scaled to `w` x `h`.
pub fn image_cover(bytes: &[u8], w: u32, h: u32) -> Result<Vec<u8>, crate::Status> {
    if w == 0 || h == 0 || w as u64 * h as u64 > crate::MAX_PIXELS {
        return Err(crate::Status::TooLarge);
    }
    let mut r = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| crate::Status::Refused)?;
    r.limits(limits());
    let img = r.decode().map_err(|e| match e {
        image::ImageError::Limits(_) => crate::Status::TooLarge,
        _ => crate::Status::Refused,
    })?;
    Ok(cover_scale(&img, w, h))
}

/// [`crate::Op::ImageFit`], [`crate::Op::ImageCenter`], [`crate::Op::ImageTile`]: an image file placed on a `w` x `h` canvas
/// (opaque RGBA, black where the picture does not reach): `Fit` scales it to show whole, `Center` keeps its size and centres it,
/// `Tile` repeats it from the top-left corner.
pub fn image_fit(bytes: &[u8], w: u32, h: u32, mode: crate::FitMode) -> Result<Vec<u8>, crate::Status> {
    if w == 0 || h == 0 || w as u64 * h as u64 > crate::MAX_PIXELS {
        return Err(crate::Status::TooLarge);
    }
    let mut r = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| crate::Status::Refused)?;
    r.limits(limits());
    let img = r.decode().map_err(|e| match e {
        image::ImageError::Limits(_) => crate::Status::TooLarge,
        _ => crate::Status::Refused,
    })?;
    let img = img.to_rgba8();
    let (iw, ih) = img.dimensions();
    let mut canvas = image::RgbaImage::from_pixel(w, h, image::Rgba([0, 0, 0, 255]));
    match mode {
        crate::FitMode::Fit => {
            let scale = (w as f64 / iw as f64).min(h as f64 / ih as f64);
            let nw = ((iw as f64 * scale).round() as u32).clamp(1, w);
            let nh = ((ih as f64 * scale).round() as u32).clamp(1, h);
            let resized = imageops::resize(&img, nw, nh, FilterType::Triangle);
            imageops::overlay(&mut canvas, &resized, ((w - nw) / 2) as i64, ((h - nh) / 2) as i64);
        }
        crate::FitMode::Center => {
            imageops::overlay(&mut canvas, &img, (w as i64 - iw as i64) / 2, (h as i64 - ih as i64) / 2);
        }
        crate::FitMode::Tile => {
            let mut ty = 0u32;
            while ty < h {
                let mut tx = 0u32;
                while tx < w {
                    imageops::overlay(&mut canvas, &img, tx as i64, ty as i64);
                    tx += iw;
                }
                ty += ih;
            }
        }
    }
    let mut out = canvas.into_raw();
    for a in out.chunks_exact_mut(4) {
        a[3] = 255;
    }
    Ok(out)
}

/// [`crate::Op::Svg`]: an SVG document rasterised to fit `size` x `size`, premultiplied RGBA (as the compositor's
/// icons were). It has no file system to read referenced files from, so only what the document holds is drawn.
pub fn svg(bytes: &[u8], size: u32) -> Result<Vec<u8>, crate::Status> {
    if size == 0 || size > crate::MAX_ICON {
        return Err(crate::Status::TooLarge);
    }
    let opts = usvg::Options::default();
    let tree = usvg::Tree::from_data(bytes, &opts).map_err(|_| crate::Status::Refused)?;
    let ts = tree.size();
    let scale = (size as f32 / ts.width()).min(size as f32 / ts.height());
    let mut pixmap = tiny_skia::Pixmap::new(size, size).ok_or(crate::Status::TooLarge)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Ok(pixmap.take())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    /// A sky-like vertical gradient of only a few 8-bit levels: the worst case for banding.
    fn sky(w: u32, h: u32, from: u8, to: u8) -> DynamicImage {
        let mut im = RgbImage::new(w, h);
        for (_, y, p) in im.enumerate_pixels_mut() {
            let t = y as f32 / (h - 1) as f32;
            let v = (from as f32 + (to as f32 - from as f32) * t).round() as u8;
            *p = Rgb([v / 2, v, v.saturating_add(40)]);
        }
        DynamicImage::ImageRgb8(im)
    }

    #[test]
    fn upscaling_a_smooth_sky_turns_hard_steps_into_fine_transitions() {
        // a gradient that steps one 8-bit level per source row, shown 8x larger (a small image on a 4K screen):
        // nearest neighbour repeats each row 8 times, a hard edge every 8 rows; filtered and dithered, the
        // in-between values come out as a fine pattern
        let img = sky(480, 270, 10, 255);
        let (w, h) = (3840, 2160);
        let ours = cover_scale(&img, w, h);
        let nearest = imageops::resize(&img.to_rgba8(), w, h, FilterType::Nearest).into_raw();
        // the biggest jump between the mean green of two neighbouring rows: a hard edge is a whole level
        let jump = |px: &[u8]| {
            let mean = |y: u32| {
                (0..w)
                    .map(|x| px[((y * w + x) * 4 + 1) as usize] as f64)
                    .sum::<f64>()
                    / w as f64
            };
            (1..h)
                .map(|y| (mean(y) - mean(y - 1)).abs())
                .fold(0.0, f64::max)
        };
        let (a, b) = (jump(&ours), jump(&nearest));
        assert!(b >= 1.0, "nearest: whole-level edges ({b})");
        assert!(
            a < 0.5,
            "filtered and dithered: steps of a fraction of a level ({a})"
        );
        // the average colour is kept
        let mean = |px: &[u8]| px.chunks(4).map(|p| p[1] as f64).sum::<f64>() / (w * h) as f64;
        assert!(
            (mean(&ours) - mean(&nearest)).abs() < 0.5,
            "{} vs {}",
            mean(&ours),
            mean(&nearest)
        );
    }

    #[test]
    fn the_shipped_wallpaper_is_4k_so_a_4k_screen_shows_it_unscaled() {
        let p = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../assets/wallpapers/fjord.jpg"
        );
        let img = image::open(p).unwrap();
        assert_eq!((img.width(), img.height()), (3840, 2160));
        let out = cover_scale(&img, 3840, 2160);
        assert_eq!(
            &out[..3],
            &img.to_rgb8().get_pixel(0, 0).0,
            "copied, not resampled"
        );
    }

    #[test]
    fn an_image_at_the_output_size_is_copied_unchanged() {
        let img = sky(64, 36, 10, 200);
        let out = cover_scale(&img, 64, 36);
        let rgb = img.to_rgb8();
        for (i, p) in rgb.pixels().enumerate() {
            assert_eq!(&out[i * 4..i * 4 + 4], &[p.0[0], p.0[1], p.0[2], 255]);
        }
    }

    #[test]
    fn a_file_is_decoded_and_scaled_and_garbage_or_a_bomb_is_refused() {
        let mut png = Vec::new();
        sky(64, 36, 10, 200)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert_eq!(image_cover(&png, 32, 18).unwrap().len(), 32 * 18 * 4);
        assert_eq!(
            image_cover(b"not an image", 32, 18),
            Err(crate::Status::Refused)
        );
        assert_eq!(image_cover(&png, 0, 18), Err(crate::Status::TooLarge));
        // a PNG header that claims 100000 x 100000 pixels
        let mut bomb = png.clone();
        bomb[16..20].copy_from_slice(&100_000u32.to_be_bytes());
        bomb[20..24].copy_from_slice(&100_000u32.to_be_bytes());
        assert!(image_cover(&bomb, 32, 18).is_err());
    }

    #[test]
    fn an_svg_is_rasterised_to_its_size() {
        let s = br##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#ff0000"/></svg>"##;
        let px = svg(s, 16).unwrap();
        assert_eq!(px.len(), 16 * 16 * 4);
        assert_eq!(&px[..4], &[255, 0, 0, 255]);
        assert_eq!(svg(b"<svg", 16), Err(crate::Status::Refused));
        assert_eq!(svg(s, crate::MAX_ICON + 1), Err(crate::Status::TooLarge));
    }

    #[test]
    fn cover_crop_keeps_the_centre_and_the_aspect_of_the_output() {
        assert_eq!(cover_crop(1920, 1080, 3840, 2160), (0, 0, 1920, 1080));
        assert_eq!(cover_crop(5000, 3333, 3840, 2160), (0, 260, 5000, 2813));
        assert_eq!(cover_crop(1000, 1000, 1920, 1080), (0, 218, 1000, 563));
        assert_eq!(cover_crop(3840, 2160, 3840, 2160), (0, 0, 3840, 2160));
    }

    #[test]
    fn the_dither_keeps_whole_values_and_spreads_fractions() {
        for v in [0u8, 1, 127, 254, 255] {
            for (x, y) in [(0, 0), (3, 1), (2, 3)] {
                assert_eq!(
                    dither16(v as u16 * 257, x, y),
                    v,
                    "an exact 8-bit value stays"
                );
            }
        }
        // halfway between 100 and 101: half of a 4x4 tile rounds up
        let half = 100 * 257 + 128;
        let ups = (0..4)
            .flat_map(|y| (0..4).map(move |x| (x, y)))
            .filter(|&(x, y)| dither16(half, x, y) == 101)
            .count();
        assert_eq!(ups, 8);
    }
}
