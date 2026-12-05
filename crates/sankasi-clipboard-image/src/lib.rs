//! BL2788: Image clipboard items — thumbnail generation, size cap, and paste-original support.
//!
//! Copying an image stores a thumbnail (max 80×80 px, aspect-preserving) in the
//! history panel; clicking pastes the original-resolution image. Images larger
//! than 10 MB are excluded from history with a toast message.

/// Maximum thumbnail dimension (width and height) in pixels.
pub const THUMBNAIL_MAX_DIM: u32 = 80;

/// Maximum image size in bytes allowed in clipboard history (10 MB).
pub const MAX_IMAGE_SIZE_BYTES: u64 = 10 * 1024 * 1024;

/// Toast message shown when an image exceeds the size cap.
pub const SIZE_EXCEEDED_TOAST: &str = "Image too large for clipboard history";

/// Result of attempting to add an image to clipboard history.
#[derive(Debug, Clone, PartialEq)]
pub enum ClipboardImageResult {
    /// Image accepted; thumbnail generated successfully.
    Accepted {
        /// Original image dimensions (width, height).
        original_size: (u32, u32),
        /// Thumbnail dimensions (width, height), aspect-preserving, max 80×80.
        thumbnail_size: (u32, u32),
        /// Thumbnail pixel data (RGBA8).
        thumbnail_data: Vec<u8>,
    },
    /// Image rejected due to size exceeding MAX_IMAGE_SIZE_BYTES.
    RejectedTooLarge {
        /// Actual size in bytes.
        size_bytes: u64,
    },
}

/// Check whether an image of the given size is eligible for clipboard history.
pub fn is_image_eligible(size_bytes: u64) -> bool {
    size_bytes <= MAX_IMAGE_SIZE_BYTES
}

/// Compute aspect-preserving thumbnail dimensions that fit within max_dim × max_dim.
fn compute_thumbnail_dims(width: u32, height: u32, max_dim: u32) -> (u32, u32) {
    if width <= max_dim && height <= max_dim {
        return (width, height);
    }
    let scale_w = max_dim as f64 / width as f64;
    let scale_h = max_dim as f64 / height as f64;
    let scale = scale_w.min(scale_h);
    let new_w = ((width as f64) * scale).round() as u32;
    let new_h = ((height as f64) * scale).round() as u32;
    // Ensure at least 1px in each dimension
    (new_w.max(1), new_h.max(1))
}

/// Generate a thumbnail from raw RGBA8 pixel data.
///
/// Returns `None` if width or height is zero.
/// The thumbnail preserves aspect ratio and fits within THUMBNAIL_MAX_DIM × THUMBNAIL_MAX_DIM.
/// Images already within the max dimension are returned unchanged (no upscaling).
pub fn generate_thumbnail(
    pixels: &[u8],
    width: u32,
    height: u32,
) -> Option<(u32, u32, Vec<u8>)> {
    if width == 0 || height == 0 {
        return None;
    }
    let (tw, th) = compute_thumbnail_dims(width, height, THUMBNAIL_MAX_DIM);
    // No resize needed if dimensions match
    if tw == width && th == height {
        return Some((width, height, pixels.to_vec()));
    }
    let img = image::RgbaImage::from_raw(width, height, pixels.to_vec())?;
    let resized = image::imageops::resize(&img, tw, th, image::imageops::FilterType::Triangle);
    Some((tw, th, resized.into_raw()))
}

/// Process an image for clipboard history: check size, generate thumbnail.
///
/// `size_bytes` is the original file/data size.
/// `pixels` is RGBA8 pixel data of the original image.
pub fn process_clipboard_image(
    pixels: &[u8],
    width: u32,
    height: u32,
    size_bytes: u64,
) -> ClipboardImageResult {
    if !is_image_eligible(size_bytes) {
        return ClipboardImageResult::RejectedTooLarge { size_bytes };
    }
    match generate_thumbnail(pixels, width, height) {
        Some((tw, th, data)) => ClipboardImageResult::Accepted {
            original_size: (width, height),
            thumbnail_size: (tw, th),
            thumbnail_data: data,
        },
        None => ClipboardImageResult::RejectedTooLarge { size_bytes: 0 },
    }
}

