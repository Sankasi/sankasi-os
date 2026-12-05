use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, ShellSurfaceId};
#[test]
fn bl1227_retained_overlay_matches_full_material_without_softening_foreground() {
    for dark in [true, false] {
        let mut state = CompositorState::new(OutputConfig {
            physical_size: (800, 600),
            scale: 1.0,
            ..Default::default()
        });
        state.windows_dark = dark;
        state.shell_surfaces.clear();
        for (id, kind, rect, layer, ns, rgba) in [
            (
                1,
                ShellKind::DesktopSurface,
                Rect {
                    x: 0,
                    y: 0,
                    width: 800,
                    height: 600,
                },
                0,
                "desktop",
                [190, 220, 240, 255],
            ),
            (
                2,
                ShellKind::TopBar,
                Rect {
                    x: 0,
                    y: 0,
                    width: 800,
                    height: 28,
                },
                20,
                "sankasi-top-bar",
                [0, 0, 0, 0],
            ),
            (
                3,
                ShellKind::Launcher,
                Rect {
                    x: 80,
                    y: 100,
                    width: 640,
                    height: 300,
                },
                30,
                "sankasi-launcher",
                [18, 21, 25, 184],
            ),
        ] {
            crate::layer_shell::register_layer_surface(
                &mut state,
                ShellSurfaceId(id),
                kind,
                rect,
                layer,
                0,
                None,
                ns.into(),
            );
            let mut pixels = rgba.repeat((rect.width * rect.height) as usize);
            if id == 3 {
                for y in 20..40 {
                    for x in 100..104 {
                        let i = ((y * rect.width + x) * 4) as usize;
                        pixels[i..i + 4].copy_from_slice(&[245, 245, 245, 255]);
                    }
                }
            }
            crate::layer_shell::set_layer_buffer(
                &mut state,
                ShellSurfaceId(id),
                ClientBufferPixels {
                    width: rect.width,
                    height: rect.height,
                    scale: 1,
                    pixels,
                },
            );
        }
        assert_eq!(
            crate::gpu::overlay(&state),
            Some(ShellSurfaceId(3)),
            "exercise the retained overlay path"
        );
        let full = capture_screenshot(&state).unwrap();
        let retained =
            compose_with_overlay_kept(&state, &mut FrameCache::default(), 1, (800, 600), None)
                .unwrap();
        for (x, y) in [(300, 200), (500, 250), (182, 125)] {
            let i = (y * 800 + x) * 4;
            for c in 0..3 {
                assert!(full[i+c].abs_diff(retained[i+c])<=1,"BL1227: retained material differs from full composition dark={dark}, x={x} y={y}: {:?} {:?}",&full[i..i+3],&retained[i..i+3]);
            }
        }
    }
}
