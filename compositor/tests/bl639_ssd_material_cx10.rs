//! BL639: live client backdrops and theme changes reach the actual SSD pixels.
use sankasi_compositor::{
    shell::{ssd_paint, SsdLook},
    ssd,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
    theme::Theme,
    windows,
};
const SIZE: (u32, u32) = (640, 360);

fn scene(scale: u32, dark: bool) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: (SIZE.0 * scale, SIZE.1 * scale),
        scale: scale as f64,
        ..Default::default()
    });
    s.windows_dark = dark;
    // Exercise the current bar material explicitly, rather than the legacy
    // schema-1 opacity of an uninitialized platform-theme fixture.
    s.active_theme.colours.glass_opacity =
        sankasi_compositor::shell::glass::material_mode_num("bar", "tint_alpha", dark).unwrap()
            as f64;
    s.active_theme.id = if dark {
        "obsidian-black"
    } else {
        "sankasi-silver"
    }
    .into();
    for (id, rect) in [
        (
            WindowId(1),
            Rect {
                x: 0,
                y: 0,
                width: SIZE.0,
                height: SIZE.1,
            },
        ),
        (
            WindowId(2),
            Rect {
                x: 80,
                y: 130,
                width: 480,
                height: 160,
            },
        ),
    ] {
        windows::add_window(
            &mut s,
            id,
            "Glass fixture".into(),
            rect,
            "bl639.fixture".into(),
        );
        let ws = s.windows.get_mut(&id).unwrap();
        ws.geometry = rect;
        ws.chrome = id == WindowId(2);
        ws.ssd_radius = if ws.chrome { 8 } else { 0 };
        ws.client_pixels = Some(ClientBufferPixels {
            width: rect.width,
            height: rect.height,
            scale: 1,
            pixels: [67, 98, 185, 255].repeat((rect.width * rect.height) as usize),
        });
    }
    windows::set_focus(&mut s, Some(WindowId(2)));
    for ws in s.windows.values_mut() {
        ws.focus_t = None;
        ws.focus_from = None;
    }
    s.motion.active.clear();
    s.motion.ghosts.clear();
    s
}

fn backdrop(s: &mut CompositorState, color: impl Fn(u32, u32) -> u8) {
    let ws = s.windows.get_mut(&WindowId(1)).unwrap();
    let cb = ws.client_pixels.as_mut().unwrap();
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            let v = color(x, y);
            let at = ((y * SIZE.0 + x) * 4) as usize;
            cb.pixels[at..at + 4].copy_from_slice(&[v, v, v, 255]);
        }
    }
    ws.client_seq += 1;
}

fn frame(s: &CompositorState, scale: u32) -> Vec<u8> {
    let (w, h) = s.output.physical_size;
    let mut pixels = [5, 10, 15, 255].repeat((w * h) as usize);
    windows::motion::draw_windows(&mut pixels, w, h, s, scale, true);
    pixels
}

fn title_pixels(s: &CompositorState, frame: &[u8], scale: u32) -> Vec<[u8; 3]> {
    let tb = ssd::titlebar_rect(&s.windows[&WindowId(2)]);
    let mut pixels = Vec::new();
    // Stay clear of controls, icons, corners and the bottom divider.
    for y in tb.y + 10..tb.y + 18 {
        for x in tb.x + 150..tb.x + 350 {
            let at =
                (((y as u32 * scale) * s.output.physical_size.0 + x as u32 * scale) * 4) as usize;
            pixels.push(frame[at..at + 3].try_into().unwrap());
        }
    }
    pixels
}