// ---------------------------------------------------------------------------
// BL2788: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2788_tests {
    use super::*;

    /// Create a solid-colour RGBA8 image of given dimensions.
    fn make_rgba(w: u32, h: u32, r: u8, g: u8, b: u8) -> Vec<u8> {
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            data.push(r);
            data.push(g);
            data.push(b);
            data.push(255);
        }
        data
    }

    #[test]
    fn bl2788_2mb_png_accepted_with_thumbnail() {
        // Simulate a 2 MB image (well under 10 MB cap)
        let size_bytes: u64 = 2 * 1024 * 1024;
        assert!(is_image_eligible(size_bytes), "BL2788: 2 MB must be eligible");

        // Use a representative image larger than thumbnail cap
        let pixels = make_rgba(200, 150, 255, 0, 0);
        let result = process_clipboard_image(&pixels, 200, 150, size_bytes);

        match result {
            ClipboardImageResult::Accepted {
                original_size,
                thumbnail_size,
                thumbnail_data,
            } => {
                assert_eq!(original_size, (200, 150), "BL2788: original size preserved");
                assert!(
                    thumbnail_size.0 <= THUMBNAIL_MAX_DIM && thumbnail_size.1 <= THUMBNAIL_MAX_DIM,
                    "BL2788: thumbnail must fit within {}x{}, got {}x{}",
                    THUMBNAIL_MAX_DIM, THUMBNAIL_MAX_DIM,
                    thumbnail_size.0, thumbnail_size.1
                );
                // Aspect ratio preserved: 200:150 = 4:3 → thumbnail should maintain ratio
                let ratio_orig = 200.0 / 150.0;
                let ratio_thumb = thumbnail_size.0 as f64 / thumbnail_size.1 as f64;
                assert!(
                    (ratio_orig - ratio_thumb).abs() / ratio_orig < 0.05,
                    "BL2788: aspect ratio must be preserved (orig={:.2}, thumb={:.2})",
                    ratio_orig, ratio_thumb
                );
                assert_eq!(
                    thumbnail_data.len(),
                    (thumbnail_size.0 * thumbnail_size.1 * 4) as usize,
                    "BL2788: thumbnail data length must match dimensions"
                );
            }
            other => panic!("BL2788: 2 MB image must be accepted, got {:?}", other),
        }
    }

    #[test]
    fn bl2788_15mb_png_rejected_with_toast_message() {
        let size_bytes: u64 = 15 * 1024 * 1024;
        assert!(!is_image_eligible(size_bytes), "BL2788: 15 MB must be rejected");

        let pixels = make_rgba(100, 100, 0, 255, 0);
        let result = process_clipboard_image(&pixels, 100, 100, size_bytes);

        match result {
            ClipboardImageResult::RejectedTooLarge { size_bytes: actual } => {
                assert_eq!(actual, size_bytes, "BL2788: rejected size must match input");
            }
            other => panic!("BL2788: 15 MB image must be rejected, got {:?}", other),
        }

        assert_eq!(
            SIZE_EXCEEDED_TOAST,
            "Image too large for clipboard history",
            "BL2788: toast message must match spec"
        );
    }

    #[test]
    fn bl2788_exactly_10mb_accepted() {
        let size_bytes: u64 = MAX_IMAGE_SIZE_BYTES;
        assert!(is_image_eligible(size_bytes), "BL2788: exactly 10 MB must be eligible");

        let pixels = make_rgba(50, 50, 128, 128, 128);
        let result = process_clipboard_image(&pixels, 50, 50, size_bytes);
        assert!(
            matches!(result, ClipboardImageResult::Accepted { .. }),
            "BL2788: exactly 10 MB must be accepted"
        );
    }

    #[test]
    fn bl2788_one_byte_over_10mb_rejected() {
        let size_bytes: u64 = MAX_IMAGE_SIZE_BYTES + 1;
        assert!(!is_image_eligible(size_bytes), "BL2788: 10 MB + 1 byte must be rejected");
    }

    #[test]
    fn bl2788_thumbnail_preserves_aspect_ratio_landscape() {
        let pixels = make_rgba(320, 160, 255, 255, 0); // 2:1 landscape
        let (tw, th, _) = generate_thumbnail(&pixels, 320, 160).unwrap();
        assert!(tw <= THUMBNAIL_MAX_DIM && th <= THUMBNAIL_MAX_DIM);
        // 2:1 ratio preserved within integer rounding tolerance
        let ratio = tw as f64 / th as f64;
        assert!(
            (ratio - 2.0).abs() < 0.05,
            "BL2788: landscape 2:1 aspect must be preserved (got {:.2}, dims {}x{})",
            ratio, tw, th
        );
    }

    #[test]
    fn bl2788_thumbnail_preserves_aspect_ratio_portrait() {
        let pixels = make_rgba(160, 320, 0, 0, 255); // 1:2 portrait
        let (tw, th, _) = generate_thumbnail(&pixels, 160, 320).unwrap();
        assert!(tw <= THUMBNAIL_MAX_DIM && th <= THUMBNAIL_MAX_DIM);
        // 1:2 ratio preserved within integer rounding tolerance
        let ratio = th as f64 / tw as f64;
        assert!(
            (ratio - 2.0).abs() < 0.05,
            "BL2788: portrait 1:2 aspect must be preserved (got {:.2}, dims {}x{})",
            ratio, tw, th
        );
    }

    #[test]
    fn bl2788_thumbnail_square_image() {
        let pixels = make_rgba(400, 400, 255, 0, 255);
        let (tw, th, _) = generate_thumbnail(&pixels, 400, 400).unwrap();
        assert_eq!(tw, th, "BL2788: square image must produce square thumbnail");
        assert!(tw <= THUMBNAIL_MAX_DIM);
    }

    #[test]
    fn bl2788_small_image_not_upscaled() {
        let pixels = make_rgba(20, 15, 100, 200, 50);
        let (tw, th, _) = generate_thumbnail(&pixels, 20, 15).unwrap();
        assert_eq!(tw, 20, "BL2788: small image width must not change");
        assert_eq!(th, 15, "BL2788: small image height must not change");
    }

    #[test]
    fn bl2788_zero_dimension_returns_none() {
        let pixels: Vec<u8> = Vec::new();
        assert!(generate_thumbnail(&pixels, 0, 100).is_none(), "BL2788: zero width must return None");
        assert!(generate_thumbnail(&pixels, 100, 0).is_none(), "BL2788: zero height must return None");
    }

    #[test]
    fn bl2788_paste_yields_original_resolution_metadata() {
        // Verify that Accepted result carries original dimensions for paste
        let pixels = make_rgba(1920, 1080, 255, 128, 0);
        let size_bytes: u64 = 5 * 1024 * 1024; // 5 MB
        let result = process_clipboard_image(&pixels, 1920, 1080, size_bytes);

        match result {
            ClipboardImageResult::Accepted { original_size, thumbnail_size, .. } => {
                assert_eq!(original_size, (1920, 1080), "BL2788: original resolution preserved for paste");
                assert!(
                    thumbnail_size.0 <= THUMBNAIL_MAX_DIM,
                    "BL2788: thumbnail width within cap"
                );
                assert!(
                    thumbnail_size.1 <= THUMBNAIL_MAX_DIM,
                    "BL2788: thumbnail height within cap"
                );
            }
            other => panic!("BL2788: 5 MB 1920x1080 image must be accepted, got {:?}", other),
        }
    }
}