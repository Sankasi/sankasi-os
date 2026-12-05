//! Direct byte-buffer box reduction for the common JPEG/PNG decoder outputs.
//! Every source pixel contributes; RGBA colour is weighted by coverage so
//! invisible RGB cannot bleed into a thumbnail's visible edge.
pub fn reduce(image: &image::DynamicImage, max: u32) -> image::RgbaImage {
    let (w, h) = (image.width(), image.height());
    if w <= max && h <= max {
        return image.to_rgba8();
    }
    let ratio = (max as f64 / w as f64).min(max as f64 / h as f64);
    let (dw, dh) = (
        ((w as f64 * ratio).round() as u32).max(1),
        ((h as f64 * ratio).round() as u32).max(1),
    );
    if let Some(rgb) = image.as_rgb8() {
        return boxes::<3>(rgb.as_raw(), w, h, dw, dh);
    }
    if let Some(rgba) = image.as_rgba8() {
        return boxes::<4>(rgba.as_raw(), w, h, dw, dh);
    }
    image.thumbnail(max, max).to_rgba8()
}

fn boxes<const C: usize>(src: &[u8], w: u32, h: u32, dw: u32, dh: u32) -> image::RgbaImage {
    let mut out = image::RgbaImage::new(dw, dh);
    let stride = w as usize * C;
    for y in 0..dh {
        let top = (y as u64 * h as u64 / dh as u64) as usize;
        let bottom = ((y + 1) as u64 * h as u64 / dh as u64) as usize;
        for x in 0..dw {
            let left = (x as u64 * w as u64 / dw as u64) as usize;
            let right = ((x + 1) as u64 * w as u64 / dw as u64) as usize;
            let (mut r, mut g, mut b, mut a) = (0u64, 0u64, 0u64, 0u64);
            for sy in top..bottom {
                for p in src[sy * stride + left * C..sy * stride + right * C].chunks_exact(C) {
                    if C == 3 {
                        r += p[0] as u64;
                        g += p[1] as u64;
                        b += p[2] as u64;
                    } else {
                        let alpha = p[3] as u64;
                        r += p[0] as u64 * alpha;
                        g += p[1] as u64 * alpha;
                        b += p[2] as u64 * alpha;
                        a += alpha;
                    }
                }
            }
            let n = ((bottom - top) * (right - left)) as u64;
            if C == 3 {
                a = n;
            }
            out.put_pixel(
                x,
                y,
                if a == 0 {
                    image::Rgba([0, 0, 0, 0])
                } else {
                    image::Rgba([
                        ((r + a / 2) / a) as u8,
                        ((g + a / 2) / a) as u8,
                        ((b + a / 2) / a) as u8,
                        if C == 3 { 255 } else { ((a + n / 2) / n) as u8 },
                    ])
                },
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn bl1165_reduction_averages_every_pixel_and_preserves_alpha_coverage() {
        let rgb = image::RgbImage::from_fn(16, 8, |x, _| {
            image::Rgb(if x % 2 == 0 { [240, 0, 0] } else { [0, 0, 240] })
        });
        let reduced = super::reduce(&image::DynamicImage::ImageRgb8(rgb), 2);
        assert_eq!(reduced.dimensions(), (2, 1));
        assert!(reduced.pixels().all(|p| p.0 == [120, 0, 120, 255]));
        let rgba = image::RgbaImage::from_fn(8, 16, |x, _| {
            image::Rgba(if x % 2 == 0 {
                [240, 0, 0, 255]
            } else {
                [0, 0, 240, 0]
            })
        });
        let reduced = super::reduce(&image::DynamicImage::ImageRgba8(rgba), 2);
        assert_eq!(reduced.dimensions(), (1, 2));
        assert!(reduced.pixels().all(|p| p.0 == [240, 0, 0, 128]));
    }
}
