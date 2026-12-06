//! Actual requests, compositor-thread replies and live 64x40 client pixels.
use base64::Engine;
use sankasi_compositor::{
    output_workspaces,
    state::{
        ClientBufferPixels, CompositorState, OutputConfig, OutputId, OutputInfo, Rect, WindowId,
    },
    windows, workspace_thumbnails as thumbs,
};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    sync::mpsc,
    time::{Duration, Instant},
};
/// The thumbnail request queue (`thumbs::REQUESTS`) is one per process, answered by whichever test calls `thumbs::tick` first, so
/// two tests running in parallel answer each other's requests from the wrong state (a protected or locked fixture's black tile came back to
/// the pixel test). In the compositor there is one thread that ticks; the tests take turns.
static QUEUE: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: (640, 480),
        scale: 1.0,
        ..Default::default()
    });
    s.outputs.push(OutputInfo {
        id: OutputId(9),
        config: OutputConfig {
            physical_size: (800, 600),
            scale: 1.25,
            ..Default::default()
        },
        position: (640, 0),
        active: true,
        primary: false,
    });
    s.pane.set_workspace_output(0, Some(s.outputs[0].id.0));
    s.pane.set_workspace_output(1, Some(s.outputs[0].id.0));
    s.pane.set_workspace_output(2, Some(9));
    s.pane.set_workspace_staging(3, true);
    for (id, workspace, x, color) in [
        (1, 0, 0, [180u8, 30, 20, 255]),
        (2, 2, 640, [40u8, 160, 60, 255]),
    ] {
        windows::add_window(
            &mut s,
            WindowId(id),
            format!("Thumbnail {id}"),
            Rect {
                x,
                y: 0,
                width: 640,
                height: 480,
            },
            "bl548".into(),
        );
        let w = s.windows.get_mut(&WindowId(id)).unwrap();
        w.geometry = Rect {
            x,
            y: 0,
            width: 640,
            height: 480,
        };
        w.chrome = false;
        w.fullscreen = true;
        // BL4604 fix: BL4507 increased compositor capture to 192×108 (was 64×40).
        w.client_pixels = Some(ClientBufferPixels {
            width: 192,
            height: 108,
            scale: 1,
            pixels: color.repeat(192 * 108),
        });
        w.client_seq = id;
        windows::set_window_workspace(&mut s, WindowId(id), Some(workspace));
    }
    output_workspaces::tick_with_slots(&mut s, &[4, 7]);
    s
}
fn query(s: &CompositorState, command: &str) -> String {
    let (client, server) = UnixStream::pair().unwrap();
    let server = std::thread::spawn(move || {
        let mut line = String::new();
        BufReader::new(&server).read_line(&mut line).unwrap();
        // This fixture represents a socket already granted shell identity. The
        // real launch handler independently tests peer credentials before this.
        let answer = thumbs::request(&line, true);
        writeln!(&server, "{answer}").unwrap();
    });
    let command = command.to_string();
    let (send, receive) = mpsc::channel();
    let client = std::thread::spawn(move || {
        writeln!(&client, "{command}").unwrap();
        let mut answer = String::new();
        BufReader::new(client).read_line(&mut answer).unwrap();
        send.send(answer).unwrap();
    });
    let deadline = Instant::now() + Duration::from_secs(3);
    let answer = loop {
        thumbs::tick(s);
        if let Ok(answer) = receive.try_recv() {
            break answer;
        }
        assert!(
            Instant::now() < deadline,
            "thumbnail socket did not respond"
        );
        std::thread::sleep(Duration::from_millis(2));
    };
    client.join().unwrap();
    server.join().unwrap();
    answer
}
fn images(answer: &str) -> Vec<Vec<u8>> {
    let mut words = answer.split_whitespace();
    assert_eq!(words.next(), Some("ok"));
    let count: usize = words.next().unwrap().parse().unwrap();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(words.next().unwrap())
        .unwrap();
    // BL4604 fix: BL4507 increased compositor capture to 192×108 (was 64×40).
    assert_eq!(bytes.len(), count * 192 * 108 * 4);
    bytes
        .chunks_exact(192 * 108 * 4)
        .map(|c| c.to_vec())
        .collect()
}
#[test]
fn bl548_bar_socket_returns_local_workspace_pixels_and_damage_refreshes_the_wire_image() {
    let _turn = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    let first = query(&s, "ws-thumbs 7");
    let tiles = images(&first);
    assert_eq!(
        tiles.len(),
        1,
        "the right output shows global workspace 2, not tile zero of the left output"
    );
    assert_eq!(
        &tiles[0][(20 * 64 + 32) * 4..(20 * 64 + 32) * 4 + 4],
        &[40, 160, 60, 255]
    );
    assert_eq!(
        query(&s, "ws-thumbs 7"),
        first,
        "unchanged damage reuses the same image"
    );
    let w = s.windows.get_mut(&WindowId(2)).unwrap();
    w.client_pixels.as_mut().unwrap().pixels[..20 * 64 * 4]
        .copy_from_slice(&[20, 60, 220, 255].repeat(20 * 64));
    w.client_prev = w.client_seq;
    w.client_seq += 1;
    w.client_rows = Some((0, 20));
    let changed = query(&s, "ws-thumbs 7");
    assert_ne!(changed, first);
    let tiles = images(&changed);
    assert_eq!(
        &tiles[0][(5 * 64 + 32) * 4..(5 * 64 + 32) * 4 + 4],
        &[20, 60, 220, 255]
    );
    assert_eq!(
        &tiles[0][(30 * 64 + 32) * 4..(30 * 64 + 32) * 4 + 4],
        &[40, 160, 60, 255]
    );
    let left = images(&query(&s, "ws-thumbs 4"));
    assert_eq!(left.len(), 2);
    assert_eq!(
        &left[0][(20 * 64 + 32) * 4..(20 * 64 + 32) * 4 + 4],
        &[180, 30, 20, 255]
    );
    assert!(query(&s, "ws-thumbs 999").starts_with("error unknown output"));
}
#[test]
fn bl548_bar_socket_redacts_protected_windows_and_locked_sessions() {
    let _turn = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    s.windows.get_mut(&WindowId(2)).unwrap().protection =
        sankasi_compositor::or10::Protection::Protected;
    let protected = images(&query(&s, "ws-thumbs 7"));
    assert!(protected[0].chunks_exact(4).all(|p| p == [0, 0, 0, 255]));
    s.windows.get_mut(&WindowId(2)).unwrap().protection =
        sankasi_compositor::or10::Protection::Normal;
    s.session_lock_state = sankasi_compositor::state::SessionLockState::Locked;
    let locked = images(&query(&s, "ws-thumbs 7"));
    let bg = sankasi_compositor::shell::ground_colour(&s);
    assert!(locked[0].chunks_exact(4).all(|p| p == bg));
    s.session_lock_state = sankasi_compositor::state::SessionLockState::Unlocked;
    assert_eq!(
        &images(&query(&s, "ws-thumbs 7"))[0][..4],
        &[40, 160, 60, 255]
    );
}
