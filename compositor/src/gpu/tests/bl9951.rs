//! BL9951 (owner, 15 Dec on PC5: in the overview "the cursor becomes very slow and unreliable"): what a frame of the open overview
//! costs with ten GPU windows at the laptop's 2560 x 1600, scale 2.
use super::*;
use crate::state::WindowId;

const W: u32 = 2560;
const H: u32 = 1600;

fn ten_windows() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL9951".into(), physical_size: (W, H), scale: 2.0, ..Default::default() });
    s.cursor_position = (640.0, 700.0);
    layer(&mut s, 1, ShellKind::DesktopSurface, (0, 0, W / 2, H / 2), 1, 255, 3);
    for n in 0..10u64 {
        let at = Rect { x: 20 + 30 * n as i32, y: 40 + 20 * n as i32, width: 900, height: 560 };
        let id = WindowId(9951_00 + n);
        crate::windows::add_window(&mut s, id, format!("Window {n}"), at, format!("com.test.bl9951.w{n}"));
        let ws = s.windows.get_mut(&id).unwrap();
        ws.geometry = at;
        ws.maximized = false;
        ws.focus_t = None;
        s.motion.seen.insert(id);
    }
    s.motion.active.clear();
    s.motion.ghosts.clear();
    s
}

fn picture(w: u32, h: u32, seed: u32) -> Vec<u8> {
    (0..w * h).flat_map(|i| { let (x, y) = (i % w, i / w); [((x / 8 + seed) % 256) as u8, ((y / 8) % 256) as u8, (seed * 20 % 256) as u8, 255] }).collect()
}

/// A new buffer from window `n`'s client, as a GPU client hands one over.
fn commit(g: &GpuCompositor, s: &mut CompositorState, n: u64, seed: u32) -> bool {
    let (w, h) = (1800, 1120);
    let Ok(d) = g.ctx.export_test_dmabuf(w, h, &picture(w, h, seed)) else { return false };
    let ws = s.windows.get_mut(&WindowId(9951_00 + n)).unwrap();
    ws.client_pixels = Some(ClientBufferPixels { width: w, height: h, scale: 2, pixels: vec![] });
    ws.client_dmabuf = Some(std::sync::Arc::new(d));
    ws.client_prev = ws.client_seq;
    ws.client_seq = crate::state::next_commit();
    true
}

fn timed(g: &mut GpuCompositor, s: &CompositorState, full: bool, buf: usize) -> f64 {
    use glow::HasContext;
    let t = std::time::Instant::now();
    g.frame(s, full, buf).unwrap();
    unsafe { g.ctx.gl.finish() };
    t.elapsed().as_secs_f64() * 1000.0
}

/// Ten windows with their first buffers, drawn once, the overview open and its zoom over. None without a GPU that exports buffers.
fn open_overview() -> Option<(CompositorState, GpuCompositor)> {
    if !layers::overview_on_gpu() {
        return None;
    }
    let mut s = ten_windows();
    s.display_modes.reduced_motion = true;
    let mut g = gpu(W, H)?;
    for n in 0..10 {
        if !commit(&g, &mut s, n, n as u32) {
            eprintln!("BL9951 GPU test skipped: this GL exports no dmabuf");
            return None;
        }
    }
    g.frame(&s, true, 0).unwrap();
    crate::shell::overview::open(&mut s);
    g.frame(&s, true, 0).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(400));
    g.frame(&s, true, 0).unwrap();
    assert!(crate::shell::overview::is_open(&s) && !crate::shell::overview::animating(&s));
    Some((s, g))
}

/// A commit of window `n` in shared memory, as an X11 app's window comes: the rows `rows` changed (None: not said).
fn commit_shm(s: &mut CompositorState, n: u64, seed: u32, rows: Option<(u32, u32)>) {
    let (w, h) = (1800u32, 1120u32);
    let new = picture(w, h, seed);
    commit_px(s, n, &new, rows);
}

