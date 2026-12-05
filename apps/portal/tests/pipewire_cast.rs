//! ScreenCast's PipeWire publisher against a real PipeWire daemon and WirePlumber on a private runtime directory, read by
//! consumers the way a browser reads a share: a stream that connects to the node and takes buffers (and gst-launch's
//! pipewiresrc, when installed). Needs `--features pipewire`; skipped where pipewire or wireplumber is not installed.
#![cfg(feature = "pipewire")]
use pipewire as pw;
use pw::{properties::properties, spa};
use sankasi_portal::pwcast::{format_pod, Frame, Publisher};
use spa::pod::Pod;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct Daemons(Vec<Child>, tempfile::TempDir);
impl Drop for Daemons {
    fn drop(&mut self) {
        for c in &mut self.0 {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

fn start_daemons() -> Option<Daemons> {
    if !Path::new("/usr/bin/pipewire").exists() || !Path::new("/usr/bin/wireplumber").exists() || !Path::new("/usr/bin/dbus-daemon").exists() {
        eprintln!("no pipewire/wireplumber/dbus-daemon: skipping");
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    // one test process, one runtime dir: the library reads these when it connects
    std::env::set_var("XDG_RUNTIME_DIR", dir.path());
    std::fs::set_permissions(dir.path(), std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let bus = Command::new("/usr/bin/dbus-daemon").args(["--session", "--fork", "--print-address"]).output().ok()?;
    let addr = String::from_utf8_lossy(&bus.stdout).trim().to_string();
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &addr);
    let mut v = vec![];
    v.push(Command::new("/usr/bin/pipewire").stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()?);
    std::thread::sleep(Duration::from_millis(800));
    v.push(Command::new("/usr/bin/wireplumber").stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()?);
    std::thread::sleep(Duration::from_secs(2));
    Some(Daemons(v, dir))
}

/// A consumer: connects to the node by name and returns the first pixels of each of the first `n` frames.
fn consume(target: &str, w: u32, h: u32, n: usize) -> Vec<Vec<u8>> {
    pw::init();
    let ml = pw::main_loop::MainLoop::new(None).unwrap();
    let ctx = pw::context::Context::new(&ml).unwrap();
    let core = ctx.connect(None).unwrap();
    let mut props = properties! { *pw::keys::MEDIA_TYPE => "Video", *pw::keys::MEDIA_CATEGORY => "Capture", *pw::keys::MEDIA_ROLE => "Screen" };
    props.insert(*pw::keys::TARGET_OBJECT, target);
    let stream = pw::stream::Stream::new(&core, "test-consumer", props).unwrap();
    let got: Arc<Mutex<Vec<Vec<u8>>>> = Default::default();
    let (g2, ml2) = (got.clone(), ml.clone());
    let _l = stream
        .add_local_listener_with_user_data(())
        .process(move |s, _| {
            if let Some(mut b) = s.dequeue_buffer() {
                let size = b.datas_mut().first().map(|d| d.chunk().size()).unwrap_or(0);
                if size as usize >= (w * h * 4) as usize {
                    if let Some(px) = b.datas_mut().first_mut().and_then(|d| d.data().map(|x| x[..16].to_vec())) {
                        let mut g = g2.lock().unwrap();
                        g.push(px);
                        if g.len() >= n {
                            ml2.quit();
                        }
                    }
                }
            }
        })
        .register()
        .unwrap();
    let pod = format_pod(w, h, 30);
    let mut params = [Pod::from_bytes(&pod).unwrap()];
    stream.connect(spa::utils::Direction::Input, None, pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS, &mut params).unwrap();
    let ml3 = ml.clone();
    let t = ml.loop_().add_timer(move |_| ml3.quit());
    t.update_timer(Some(Duration::from_secs(12)), None).into_result().unwrap();
    ml.run();
    let r = got.lock().unwrap().clone();
    r
}

#[test]
fn a_consumer_receives_the_published_frames_with_their_pixels() {
    let Some(_d) = start_daemons() else { return };
    let (w, h) = (64u32, 48u32);
    let p = Publisher::start("sankasi-test-cast", w, h, 30).expect("a publisher");
    // a recognisable picture: RGBA red on top, blue at the bottom, as the compositor hands it over
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        let top = (i as u32) < w * h / 2;
        px.copy_from_slice(if top { &[255, 0, 0, 255] } else { &[0, 0, 255, 255] });
    }
    p.push(Frame::from_rgba(w, h, &rgba));
    assert!(p.node_id(Duration::from_secs(5)).is_some(), "the node exists");
    let frames = consume("sankasi-test-cast", w, h, 5);
    assert!(frames.len() >= 5, "the consumer got {} frames", frames.len());
    // BGRx on the wire: red is [0, 0, 255, x]
    assert_eq!(&frames[0][..3], &[0, 0, 255], "the first pixel is red");
    assert!(p.frames_sent() >= 5 && p.streaming() || p.frames_sent() >= 5);
    // the picture changes: the next frames are the new one
    let blue = Frame::from_rgba(w, h, &[0u8, 255, 0, 255].repeat((w * h) as usize));
    p.push(blue);
    let later = consume("sankasi-test-cast", w, h, 5);
    assert_eq!(&later[later.len() - 1][..3], &[0, 255, 0], "a new frame replaces the old: green");
}

#[test]
fn gst_pipewiresrc_reads_the_share_like_a_browser_does() {
    let Some(_d) = start_daemons() else { return };
    if !Path::new("/usr/bin/gst-launch-1.0").exists() {
        eprintln!("no gst-launch: skipping");
        return;
    }
    let (w, h) = (64u32, 48u32);
    let p = Publisher::start("sankasi-gst-cast", w, h, 30).unwrap();
    p.push(Frame::from_rgba(w, h, &[10u8, 20, 30, 255].repeat((w * h) as usize)));
    assert!(p.node_id(Duration::from_secs(5)).is_some());
    let out = Command::new("/usr/bin/timeout").arg("30").arg("/usr/bin/gst-launch-1.0")
        .args(["-q", "pipewiresrc", "target-object=sankasi-gst-cast", "num-buffers=10", "!", "video/x-raw,format=BGRx", "!", "fakesink", "dump=false"])
        .env("GST_DEBUG", "0")
        .output()
        .unwrap();
    assert!(out.status.success(), "gst-launch: {}", String::from_utf8_lossy(&out.stderr));
    assert!(p.frames_sent() >= 10, "frames sent: {}", p.frames_sent());
}
