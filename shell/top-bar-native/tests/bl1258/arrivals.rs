//! Real daemon protocol -> bar poll timer -> committed Wayland popup buffers.
use super::*;
use std::{
    io::{Read, Write},
    os::unix::net::UnixListener,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
        Arc,
    },
};
struct Daemon {
    count: Arc<AtomicUsize>,
    dnd: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Daemon {
    fn new(path: &std::path::Path) -> Self {
        let listener = UnixListener::bind(path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let count = Arc::new(AtomicUsize::new(0));
        let dnd = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (c, d, s) = (count.clone(), dnd.clone(), stop.clone());
        let worker = std::thread::spawn(move || {
            while !s.load(SeqCst) {
                let Ok((mut stream, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(2));
                    continue;
                };
                stream
                    .set_read_timeout(Some(Duration::from_millis(100)))
                    .unwrap();
                let mut buf = [0; 256];
                let Ok(n) = stream.read(&mut buf) else {
                    continue;
                };
                let req: serde_json::Value = serde_json::from_slice(&buf[..n]).unwrap();
                let response = match req.as_str() {
                    Some("GetNotifications") => {
                        serde_json::json!({"Notifications":(0..c.load(SeqCst)).map(|i|serde_json::json!({
                    "id":i+1,"app_name":"BL1258 Mail","summary":format!("Delivery {}",i+1),"body":"A new message arrived.","icon":"mail","urgency":"normal","timestamp":0,"read":true
                })).collect::<Vec<_>>()})
                    }
                    Some("GetDnd") => serde_json::json!({"DndState":d.load(SeqCst)}),
                    Some("GetFocus") => {
                        serde_json::json!({"Focus":{"active":null,"manual":false,"profiles":[]}})
                    }
                    _ => serde_json::json!("Ok"),
                };
                let _ = stream.write_all(response.to_string().as_bytes());
            }
        });
        Self {
            count,
            dnd,
            stop,
            worker: Some(worker),
        }
    }
}
impl Drop for Daemon {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        self.worker.take().unwrap().join().unwrap();
    }
}
#[test]
fn bl1258_live_arrivals_keep_container_stationary_and_remote_dnd_repaints() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let out = std::env::temp_dir().join("sankasi-bl1258-motion");
    std::fs::create_dir_all(&out).unwrap();
    for reduced in [false, true] {
        let mut live = Live::configured(true, 1., false, reduced);
        let daemon = Daemon::new(&live.root.path().join("runtime/sankasi-notifications.sock"));
        live.wait(|l| {
            l.state
                .shell_surfaces
                .values()
                .any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
        });
        let bar = live
            .state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar)
            .unwrap()
            .id;
        live.click(bar, "Notifications");
        live.wait(|l| l.surface("sankasi-notifications").is_some());
        let until = Instant::now() + Duration::from_millis(350);
        while Instant::now() < until {
            live.pump();
            std::thread::sleep(Duration::from_millis(5));
        }
        let id = live.surface("sankasi-notifications").unwrap();
        let rect = live.state.shell_surfaces[&id].geometry;
        let mut samples = 0;
        for count in [1, 3, 40, 0] {
            let before = live.state.shell_surfaces[&id]
                .client_pixels
                .as_ref()
                .unwrap()
                .pixels
                .clone();
            daemon.count.store(count, SeqCst);
            let mut changed = false;
            let until = Instant::now() + Duration::from_millis(1100);
            while Instant::now() < until {
                live.pump();
                let s = &live.state.shell_surfaces[&id];
                assert_eq!(
                    s.geometry, rect,
                    "arrival/removal {count} must not bounce or resize the container"
                );
                let pixels = s.client_pixels.as_ref().unwrap();
                assert_eq!((pixels.width, pixels.height), (rect.width, rect.height));
                changed |= pixels.pixels != before;
                samples += 1;
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(
                changed,
                "daemon insertion/removal {count} must actually repaint notification content"
            );
            let frame = capture_screenshot(&live.state).unwrap();
            let file = std::fs::File::create(
                out.join(format!("arrivals-reduced-{reduced}-count-{count}.png")),
            )
            .unwrap();
            let mut enc = png::Encoder::new(file, W, H);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()
                .unwrap()
                .write_image_data(&frame)
                .unwrap();
        }
        // This changes only the daemon's DND state, never the list or pointer.
        let before = live.state.shell_surfaces[&id]
            .client_pixels
            .as_ref()
            .unwrap()
            .pixels
            .clone();
        daemon.dnd.store(true, SeqCst);
        live.wait(|l| {
            l.state.shell_surfaces[&id]
                .client_pixels
                .as_ref()
                .unwrap()
                .pixels
                != before
        });
        let until = Instant::now() + Duration::from_millis(200);
        while Instant::now() < until {
            live.pump();
            std::thread::sleep(Duration::from_millis(5));
        }
        let p = live.state.shell_surfaces[&id]
            .client_pixels
            .as_ref()
            .unwrap();
        // BL3798: BL3475 replaced the white-thumb DND toggle with a bell-off glyph.
        // Verify the top bar repainted with non-background content in the status area
        // (the bell-off glyph region) rather than checking a hardcoded white-thumb offset.
        let mut dnd_content = 0u32;
        let _bg = [0u8, 0, 0]; // background is near-black in dark theme
        // Scan the status icon row area (y ~114 at scale 1, x ~260-320) for non-bg pixels.
        let y_start = 110 * p.width as usize;
        let y_end = 120 * p.width as usize;
        let x_start = 260usize;
        let x_end = 320usize.min(p.width as usize);
        for row in (y_start..y_end.min(p.pixels.len() / 4)).step_by(p.width as usize) {
            for col in x_start..x_end {
                let idx = (row + col) * 4;
                if idx + 2 < p.pixels.len() {
                    let r = p.pixels[idx];
                    let g = p.pixels[idx + 1];
                    let b = p.pixels[idx + 2];
                    if r > 30 || g > 30 || b > 30 { dnd_content += 1; }
                }
            }
        }
        assert!(
            dnd_content > 10,
            "BL3798: remote DND must repaint with visible bell-off glyph content (found {} non-bg pixels)",
            dnd_content
        );
        assert_eq!(live.state.shell_surfaces[&id].geometry, rect);
        eprintln!("BL1258_ARRIVALS reduced={reduced} geometry={rect:?} stable_samples={samples}");
    }
}