fn commit_px(s: &mut CompositorState, n: u64, new: &[u8], rows: Option<(u32, u32)>) {
    let (w, h) = (1800u32, 1120u32);
    let ws = s.windows.get_mut(&WindowId(9951_00 + n)).unwrap();
    match (rows, ws.client_pixels.as_mut().filter(|c| !c.pixels.is_empty())) {
        (Some((a, b)), Some(c)) => { let r = (a * w * 4) as usize..(b * w * 4) as usize; c.pixels[r.clone()].copy_from_slice(&new[r]); }
        _ => ws.client_pixels = Some(ClientBufferPixels { width: w, height: h, scale: 2, pixels: new.to_vec() }),
    }
    ws.client_dmabuf = None;
    ws.client_rows = rows;
    ws.client_prev = ws.client_seq;
    ws.client_seq = crate::state::next_commit();
}

/// Loop 138 on PC5: the pointer still stuttered (28 of 182 frames over 33 ms): Claude, an X11 window in shared memory, was drawn again by
/// the CPU ten times a second. Its thumbnail is refreshed on the GPU, from the rows that changed, and is what the CPU would draw.
#[test]
#[serial_test::serial(gpu)]
fn bl9951_a_shared_memory_window_is_refreshed_on_the_gpu_too() {
    let Some((mut s, mut g)) = open_overview() else { return };
    let settle = |g: &mut GpuCompositor, s: &CompositorState| {
        g.frame(s, true, 0).unwrap();
        while g.ov_due.is_some() {
            std::thread::sleep(std::time::Duration::from_millis(20));
            g.frame(s, true, 0).unwrap();
        }
    };
    commit_shm(&mut s, 3, 40, None);
    settle(&mut g, &s);
    let (rebuilt, refreshed) = (g.ov_rebuilds, g.ov_gpu_refreshes);
    // commits the refresh limit skips change other rows than the last one
    for (k, rows) in [(100, 300), (700, 720), (400, 410), (900, 1000)].into_iter().enumerate() {
        commit_shm(&mut s, 3, 60 + k as u32, Some(rows));
        g.frame(&s, true, 0).unwrap();
    }
    settle(&mut g, &s);
    assert_eq!(g.ov_rebuilds, rebuilt, "none of them on the CPU");
    assert!(g.ov_gpu_refreshes > refreshed);
    let shown = g.read_offscreen().unwrap();
    // the same content, all of it from a CPU snapshot
    g.ov_snaps.clear();
    g.force_whole();
    settle(&mut g, &s);
    assert!(g.ov_rebuilds > rebuilt);
    let cpu = g.read_offscreen().unwrap();
    let off: Vec<(u32, u32)> = shown.chunks_exact(4).zip(cpu.chunks_exact(4)).enumerate()
        .filter(|(_, (a, b))| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 2)).map(|(i, _)| (i as u32 % W, i as u32 / W)).collect();
    // the hairline over the window's edge and its rounded corners stay as the last CPU snapshot had them: nothing inside them differs
    if let (Some(x0), Some(x1), Some(y0), Some(y1)) = (off.iter().map(|p| p.0).min(), off.iter().map(|p| p.0).max(), off.iter().map(|p| p.1).min(), off.iter().map(|p| p.1).max()) {
        let inside: Vec<_> = off.iter().filter(|(x, y)| {
            let (dx, dy) = ((x - x0).min(x1 - x), (y - y0).min(y1 - y));
            dx.min(dy) > 2 && dx.max(dy) > 14
        }).take(5).collect();
        assert!(inside.is_empty(), "the content differs from the CPU's thumbnail at {inside:?}");
        assert!(off.len() < 2500 && x1 - x0 < 700, "{} px in {x0}..{x1} x {y0}..{y1}", off.len());
    }

    // a client that redraws at 30 frames a second while the pointer moves at 60; the pictures are made beforehand
    let px = [picture(1800, 1120, 80), picture(1800, 1120, 81)];
    let mut times = Vec::new();
    let t0 = std::time::Instant::now();
    while t0.elapsed() < std::time::Duration::from_millis(3000) {
        let k = times.len();
        let next = t0.elapsed() + std::time::Duration::from_millis(16);
        if k % 2 == 0 {
            commit_px(&mut s, 3, &px[k / 2 % 2], Some((200, 600)));
        }
        s.cursor_position.0 = 300.0 + (k % 60) as f64;
        let made = (g.ov_gpu_refreshes, g.ov_piece_draws);
        times.push((timed(&mut g, &s, true, 0), g.ov_gpu_refreshes - made.0, g.ov_piece_draws - made.1));
        std::thread::sleep(next.saturating_sub(t0.elapsed()));
    }
    let of = |f: &dyn Fn(&(f64, u64, u64)) -> bool| {
        let mut t: Vec<f64> = times.iter().filter(|t| f(t)).map(|t| t.0).collect();
        t.sort_by(f64::total_cmp);
        let n = t.len();
        if n == 0 { (0, 0.0, 0.0, 0.0) } else { (n, t[n / 2], t[(n * 95 / 100).min(n - 1)], t[n - 1]) }
    };
    eprintln!("BL9951: a busy shared-memory window (frames, median, p95, worst ms): all {:.1?}; nothing to refresh {:.1?}; thumbnail refreshed {:.1?}; strip drawn too {:.1?}",
        of(&|_| true), of(&|t| t.1 + t.2 == 0), of(&|t| t.1 > 0 && t.2 == 0), of(&|t| t.2 > 0));
    assert!(times.iter().skip(1).all(|t| t.2 == 0), "no strip is drawn again while the pointer moves");
    // when it rests, the strip shows what the window has now
    let drawn = g.ov_piece_draws;
    let t0 = std::time::Instant::now();
    while g.ov_piece_draws == drawn && t0.elapsed() < std::time::Duration::from_secs(3) {
        std::thread::sleep(std::time::Duration::from_millis(20));
        if g.overview_due() {
            g.frame(&s, true, 0).unwrap();
        }
    }
    assert!(g.ov_piece_draws > drawn, "the strip catches up after the pointer rests");
    // (an unoptimised build draws the strip's picture on the CPU many times slower than the one people have: set BL9951_TIMES with
    // `--config 'profile.dev.package.sankasi-compositor.opt-level=2'`)
    if std::env::var_os("BL9951_TIMES").is_some() {
        assert!(of(&|_| true).3 < 33.0, "no frame takes two refreshes: {:.1?}", of(&|_| true));
        assert!(of(&|_| true).2 < 16.6, "95 of 100 frames fit a 60 Hz refresh: {:.1?}", of(&|_| true));
    }
}

