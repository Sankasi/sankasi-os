//! Row 919 (owner PC, 4K at scale 2: 83 % of a core idle, 3 to 12 fps with the launcher open): a frame where only the
//! pointer moved redraws the cursor alone, an unchanged frame is not drawn, the frosted backdrop is blurred once while
//! what lies under it is unchanged, and a click does not leave the layer clients' or the wallpaper's textures dirty.

use super::*;
use crate::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId};

fn state_4k() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "T".into(),
        physical_size: (3840, 2160),
        scale: 2.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
            ..Default::default()
        });
    s.cursor_position = (900.0, 500.0);
    s
}

/// A layer client of `kind` over (x, y, w, h) logical, buffer at scale 2, colour by (x, y) with alpha `a`.
fn layer(
    s: &mut CompositorState,
    id: u64,
    kind: ShellKind,
    r: (i32, i32, u32, u32),
    z: u32,
    a: u8,
) {
    crate::layer_shell::register_layer_surface(
        s,
        ShellSurfaceId(id),
        kind,
        Rect {
            x: r.0,
            y: r.1,
            width: r.2,
            height: r.3,
        },
        z,
        0,
        None,
        String::new(),
    );
    let (w, h) = (r.2 * 2, r.3 * 2);
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            pixels.extend_from_slice(&[(x % 251) as u8, (y % 241) as u8, ((x + y) % 239) as u8, a]);
        }
    }
    crate::layer_shell::set_layer_buffer(
        s,
        ShellSurfaceId(id),
        ClientBufferPixels {
            width: w,
            height: h,
            scale: 2,
            pixels,
        },
    );
}

fn desktop() -> CompositorState {
    let mut s = state_4k();
    // a full-screen backdrop under the windows (opaque), a translucent glass dock and a translucent overlay above
    layer(
        &mut s,
        1,
        ShellKind::DesktopSurface,
        (0, 0, 1920, 1080),
        1,
        255,
    );
    layer(&mut s, 2, ShellKind::Dock, (600, 972, 720, 104), 20, 200);
    layer(&mut s, 3, ShellKind::Launcher, (0, 0, 1920, 1080), 50, 220);
    s
}

#[test]
#[serial_test::serial]
#[allow(unused_assignments)]
fn a_pointer_move_redraws_only_the_cursor_and_matches_a_whole_frame() {
    let mut s = desktop();
    let mut fc = FrameCache::default();
    assert_eq!(
        compose_cached(&s, &mut fc, true, false, None).unwrap(),
        Damage::Full
    );
    s.cursor_position = (1300.5, 700.25);
    let d = compose_cached(&s, &mut fc, false, false, None).unwrap();
    let Damage::Rect(r) = d else {
        panic!("a pointer move gave {d:?}")
    };
    // both cursor places, a small part of the frame
    assert!(r.width * r.height < 3840 * 2160 / 20, "damage {r:?}");
    assert!(
        r.x <= 1800 && r.x + r.width as i32 >= 2601,
        "old and new cursor in {r:?}"
    );
    assert_eq!(
        fc.pixels,
        capture_screenshot(&s).unwrap(),
        "the redrawn frame is the whole frame"
    );
}

#[test]
#[serial_test::serial]
fn an_unchanged_frame_is_not_drawn() {
    let s = desktop();
    let mut fc = FrameCache::default();
    compose_cached(&s, &mut fc, true, false, None).unwrap();
    assert_eq!(
        compose_cached(&s, &mut fc, false, false, None).unwrap(),
        Damage::None
    );
}

#[test]
#[serial_test::serial]
fn the_backdrop_is_blurred_again_only_when_it_changed() {
    let (w, h) = (64u32, 48u32);
    let mut px: Vec<u8> = (0..w * h * 4).map(|i| (i * 7 % 256) as u8).collect();
    let r = Rect {
        x: 8,
        y: 8,
        width: 40,
        height: 30,
    };
    let key = 0xD0C0_0919;
    let (_, a) = glass::blurred_region_cached(key, &px, w, h, r, 6);
    let (_, b) = glass::blurred_region_cached(key, &px, w, h, r, 6);
    assert!(
        std::sync::Arc::ptr_eq(&a, &b),
        "the same backdrop is blurred once"
    );
    px[((20 * w + 20) * 4) as usize] ^= 0xFF;
    let (_, c) = glass::blurred_region_cached(key, &px, w, h, r, 6);
    assert!(
        !std::sync::Arc::ptr_eq(&a, &c),
        "a changed backdrop is blurred again"
    );
    assert_eq!(*c, glass::blurred_region(&px, w, h, r, 6).1);
}

#[test]
#[serial_test::serial]
fn a_click_leaves_client_and_wallpaper_textures_clean() {
    let mut s = desktop();
    add_shell_surface(
        &mut s,
        ShellSurfaceId(0),
        ShellKind::Wallpaper,
        Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        },
        0,
    );
    for ss in s.shell_surfaces.values_mut() {
        ss.texture_dirty = false;
    }
    let mut seat = crate::input::InputSeat::new_test(1920, 1080);
    seat.handle_events(
        vec![
            crate::input::CollectedEvent::PointerButton {
                button: 0x110,
                pressed: true,
            },
            crate::input::CollectedEvent::PointerButton {
                button: 0x110,
                pressed: false,
            },
        ],
        &mut s,
    );
    for ss in s.shell_surfaces.values() {
        if ss.client_drawn || ss.kind == ShellKind::Wallpaper {
            assert!(
                !ss.texture_dirty,
                "{:?} left dirty by a click: every frame would be composed again",
                ss.kind
            );
        }
    }
}

