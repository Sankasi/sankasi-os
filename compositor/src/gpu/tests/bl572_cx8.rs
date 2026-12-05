//! Hidden desktops must neither draw nor occlude the selected monitor desktop.
use super::*;
use crate::{
    output_workspaces,
    state::{OutputId, OutputInfo, WindowId},
    windows,
};
fn background(state: &mut CompositorState, shade: u8) {
    let surface = state.shell_surfaces.get_mut(&ShellSurfaceId(1)).unwrap();
    surface.buffer_seq += 1;
    for pixel in surface
        .client_pixels
        .as_mut()
        .unwrap()
        .pixels
        .chunks_exact_mut(4)
    {
        pixel.copy_from_slice(&[shade, shade, shade, 255]);
    }
}
#[test]
#[serial_test::serial(gpu)]
fn bl572_hidden_bound_window_cannot_draw_or_occlude_visible_monitor_pixels() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback); bl572_hidden_bound_window_cannot_draw_or_occlude_visible_monitor_pixels_with_the_acrylic is the shipped default
    crate::window_acrylic::set_enabled_for_test(false);
    bl572_hidden_bound_window_cannot_draw_or_occlude_visible_monitor_pixels_body();
}

/// BL4415 / BL4429: the same with the window acrylic on (the shipped default): the GPU and the CPU frame agree.
#[test]
#[serial_test::serial(gpu)]
fn bl572_hidden_bound_window_cannot_draw_or_occlude_visible_monitor_pixels_with_the_acrylic() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl572_hidden_bound_window_cannot_draw_or_occlude_visible_monitor_pixels_body();
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl572_hidden_bound_window_cannot_draw_or_occlude_visible_monitor_pixels_body() {
    for scale in [1, 2] {
        let (w, h) = (640 * scale, 480 * scale);
        let config = OutputConfig {
            physical_size: (w, h),
            scale: scale as f64,
            ..Default::default()
        };
        let mut state = CompositorState::new(config.clone());
        state.outputs.push(OutputInfo {
            id: OutputId(9),
            config,
            position: (640, 0),
            active: true,
            primary: false,
        });
        layer(
            &mut state,
            1,
            ShellKind::DesktopSurface,
            (0, 0, 640, 480),
            1,
            255,
            0,
        );
        state
            .shell_surfaces
            .get_mut(&ShellSurfaceId(1))
            .unwrap()
            .output_id = Some(crate::output::OutputId("sankasi-output-1".into()));
        background(&mut state, 200);
        state.display_modes.reduced_motion = true;
        state.cursor_position = (-100.0, -100.0);
        for (workspace, output) in [(0, state.outputs[0].id.0), (1, 9), (2, 9)] {
            state.pane.set_workspace_output(workspace, Some(output));
        }
        assert!(output_workspaces::switch(&mut state, 0, 0));
        assert!(output_workspaces::switch(&mut state, 1, 1));
        add_window(&mut state, 71, (800, 120), (240, 180), true);
        state.window_output.insert(WindowId(71), 1);
        windows::set_window_workspace(&mut state, WindowId(71), Some(1));
        windows::set_focus(&mut state, Some(WindowId(71)));
        for ws in state.windows.values_mut() {
            ws.focus_t = None;
        }
        let mut gpu = gpu(w, h).expect("BL572 requires headless native EGL decoration");
        let view = state.enter_output_view(1).unwrap();
        let before_cpu = capture_screenshot(&state).unwrap();
        gpu.force_whole();
        gpu.frame(&state, true, 0).unwrap();
        assert!(gpu.gpu_deco && gpu.scene.has_gpu_decoration());
        let before_gpu = gpu.read_offscreen().unwrap();
        state.leave_output_view(view);
        // This opaque hidden frame completely covers the visible client. It
        // would incorrectly cull that client if occlusion ignored membership.
        add_window(&mut state, 72, (760, 80), (340, 280), false);
        state.window_output.insert(WindowId(72), 1);
        windows::set_window_workspace(&mut state, WindowId(72), Some(2));
        assert!(!windows::is_window_visible(&state, WindowId(72)));
        state.display_modes.reduced_motion = false;
        windows::motion::start(&mut state, WindowId(72), windows::motion::Kind::Open);
        assert!(
            state.motion.active.contains_key(&WindowId(72)),
            "exercise a real hidden open animation"
        );
        assert!(!crate::occlusion::compute_occluded(&state).contains(&WindowId(71)));
        assert_eq!(
            windows::window_at_point(&state, 820, 150),
            Some(WindowId(71))
        );
        assert_eq!(
            windows::window_at_point(&state, 770, 100),
            None,
            "hidden-only client pixels must not receive input"
        );
        assert_eq!(
            windows::resize_grab_at(&state, 758, 200),
            None,
            "a hidden frame must not capture resize input"
        );
        let view = state.enter_output_view(1).unwrap();
        let after_cpu = capture_screenshot(&state).unwrap();
        gpu.force_whole();
        gpu.frame(&state, true, 0).unwrap();
        let after_gpu = gpu.read_offscreen().unwrap();
        assert!(
            before_cpu == after_cpu,
            "scale={scale}: hidden client changed CPU pixels"
        );
        assert!(
            before_gpu == after_gpu,
            "scale={scale}: hidden client changed native GPU pixels"
        );
        let (max, bad) = frame_diff(&after_gpu, &after_cpu, 4);
        assert!(
            max <= 4 && bad == 0,
            "scale={scale}: CPU/GPU max={max} bad={bad}"
        );
        // Changing the backdrop must repaint the hidden window's entire old
        // coverage. A stale opaque hole can otherwise retain the previous frame.
        background(&mut state, 100);
        let changed_cpu = capture_screenshot(&state).unwrap();
        gpu.force_whole();
        gpu.frame(&state, true, 0).unwrap();
        let changed_gpu = gpu.read_offscreen().unwrap();
        assert!(changed_cpu != after_cpu && changed_gpu != after_gpu);
        let (max, bad) = frame_diff(&changed_gpu, &changed_cpu, 4);
        assert!(
            max <= 4 && bad == 0,
            "background scale={scale}: CPU/GPU max={max} bad={bad}"
        );
        state.leave_output_view(view);
        state.display_modes.reduced_motion = true;
        windows::activate(&mut state, WindowId(72));
        assert_eq!(output_workspaces::active(&state, 0), 0);
        assert_eq!(output_workspaces::active(&state, 1), 2);
        assert_eq!(
            windows::window_at_point(&state, 770, 100),
            Some(WindowId(72))
        );
        let view = state.enter_output_view(1).unwrap();
        let activated_cpu = capture_screenshot(&state).unwrap();
        gpu.force_whole();
        gpu.frame(&state, true, 0).unwrap();
        let activated_gpu = gpu.read_offscreen().unwrap();
        assert!(
            activated_cpu != changed_cpu && activated_gpu != changed_gpu,
            "activating a hidden client must reveal its desktop in both renderers"
        );
        let (max, bad) = frame_diff(&activated_gpu, &activated_cpu, 4);
        assert!(
            max <= 4 && bad == 0,
            "activated scale={scale}: CPU/GPU max={max} bad={bad}"
        );
        state.leave_output_view(view);
    }
}