#[test]
fn bl639_live_titlebar_blurs_client_detail_but_tracks_its_broad_colour_changes() {
    for scale in [1, 2] {
        for dark in [true, false] {
            let mut s = scene(scale, dark);
            backdrop(&mut s, |_, _| 0);
            let black = title_pixels(&s, &frame(&s, scale), scale);
            backdrop(&mut s, |_, _| 255);
            let white = title_pixels(&s, &frame(&s, scale), scale);
            let transmission = black
                .iter()
                .zip(&white)
                .map(|(a, b)| b[0].abs_diff(a[0]) as u64)
                .sum::<u64>() as f64
                / black.len() as f64;
            assert!(
                transmission >= 20.0,
                "scale={scale} dark={dark}: opaque/stale titlebar only transmits {transmission}"
            );
            backdrop(&mut s, |_, _| 128);
            let uniform = title_pixels(&s, &frame(&s, scale), scale);
            backdrop(
                &mut s,
                |x, y| if (x / 4 + y / 4) % 2 == 0 { 0 } else { 255 },
            );
            let detail = title_pixels(&s, &frame(&s, scale), scale);
            let error = uniform
                .iter()
                .zip(&detail)
                .flat_map(|(a, b)| {
                    a.iter()
                        .copied()
                        .zip(b.iter().copied())
                        .map(|(x, y)| x.abs_diff(y))
                })
                .max()
                .unwrap();
            if error > 3 {
                let at = uniform
                    .iter()
                    .zip(&detail)
                    .enumerate()
                    .max_by_key(|(_, (a, b))| (0..3).map(|c| a[c].abs_diff(b[c])).max())
                    .unwrap()
                    .0;
                eprintln!(
                    "worst sample {at}, uniform {:?}, checker {:?}, look alpha {} radius {}",
                    uniform[at],
                    detail[at],
                    SsdLook::for_state(&s).bar_alpha,
                    SsdLook::for_state(&s).blur_radius
                );
            }
            assert!(error <= 3, "scale={scale} dark={dark}: sharp client detail leaked through SSD, max error {error}");
        }
    }
}

#[test]
fn bl639_reduced_transparency_and_high_contrast_hide_the_actual_client_backdrop() {
    for scale in [1, 2] {
        for high_contrast in [false, true] {
            let mut s = scene(scale, true);
            s.display_modes.reduced_transparency = !high_contrast;
            s.display_modes.increased_contrast = high_contrast;
            backdrop(&mut s, |_, _| 0);
            let black = title_pixels(&s, &frame(&s, scale), scale);
            backdrop(&mut s, |_, _| 255);
            let white = title_pixels(&s, &frame(&s, scale), scale);
            assert!(
                black == white,
                "scale={scale} hc={high_contrast}: solid fallback exposed the client behind it"
            );
        }
    }
}

#[test]
fn bl639_switching_dark_themes_refreshes_cpu_and_gpu_border_tile_pixels() {
    for scale in [1, 2] {
        let look = |name: &str| {
            let mut theme = Theme::default();
            theme.id = name.into();
            SsdLook::for_windows(&theme, true)
        };
        let a = look("obsidian-black");
        let b = look("sankasi-v1");
        assert_ne!(
            a.border_active, b.border_active,
            "fixture themes must have different borders"
        );
        let first = ssd_paint::edge_tile_rgba(scale, 8, true, &a).unwrap();
        let second = ssd_paint::edge_tile_rgba(scale, 8, true, &b).unwrap();
        assert!(
            first.0 != second.0,
            "same-darkness theme switch reused the previous border tile"
        );
        assert!(
            second
                .0
                .chunks_exact(4)
                .any(|p| p[..3] == b.border_active && p[3] == 255),
            "new theme's border colour must actually be drawn"
        );
        assert_eq!(
            first,
            ssd_paint::edge_tile_rgba(scale, 8, true, &a).unwrap()
        );
    }
}

#[test]
fn bl639_border_ring_material_changes_invalidate_the_existing_tile_cache() {
    let a = SsdLook::for_windows(&Theme::default(), true);
    let mut b = a;
    b.ring_active = ([22, 99, 177], 0.65);
    let first = ssd_paint::edge_tile_rgba(1, 11, true, &a).unwrap();
    let second = ssd_paint::edge_tile_rgba(1, 11, true, &b).unwrap();
    assert!(
        first.0 != second.0,
        "ring RGB/alpha changed without refreshing edge pixels"
    );
    let mut c = b;
    c.ring_active.1 = 0.2;
    assert!(
        second.0 != ssd_paint::edge_tile_rgba(1, 11, true, &c).unwrap().0,
        "ring alpha alone must refresh the tile"
    );
}