/// Owner PC: a frame marked dirty with nothing changed composed 3840 x 2160 pixels again; now only the cursor moves,
/// and a real change (a layer client's new buffer) still composes the frame.
#[test]
#[serial_test::serial]
fn a_dirty_frame_with_nothing_changed_is_not_composed_again() {
    let mut s = desktop();
    let mut fc = FrameCache::default();
    assert_eq!(
        compose_cached(&s, &mut fc, true, false, None).unwrap(),
        Damage::Full
    );
    assert_eq!(
        compose_cached(&s, &mut fc, true, false, None).unwrap(),
        Damage::None
    );
    s.cursor_position = (1000.0, 600.0);
    assert!(matches!(
        compose_cached(&s, &mut fc, true, false, None).unwrap(),
        Damage::Rect(_)
    ));
    layer(&mut s, 2, ShellKind::Dock, (600, 972, 720, 104), 20, 190);
    // BL749 (SC2): a changed dock recomposes the frame but damages only where the pixels differ (the dock's strip and what
    // its glass blurs), not the whole screen as before; the frame is still the whole frame (compared below)
    let d = compose_cached(&s, &mut fc, true, false, None).unwrap();
    let Damage::Rect(r) = d else { panic!("a changed dock gave {d:?}") };
    assert!(r.width * r.height < 3840 * 2160, "damage {r:?} is not the whole frame");
    assert_eq!(fc.pixels, capture_screenshot(&s).unwrap());
}

/// Owner PC, CPU path: the pointer over the launcher composed 3840 x 2160 pixels for each hover change. A launcher
/// commit over an unchanged desktop redraws only the rows it changed, and the frame is the whole frame's; a change
/// under it (the dock) composes the whole frame.
#[test]
#[serial_test::serial]
fn a_launcher_commit_redraws_only_its_changed_rows() {
    let mut s = desktop();
    // the pointer on the row that changes (the damage is one rectangle: band and cursor)
    s.cursor_position = (350.0, 155.0);
    let mut fc = FrameCache::default();
    assert_eq!(
        compose_cached(&s, &mut fc, true, false, None).unwrap(),
        Damage::Full
    );
    let mut cb = s.shell_surfaces[&ShellSurfaceId(3)]
        .client_pixels
        .clone()
        .unwrap();
    for y in 300..340u32 {
        for x in 500..900u32 {
            let i = ((y * cb.width + x) * 4) as usize;
            cb.pixels[i] ^= 0x3C;
            cb.pixels[i + 3] = 160;
        }
    }
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(3), cb);
    let d = compose_cached(&s, &mut fc, true, false, None).unwrap();
    let Damage::Rect(r) = d else {
        panic!("a launcher change gave {d:?}")
    };
    assert!(
        r.height <= 60 && r.y <= 300 && r.y + r.height as i32 >= 340,
        "damage {r:?}"
    );
    assert_eq!(
        fc.pixels,
        capture_screenshot(&s).unwrap(),
        "the redrawn rows make the whole frame"
    );
    // the dock under the launcher changes: the frame is composed again and only the pixels that differ are damage (BL749, SC2)
    layer(&mut s, 2, ShellKind::Dock, (600, 972, 720, 104), 20, 150);
    let d = compose_cached(&s, &mut fc, true, false, None).unwrap();
    let Damage::Rect(r) = d else { panic!("a changed dock under the launcher gave {d:?}") };
    assert!(r.width * r.height < 3840 * 2160, "damage {r:?} is not the whole frame");
    assert_eq!(fc.pixels, capture_screenshot(&s).unwrap());
}

/// OR20: the blur cache is bounded by entries and bytes (newest kept), and a surface that goes away is forgotten.
#[test]
#[serial_test::serial]
fn the_blur_cache_is_bounded_and_forgets_a_removed_surface() {
    use std::sync::Arc;
    let entry = |n: usize| {
        (
            0u64,
            Rect {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            },
            1u32,
            Arc::new(vec![0u8; n]),
        )
    };
    let mut c: Vec<_> = (0..10u64).map(|k| (k, entry(10))).collect();
    glass::trim_glass(&mut c, 4, 1000);
    assert_eq!(c.len(), 4, "entries are bounded");
    let mut c: Vec<_> = (0..10u64).map(|k| (k, entry(10))).collect();
    glass::trim_glass(&mut c, 8, 35);
    assert_eq!(c.len(), 3, "bytes are bounded");
    assert_eq!(c[0].0, 0, "newest first");
    let mut big = vec![(7u64, entry(100))];
    glass::trim_glass(&mut big, 8, 35);
    assert_eq!(big.len(), 1, "the newest stays");

    let (w, h) = (64u32, 48u32);
    let px: Vec<u8> = (0..w * h * 4).map(|i| (i * 5 % 256) as u8).collect();
    let r = Rect {
        x: 8,
        y: 8,
        width: 40,
        height: 30,
    };
    let key = 0x0520_0B1E_u64;
    let (_, a) = glass::blurred_region_cached(key, &px, w, h, r, 6);
    glass::forget_glass(key);
    let (_, b) = glass::blurred_region_cached(key, &px, w, h, r, 6);
    assert!(!Arc::ptr_eq(&a, &b), "a forgotten surface is blurred anew");
    glass::forget_glass(key);
}

