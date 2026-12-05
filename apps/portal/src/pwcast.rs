//! ScreenCast's PipeWire side: a `Video/Source` node that publishes the frames it is given, which is what a browser's or a
//! meeting app's screen-sharing code connects to (xdg-desktop-portal's `OpenPipeWireRemote` / the node id of `Start`).
//!
//! `Publisher::start` runs a PipeWire main loop on a thread of its own with one stream (BGRx, SHM buffers the server
//! allocates). `push` hands it the newest frame; a timer asks the graph for a cycle at the frame rate (`DRIVER`), and each
//! cycle copies the newest frame into the buffer, again if nothing new came (a consumer that gets no frames shows a frozen
//! or black share). The frames never leave this process except through PipeWire.
use pipewire as pw;
use pw::{properties::properties, spa};
use spa::pod::Pod;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

/// One picture: BGRx, `stride` bytes a row.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub bgrx: Vec<u8>,
}

impl Frame {
    /// From RGBA (the compositor's frames): the red and blue swapped, the alpha made opaque.
    pub fn from_rgba(width: u32, height: u32, rgba: &[u8]) -> Frame {
        let mut bgrx = Vec::with_capacity(rgba.len());
        for p in rgba.chunks_exact(4) {
            bgrx.extend_from_slice(&[p[2], p[1], p[0], 0xff]);
        }
        Frame { width, height, stride: width * 4, bgrx }
    }
}

struct Shared {
    latest: Mutex<Option<Frame>>,
    node_id: AtomicU32,
    sent: AtomicU64,
    streaming: AtomicBool,
}

pub struct Publisher {
    shared: Arc<Shared>,
    quit: pw::channel::Sender<()>,
    thread: Option<std::thread::JoinHandle<()>>,
    pub node_name: String,
}

pub fn format_pod(w: u32, h: u32, fps: u32) -> Vec<u8> {
    use spa::param::format::{FormatProperties, MediaSubtype, MediaType};
    use spa::param::video::VideoFormat;
    use spa::pod::{property, Value};
    use spa::utils::{Fraction, Rectangle};
    let obj = spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamFormat,
        spa::param::ParamType::EnumFormat,
        property!(FormatProperties::MediaType, Id, MediaType::Video),
        property!(FormatProperties::MediaSubtype, Id, MediaSubtype::Raw),
        property!(FormatProperties::VideoFormat, Id, VideoFormat::BGRx),
        property!(FormatProperties::VideoSize, Rectangle, Rectangle { width: w, height: h }),
        property!(FormatProperties::VideoFramerate, Fraction, Fraction { num: fps, denom: 1 }),
    );
    spa::pod::serialize::PodSerializer::serialize(std::io::Cursor::new(Vec::new()), &Value::Object(obj))
        .expect("a format pod")
        .0
        .into_inner()
}

/// What the stream asks of its buffers once the format is fixed: whole frames (`w * h * 4`), 2 to 8 of them, in memory the
/// consumer can map (memfd, or plain memory). Without this the server's default buffer is 8 KiB, far less than a frame.
pub fn buffers_pod(w: u32, h: u32) -> Vec<u8> {
    use spa::pod::{ChoiceValue, Property, PropertyFlags, Value};
    use spa::utils::{Choice, ChoiceEnum, ChoiceFlags};
    let prop = |key: u32, value: Value| Property { key, flags: PropertyFlags::empty(), value };
    let obj = spa::pod::Object {
        type_: spa::utils::SpaTypes::ObjectParamBuffers.as_raw(),
        id: spa::param::ParamType::Buffers.as_raw(),
        properties: vec![
            prop(
                spa::sys::SPA_PARAM_BUFFERS_buffers,
                Value::Choice(ChoiceValue::Int(Choice(ChoiceFlags::empty(), ChoiceEnum::Range { default: 4, min: 2, max: 8 }))),
            ),
            prop(spa::sys::SPA_PARAM_BUFFERS_blocks, Value::Int(1)),
            prop(spa::sys::SPA_PARAM_BUFFERS_size, Value::Int((w * h * 4) as i32)),
            prop(spa::sys::SPA_PARAM_BUFFERS_stride, Value::Int((w * 4) as i32)),
            prop(spa::sys::SPA_PARAM_BUFFERS_dataType, Value::Int((1 << spa::sys::SPA_DATA_MemFd) | (1 << spa::sys::SPA_DATA_MemPtr))),
        ],
    };
    spa::pod::serialize::PodSerializer::serialize(std::io::Cursor::new(Vec::new()), &Value::Object(obj))
        .expect("a buffers pod")
        .0
        .into_inner()
}