#[test]
fn bl9951_changed_rows_add_up_until_the_upload() {
    let mut c = ChangedRows::since(5);
    c.commit(5, 6, 5, Some((10, 20)));
    c.commit(5, 6, 5, Some((10, 20)));
    c.commit(5, 7, 6, Some((40, 50)));
    assert_eq!(c.rows, Some((10, 50)));
    // a commit no frame saw: its rows are not known
    c.commit(5, 9, 8, Some((1, 2)));
    assert_eq!(c.rows, None);
    c.commit(9, 10, 9, Some((3, 4)));
    assert_eq!(c.rows, Some((3, 4)), "from the new upload on");
    c.commit(9, 11, 10, None);
    assert_eq!(c.rows, None);
}

fn damaged(g: &GpuCompositor) -> u64 {
    g.last_damage.as_ref().expect("the frame knows what changed").iter().map(|r| r.width as u64 * r.height as u64).sum()
}

#[test]
#[serial_test::serial(gpu)]
fn bl9951_a_moving_pointer_costs_the_overview_the_pointer_alone() {
    let Some((mut s, mut g)) = open_overview() else { return };
    let drawn = g.ov_piece_draws;
    let mut times = Vec::new();
    for k in 0..40 {
        // between the thumbnails' rows and over them
        s.cursor_position = (300.0 + 17.0 * k as f64, 500.0 + (k % 7) as f64);
        // marked changed or not: a commit nobody sees marks the frame too
        times.push(timed(&mut g, &s, k % 2 == 0, 0));
        assert!(damaged(&g) < 200 * 200, "frame {k} redraws {} px for the pointer", damaged(&g));
    }
    assert_eq!(g.ov_piece_draws, drawn, "no label, strip or search picture is drawn again for the pointer");
    times.sort_by(f64::total_cmp);
    eprintln!("BL9951: a pointer frame: median {:.1} ms, worst {:.1} ms", times[20], times[39]);
    assert!(times[20] < 16.6, "a pointer frame of the overview with ten windows fits a 60 Hz refresh: {:.1} ms", times[20]);
}