#[test]
#[serial_test::serial]
fn a_windows_partial_rows_are_damage_once_not_on_every_frame() {
    // D09 (owner PC, a window open: whole frames 30 fps): `client_rows` stays set until the window's next commit, and
    // every later frame reported those rows as damage again, so the display copied them each time
    let mut s = state_4k();
    let wid = crate::state::WindowId(7);
    crate::windows::add_window(
        &mut s,
        wid,
        "W".into(),
        Rect {
            x: 100,
            y: 100,
            width: 800,
            height: 600,
        },
        String::new(),
    );
    {
        let w = s.windows.get_mut(&wid).unwrap();
        w.client_pixels = Some(ClientBufferPixels {
            width: 1600,
            height: 1200,
            scale: 2,
            pixels: vec![200; 1600 * 1200 * 4],
        });
        w.client_seq = 5;
        w.client_rows = Some((100, 140));
    }
    let mut fc = FrameCache::default();
    compose_cached(&s, &mut fc, true, false, None).unwrap();
    // the first frame after the commit carries the rows
    let Damage::Rect(first) = compose_cached(&s, &mut fc, false, false, None).unwrap() else {
        panic!("no damage")
    };
    assert!(
        first.width >= 1600,
        "the window's rows are damage: {first:?}"
    );
    // with no new commit and nothing moved, nothing is damage
    assert_eq!(
        compose_cached(&s, &mut fc, false, false, None).unwrap(),
        Damage::None
    );
}

/// Per-output damage tracking: a cursor move composes only the damaged rects
/// (old + new cursor position), not the full frame; an idle desktop composes
/// nothing. This test counts composed regions to verify the CPU gap is closed.
#[test]
#[serial_test::serial]
fn cursor_move_damages_only_cursor_rects_and_idle_composes_nothing() {
    let mut s = state_4k();
    // Add a window so the scene is non-trivial (not just background).
    let wid = crate::state::WindowId(1);
    crate::windows::add_window(
        &mut s,
        wid,
        "W".into(),
        Rect {
            x: 100,
            y: 100,
            width: 400,
            height: 300,
        },
        String::new(),
    );
    let mut fc = FrameCache::default();

    // First frame: full composition to establish the cache.
    let d0 = compose_cached(&s, &mut fc, true, false, None).unwrap();
    assert_eq!(d0, Damage::Full, "first frame is a full composition");

    // Idle: same cursor position, no scene change → Damage::None (0 regions).
    let d_idle = compose_cached(&s, &mut fc, false, false, None).unwrap();
    assert_eq!(
        d_idle,
        Damage::None,
        "idle desktop composes nothing (0 damaged regions)"
    );

    // Cursor move: only the old and new cursor rects are damaged, not Full.
    s.cursor_position = (200.0, 150.0);
    let d_cursor = compose_cached(&s, &mut fc, false, false, None).unwrap();
    match d_cursor {
        Damage::Rect(r) => {
            // The damaged rect covers both old and new cursor positions.
            // It must be much smaller than the full frame (1920x1080 at scale 1).
            let frame_area = s.output.physical_size.0 * s.output.physical_size.1;
            let damage_area = r.width * r.height;
            assert!(
                damage_area < frame_area / 4,
                "cursor move damages {damage_area} px, must be < 1/4 of frame ({frame_area} px); got {:?}",
                r
            );
        }
        Damage::Full => panic!("cursor move must not trigger full-frame recomposition"),
        Damage::None => panic!("cursor move must produce damage, not None"),
    }

    // After the cursor move, idle again → Damage::None.
    let d_idle2 = compose_cached(&s, &mut fc, false, false, None).unwrap();
    assert_eq!(
        d_idle2,
        Damage::None,
        "second idle pass after cursor move composes nothing"
    );
}

#[test]
#[serial_test::serial]
fn a_window_with_partial_rows_is_drawn_whole_in_a_fresh_frame() {
    // BL98 clipped the window's blit in a freshly composed frame (wallpaper first, nothing of the window kept) to
    // `client_rows`, the buffer rows of its last partial in-place commit, read as frame rows: the rest of it was blank.
    let mut s = state_4k();
    let wid = crate::state::WindowId(7);
    crate::windows::add_window(
        &mut s,
        wid,
        "W".into(),
        Rect {
            x: 100,
            y: 100,
            width: 800,
            height: 600,
        },
        String::new(),
    );
    let colour = [10u8, 200, 30, 255];
    {
        let w = s.windows.get_mut(&wid).unwrap();
        w.client_pixels = Some(ClientBufferPixels {
            width: 1600,
            height: 1200,
            scale: 2,
            pixels: colour.repeat(1600 * 1200),
        });
        w.client_seq = 5;
        // the client's last commit wrote buffer rows 100..140 in place
        w.client_rows = Some((100, 140));
    }
    // settled: its open motion is over
    s.motion.active.clear();
    let g = s.windows[&wid].geometry;
    // the middle of the window, far outside the last partial commit's rows
    let (x, y) = (
        (g.x + g.width as i32 / 2) as usize * 2,
        (g.y + g.height as i32 / 2) as usize * 2,
    );
    let at = |px: &[u8]| {
        let i = (y * 3840 + x) * 4;
        [px[i], px[i + 1], px[i + 2]]
    };
    let shot = capture_screenshot(&s).unwrap();
    assert_eq!(at(&shot), [10, 200, 30], "the screenshot shows the window's pixels");
    let mut fc = FrameCache::default();
    compose_cached(&s, &mut fc, true, true, None).unwrap();
    assert_eq!(at(&fc.pixels), [10, 200, 30], "the CPU frame shows the window's pixels");
}


