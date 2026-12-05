//! BL2468: each output has its own wallpaper: changing output B's picture does not touch output A's frame (its image or its retained
//! frame), and B's own frame does change. Headless: two secondary monitors beside the primary, each with a picture of its own,
//! composed as the compositor composes a monitor (the same frame the screen shows), A hashed before and after B changes.
//! (Settings > Wallpaper already has a per-display target; the picture is chosen per output name, `wallpaper_per_output`.)
use crate::decode::WallpaperFitMode;
use crate::state::{CompositorState, OutputConfig};
use std::hash::{Hash, Hasher};

fn picture(dir: &std::path::Path, name: &str, colour: [u8; 4]) -> String {
    let path = dir.join(name);
    image::RgbaImage::from_pixel(64, 36, image::Rgba(colour)).save(&path).unwrap();
    path.to_string_lossy().into_owned()
}

fn hash_of(frame: &[u8]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    frame.hash(&mut h);
    h.finish()
}

/// The compositor's frame of secondary monitor `index`.
fn frame(state: &mut CompositorState, index: usize) -> Vec<u8> {
    let view = state.enter_output_view(index).unwrap();
    let (w, h) = state.output.physical_size;
    // the picture is decoded for this monitor's size (a frame draws it once it is in the cache)
    let (path, fit) = crate::shell::wallpaper_choice_for(&state.output.name);
    crate::shell::decode_wallpaper_for_test(&path, fit, w, h);
    let image = crate::shell::compose_secondary_frame(state, index).unwrap();
    state.leave_output_view(view);
    image
}

fn centre(frame: &[u8], w: u32, h: u32) -> [u8; 3] {
    let i = (((h / 2) * w + w / 2) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2]]
}

#[test]
#[serial_test::serial(wallpaper)]
fn bl2468_changing_one_outputs_wallpaper_leaves_the_other_outputs_frame_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let (red, blue, green) = (
        picture(dir.path(), "red.png", [200, 30, 30, 255]),
        picture(dir.path(), "blue.png", [30, 30, 200, 255]),
        picture(dir.path(), "green.png", [30, 200, 30, 255]),
    );
    let mut state = CompositorState::new(OutputConfig { name: "eDP-1".into(), physical_size: (320, 180), scale: 1., ..Default::default() });
    state.register_secondary_output(OutputConfig { name: "HDMI-A-1".into(), physical_size: (320, 180), scale: 1., ..Default::default() }, (320, 0));
    state.register_secondary_output(OutputConfig { name: "DP-2".into(), physical_size: (320, 180), scale: 1., ..Default::default() }, (640, 0));
    // a wallpaper shell surface (it belongs to every monitor), and a distinct picture on each secondary
    crate::layer_shell::register_layer_surface(&mut state, crate::state::ShellSurfaceId(1), crate::state::ShellKind::Wallpaper,
        crate::state::Rect { x: 0, y: 0, width: 320, height: 180 }, 0, 0, None, String::new());
    crate::shell::set_wallpaper_choice_for_test("HDMI-A-1", &red, WallpaperFitMode::Fill);
    crate::shell::set_wallpaper_choice_for_test("DP-2", &blue, WallpaperFitMode::Fill);

    let a_before = frame(&mut state, 1);
    let b_before = frame(&mut state, 2);
    assert!(centre(&a_before, 320, 180)[0] > 150 && centre(&a_before, 320, 180)[2] < 100, "A shows its red picture: {:?}", centre(&a_before, 320, 180));
    assert!(centre(&b_before, 320, 180)[2] > 150 && centre(&b_before, 320, 180)[0] < 100, "B shows its blue picture: {:?}", centre(&b_before, 320, 180));
    assert!(hash_of(&a_before) != hash_of(&b_before), "two outputs, two pictures");

    // change B's wallpaper (what Settings does for one display: desktop.json wallpaper_per_output[B]); A is not touched
    crate::shell::set_wallpaper_choice_for_test("DP-2", &green, WallpaperFitMode::Fill);
    let a_after = frame(&mut state, 1);
    let b_after = frame(&mut state, 2);
    assert_eq!(hash_of(&a_after), hash_of(&a_before), "A's frame is pixel-identical after B changed");
    let c = centre(&b_after, 320, 180);
    assert!(c[1] > 150 && c[0] < 100 && c[2] < 100, "B shows its new green picture: {c:?}");
    assert!(hash_of(&b_after) != hash_of(&b_before));
}