#[test]
#[serial_test::serial(gpu)]
fn bl9951_a_busy_window_is_refreshed_ten_times_a_second_and_redraws_its_own_thumbnail() {
    let Some((mut s, mut g)) = open_overview() else { return };
    let (refreshed, rebuilt, drawn) = (g.ov_gpu_refreshes, g.ov_rebuilds, g.ov_piece_draws);
    let t0 = std::time::Instant::now();
    let (mut n, mut waited) = (0, 0);
    while t0.elapsed() < std::time::Duration::from_millis(1000) {
        commit(&g, &mut s, 3, 40 + n);
        g.frame(&s, true, 0).unwrap();
        assert!(damaged(&g) < (W * H / 4) as u64, "one window's commit redraws {} px", damaged(&g));
        waited += g.ov_due.is_some() as u32;
        n += 1;
    }
    let most = t0.elapsed().as_millis() as u64 / 100 + 1;
    let made = g.ov_gpu_refreshes - refreshed;
    assert!(made >= 1 && made <= most, "{made} refreshes for {n} commits in {:?}", t0.elapsed());
    let ws = &s.windows[&WindowId(9951_03)];
    assert_eq!(g.ov_rebuilds, rebuilt, "none of them on the CPU (after {n} commits; refreshable {}, import error {:?})", GpuCompositor::overview_refreshable(&s, ws, 2), g.last_import_error);
    assert!(g.ov_piece_draws - drawn <= most, "the strip that shows it is drawn with it, not more often");
    // the commit the limit put off is shown when the limit is over, with nothing else asking for a frame
    commit(&g, &mut s, 3, 200);
    g.frame(&s, true, 0).unwrap();
    if waited > 0 && g.ov_due.is_some() {
        std::thread::sleep(std::time::Duration::from_millis(110));
        assert!(g.overview_due());
        let before = g.ov_gpu_refreshes;
        g.frame(&s, true, 0).unwrap();
        assert_eq!(g.ov_gpu_refreshes, before + 1);
        assert!(!g.overview_due());
    }
}

/// What is drawn part by part is what a whole frame draws: the pointer, hovers, commits, a typed filter and the zoom, in any order.
#[test]
#[serial_test::serial(gpu)]
fn bl9951_the_parts_add_up_to_the_whole_overview() {
    let Some((mut s, mut g)) = open_overview() else { return };
    let mut r = 777u32;
    let mut rnd = |n: u32| { r = r.wrapping_mul(1103515245).wrapping_add(12345); (r >> 8) % n };
    for f in 0..60 {
        match rnd(5) {
            0 | 1 => {
                s.cursor_position = (rnd(W / 2) as f64, rnd(H / 2) as f64);
                let (x, y) = s.cursor_position;
                crate::shell::overview::pointer_moved(&mut s, x, y);
            }
            2 => { commit(&g, &mut s, rnd(10) as u64, 60 + f); }
            3 => { let w = s.windows.get_mut(&WindowId(9951_00 + rnd(10) as u64)).unwrap(); w.title = format!("Renamed {f}"); }
            _ => s.overview.as_mut().unwrap().query = ["", "w1", "window", ""][rnd(4) as usize].into(),
        }
        g.frame(&s, true, 0).unwrap();
        if f % 6 == 5 {
            // what the refresh limit put off comes first, so that both frames show the same content
            while g.ov_due.is_some() {
                std::thread::sleep(std::time::Duration::from_millis(20));
                g.frame(&s, true, 0).unwrap();
            }
            let parts = g.read_offscreen().unwrap();
            g.force_whole();
            g.frame(&s, true, 0).unwrap();
            let whole = g.read_offscreen().unwrap();
            let off = parts.chunks_exact(4).zip(whole.chunks_exact(4)).filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 2)).count();
            let at: Vec<_> = parts.chunks_exact(4).zip(whole.chunks_exact(4)).enumerate().filter(|(_, (a, b))| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 2))
                .map(|(i, (a, b))| (i as u32 % W, i as u32 / W, a.to_vec(), b.to_vec())).take(6).collect();
            assert_eq!(off, 0, "step {f}: {off} px differ from a whole frame: {at:?}, pointer {:?}", s.cursor_position);
        }
    }
}

