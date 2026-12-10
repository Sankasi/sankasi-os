// BL5041 capture helper: renders the shipped lock frame and writes it to a PNG
// when SANKASI_BL5041_CAPTURE points at an output path (test-only; the shipped
// path lock_frame is what is rendered either way).
use super::*;
use crate::state::{CompositorState, OutputConfig};

#[test]
fn bl5041_capture_lock_frame_when_env_set() {
    let Some(path) = sankasi_env::var_os("SANKASI_BL5041_CAPTURE") else {
        return;
    };
    let state = CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    let frame = lock_frame(&state, 1920, 1080, 1);
    let mut img = image::RgbImage::new(1920, 1080);
    for y in 0..1080usize {
        for x in 0..1920usize {
            let o = (y * 1920 + x) * 4;
            img.put_pixel(
                x as u32,
                y as u32,
                image::Rgb([frame[o], frame[o + 1], frame[o + 2]]),
            );
        }
    }
    img.save(&path).expect("save capture");
}