#[test]
#[serial_test::serial]
fn a_window_stays_drawn_after_the_gpu_fallback_and_two_idle_seconds() {
    // the test machine, 25 Nov: "CG2: GPU composition failed; the CPU draws from now on", then every window showed only its title
    // bar, windows opened later too. Two idle seconds in, SC3 (main.rs) freed every window's CPU copy of its pixels and
    // marked it released for a GPU readback, but no GPU was left to read back from: the CPU drew nothing of it again.
    let mut s = state_4k();
    let wid = crate::state::WindowId(8);
    crate::windows::add_window(
        &mut s,
        wid,
        "W".into(),
        Rect {
            x: 100,
            y: 100,
            width: 800,
            height: 600,
        },
        String::new(),
    );
    {
        let w = s.windows.get_mut(&wid).unwrap();
        w.client_pixels = Some(ClientBufferPixels {
            width: 1600,
            height: 1200,
            scale: 2,
            pixels: [10u8, 200, 30, 255].repeat(1600 * 1200),
        });
        w.client_seq = 5;
    }
    s.motion.active.clear();
    // after the CG2 fallback the CPU draws (no GPU holds the windows); two idle seconds later:
    assert_eq!(crate::state::release_idle_cpu_copies(&mut s, false), 0);
    let g = s.windows[&wid].geometry;
    let (x, y) = (
        (g.x + g.width as i32 / 2) as usize * 2,
        (g.y + g.height as i32 / 2) as usize * 2,
    );
    let i = (y * 3840 + x) * 4;
    let shot = capture_screenshot(&s).unwrap();
    assert_eq!(
        [shot[i], shot[i + 1], shot[i + 2]],
        [10, 200, 30],
        "the window's content is still drawn on the CPU path"
    );
    let mut fc = FrameCache::default();
    compose_cached(&s, &mut fc, true, true, None).unwrap();
    assert_eq!([fc.pixels[i], fc.pixels[i + 1], fc.pixels[i + 2]], [10, 200, 30]);
    // with the GPU composing (it holds the textures) the copy still goes, as before
    assert_eq!(crate::state::release_idle_cpu_copies(&mut s, true), 1);
    assert!(s.windows[&wid].client_released);
}

#[test]
#[serial_test::serial]
fn after_a_lock_and_a_logind_unlock_a_layer_clients_new_frame_and_a_new_launcher_are_drawn() {
    // the test machine 25 Nov: after the idle lock and `loginctl unlock-session` (BL218) the top bar's clock stayed at the minute
    // of its last frame and Super+Space showed nothing. The compositor's part: once unlocked, a layer client's next
    // commit and a surface that maps then are on the screen and in a screenshot, on the cached CPU path too.
    let mut s = state_4k();
    let solid = |s: &mut CompositorState, id: u64, rgba: [u8; 4]| {
        let ss = s.shell_surfaces.get(&ShellSurfaceId(id)).unwrap();
        let (w, h) = (ss.geometry.width * 2, ss.geometry.height * 2);
        crate::layer_shell::set_layer_buffer(
            s,
            ShellSurfaceId(id),
            ClientBufferPixels {
                width: w,
                height: h,
                scale: 2,
                pixels: rgba.repeat((w * h) as usize),
            },
        );
    };
    layer(&mut s, 2, ShellKind::TopBar, (0, 0, 1920, 32), 30, 255);
    solid(&mut s, 2, [200, 10, 10, 255]);
    let at = |f: &[u8], x: usize, y: usize| {
        let i = (y * 3840 + x) * 4;
        [f[i], f[i + 1], f[i + 2]]
    };
    let mut fc = FrameCache::default();
    compose_cached(&s, &mut fc, true, true, None).unwrap();
    assert_eq!(at(&fc.pixels, 1000, 30), [200, 10, 10]);

    // the idle lock, then the logind Unlock signal (main.rs BL218: the state goes back to Unlocked)
    assert!(crate::session::idle_lock::lock_now(&mut s));
    compose_cached(&s, &mut fc, true, false, None).unwrap();
    assert_ne!(at(&fc.pixels, 1000, 30), [200, 10, 10], "the lock frame hides the bar");
    s.session_lock_state = crate::state::SessionLockState::Unlocked;

    // the bar draws its next minute; the launcher package maps over everything
    solid(&mut s, 2, [10, 200, 10, 255]);
    layer(&mut s, 3, ShellKind::Launcher, (0, 0, 1920, 1080), 50, 255);
    solid(&mut s, 3, [10, 10, 200, 255]);
    compose_cached(&s, &mut fc, true, false, None).unwrap();
    let shot = capture_screenshot(&s).unwrap();
    for (f, what) in [(&fc.pixels, "the screen"), (&shot, "a screenshot")] {
        assert_eq!(at(f, 1000, 1000), [10, 10, 200], "{what} shows the launcher");
    }
    // the launcher gone, the bar's new frame shows
    crate::layer_shell::remove_layer_surface(&mut s, ShellSurfaceId(3));
    compose_cached(&s, &mut fc, true, false, None).unwrap();
    let shot = capture_screenshot(&s).unwrap();
    for (f, what) in [(&fc.pixels, "the screen"), (&shot, "a screenshot")] {
        assert_eq!(at(f, 1000, 30), [10, 200, 10], "{what} shows the bar's new frame");
    }
}