#[test]
#[ignore]
#[serial_test::serial(gpu)]
fn bl9951_measure() {
    let mut s = ten_windows();
    let Some(mut g) = gpu(W, H) else { return };
    for n in 0..10 {
        if !commit(&g, &mut s, n, n as u32) { eprintln!("skipped: no dmabuf export"); return; }
    }
    eprintln!("desktop first {:.1} then {:.1} ms", timed(&mut g, &s, true, 0), timed(&mut g, &s, true, 0));
    crate::shell::overview::open(&mut s);
    for k in 0..6 { eprintln!("opening frame {k}: {:.1} ms", timed(&mut g, &s, true, 0)); }
    std::thread::sleep(std::time::Duration::from_millis(700));
    for k in 0..4 { s.cursor_position.0 += 7.0; eprintln!("open, pointer moves {k}: {:.1} ms", timed(&mut g, &s, true, 0)); }
    for k in 0..4 { commit(&g, &mut s, 3, 40 + k); eprintln!("open, one window commits {k}: {:.1} ms", timed(&mut g, &s, true, 0)); }
    s.overview = None;
    for k in 0..3 { eprintln!("desktop {k}: {:.1} ms", timed(&mut g, &s, true, 0)); }
    crate::shell::overview::open(&mut s);
    let t = std::time::Instant::now();
    while t.elapsed().as_millis() < 300 { eprint!("{:.0} ", timed(&mut g, &s, true, 0)); std::thread::sleep(std::time::Duration::from_millis(8)); }
    eprintln!("<- opened again, each frame in ms");
    // the parts
    let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1e3;
    for spec in crate::shell::overview::piece_specs(&s, W, H, 2, Some(&g.ov_minis)).iter().take(6) {
        let t = std::time::Instant::now();
        let px = crate::shell::overview::draw_piece(&s, spec, (W, H), 2, Some(&g.ov_minis));
        eprintln!("{:?} {}x{} {:.1} ms", spec.part, spec.rect.width, spec.rect.height, ms(t));
        std::hint::black_box(px);
    }
    let t = std::time::Instant::now(); let _ = crate::shell::overview::piece_specs(&s, W, H, 2, Some(&g.ov_minis)); eprintln!("specs {:.1} ms", ms(t));
    let lid = motion::overview_layer(WindowId(9951_03));
    let t = std::time::Instant::now(); let _ = g.scene.reduce_layer(&g.ctx.gl, lid, 0, (320, 200)); eprintln!("reduce {:.1} ms", ms(t));
    let t = std::time::Instant::now(); g.scene.mipmap_layer(&g.ctx.gl, lid); unsafe { use glow::HasContext; g.ctx.gl.finish() }; eprintln!("mipmap {:.1} ms", ms(t));
    let px = picture(1812, 1180, 3);
    let t = std::time::Instant::now(); g.scene.upload_layer(&g.ctx.gl, 99u64 << 56, &px, 1812, 1180, None).unwrap(); unsafe { use glow::HasContext; g.ctx.gl.finish() }; eprintln!("upload {:.1} ms", ms(t));
    let wp = picture(W, H, 9);
    let t = std::time::Instant::now(); let _ = crate::shell::overview::scrim_glass(&s, &wp, W, H, 2); eprintln!("scrim, new wallpaper {:.1} ms", ms(t));
    let t = std::time::Instant::now(); let _ = crate::shell::glass::blurred_region(&wp, W, H, Rect { x: 0, y: 0, width: W, height: H }, 88); eprintln!("  its blur {:.1} ms", ms(t));
    let mut g2 = wp.clone();
    let t = std::time::Instant::now(); crate::shell::glass::grain_and_saturate(&mut g2, W, true, "regular"); eprintln!("  its grain {:.1} ms", ms(t));
    let t = std::time::Instant::now(); drop(g.ctx.import_dmabuf(s.windows[&WindowId(9951_03)].client_dmabuf.as_ref().unwrap())); eprintln!("import {:.1} ms", ms(t));
    let t = std::time::Instant::now(); let _ = crate::shell::overview::pieces(&s, W, H, 2); eprintln!("pieces {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    let t = std::time::Instant::now(); let _ = crate::shell::overview::scrim_glass_gpu(&s, (W, H), 2); eprintln!("scrim, cached {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    let ws = &s.windows[&WindowId(9951_03)];
    let t = std::time::Instant::now(); let _ = crate::shell::thumbnail::live_window_image(&s, ws, crate::or10::CaptureRequester::Overview, 1); eprintln!("one miniature {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    let look = crate::shell::SsdLook::for_state(&s);
    let t = std::time::Instant::now(); let _ = crate::windows::motion::snapshot_opacity(ws, 2, &look, 1.0); eprintln!("one snapshot {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
}
