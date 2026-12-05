//! The real compositor reply -> Unix socket -> bar decoder -> tile painter.
use sankasi_compositor::{
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
    windows, workspace_thumbnails,
};
use sankasi_top_bar_native::{dbus, workspace_thumbnail};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixListener,
    sync::mpsc,
    time::{Duration, Instant},
};
fn query(s: &CompositorState) -> Vec<Vec<u8>> {
    query_for(s, Some(4))
}
fn query_for(s: &CompositorState, output: Option<usize>) -> Vec<Vec<u8>> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("launch.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let server = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&socket).read_line(&mut line).unwrap();
        assert_eq!(
            line,
            if output.is_some() {
                "ws-thumbs 4\n"
            } else {
                "ws-thumbs\n"
            }
        );
        let answer = workspace_thumbnails::request(&line, true);
        writeln!(socket, "{answer}").unwrap();
    });
    let (send, receive) = mpsc::channel();
    let client = std::thread::spawn(move || {
        send.send(dbus::query_ws_thumbnails_at(&path, output))
            .unwrap();
    });
    let deadline = Instant::now() + Duration::from_secs(3);
    let images = loop {
        workspace_thumbnails::tick(s);
        if let Ok(images) = receive.try_recv() {
            break images;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    };
    client.join().unwrap();
    server.join().unwrap();
    images
}
#[test]
fn bl548_client_buffer_damage_reaches_the_bars_actual_thumbnail_pixels() {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: (640, 480),
        ..Default::default()
    });
    windows::add_window(
        &mut s,
        WindowId(548),
        "Real thumbnail".into(),
        Rect {
            x: 0,
            y: 0,
            width: 640,
            height: 480,
        },
        "bl548".into(),
    );
    windows::set_window_workspace(&mut s, WindowId(548), Some(0));
    let w = s.windows.get_mut(&WindowId(548)).unwrap();
    w.chrome = false;
    w.geometry = Rect {
        x: 0,
        y: 0,
        width: 640,
        height: 480,
    };
    w.client_seq = 1;
    w.client_pixels = Some(ClientBufferPixels {
        width: 64,
        height: 40,
        scale: 1,
        pixels: [40u8, 160, 60, 255].repeat(64 * 40),
    });
    sankasi_compositor::output_workspaces::tick_with_slots(&mut s, &[4]);
    let first = query(&s);
    assert_eq!(first.len(), 4);
    for scale in [1.0f32, 1.25, 2.0] {
        let mut tile =
            tiny_skia::Pixmap::new((64.0 * scale) as u32, (40.0 * scale) as u32).unwrap();
        assert!(workspace_thumbnail::draw(
            &mut tile, 0.0, 0.0, 64.0, 40.0, &first[0], scale
        ));
        let p = tile.pixel(tile.width() / 2, tile.height() / 2).unwrap();
        assert_eq!(
            (p.red(), p.green(), p.blue(), p.alpha()),
            (40, 160, 60, 255)
        );
    }
    let w = s.windows.get_mut(&WindowId(548)).unwrap();
    w.client_pixels.as_mut().unwrap().pixels = [20, 60, 220, 255].repeat(64 * 40);
    w.client_prev = w.client_seq;
    w.client_seq += 1;
    w.client_rows = Some((0, 40));
    let after = query(&s);
    assert_ne!(first[0], after[0]);
    assert_eq!(first[1], after[1], "another workspace stays unchanged");
    let mut tile = tiny_skia::Pixmap::new(128, 80).unwrap();
    assert!(workspace_thumbnail::draw(
        &mut tile, 0.0, 0.0, 64.0, 40.0, &after[0], 2.0
    ));
    let p = tile.pixel(64, 40).unwrap();
    assert_eq!(
        (p.red(), p.green(), p.blue(), p.alpha()),
        (20, 60, 220, 255)
    );
    for _ in 0..8 {
        windows::add_workspace(&mut s);
    }
    let many = query(&s);
    assert_eq!(
        many.len(),
        12,
        "the chooser supports more than eight workspaces"
    );
    assert_eq!(many[0], after[0]);
    let legacy = query_for(&s, None);
    assert_eq!(legacy.len(), 12);
    assert_eq!(
        legacy[0], after[0],
        "the original ws-thumbs request remains compatible"
    );
}
