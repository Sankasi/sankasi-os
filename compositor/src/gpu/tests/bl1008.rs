//! SC2: real input drag, real EGL scissors, real per-frame damage counters.
use super::*;
use crate::{
    input::InputSeat,
    state::{Rect, WindowId},
};

#[test]
#[serial_test::serial(gpu)]
fn bl1008_window_drag_redraws_under_five_percent_even_across_refresh_deadlines() {
    let (w, h) = (3840u32, 2160u32);
    // The partial frame and the whole render it is compared with are drawn some milliseconds apart: with the clock running, a traffic light still easing (hover or press, 1 level in the
    // red channel) differs between them, and how many pixels depends on how loaded the machine is (353, 2766 or 12847 in the full suite). One instant for both (BL4281).
    let _clock = crate::windows::motion::freeze_clock();
    let mut s = CompositorState::new(OutputConfig {
        name: "BL1008".into(),
        physical_size: (w, h),
        scale: 1.0,
        refresh_hz: 60,
        ..Default::default()
    });
    s.display_modes.reduced_motion = false;
    // A stable opaque desktop keeps asynchronous wallpaper decode out of the
    // measurement. Window decorations and their real e4 shadows remain enabled.
    crate::layer_shell::register_layer_surface(
        &mut s,
        ShellSurfaceId(10080),
        ShellKind::DesktopSurface,
        Rect {
            x: 0,
            y: 0,
            width: w,
            height: h,
        },
        1,
        0,
        None,
        String::new(),
    );
    crate::layer_shell::set_layer_buffer(
        &mut s,
        ShellSurfaceId(10080),
        ClientBufferPixels {
            width: w,
            height: h,
            scale: 1,
            pixels: [37u8, 45, 60, 255].repeat((w * h) as usize),
        },
    );
    let id = WindowId(1008);
    let at = Rect {
        x: 1200,
        y: 700,
        width: 360,
        height: 240,
    };
    crate::windows::add_window(&mut s, id, "SC2 drag".into(), at, "com.test.bl1008".into());
    let ws = s.windows.get_mut(&id).unwrap();
    ws.geometry = at;
    ws.maximized = false;
    ws.chrome = true;
    ws.focus_t = None;
    let mut pixels = Vec::new();
    for y in 0..at.height {
        for x in 0..at.width {
            pixels.extend_from_slice(&[(x % 173 + 40) as u8, (y % 151 + 50) as u8, 137, 255]);
        }
    }
    ws.client_pixels = Some(ClientBufferPixels {
        width: at.width,
        height: at.height,
        scale: 1,
        pixels,
    });
    s.motion.active.clear();
    s.motion.ghosts.clear();
    s.motion.seen.insert(id);
    let mut seat = InputSeat::new_test(w, h);
    seat.cursor.x = (at.x + at.width as i32 / 2) as f64;
    seat.cursor.y = (at.y - crate::ssd::TITLEBAR_HEIGHT as i32 / 2) as f64;
    s.cursor_position = (seat.cursor.x, seat.cursor.y);
    seat.simulate_pointer_button(272, true, &mut s);
    assert!(
        s.windows[&id].drag_pointer_origin.is_some(),
        "the title-bar press starts a real move"
    );
    let mut g = gpu(w, h).expect("BL1008 requires surfaceless EGL, never silently skip the budget");
    g.frame(&s, true, 0).unwrap();
    let base_frames = g.base_frames;
    let mut records = Vec::new();
    for step in 0..12 {
        let before = s.windows[&id].geometry;
        seat.simulate_pointer_motion(6.0, 3.0, &mut s);
        let after = s.windows[&id].geometry;
        assert_eq!((after.x - before.x, after.y - before.y), (6, 3));
        // Cross the real periodic refresh deadline without sleeping. Dirty drag
        // frames already compare every scene item, so they do not need a full refresh.
        if step == 3 || step == 7 {
            g.whole_at = Some(std::time::Instant::now() - std::time::Duration::from_secs(2));
        }
        let (px, whole, partial) = (g.damage_px, g.whole_frames, g.partial_frames);
        g.frame(&s, true, 0).unwrap();
        assert_eq!(
            g.whole_frames, whole,
            "drag frame {step} must never become whole, including at the refresh deadline"
        );
        assert_eq!(g.partial_frames, partial + 1);
        let damage_px = g.damage_px - px;
        assert!(
            damage_px > 0 && damage_px * 100 < (w as u64 * h as u64) * 5,
            "frame {step}: {damage_px} actual scissored pixels must be below 5% of {}",
            w as u64 * h as u64
        );
        assert_eq!(
            g.base_frames, base_frames,
            "drag must not rerasterize the desktop"
        );
        let regions = g.last_damage.as_ref().expect("drag has bounded damage");
        assert!(!regions.is_empty());
        let bound = regions.iter().copied().reduce(damage::bounding).unwrap();
        assert!(
            damage::contains(&bound, &before) && damage::contains(&bound, &after),
            "damage covers old and new window positions"
        );
        let actual = g.read_offscreen().unwrap();
        // The same real scene, freshly drawn whole, must be byte-identical:
        // this catches trails, missed shadows and stale blur under the window.
        g.force_whole();
        g.frame(&s, true, 0).unwrap();
        let reference = g.read_offscreen().unwrap();
        let mismatches = actual
            .chunks_exact(4)
            .zip(reference.chunks_exact(4))
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(
            mismatches, 0,
            "partial drag frame {step} must equal a whole render"
        );
        records.push(serde_json::json!({"frame":step,"damage_px":damage_px,"screen_px":w as u64*h as u64,
            "percent":damage_px as f64*100.0/(w as f64*h as f64),"rect":[bound.x,bound.y,bound.width,bound.height],"full_render_mismatches":mismatches}));
    }
    seat.simulate_pointer_button(272, false, &mut s);
    let released = s.windows[&id].geometry;
    seat.simulate_pointer_motion(12.0, 6.0, &mut s);
    assert_eq!(
        s.windows[&id].geometry, released,
        "release ends the real drag"
    );
    if let Ok(dir) = std::env::var("BL1008_EVIDENCE_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            std::path::Path::new(&dir).join("damage.json"),
            serde_json::to_vec_pretty(&records).unwrap(),
        )
        .unwrap();
    }
    eprintln!(
        "BL1008 measured drag damage: {}",
        serde_json::to_string(&records).unwrap()
    );
}
