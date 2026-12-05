use super::*;
use crate::panels::{
    self,
    hits::{self, Act},
};
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};

fn completed(result: UpdateCheckResult, reduced: bool, t0: Instant) -> UpdateFlow {
    let mut flow = UpdateFlow::new();
    let (tx, rx) = mpsc::channel();
    flow.phase = Phase::Checking;
    flow.receiver = Some(rx);
    tx.send(result).unwrap();
    assert!(flow.poll(t0, reduced));
    flow
}

#[test]
fn bl1274_result_uses_125ms_standard_easing_for_every_outcome() {
    let t0 = Instant::now();
    for result in [
        UpdateCheckResult::UpToDate,
        UpdateCheckResult::UpdatesAvailable(7),
        UpdateCheckResult::Error("Offline".into()),
    ] {
        let mut flow = completed(result.clone(), false, t0);
        assert_eq!(flow.phase, Phase::Result(result));
        assert_eq!(flow.opacity(t0), 0.0);
        assert!(flow.animating(t0));
        let early = flow.opacity(t0 + Duration::from_millis(25));
        let mid = flow.opacity(t0 + Duration::from_millis(63));
        let late = flow.opacity(t0 + Duration::from_millis(100));
        assert!(0.0 < early && early < mid && mid < late && late < 1.0);
        assert!(
            (mid - 0.504).abs() > 0.1,
            "standard easing must not become a linear fade: {mid}"
        );
        assert!(flow.animating(t0 + Duration::from_millis(124)));
        assert!(!flow.animating(t0 + Duration::from_millis(125)));
        assert_eq!(flow.opacity(t0 + Duration::from_millis(125)), 1.0);
        assert!(
            !flow.poll(t0 + Duration::from_millis(150), false),
            "poll cannot replay the result animation"
        );
    }
}

#[test]
fn bl1274_reduce_motion_settles_immediately_and_never_rewinds() {
    let t0 = Instant::now();
    let reduced = completed(UpdateCheckResult::UpToDate, true, t0);
    assert_eq!(reduced.opacity(t0), 1.0);
    assert!(!reduced.animating(t0));
    let mut flow = completed(UpdateCheckResult::UpToDate, false, t0);
    let t1 = t0 + Duration::from_millis(20);
    assert!(flow.opacity(t1) < 1.0);
    flow.poll(t1, true);
    assert_eq!(flow.opacity(t1), 1.0);
    assert!(!flow.animating(t1));
    flow.poll(t1 + Duration::from_millis(1), false);
    assert_eq!(flow.opacity(t1 + Duration::from_millis(1)), 1.0);
    assert!(!flow.animating(t1 + Duration::from_millis(1)));
}