#[test]
fn bl639_ssd_tint_matches_the_top_bar_titlebar_role_in_every_token_theme() {
    let tokens: serde_json::Value =
        serde_json::from_str(include_str!("../../design/tokens.json")).unwrap();
    let mut s = scene(1, true);
    backdrop(&mut s, |_, _| 0);
    s.windows.get_mut(&WindowId(2)).unwrap().maximized = true;
    for name in tokens["theme"].as_object().unwrap().keys() {
        s.active_theme.id = name.clone();
        let theme = sankasi_ui::theme::Theme::named_in("crystal", name);
        // The windows follow the theme's look: the title bar's tint opacity is the bar row's dark or light value (0.72 or 0.78), as the
        // native bar's is. (The fixture held windows_dark = true for every theme, so the light themes got the dark opacity against the
        // native bar's light one and differed by 15 levels: the code on both sides was right, the fixture mixed the two looks.)
        s.windows_dark = theme.dark;
        s.active_theme.colours.glass_opacity =
            sankasi_compositor::shell::glass::material_mode_num("bar", "tint_alpha", theme.dark).unwrap() as f64;
        // Same titlebar role and fallback order as the native bar's tint.
        let expected = theme
            .x
            .get("titlebar")
            .or_else(|| theme.x.get("title_bar"))
            .copied()
            .unwrap_or(theme.panel);
        let look = SsdLook::for_state(&s);
        for color in [
            look.bar_top,
            look.bar_bottom,
            look.bar_inactive_top,
            look.bar_inactive_bottom,
        ] {
            assert_eq!(
                color, expected,
                "{name}: SSD tint must follow the bar's titlebar role"
            );
        }
        // Independently compose the same sharp chrome through a native shell
        // TopBar surface. Main's neutral frost includes lift/adaptation, so a
        // raw tint-over-black equation is not a valid reference any more.
        let bar = ssd::titlebar_rect(&s.windows[&WindowId(2)]);
        let mut image = vec![0; (bar.width * bar.height * 4) as usize];
        ssd_paint::draw_ssd_unfrosted_at(
            &mut image,
            bar.width,
            bar.height,
            &s.windows[&WindowId(2)],
            1,
            (bar.x, bar.y),
            &look,
        );
        let background = s.windows[&WindowId(1)].client_pixels.clone().unwrap();
        let mut reference = scene(1, true);
        reference.active_theme.id = name.clone();
        reference.windows_dark = s.windows_dark;
        reference.active_theme.colours.glass_opacity = s.active_theme.colours.glass_opacity;
        reference.windows.clear();
        for (id, kind, rect, pixels) in [
            (
                991,
                sankasi_compositor::state::ShellKind::DesktopSurface,
                Rect {
                    x: 0,
                    y: 0,
                    width: SIZE.0,
                    height: SIZE.1,
                },
                background,
            ),
            (
                992,
                sankasi_compositor::state::ShellKind::TopBar,
                bar,
                ClientBufferPixels {
                    width: bar.width,
                    height: bar.height,
                    scale: 1,
                    pixels: image,
                },
            ),
        ] {
            sankasi_compositor::layer_shell::register_layer_surface(
                &mut reference,
                sankasi_compositor::state::ShellSurfaceId(id),
                kind,
                rect,
                if id == 991 { 0 } else { 100 },
                0,
                None,
                String::new(),
            );
            sankasi_compositor::layer_shell::set_layer_buffer(
                &mut reference,
                sankasi_compositor::state::ShellSurfaceId(id),
                pixels,
            );
        }
        let actual = title_pixels(&s, &frame(&s, 1), 1);
        let native = title_pixels(
            &s,
            &sankasi_compositor::shell::capture_screenshot(&reference).unwrap(),
            1,
        );
        assert!(
            actual
                .iter()
                .zip(&native)
                .all(|(a, b)| (0..3).all(|c| a[c].abs_diff(b[c]) <= 2)),
            "{name}: actual SSD tint/frost must match the independently composed native bar"
        );
    }
}
