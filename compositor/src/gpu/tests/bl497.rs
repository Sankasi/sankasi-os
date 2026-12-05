//! Real Mesa rendering through both production presentation targets. No DRM
//! hardware is needed; KMS registration/lifetimes have separate C-ABI fixtures.
use super::*;

struct Run {
    renderer: String,
    ms: Vec<f64>,
    pixels: Vec<Vec<u8>>,
    readbacks: u64,
}

fn run(readback: bool, w: u32, h: u32) -> Run {
    let ctx = GlContext::new(None).expect("BL497 requires surfaceless Mesa EGL on the build host");
    let renderer = ctx.renderer.clone();
    let pitch = w * 4 + 16;
    let mut cpu = vec![vec![0xa5; (pitch * h) as usize]; 2];
    let target = if readback {
        Target::readback(
            &ctx.gl,
            w,
            h,
            cpu.iter_mut()
                .map(|bytes| ReadbackSlot {
                    ptr: bytes.as_mut_ptr(),
                    pitch,
                    width: w,
                    height: h,
                })
                .collect(),
        )
        .unwrap()
    } else {
        let buffers = (0..2)
            .map(|_| {
                let target = OffscreenTarget::new(&ctx.gl, w, h).unwrap();
                (target.fb, None)
            })
            .collect();
        Target::Display(buffers)
    };
    let mut g = GpuCompositor::new(ctx, target, (w, h), true).unwrap();
    // Match the opt-in NVIDIA completion rule, rather than timing unsynchronised
    // command submission against a completed readback frame.
    g.scanout_needs_finish = !readback;
    let mut s = state(w, h);
    layer(
        &mut s,
        1,
        ShellKind::DesktopSurface,
        (0, 0, w / 2, h / 2),
        1,
        255,
        37,
    );
    let mut ms = Vec::new();
    for frame in 0..28 {
        let slot = frame % 2;
        let start = std::time::Instant::now();
        g.force_whole();
        g.frame(&s, true, slot).unwrap();
        g.readback_into(slot).unwrap();
        if frame >= 4 {
            ms.push(start.elapsed().as_secs_f64() * 1000.0);
        }
    }
    assert_eq!(
        g.layered_frames, 28,
        "all frames must use the production layered GL renderer"
    );
    assert_eq!(g.readback_frames.get(), if readback { 28 } else { 0 });
    let pixels = if readback {
        cpu.iter()
            .map(|bytes| {
                let mut rgba = Vec::with_capacity((w * h * 4) as usize);
                for row in bytes.chunks_exact(pitch as usize) {
                    assert!(row[(w * 4) as usize..].iter().all(|v| *v == 0xa5));
                    for pixel in row[..(w * 4) as usize].chunks_exact(4) {
                        rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
                    }
                }
                rgba
            })
            .collect()
    } else {
        assert!(
            cpu.iter().flatten().all(|v| *v == 0xa5),
            "display presentation cannot touch CPU scan-out memory"
        );
        (0..2).map(|slot| g.read_display(slot).unwrap()).collect()
    };
    if !readback {
        let test = cg2_gpu_test_frame(&mut g, w, h, |_, _| {
            panic!("a GBM/display selfcheck must read its attachment, not stale dumb-buffer memory")
        })
        .unwrap();
        let expected = cg2_cpu_test_frame(w, h);
        assert!(test.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2));
        assert_eq!(
            g.readback_frames.get(),
            0,
            "diagnostic validation does not become a per-frame CPU copy"
        );
    }
    Run {
        renderer,
        ms,
        pixels,
        readbacks: g.readback_frames.get(),
    }
}