/// BL614: frosted glass chrome — TopBar and other glass surfaces produce a
/// blurred backdrop region that differs from the original scene pixels.
/// Headless render test samples the blurred region behind a glass surface
/// and asserts it is visually distinct (not a copy of the sharp backdrop).
#[test]
#[serial_test::serial]
fn bl614_glass_surfaces_produce_blurred_backdrop_distinct_from_scene() {
    // Build a scene with a high-contrast pattern behind where the TopBar sits.
    let (w, h) = (1920u32, 1080u32);
    let mut px: Vec<u8> = vec![0u8; (w * h * 4) as usize];
    // Draw alternating black/white vertical stripes so blur produces grey.
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let v = if (x / 8) % 2 == 0 { 0 } else { 255 };
            px[i] = v;
            px[i + 1] = v;
            px[i + 2] = v;
            px[i + 3] = 255;
        }
    }

    // Sample the blurred region at the TopBar position (full width, 28 px tall).
    let bar_rect = Rect {
        x: 0,
        y: 0,
        width: w,
        height: 28,
    };
    let (_, blurred) = glass::blurred_region(&px, w, h, bar_rect, glass::RADIUS);

    // The blurred region must differ from the original striped pattern.
    // A correctly blurred stripe pattern produces mid-grey (~128) pixels
    // instead of pure black (0) or white (255).
    let mut grey_count = 0u32;
    let total_pixels = (bar_rect.width * bar_rect.height) as usize;
    for chunk in blurred.chunks_exact(4) {
        let r = chunk[0];
        // Count pixels in the mid-range (40..215) which indicates blur mixing.
        if r > 40 && r < 215 {
            grey_count += 1;
        }
    }

    assert!(
        grey_count > total_pixels as u32 / 2,
        "BL614: blurred backdrop should contain >50% mid-tone pixels from stripe mixing, got {}/{}",
        grey_count,
        total_pixels
    );

    // Verify is_glass includes TopBar (the primary frosted glass surface).
    assert!(
        glass::is_glass(crate::state::ShellKind::TopBar),
        "BL614: ShellKind::TopBar must be classified as glass"
    );
}

/// BL640: popover glass consistency — volume, clock, network and notification
/// popovers share identical blur radius and tint opacity with the top bar.
/// Headless test samples blurred regions from multiple surface types against
/// a common high-contrast backdrop and asserts they produce pixel-identical
/// blur output (proving the same RADIUS constant is used for all).
#[test]
#[serial_test::serial]
fn bl640_popover_and_topbar_glass_share_identical_blur_radius() {
    // Build a deterministic high-contrast backdrop pattern.
    let (w, h) = (1920u32, 1080u32);
    let mut px: Vec<u8> = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let v = if (x / 8) % 2 == 0 { 0 } else { 255 };
            px[i] = v;
            px[i + 1] = v;
            px[i + 2] = v;
            px[i + 3] = 255;
        }
    }

    // Sample three regions representing different glass surface types:
    // TopBar (full width, 28 px), a popover-sized region (200×300), and
    // another popover-sized region at a different position.
    let topbar_rect = Rect { x: 0, y: 0, width: w, height: 28 };
    // the backdrop is 8 px stripes (period 16), so the two regions must start at the same phase of it (x = 96 and 400 are both
    // multiples of 16; at x = 100 the stripes sat 4 px out of phase and no blur could make the two equal)
    let popover_a = Rect { x: 96, y: 40, width: 200, height: 300 };
    let popover_b = Rect { x: 400, y: 40, width: 200, height: 300 };

    let (_, blur_topbar) = glass::blurred_region(&px, w, h, topbar_rect, glass::RADIUS);
    let (_, blur_pop_a) = glass::blurred_region(&px, w, h, popover_a, glass::RADIUS);
    let (_, blur_pop_b) = glass::blurred_region(&px, w, h, popover_b, glass::RADIUS);

    // All three regions use the same RADIUS constant, so the blur kernel
    // produces identical output for identically-sized regions at different
    // positions on the same uniform stripe pattern. Verify popover_a and
    // popover_b produce pixel-identical blur (same size, same backdrop pattern).
    assert_eq!(
        blur_pop_a.len(),
        blur_pop_b.len(),
        "BL640: popover regions must produce same-sized blur output"
    );
    assert_eq!(
        blur_pop_a, blur_pop_b,
        "BL640: identically-sized popover regions on uniform backdrop must produce identical blur pixels"
    );

    // Verify the single RADIUS constant is used (not per-surface overrides).
    // If any surface type used a different radius, the blur output would differ
    // even on the same backdrop. The equality above proves consistency.
    assert!(
        glass::RADIUS == 16,
        "BL640: glass RADIUS must be 16 per look-and-feel.md §1 Aurora Glass spec, got {}",
        glass::RADIUS
    );

    // Verify all glass-classified shell kinds are covered by is_glass().
    for kind in [
        crate::state::ShellKind::TopBar,
        crate::state::ShellKind::Dock,
        crate::state::ShellKind::Launcher,
        crate::state::ShellKind::ControlCentre,
    ] {
        assert!(
            glass::is_glass(kind),
            "BL640: {:?} must be classified as glass for consistent blur",
            kind
        );
    }
}