#[test]
fn bl1274_slow_worker_is_nonblocking_and_duplicate_checks_are_inert() {
    let mut flow = UpdateFlow::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let (release, gate) = mpsc::channel();
    let (entered, started) = mpsc::channel();
    assert!(flow.start_with(move || {
        count.fetch_add(1, Ordering::SeqCst);
        entered.send(()).unwrap();
        gate.recv().unwrap();
        UpdateCheckResult::UpdatesAvailable(3)
    }));
    started.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(flow.checking());
    assert_eq!(flow.label(), "Checking…");
    assert!(!flow.start_with(|| panic!("duplicate job must never execute")));
    assert!(!flow.poll(Instant::now(), false));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    release.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !flow.poll(Instant::now(), false) {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert_eq!(flow.label(), "Open Updates");
    assert_eq!(flow.status(), "3 updates available");
}

#[test]
fn bl1274_lost_worker_becomes_a_retryable_error() {
    let mut flow = UpdateFlow::new();
    let (tx, rx) = mpsc::channel();
    flow.phase = Phase::Checking;
    flow.receiver = Some(rx);
    drop(tx);
    assert!(flow.poll(Instant::now(), true));
    assert_eq!(
        flow.phase,
        Phase::Result(UpdateCheckResult::Error("Update checker stopped".into()))
    );
    assert_eq!(flow.label(), "Check Again");
    assert!(!flow.checking());
}

fn frame(flow: &UpdateFlow, now: Instant, theme: &Theme) -> (Renderer, Vec<(i32, i32, i32, i32)>) {
    let mut image = Renderer::new(1000, 760);
    image.clear(theme.bg);
    let mut font = FontCache::new(13.0);
    hits::clear();
    panels::draw_about_at(&mut image, theme, &mut font, 32, 24, 936, flow, now);
    let geometry = [Act::CheckUpdates, Act::SystemReport]
        .iter()
        .map(|act| {
            let h = hits::all().into_iter().find(|h| &h.act == act).unwrap();
            (h.x, h.y, h.w, h.h)
        })
        .collect();
    (image, geometry)
}

fn assert_action_pixels_stay_fixed(
    idle: &Renderer,
    current: &Renderer,
    geometry: &[(i32, i32, i32, i32)],
) {
    for (index, &(x, y, w, h)) in geometry.iter().enumerate() {
        for dy in 0..h {
            // The primary label changes, but its complete outline/fill must not.
            // System Report has no changing text: compare its entire rectangle.
            if index == 0 && (8..31).contains(&dy) {
                continue;
            }
            for dx in 0..w {
                let at = ((y + dy) * 1000 + x + dx) as usize;
                assert_eq!(
                    idle.pixels()[at],
                    current.pixels()[at],
                    "action {index} paint moved at {dx},{dy}"
                );
            }
        }
    }
}

fn save_frame(image: &Renderer, name: &str) {
    let Ok(dir) = std::env::var("SANKASI_BL1274_EVIDENCE_DIR") else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let rgb: Vec<u8> = image
        .pixels()
        .iter()
        .flat_map(|p| {
            [
                ((p >> 16) & 255) as u8,
                ((p >> 8) & 255) as u8,
                (p & 255) as u8,
            ]
        })
        .collect();
    let (w, h) = image.size_px();
    image::save_buffer(
        std::path::Path::new(&dir).join(name),
        &rgb,
        w,
        h,
        image::ColorType::Rgb8,
    )
    .unwrap();
}

#[test]
fn bl1274_real_about_frames_keep_actions_fixed_and_reveal_result_ink() {
    let t0 = Instant::now();
    for (theme_name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let (idle, geometry) = frame(&UpdateFlow::new(), t0, &theme);
        assert_eq!(geometry[0].2, 160);
        assert_eq!(geometry[0].3, 36);
        save_frame(&idle, &format!("{theme_name}-00-idle.png"));
        let mut checking = UpdateFlow::new();
        checking.phase = Phase::Checking;
        let (image, rects) = frame(&checking, t0, &theme);
        assert_eq!(rects, geometry);
        assert_action_pixels_stay_fixed(&idle, &image, &geometry);
        save_frame(&image, &format!("{theme_name}-01-checking.png"));
        for (name, result) in [
            ("current", UpdateCheckResult::UpToDate),
            ("available", UpdateCheckResult::UpdatesAvailable(3)),
            (
                "error",
                UpdateCheckResult::Error("Network unavailable; try again.".into()),
            ),
        ] {
            let flow = completed(result.clone(), false, t0);
            let mut frames = Vec::new();
            for ms in [0, 25, 63, 100, 125] {
                let (image, rects) = frame(&flow, t0 + Duration::from_millis(ms), &theme);
                assert_eq!(
                    rects, geometry,
                    "{name} at {ms}ms must not move either action"
                );
                assert_action_pixels_stay_fixed(&idle, &image, &geometry);
                save_frame(&image, &format!("{theme_name}-{name}-{ms:03}ms.png"));
                // Read just the reserved result line, so hardware/uptime changes
                // cannot masquerade as animation evidence.
                let (x, y, _, _) = geometry[0];
                let pixels: Vec<u32> = (y + 44..y + 63)
                    .flat_map(|py| {
                        let image = &image;
                        (x..x + 580).map(move |px| image.pixels()[(py * 1000 + px) as usize])
                    })
                    .collect();
                frames.push(pixels);
            }
            for pair in frames.windows(2) {
                assert_ne!(
                    pair[0], pair[1],
                    "{theme_name}/{name} must visibly ease its result ink"
                );
            }
            let instant = completed(result, true, t0);
            let (reduced, rects) = frame(&instant, t0, &theme);
            assert_eq!(rects, geometry);
            assert_action_pixels_stay_fixed(&idle, &reduced, &geometry);
            let (settled, _) = frame(&flow, t0 + Duration::from_millis(125), &theme);
            let mut reduced_theme = theme.clone();
            reduced_theme.reduce_motion = true;
            let (live_reduced, live_rects) =
                frame(&flow, t0 + Duration::from_millis(25), &reduced_theme);
            assert_eq!(live_rects, geometry);
            let (x, y, _, _) = geometry[0];
            for py in y + 44..y + 63 {
                for px in x..x + 580 {
                    assert_eq!(
                        live_reduced.pixels()[(py * 1000 + px) as usize],
                        settled.pixels()[(py * 1000 + px) as usize],
                        "live Reduce Motion must settle on the very next paint"
                    );
                    assert_eq!(
                        reduced.pixels()[(py * 1000 + px) as usize],
                        settled.pixels()[(py * 1000 + px) as usize]
                    );
                }
            }
            save_frame(&reduced, &format!("{theme_name}-{name}-reduced.png"));
        }
    }
}

#[test]
fn bl1274_real_about_action_captures_fake_backend_and_store_route_is_preserved() {
    FLOW.with(|flow| *flow.borrow_mut() = UpdateFlow::new());
    crate::system_info::install_fake_updates(UpdateCheckResult::UpdatesAvailable(9));
    hits::perform(&Act::CheckUpdates).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !poll(Instant::now(), true) {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(opens_store());
    assert!(crate::a11y_tree::describe(&Act::CheckUpdates)
        .1
        .contains("9 updates available"));
    hits::perform(&Act::CheckUpdates).unwrap();
    assert_eq!(hits::performed().last(), Some(&Act::OpenStoreUpdates));
    assert!(
        with(|flow| flow.phase == Phase::Idle),
        "returning from Store must allow a fresh check"
    );
    crate::system_info::remove_fake_updates();
    FLOW.with(|flow| *flow.borrow_mut() = UpdateFlow::new());
}


/// BL1756: while the update check runs, a spinner turns beside its text; under Reduce motion it is paused and the text is the
/// label. Frames over one second: identical with Reduce motion, different without.
#[test]
fn bl1756_the_update_check_spinner_pauses_under_reduced_motion_and_keeps_its_label() {
    use sankasi_toolkit::{render::Renderer, text::FontCache};
    use sankasi_ui::theme::Theme;
    let mut flow = UpdateFlow::new();
    assert!(flow.start_with(|| {
        std::thread::sleep(std::time::Duration::from_secs(3));
        UpdateCheckResult::UpToDate
    }));
    let t0 = flow.started.unwrap();
    assert_eq!(flow.status(), "Checking for updates…", "the text label");
    let frames = |reduce: bool| -> Vec<Vec<u32>> {
        let mut theme = Theme::dark();
        theme.reduce_motion = reduce;
        [0u64, 300, 600, 1000]
            .iter()
            .map(|&ms| {
                let mut buf = Renderer::new(760, 700);
                buf.clear(theme.bg);
                let mut font = FontCache::new(13.0);
                crate::panels::hits::clear();
                crate::panels::draw_about_at(&mut buf, &theme, &mut font, 10, 10, 700, &flow, t0 + std::time::Duration::from_millis(ms));
                buf.pixels().to_vec()
            })
            .collect()
    };
    let still = frames(true);
    assert!(still.windows(2).all(|w| w[0] == w[1]), "Reduce motion: identical frames over one second");
    let moving = frames(false);
    assert!(moving.windows(2).any(|w| w[0] != w[1]), "motion on: the frames differ");
    // the label is on screen in the paused frame: ink on the reserved status line
    let theme = Theme::dark();
    let raised = sankasi_toolkit::controls::raised(&theme);
    let want = sankasi_toolkit::render::rgb_to_u32(raised);
    let (tx, by) = (10 + 24, 10 + 104 + 40); // BL3916: no illustration, the text starts at the card edge
    let ink = (by + 44..by + 60).flat_map(|y| (tx..tx + 160).map(move |x| (x, y))).filter(|&(x, y)| still[0][(y as usize) * 760 + x as usize] != want).count();
    assert!(ink > 30, "the status text is drawn: {ink} ink pixels");
}
