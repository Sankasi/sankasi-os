//! Workspace visibility must be shared by CPU painting, GPU painting and culling.
use super::*;
use crate::{
    output_workspaces,
    state::{OutputId, OutputInfo, Rect, WindowId},
    windows,
};

#[test]
#[serial_test::serial(gpu)]
fn bl572_hidden_workspace_does_not_paint_or_occlude_on_its_bound_output() {
    for scale in [1u32, 2] {
        let mut s = CompositorState::new(OutputConfig {
            physical_size: (640, 480),
            scale: 1.0,
            ..Default::default()
        });
        s.outputs.push(OutputInfo {
            id: OutputId(9),
            position: (640, 100),
            active: true,
            primary: false,
            config: OutputConfig {
                physical_size: (640 * scale, 480 * scale),
                scale: scale as f64,
                ..Default::default()
            },
        });
        s.display_modes.reduced_motion = true;
        s.cursor_position = (5.0, 5.0);
        s.pane.set_workspace_output(1, Some(9));
        s.pane.set_workspace_output(3, Some(9));
        for (id, workspace, color) in [(1, 3, [20, 180, 60, 255]), (2, 1, [20, 60, 220, 255])] {
            let id = WindowId(id);
            let rect = Rect {
                x: 720,
                y: 180,
                width: 160,
                height: 120,
            };
            windows::add_window(
                &mut s,
                id,
                format!("BL572 GPU {}", id.0),
                rect,
                "bl572-gpu".into(),
            );
            let w = s.windows.get_mut(&id).unwrap();
            w.geometry = rect;
            w.chrome = false;
            w.ssd_radius = 0;
            w.focus_t = None;
            w.map_anim_start = None;
            w.client_seq = crate::state::next_commit();
            w.client_pixels = Some(ClientBufferPixels {
                width: 160 * scale,
                height: 120 * scale,
                scale,
                pixels: color.repeat((160 * 120 * scale * scale) as usize),
            });
            s.window_output.insert(id, 1);
            windows::set_window_workspace(&mut s, id, Some(workspace));
        }
        s.motion.active.clear();
        s.retained.entering.clear();
        assert!(output_workspaces::switch(&mut s, 1, 3));
        // An old/in-flight focus record may still put a hidden client at the
        // top of the global stack. It must not paint or occlude visible content.
        windows::set_focus(&mut s, Some(WindowId(2)));
        assert_eq!(windows::stacking_order(&s).last(), Some(&WindowId(2)));
        let mut g = gpu(640 * scale, 480 * scale).expect("BL572 requires actual headless Mesa/EGL");
        let sequences: Vec<_> = [WindowId(1), WindowId(2)]
            .map(|id| s.windows[&id].client_seq)
            .into();
        for (workspace, expected) in [(3, [20u8, 180, 60]), (1, [20, 60, 220]), (3, [20, 180, 60])]
        {
            assert!(output_workspaces::switch(&mut s, 1, workspace));
            if workspace == 3 {
                windows::set_focus(&mut s, Some(WindowId(2)));
            }
            let view = s.enter_output_view(1).unwrap();
            let expected_id = if workspace == 3 {
                WindowId(1)
            } else {
                WindowId(2)
            };
            assert_eq!(windows::window_at_point(&s, 120, 120), Some(expected_id));
            let (occluded, _) = crate::occlusion::compute_occluded_with_opaque(&s);
            assert!(
                !occluded.contains(&expected_id),
                "hidden opaque client must not cull the visible client"
            );
            g.frame(&s, true, 0).unwrap();
            let actual = g.read_offscreen().unwrap();
            let cpu = capture_screenshot(&s).unwrap();
            let i = ((120 * scale * 640 * scale + 120 * scale) * 4) as usize;
            for c in 0..3 {
                assert!(
                    actual[i + c].abs_diff(expected[c]) <= 2,
                    "scale={scale} workspace={workspace}: GPU {:?}, expected {expected:?}",
                    &actual[i..i + 3]
                );
                assert_eq!(
                    cpu[i + c],
                    expected[c],
                    "CPU must match the selected output's workspace"
                );
            }
            s.leave_output_view(view);
        }
        let view = s.enter_output_view(1).unwrap();
        crate::shell::overview::open(&mut s);
        let overview = s.overview.as_mut().unwrap();
        overview.query = "BL572 GPU".into();
        overview.opened = std::time::Instant::now() - std::time::Duration::from_secs(1);
        g.frame(&s, true, 0).unwrap();
        let frame = g.read_offscreen().unwrap();
        let layout = crate::shell::overview::layout_now(&s).unwrap();
        assert_eq!(
            layout.thumbs.len(),
            2,
            "overview search includes both workspaces"
        );
        for thumb in layout.thumbs {
            let x = (thumb.rect.x as u32 + thumb.rect.width / 2) * scale;
            let y = (thumb.rect.y as u32 + thumb.rect.height * 2 / 3) * scale;
            let i = ((y * 640 * scale + x) * 4) as usize;
            let expected = if thumb.id == WindowId(1) {
                [20u8, 180, 60]
            } else {
                [20, 60, 220]
            };
            for c in 0..3 {
                assert!(frame[i + c].abs_diff(expected[c]) <= 3,
                    "scale={scale}: overview must retain the hidden workspace's thumbnail {:?}, got {:?}", thumb.id, &frame[i..i + 3]);
            }
        }
        s.leave_output_view(view);
        assert_eq!(
            g.layered_frames, 4,
            "measured native GPU frames, with no CPU fallback"
        );
        assert_eq!(
            [WindowId(1), WindowId(2)]
                .map(|id| s.windows[&id].client_seq)
                .as_slice(),
            sequences,
            "workspace selection must refresh without a client repaint"
        );
    }
}