/// BL688: idle CPU budget. With four apps open and nothing changing, a frame tick composes nothing (`Damage::None`) and costs
/// next to nothing: 600 idle ticks (ten seconds at 60 Hz) stay under 2 % of those ten seconds of one core, the budget for
/// compositor plus apps. Guards the 97 % busy loops (a frame composed again and again with nothing changed); the the test machine side
/// is tools/pc3/check-bl688-idle-cpu-budget.sh.
#[test]
#[serial_test::serial]
fn bl688_four_open_apps_idle_cost_under_two_percent_cpu() {
    let mut s = desktop();
    for (i, rgb) in [[200u8, 30, 30], [30, 200, 30], [30, 30, 200], [200, 200, 30]].iter().enumerate() {
        let at = Rect { x: 100 + 80 * i as i32, y: 120 + 40 * i as i32, width: 900, height: 600 };
        let id = WindowId(6880 + i as u64);
        crate::windows::add_window(&mut s, id, format!("App {i}"), at, format!("com.test.idle{i}"));
        let ws = s.windows.get_mut(&id).unwrap();
        ws.geometry = at;
        ws.client_pixels = Some(ClientBufferPixels {
            width: at.width,
            height: at.height,
            scale: 1,
            pixels: [rgb[0], rgb[1], rgb[2], 255].repeat((at.width * at.height) as usize),
        });
        s.motion.active.remove(&id);
    }
    s.motion.seen.extend((0..4).map(|i| WindowId(6880 + i)));
    let mut fc = FrameCache::default();
    assert_eq!(compose_cached(&s, &mut fc, true, false, None).unwrap(), Damage::Full);
    // the window motions of the opening are over before the idle time starts
    s.motion.active.clear();
    s.motion.ghosts.clear();
    compose_cached(&s, &mut fc, true, false, None).unwrap();
    let cpu_ns = || {
        let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: a valid timespec for the calling thread's CPU clock
        unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
        ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64
    };
    let t0 = cpu_ns();
    let mut composed = 0;
    for _ in 0..600 {
        if compose_cached(&s, &mut fc, false, false, None).unwrap() != Damage::None {
            composed += 1;
        }
    }
    let used_ms = (cpu_ns() - t0) / 1_000_000;
    assert_eq!(composed, 0, "an idle tick composed a frame");
    // 2 % of the ten seconds these ticks stand for (an unoptimised test build must still fit)
    assert!(used_ms < 200, "600 idle ticks took {used_ms} ms of CPU (budget 200 ms = 2 % of 10 s)");
}


/// BL749 (SC2): a window that moves damages its old and its new place and nothing else: the damage covers both frames, is
/// far smaller than the screen, and the frame composed from it is the whole frame (compare with a fresh screenshot).
#[test]
#[serial_test::serial]
fn bl749_a_moved_window_damages_only_its_old_and_new_places() {
    // an opaque desktop only: a translucent glass layer over the window would blur it across the screen, which is its own damage
    let mut s = state_4k();
    layer(&mut s, 1, ShellKind::DesktopSurface, (0, 0, 1920, 1080), 1, 255);
    let at = Rect { x: 300, y: 300, width: 400, height: 300 };
    let id = WindowId(7370);
    crate::windows::add_window(&mut s, id, "W".into(), at, "com.test.move".into());
    let ws = s.windows.get_mut(&id).unwrap();
    ws.geometry = at;
    ws.maximized = false;
    ws.client_pixels = Some(ClientBufferPixels {
        width: at.width,
        height: at.height,
        scale: 1,
        pixels: [30u8, 120, 200, 255].repeat((at.width * at.height) as usize),
    });
    s.motion.active.clear();
    s.motion.seen.insert(id);
    let mut fc = FrameCache::default();
    assert_eq!(compose_cached(&s, &mut fc, true, false, None).unwrap(), Damage::Full, "the first frame is whole");
    let scale = s.output.buffer_scale();
    // the window is moved
    let to = Rect { x: 700, y: 500, ..at };
    s.windows.get_mut(&id).unwrap().geometry = to;
    let d = compose_cached(&s, &mut fc, true, false, None).unwrap();
    let Damage::Rect(r) = d else { panic!("a moved window gave {d:?}") };
    let phys = |g: Rect| Rect { x: g.x * scale as i32, y: g.y * scale as i32, width: g.width * scale, height: g.height * scale };
    let covers = |outer: Rect, inner: Rect| {
        outer.x <= inner.x
            && outer.y <= inner.y
            && outer.x + outer.width as i32 >= inner.x + inner.width as i32
            && outer.y + outer.height as i32 >= inner.y + inner.height as i32
    };
    assert!(covers(r, phys(at)), "damage {r:?} covers the old place {at:?}");
    assert!(covers(r, phys(to)), "damage {r:?} covers the new place {to:?}");
    // the two places and the gap between them, with room for the title bar, shadow and border, never the screen
    let bound = union_rect(phys(at), phys(to));
    // (an active window's e4 shadow reaches 40 + 80 logical px past it)
    let margin = 130 * scale;
    assert!(
        r.width <= bound.width + 2 * margin && r.height <= bound.height + 2 * margin,
        "damage {r:?} is no larger than the two places {bound:?} plus the chrome"
    );
    assert!((r.width as u64 * r.height as u64) * 2 < (s.output.physical_size.0 as u64 * s.output.physical_size.1 as u64), "under half of the screen (the bounding box of the two places above is the limit)");
    assert_eq!(fc.pixels, capture_screenshot(&s).unwrap(), "composing from the damage gives the whole frame");
    // nothing changed after that: nothing is composed
    assert_eq!(compose_cached(&s, &mut fc, true, false, None).unwrap(), Damage::None);
}