impl Publisher {
    /// Start publishing a `width` x `height` stream at `fps`. `name` becomes the node's name and description. Err when
    /// there is no PipeWire daemon.
    pub fn start(name: &str, width: u32, height: u32, fps: u32) -> Result<Publisher, String> {
        let shared = Arc::new(Shared { latest: Mutex::new(None), node_id: AtomicU32::new(u32::MAX), sent: AtomicU64::new(0), streaming: AtomicBool::new(false) });
        let (quit, quit_rx) = pw::channel::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let (sh, node_name) = (shared.clone(), name.to_string());
        let n2 = node_name.clone();
        let thread = std::thread::Builder::new()
            .name("portal-pipewire".into())
            .spawn(move || {
                if let Err(e) = run(&n2, width, height, fps.max(1), sh, quit_rx, &ready_tx) {
                    let _ = ready_tx.send(Err(e.to_string()));
                }
            })
            .map_err(|e| e.to_string())?;
        match ready_rx.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok(())) => Ok(Publisher { shared, quit, thread: Some(thread), node_name }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("PipeWire did not answer".into()),
        }
    }

    /// The newest picture; the next cycle shows it.
    pub fn push(&self, f: Frame) {
        *self.shared.latest.lock().unwrap() = Some(f);
    }

    /// The node's id once the server has made it (what the portal answers an app with).
    pub fn node_id(&self, wait: Duration) -> Option<u32> {
        let end = std::time::Instant::now() + wait;
        loop {
            let id = self.shared.node_id.load(Ordering::Acquire);
            if id != u32::MAX {
                return Some(id);
            }
            if std::time::Instant::now() >= end {
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// How many frames went into buffers, and whether a consumer is pulling (Streaming).
    pub fn frames_sent(&self) -> u64 {
        self.shared.sent.load(Ordering::Relaxed)
    }
    pub fn streaming(&self) -> bool {
        self.shared.streaming.load(Ordering::Relaxed)
    }
}

impl Drop for Publisher {
    fn drop(&mut self) {
        let _ = self.quit.send(());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(
    name: &str,
    w: u32,
    h: u32,
    fps: u32,
    shared: Arc<Shared>,
    quit_rx: pw::channel::Receiver<()>,
    ready: &mpsc::Sender<Result<(), String>>,
) -> Result<(), pw::Error> {
    pw::init();
    let mainloop = pw::main_loop::MainLoop::new(None)?;
    let context = pw::context::Context::new(&mainloop)?;
    let core = context.connect(None)?;
    let stream = pw::stream::Stream::new(
        &core,
        name,
        properties! {
            *pw::keys::MEDIA_CLASS => "Video/Source",
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Screen",
            *pw::keys::NODE_NAME => name,
            *pw::keys::NODE_DESCRIPTION => name,
        },
    )?;
    let (sh_state, sh_proc) = (shared.clone(), shared.clone());
    let _listener = stream
        .add_local_listener_with_user_data(())
        .param_changed(move |stream, _, id, param| {
            if param.is_some() && id == spa::param::ParamType::Format.as_raw() {
                let b = buffers_pod(w, h);
                let mut ps = [Pod::from_bytes(&b).expect("a pod")];
                let _ = stream.update_params(&mut ps);
            }
        })
        .state_changed(move |stream, _, _old, new| {
            sh_state.streaming.store(matches!(new, pw::stream::StreamState::Streaming), Ordering::Relaxed);
            if matches!(new, pw::stream::StreamState::Paused | pw::stream::StreamState::Streaming) {
                sh_state.node_id.store(stream.node_id(), Ordering::Release);
            }
        })
        .process(move |stream, _| {
            let Some(mut buf) = stream.dequeue_buffer() else { return };
            let latest = sh_proc.latest.lock().unwrap();
            let Some(f) = latest.as_ref() else { return };
            let datas = buf.datas_mut();
            let Some(d) = datas.first_mut() else { return };
            let (row, rows) = ((w * 4) as usize, h as usize);
            let Some(dst) = d.data() else { return };
            if dst.len() < row * rows {
                return;
            }
            // the frame, cut or padded to the negotiated size (black where the frame is smaller)
            for y in 0..rows {
                let drow = &mut dst[y * row..(y + 1) * row];
                if y < f.height as usize {
                    let src = &f.bgrx[y * f.stride as usize..y * f.stride as usize + (f.width as usize * 4).min(f.stride as usize)];
                    let n = src.len().min(row);
                    drow[..n].copy_from_slice(&src[..n]);
                    drow[n..].fill(0);
                } else {
                    drow.fill(0);
                }
            }
            let c = d.chunk_mut();
            *c.offset_mut() = 0;
            *c.stride_mut() = row as i32;
            *c.size_mut() = (row * rows) as u32;
            sh_proc.sent.fetch_add(1, Ordering::Relaxed);
        })
        .register()?;
    let pod = format_pod(w, h, fps);
    let mut params = [Pod::from_bytes(&pod).expect("a pod")];
    stream.connect(
        spa::utils::Direction::Output,
        None,
        pw::stream::StreamFlags::DRIVER | pw::stream::StreamFlags::MAP_BUFFERS | pw::stream::StreamFlags::RT_PROCESS,
        &mut params,
    )?;
    // a cycle at the frame rate
    let sp = stream.as_raw_ptr() as usize;
    let timer = mainloop.loop_().add_timer(move |_| {
        // SAFETY: the stream outlives the loop that runs this timer (both live in this function)
        unsafe { pw::sys::pw_stream_trigger_process(sp as *mut _) };
    });
    let every = Duration::from_micros(1_000_000 / fps as u64);
    timer.update_timer(Some(Duration::from_millis(50)), Some(every)).into_result().map_err(|_| pw::Error::CreationFailed)?;
    let ml = mainloop.clone();
    let _quit = quit_rx.attach(mainloop.loop_(), move |_| ml.quit());
    let _ = ready.send(Ok(()));
    mainloop.run();
    let _ = stream.disconnect();
    Ok(())
}