#[test]
#[serial_test::serial(gpu)]
fn bl497_display_target_matches_both_readback_slots_without_cpu_copies_and_measures_compose_ms() {
    let (w, h) = (1920, 1080);
    let before = run(true, w, h);
    let after = run(false, w, h);
    for slot in 0..2 {
        assert_eq!(before.pixels[slot].len(), (w * h * 4) as usize);
        assert!(
            before.pixels[slot]
                .iter()
                .zip(&after.pixels[slot])
                .all(|(a, b)| a.abs_diff(*b) <= 2),
            "the actual presented pixels, orientation and colour must agree in slot {slot}"
        );
        assert!(
            after.pixels[slot]
                .chunks_exact(4)
                .any(|p| p[0] > 160 && p[1] < 100),
            "the fixture must render distinctive content"
        );
    }
    let median = |values: &[f64]| {
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        sorted[sorted.len() / 2]
    };
    let old = median(&before.ms);
    let new = median(&after.ms);
    println!(
        "BL497_MEASUREMENT {}",
        serde_json::json!({
            "renderer":after.renderer,"size":[w,h],"warmup_frames":4,"sample_frames":24,
            "before_compose_ms_p50":old,"after_compose_ms_p50":new,
            "removed_compose_ms_p50":old-new,"before_cpu_readback_frames":before.readbacks,
            "after_cpu_readback_frames":after.readbacks,"before_cpu_copy_bytes":28u64*w as u64*h as u64*4,
            "after_cpu_copy_bytes":0,"kms_hardware_present":false
        })
    );
    // Timing is evidence, not a flaky load-dependent correctness threshold.
    assert!(old > 0.0 && new > 0.0 && old.is_finite() && new.is_finite());
}

#[test]
#[serial_test::serial(gpu)]
fn bl497_interleaved_outputs_render_and_read_their_own_current_context() {
    fn display() -> GpuCompositor {
        let ctx = GlContext::new(None).unwrap();
        let targets = (0..2)
            .map(|_| (OffscreenTarget::new(&ctx.gl, 320, 240).unwrap().fb, None))
            .collect();
        let mut gpu = GpuCompositor::new(ctx, Target::Display(targets), (320, 240), true).unwrap();
        gpu.scanout_needs_finish = true;
        gpu
    }
    let mut a = display();
    let mut b = display();
    let mut sa = state(320, 240);
    let mut sb = state(320, 240);
    layer(
        &mut sa,
        1,
        ShellKind::DesktopSurface,
        (0, 0, 160, 120),
        1,
        255,
        37,
    );
    layer(
        &mut sb,
        1,
        ShellKind::DesktopSurface,
        (0, 0, 160, 120),
        1,
        255,
        91,
    );
    for frame in 0..4 {
        let slot = frame % 2;
        a.force_whole();
        a.frame(&sa, true, slot).unwrap();
        a.readback_into(slot).unwrap();
        b.force_whole();
        b.frame(&sb, true, slot).unwrap();
        b.readback_into(slot).unwrap();
        for (gpu, seed) in [(&a, 37u32), (&b, 91)] {
            let pixels = gpu.read_display(slot).unwrap();
            let (x, y) = (40, 100);
            let v = x * 3 + y * 5 + seed;
            let expected = [
                (v % 251) as u8,
                ((v / 3) % 241) as u8,
                ((x + seed) % 239) as u8,
                255,
            ];
            let offset = ((y * 320 + x) * 4) as usize;
            assert!(
                pixels[offset..offset + 4]
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 2),
                "output slot {slot} used the wrong GL context: {:?} / {expected:?}",
                &pixels[offset..offset + 4]
            );
            assert_eq!(gpu.readback_frames.get(), 0);
        }
    }
}