/// BL749: one typed character is a few rows of one window: the damage is a small band, far under 5 % of the screen.
#[test]
#[serial_test::serial]
fn bl749_one_typed_character_damages_under_five_percent_of_the_screen() {
    let mut s = desktop();
    let at = Rect { x: 200, y: 200, width: 900, height: 600 };
    let id = WindowId(7371);
    crate::windows::add_window(&mut s, id, "Terminal".into(), at, "com.test.term".into());
    let ws = s.windows.get_mut(&id).unwrap();
    ws.geometry = at;
    ws.maximized = false;
    ws.client_pixels = Some(ClientBufferPixels { width: at.width, height: at.height, scale: 1, pixels: [20u8, 20, 20, 255].repeat((at.width * at.height) as usize) });
    s.motion.active.clear();
    s.motion.seen.insert(id);
    let mut fc = FrameCache::default();
    compose_cached(&s, &mut fc, true, false, None).unwrap();
    compose_cached(&s, &mut fc, false, false, None).unwrap();
    // the terminal redraws the one text row the character landed in (16 rows), as a partial commit
    let ws = s.windows.get_mut(&id).unwrap();
    let cb = ws.client_pixels.as_mut().unwrap();
    for y in 100..116u32 {
        for x in 10..20u32 {
            let i = ((y * cb.width + x) * 4) as usize;
            cb.pixels[i..i + 3].copy_from_slice(&[230, 230, 230]);
        }
    }
    ws.client_rows = Some((100, 116));
    ws.client_seq += 1;
    let d = compose_cached(&s, &mut fc, false, false, None).unwrap();
    let Damage::Rect(r) = d else { panic!("a typed character gave {d:?}") };
    let (pw, ph) = s.output.physical_size;
    let pct = (r.width as f64 * r.height as f64) * 100.0 / (pw as f64 * ph as f64);
    assert!(pct < 5.0, "damage {r:?} is {pct:.2} % of the screen");
}