#[test]
#[serial_test::serial(gpu)]
fn bl497_selfcheck_uses_the_selected_back_buffer_and_never_draws_into_the_front() {
    let (w, h) = (320, 240);
    let ctx = GlContext::new(None).unwrap();
    let targets = (0..2)
        .map(|_| (OffscreenTarget::new(&ctx.gl, w, h).unwrap().fb, None))
        .collect();
    let mut gpu = GpuCompositor::new(ctx, Target::Display(targets), (w, h), true).unwrap();
    gpu.scanout_needs_finish = true;
    let mut s = state(w, h);
    layer(
        &mut s,
        1,
        ShellKind::DesktopSurface,
        (0, 0, w / 2, h / 2),
        1,
        255,
        37,
    );
    for slot in 0..2 {
        gpu.force_whole();
        gpu.frame(&s, true, slot).unwrap();
        gpu.readback_into(slot).unwrap();
    }
    let front = gpu.read_display(0).unwrap();
    let checked = cg2_gpu_test_frame_on(&mut gpu, w, h, 1, |_, _| {
        panic!("cannot validate using stale CPU memory")
    })
    .unwrap();
    assert_eq!(
        gpu.read_display(0).unwrap(),
        front,
        "self-check modified the actively scanned-out front slot"
    );
    assert_eq!(
        gpu.read_display(1).unwrap(),
        checked,
        "self-check must actually read its selected back attachment"
    );
    let expected = cg2_cpu_test_frame(w, h);
    assert!(checked
        .iter()
        .zip(expected)
        .all(|(a, b)| a.abs_diff(b) <= 2));
    gpu.force_whole();
    gpu.frame(&s, true, 1).unwrap();
    gpu.readback_into(1).unwrap();
    assert_eq!(
        gpu.read_display(1).unwrap(),
        front,
        "the real desktop must replace the test scene before submission"
    );
    assert_eq!(gpu.readback_frames.get(), 0);
}

#[test]
#[serial_test::serial(gpu)]
fn bl497_failed_display_selfcheck_never_accepts_stale_dumb_buffer_pixels() {
    let ctx = GlContext::new(None).unwrap();
    let bad = unsafe { ctx.gl.create_framebuffer().unwrap() }; // real incomplete FBO
    let mut gpu =
        GpuCompositor::new(ctx, Target::Display(vec![(bad, None)]), (32, 24), true).unwrap();
    let checked = cg2_gpu_test_frame_on(&mut gpu, 32, 24, 0, |_, _| {
        panic!("stale CPU pixels cannot rescue a failed display check")
    });
    assert!(checked.is_none());
    assert!(cg2_gpu_test_frame_on(&mut gpu, 32, 24, 1, |_, _| panic!(
        "an invalid slot cannot use CPU fallback"
    ))
    .is_none());
}

#[test]
#[serial_test::serial(gpu)]
fn bl497_selfcheck_invalidates_a_cached_nonlayered_desktop_before_restoring_it() {
    let (w, h) = (640, 480);
    let ctx = GlContext::new(None).unwrap();
    let targets = (0..2)
        .map(|_| (OffscreenTarget::new(&ctx.gl, w, h).unwrap().fb, None))
        .collect();
    let mut gpu = GpuCompositor::new(ctx, Target::Display(targets), (w, h), true).unwrap();
    gpu.scanout_needs_finish = true;
    let mut s = state(w, h);
    layer(
        &mut s,
        1,
        ShellKind::DesktopSurface,
        (0, 0, w / 2, h / 2),
        1,
        255,
        37,
    );
    gpu.frame(&s, true, 0).unwrap();
    assert!(gpu.scene.has_layer(1, w, h));
    s.remote_session = Some(crate::state::RemoteSession {
        who: "BL497 fixture".into(),
        control: false,
    });
    assert!(!layers::layered_ok(&s));
    for slot in 0..2 {
        gpu.frame(&s, true, slot).unwrap();
        gpu.readback_into(slot).unwrap();
    }
    let front = gpu.read_display(0).unwrap();
    let cached = gpu.base_frames;
    cg2_gpu_test_frame_on(&mut gpu, w, h, 1, |_, _| {
        panic!("no CPU selfcheck fallback")
    })
    .unwrap();
    gpu.force_whole();
    gpu.frame(&s, true, 1).unwrap();
    gpu.readback_into(1).unwrap();
    assert_eq!(
        gpu.read_display(0).unwrap(),
        front,
        "selfcheck wrote the front buffer"
    );
    assert_eq!(
        gpu.read_display(1).unwrap(),
        front,
        "cached base showed the test pattern instead of the desktop"
    );
    assert_eq!(
        gpu.base_frames,
        cached + 1,
        "selfcheck must invalidate the replaced base texture"
    );
}