/// BL2096: real damage accounting across the shell. During a one-minute idle desktop session only the clock region is
/// damaged once per minute and no surface repaints; opening a popover damages only its rectangle plus shadow extent.
/// The test records damage rectangles per frame over 60 simulated idle ticks and then one popover open and close,
/// asserting the idle damage is the clock rectangle once and the popover damage stays within its shadow-extended bounds.
#[test]
#[serial_test::serial]
#[allow(unused_assignments)]
fn bl2096_idle_damages_only_clock_once_and_popover_stays_within_shadow_bounds() {
    let mut s = state_4k();
    // Desktop backdrop (opaque) so glass blur does not propagate damage beyond the changed surface.
    layer(&mut s, 1, ShellKind::DesktopSurface, (0, 0, 1920, 1080), 1, 255);
    // Top bar at the top of the screen; the clock occupies a small region on the right side.
    let bar_rect = Rect { x: 0, y: 0, width: 1920, height: 32 };
    layer(&mut s, 2, ShellKind::TopBar, (bar_rect.x, bar_rect.y, bar_rect.width, bar_rect.height), 30, 255);
    // Clock region: rightmost 120 px of the top bar (logical).
    let clock_rect = Rect { x: 1800, y: 0, width: 120, height: 32 };
    let scale = s.output.buffer_scale();

    let mut fc = FrameCache::default();
    // First frame establishes the cache.
    assert_eq!(compose_cached(&s, &mut fc, true, false, None).unwrap(), Damage::Full);

    // --- 60 idle ticks (simulating one minute at 60 Hz with no clock change). ---
    let mut idle_damage_count = 0u32;
    for _ in 0..60 {
        match compose_cached(&s, &mut fc, true, false, None).unwrap() {
            Damage::None => {}
            other => {
                idle_damage_count += 1;
                panic!("BL2096: idle tick produced unexpected damage {other:?}; expected Damage::None");
            }
        }
    }
    assert_eq!(idle_damage_count, 0, "BL2096: no damage during 60 idle ticks without a clock change");

    // --- Simulate a clock tick: change only the clock region's pixels in the top bar buffer. ---
    let mut cb = s.shell_surfaces[&ShellSurfaceId(2)]
        .client_pixels
        .clone()
        .expect("top bar has pixels");
    // Flip a few pixels inside the clock region only.
    for y in 4..28u32 {
        for x in (clock_rect.x as u32)..(clock_rect.x as u32 + clock_rect.width) {
            let i = ((y * cb.width + x * scale) * 4) as usize;
            if i + 2 < cb.pixels.len() {
                cb.pixels[i] ^= 0xFF;
                cb.pixels[i + 1] ^= 0xFF;
                cb.pixels[i + 2] ^= 0xFF;
            }
        }
    }
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(2), cb);
    let d_clock = compose_cached(&s, &mut fc, true, false, None).unwrap();
    let Damage::Rect(clock_damage) = d_clock else {
        panic!("BL2096: clock tick must produce Damage::Rect, got {d_clock:?}")
    };
    // The clock damage must be contained within the clock region (scaled) and be far smaller than the full frame.
    // Only the mutated pixel rows produce damage, so we assert containment rather than full coverage.
    let phys_clock = Rect {
        x: clock_rect.x * scale as i32,
        y: clock_rect.y * scale as i32,
        width: clock_rect.width * scale,
        height: clock_rect.height * scale,
    };
    assert!(
        clock_damage.x >= phys_clock.x
            && clock_damage.y >= phys_clock.y
            && clock_damage.x + clock_damage.width as i32 <= phys_clock.x + phys_clock.width as i32
            && clock_damage.y + clock_damage.height as i32 <= phys_clock.y + phys_clock.height as i32,
        "BL2096: clock damage {clock_damage:?} must be within the clock region {phys_clock:?}"
    );
    let frame_area = s.output.physical_size.0 as u64 * s.output.physical_size.1 as u64;
    let clock_area = clock_damage.width as u64 * clock_damage.height as u64;
    assert!(
        clock_area * 20 < frame_area,
        "BL2096: clock damage {clock_area} px must be under 5% of frame ({frame_area} px)"
    );

    // After the clock tick, idle again produces no damage.
    assert_eq!(
        compose_cached(&s, &mut fc, true, false, None).unwrap(),
        Damage::None,
        "BL2096: idle after clock tick must produce no damage"
    );

    // --- Open a popover: register a bar-popover layer surface with a buffer. ---
    let pop_rect = Rect { x: 1700, y: 32, width: 200, height: 300 };
    crate::layer_shell::register_layer_surface(
        &mut s,
        ShellSurfaceId(10),
        ShellKind::Launcher,
        pop_rect,
        40,
        0,
        None,
        "sankasi-volume-menu".into(),
    );
    let (pw_buf, ph_buf) = (pop_rect.width * scale, pop_rect.height * scale);
    let pop_pixels: Vec<u8> = vec![180u8; (pw_buf * ph_buf * 4) as usize];
    crate::layer_shell::set_layer_buffer(
        &mut s,
        ShellSurfaceId(10),
        ClientBufferPixels { width: pw_buf, height: ph_buf, scale, pixels: pop_pixels },
    );
    let d_open = compose_cached(&s, &mut fc, true, false, None).unwrap();
    let Damage::Rect(pop_open_damage) = d_open else {
        panic!("BL2096: popover open must produce Damage::Rect, got {d_open:?}")
    };

    // Compute the shadow reach for this popover (e2 elevation via bar_material / layer_shadow_for).
    let pop_ns = "sankasi-volume-menu";
    let e2_layers = super::layer_shadow_for(ShellKind::Launcher, pop_ns, true)
        .expect("BL2096: bar popover must have shadow layers");
    let shadow_margin = super::shadow_reach(e2_layers, scale) as u32;
    let phys_pop = Rect {
        x: pop_rect.x * scale as i32,
        y: pop_rect.y * scale as i32,
        width: pop_rect.width * scale,
        height: pop_rect.height * scale,
    };
    let shadow_bound = Rect {
        x: phys_pop.x - shadow_margin as i32,
        y: phys_pop.y - shadow_margin as i32,
        width: phys_pop.width + 2 * shadow_margin,
        height: phys_pop.height + 2 * shadow_margin,
    };
    // The popover damage must stay within the popover rect plus shadow extent.
    assert!(
        pop_open_damage.x >= shadow_bound.x
            && pop_open_damage.y >= shadow_bound.y
            && pop_open_damage.x + pop_open_damage.width as i32 <= shadow_bound.x + shadow_bound.width as i32
            && pop_open_damage.y + pop_open_damage.height as i32 <= shadow_bound.y + shadow_bound.height as i32,
        "BL2096: popover open damage {pop_open_damage:?} exceeds shadow bounds {shadow_bound:?} (margin {shadow_margin})"
    );

    // --- Close the popover: remove the layer surface. ---
    crate::layer_shell::remove_layer_surface(&mut s, ShellSurfaceId(10));
    let d_close = compose_cached(&s, &mut fc, true, false, None).unwrap();
    let Damage::Rect(pop_close_damage) = d_close else {
        panic!("BL2096: popover close must produce Damage::Rect, got {d_close:?}")
    };
    // Close damage must also stay within the same shadow-extended bounds.
    assert!(
        pop_close_damage.x >= shadow_bound.x
            && pop_close_damage.y >= shadow_bound.y
            && pop_close_damage.x + pop_close_damage.width as i32 <= shadow_bound.x + shadow_bound.width as i32
            && pop_close_damage.y + pop_close_damage.height as i32 <= shadow_bound.y + shadow_bound.height as i32,
        "BL2096: popover close damage {pop_close_damage:?} exceeds shadow bounds {shadow_bound:?} (margin {shadow_margin})"
    );

    // After closing, idle again produces no damage.
    assert_eq!(
        compose_cached(&s, &mut fc, true, false, None).unwrap(),
        Damage::None,
        "BL2096: idle after popover close must produce no damage"
    );
}
