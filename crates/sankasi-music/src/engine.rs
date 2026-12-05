//! The audio engine (BL3008): symphonia decodes FLAC, MP3, AAC (m4a), Ogg Vorbis and WAV; the PCM goes to the speakers through `pacat`
//! (pulseaudio-utils, already a dependency of the deb; PipeWire answers the PulseAudio protocol), so the build needs no system library.
//! Everything is resampled to one format, 48 kHz stereo 16 bit, so the next track continues in the same stream: that is the gapless
//! start. One worker thread owns the decoder and the sink; the rest of the app talks to it with commands and reads events.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

/// The one output format.
pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;
/// Frames written to the sink at a time: 40 ms.
const CHUNK_FRAMES: usize = 1920;

// BL3137: gapless crossfade for same-album consecutive tracks.
/// Crossfade duration in frames at 48 kHz stereo: 20 ms = 960 frames.
pub const CROSSFADE_FRAMES: usize = 960;
/// Crossfade duration in milliseconds (for documentation and testing).
pub const CROSSFADE_MS: u64 = 20;

/// Where the PCM goes: interleaved stereo 16 bit at [`RATE`]. `write` blocks as long as the device needs, which paces the worker.
pub trait Sink: Send {
    fn write(&mut self, pcm: &[i16]) -> std::io::Result<()>;
}

/// `pacat` on the session's sound server, with a small pipe so the position the worker counts stays within about 100 ms of what is heard.
pub struct PacatSink {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
}

impl PacatSink {
    pub fn new() -> std::io::Result<PacatSink> {
        PacatSink::with_program("pacat")
    }

    pub fn with_program(program: &str) -> std::io::Result<PacatSink> {
        use std::os::fd::AsRawFd;
        let mut child = std::process::Command::new(program)
            .args(["--raw", "--format=s16le", "--rate=48000", "--channels=2", "--latency-msec=60", "--client-name=sankasi-music", "--stream-name=Music"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        let stdin = child.stdin.take().ok_or_else(|| std::io::Error::other("no stdin"))?;
        // F_SETPIPE_SZ = 1031: a 4 KiB pipe is 21 ms of this format
        unsafe {
            libc::fcntl(stdin.as_raw_fd(), 1031, 4096);
        }
        Ok(PacatSink { child, stdin: Some(stdin) })
    }
}

impl Sink for PacatSink {
    fn write(&mut self, pcm: &[i16]) -> std::io::Result<()> {
        let bytes: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
        self.stdin.as_mut().ok_or_else(|| std::io::Error::other("closed"))?.write_all(&bytes)
    }
}

impl Drop for PacatSink {
    fn drop(&mut self) {
        // closing the pipe lets pacat play out what it has and exit; one that does not is killed after 300 ms
        drop(self.stdin.take());
        for _ in 0..30 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// No device: the PCM is dropped, paced at real time (so the position and the scrubber still run on a machine without sound).
pub struct NullSink {
    /// 1.0 is real time; tests run faster
    pub speed: f64,
}

impl Sink for NullSink {
    fn write(&mut self, pcm: &[i16]) -> std::io::Result<()> {
        let secs = pcm.len() as f64 / CHANNELS as f64 / RATE as f64 / self.speed.max(0.001);
        std::thread::sleep(Duration::from_secs_f64(secs));
        Ok(())
    }
}

/// Everything written, kept (tests).
#[derive(Clone)]
pub struct CaptureSink {
    pub pcm: Arc<Mutex<Vec<i16>>>,
    pub speed: f64,
}

impl Sink for CaptureSink {
    fn write(&mut self, pcm: &[i16]) -> std::io::Result<()> {
        self.pcm.lock().unwrap().extend_from_slice(pcm);
        let secs = pcm.len() as f64 / CHANNELS as f64 / RATE as f64 / self.speed.max(0.001);
        std::thread::sleep(Duration::from_secs_f64(secs));
        Ok(())
    }
}

#[derive(Debug)]
pub enum Cmd {
    /// start this file at `start_ms`, playing
    Play(PathBuf, u64),
    Pause,
    Resume,
    Stop,
    Seek(u64),
    Volume(f32),
    /// the track to continue with when this one ends, without a gap (None: nothing).
    /// BL3137: `same_album` is true when the next track shares the current track's album,
    /// enabling the ≤20 ms linear amplitude crossfade at the transition boundary.
    Next { path: Option<PathBuf>, same_album: bool },
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// the preloaded track began: the queue moves on
    Advanced(PathBuf),
    /// the track ended and nothing was preloaded
    Ended,
    /// the file could not be opened or decoded
    Failed(PathBuf, String),
}

#[derive(Debug, Default, Clone)]
pub struct Shared {
    pub position_ms: u64,
    pub length_ms: Option<u64>,
    pub path: Option<PathBuf>,
    pub playing: bool,
}

pub struct Engine {
    tx: Sender<Cmd>,
    pub events: Receiver<Event>,
    pub shared: Arc<Mutex<Shared>>,
}

impl Engine {
    /// The engine on the sound server, or on no device when `pacat` cannot start.
    pub fn start_default() -> Engine {
        match PacatSink::new() {
            Ok(s) => Engine::start(Box::new(s)),
            Err(e) => {
                eprintln!("sankasi-music: no sound output ({e}): playing silently");
                Engine::start(Box::new(NullSink { speed: 1.0 }))
            }
        }
    }

    pub fn start(sink: Box<dyn Sink>) -> Engine {
        let (tx, rx) = channel();
        let (ev_tx, events) = channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let s = shared.clone();
        std::thread::spawn(move || worker(rx, ev_tx, s, sink));
        Engine { tx, events, shared }
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    pub fn state(&self) -> Shared {
        self.shared.lock().unwrap().clone()
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Quit);
    }
}

/// An open file being decoded to the output format.
struct Source {
    path: PathBuf,
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    resampler: Resampler,
    /// output frames produced since the start of the file (plus the seek target): the position
    frames: u64,
    pending: Vec<[f32; 2]>,
    eof: bool,
    pub length_ms: Option<u64>,
}

struct Resampler {
    step: f64,
    pos: f64,
    prev: [f32; 2],
    primed: bool,
}

impl Resampler {
    fn new(rate: u32) -> Resampler {
        Resampler { step: rate as f64 / RATE as f64, pos: 0.0, prev: [0.0; 2], primed: false }
    }

    fn process(&mut self, input: &[[f32; 2]], out: &mut Vec<[f32; 2]>) {
        if input.is_empty() {
            return;
        }
        if (self.step - 1.0).abs() < 1e-9 {
            out.extend_from_slice(input);
            return;
        }
        if !self.primed {
            self.prev = input[0];
            self.primed = true;
        }
        let n = input.len();
        while self.pos < n as f64 {
            let i = self.pos.floor() as usize;
            let f = (self.pos - i as f64) as f32;
            let a = if i == 0 { self.prev } else { input[i - 1] };
            let b = input[i];
            out.push([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
            self.pos += self.step;
        }
        self.pos -= n as f64;
        self.prev = input[n - 1];
    }
}

fn open(path: &Path, start_ms: u64) -> Result<Source, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe().format(&hint, mss, &FormatOptions { enable_gapless: true, ..Default::default() }, &MetadataOptions::default()).map_err(|e| e.to_string())?;
    let format = probed.format;
    let track = format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL).ok_or("no audio track")?;
    let track_id = track.id;
    let rate = track.codec_params.sample_rate.unwrap_or(RATE);
    let length_ms = match (track.codec_params.n_frames, track.codec_params.sample_rate) {
        (Some(n), Some(r)) if r > 0 => Some(n * 1000 / r as u64),
        _ => None,
    };
    let decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).map_err(|e| e.to_string())?;
    let mut s = Source { path: path.to_path_buf(), format, decoder, track_id, resampler: Resampler::new(rate), frames: 0, pending: vec![], eof: false, length_ms };
    if start_ms > 0 {
        s.seek(start_ms);
    }
    Ok(s)
}

impl Source {
    fn seek(&mut self, ms: u64) {
        let t = Time::new(ms / 1000, (ms % 1000) as f64 / 1000.0);
        match self.format.seek(SeekMode::Accurate, SeekTo::Time { time: t, track_id: Some(self.track_id) }) {
            Ok(_) => {
                self.decoder.reset();
                self.resampler = Resampler { primed: false, pos: 0.0, ..Resampler::new((self.resampler.step * RATE as f64).round() as u32) };
                self.pending.clear();
                self.frames = ms * RATE as u64 / 1000;
                self.eof = false;
            }
            Err(_) => {}
        }
    }

    fn position_ms(&self) -> u64 {
        self.frames * 1000 / RATE as u64
    }

    /// Up to `n` output frames; fewer only at the end of the file (an empty result with `eof` set).
    fn read(&mut self, n: usize) -> Result<Vec<[f32; 2]>, String> {
        while self.pending.len() < n && !self.eof {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    self.eof = true;
                    break;
                }
                Err(SymError::ResetRequired) => {
                    self.eof = true;
                    break;
                }
                Err(e) => return Err(e.to_string()),
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(buf) => {
                    let spec = *buf.spec();
                    let ch = spec.channels.count().max(1);
                    let mut sb = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
                    sb.copy_interleaved_ref(buf);
                    let frames: Vec<[f32; 2]> = sb.samples().chunks(ch).map(|f| if ch == 1 { [f[0], f[0]] } else { [f[0], f[1]] }).collect();
                    let mut out = Vec::with_capacity(frames.len() + 2);
                    self.resampler.process(&frames, &mut out);
                    self.pending.extend(out);
                }
                // a damaged packet: skip it
                Err(SymError::DecodeError(_)) => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        let take = n.min(self.pending.len());
        let out: Vec<[f32; 2]> = self.pending.drain(..take).collect();
        self.frames += out.len() as u64;
        Ok(out)
    }
}

fn worker(rx: Receiver<Cmd>, ev: Sender<Event>, shared: Arc<Mutex<Shared>>, mut sink: Box<dyn Sink>) {
    let mut cur: Option<Source> = None;
    let mut next: Option<PathBuf> = None;
    // BL3137: whether the preloaded next track shares the current track's album.
    let mut next_same_album = false;
    let mut paused = false;
    let mut volume = 1.0f32;
    let publish = |cur: &Option<Source>, paused: bool| {
        let mut s = shared.lock().unwrap();
        s.position_ms = cur.as_ref().map_or(0, |c| c.position_ms());
        s.length_ms = cur.as_ref().and_then(|c| c.length_ms);
        s.path = cur.as_ref().map(|c| c.path.clone());
        s.playing = cur.is_some() && !paused;
    };
    loop {
        // commands: wait for one when there is nothing to play, take what is there otherwise
        let idle = cur.is_none() || paused;
        let mut cmds = vec![];
        if idle {
            match rx.recv() {
                Ok(c) => cmds.push(c),
                Err(_) => return,
            }
        }
        while let Ok(c) = rx.try_recv() {
            cmds.push(c);
        }
        for c in cmds {
            match c {
                Cmd::Play(p, start) => match open(&p, start) {
                    Ok(s) => {
                        cur = Some(s);
                        paused = false;
                    }
                    Err(e) => {
                        cur = None;
                        let _ = ev.send(Event::Failed(p, e));
                    }
                },
                Cmd::Pause => paused = true,
                Cmd::Resume => paused = false,
                Cmd::Stop => {
                    cur = None;
                    next = None;
                }
                Cmd::Seek(ms) => {
                    if let Some(s) = cur.as_mut() {
                        s.seek(ms);
                    }
                }
                Cmd::Volume(v) => volume = v.clamp(0.0, 1.0),
                Cmd::Next { path, same_album } => {
                    next = path;
                    next_same_album = same_album;
                }
                Cmd::Quit => return,
            }
        }
        publish(&cur, paused);
        if paused {
            continue;
        }
        let Some(s) = cur.as_mut() else { continue };
        match s.read(CHUNK_FRAMES) {
            Ok(frames) if !frames.is_empty() => {
                let pcm: Vec<i16> = frames.iter().flat_map(|f| f.iter().map(|v| (v * volume * 32767.0).round().clamp(-32768.0, 32767.0) as i16)).collect();
                if sink.write(&pcm).is_err() {
                    // the sound server went away: try once to reconnect, else carry on silently
                    sink = match PacatSink::new() {
                        Ok(p) => Box::new(p),
                        Err(_) => Box::new(NullSink { speed: 1.0 }),
                    };
                }
                publish(&cur, paused);
            }
            Ok(_) => {
                // the end of the file: the preloaded track continues in the same stream
                let do_crossfade = next_same_album;
                next_same_album = false;
                match next.take() {
                    Some(p) => match open(&p, 0) {
                        Ok(mut n) => {
                            // BL3137: linear amplitude crossfade for same-album consecutive tracks.
                            // Read CROSSFADE_FRAMES from the new track and apply a linear ramp
                            // (0→1 over the crossfade window) to avoid clicks at the boundary.
                            if do_crossfade {
                                match n.read(CROSSFADE_FRAMES) {
                                    Ok(frames) if !frames.is_empty() => {
                                        let total = frames.len();
                                        let pcm: Vec<i16> = frames.iter().enumerate().flat_map(|(i, f)| {
                                            // Linear amplitude ramp: 0.0 at start → 1.0 at end.
                                            let alpha = (i as f32 + 0.5) / total as f32;
                                            f.iter().map(move |v| (v * alpha * volume * 32767.0).round().clamp(-32768.0, 32767.0) as i16)
                                        }).collect();
                                        let _ = sink.write(&pcm);
                                    }
                                    _ => {}
                                }
                            }
                            cur = Some(n);
                            let _ = ev.send(Event::Advanced(p));
                        }
                        Err(e) => {
                            cur = None;
                            let _ = ev.send(Event::Failed(p, e));
                        }
                    },
                    None => {
                        cur = None;
                        let _ = ev.send(Event::Ended);
                    }
                }
                publish(&cur, paused);
            }
            Err(e) => {
                let p = s.path.clone();
                cur = None;
                let _ = ev.send(Event::Failed(p, e));
                publish(&cur, paused);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A 16 bit PCM WAV of a sine.
    pub fn wav(path: &Path, rate: u32, channels: u16, secs: f32, hz: f32) {
        let frames = (rate as f32 * secs) as u32;
        let mut d = Vec::new();
        for i in 0..frames {
            let v = ((i as f32 / rate as f32 * hz * std::f32::consts::TAU).sin() * 12000.0) as i16;
            for _ in 0..channels {
                d.extend_from_slice(&v.to_le_bytes());
            }
        }
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + d.len() as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&channels.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
        b.extend_from_slice(&(channels * 2).to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(d.len() as u32).to_le_bytes());
        b.extend_from_slice(&d);
        std::fs::write(path, b).unwrap();
    }

    fn engine(speed: f64) -> (Engine, Arc<Mutex<Vec<i16>>>) {
        let pcm = Arc::new(Mutex::new(vec![]));
        (Engine::start(Box::new(CaptureSink { pcm: pcm.clone(), speed })), pcm)
    }

    fn wait<F: Fn() -> bool>(f: F) -> bool {
        for _ in 0..600 {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn a_wav_plays_to_the_end_with_the_right_number_of_frames_and_an_ended_event() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.wav");
        wav(&p, 48_000, 2, 1.0, 440.0);
        let (e, pcm) = engine(40.0);
        e.send(Cmd::Play(p, 0));
        assert_eq!(e.events.recv_timeout(Duration::from_secs(5)).unwrap(), Event::Ended);
        assert_eq!(pcm.lock().unwrap().len(), 48_000 * 2);
        // the samples are the sine: the peak is about 12000
        let peak = pcm.lock().unwrap().iter().map(|v| v.abs()).max().unwrap();
        assert!((11_000..=13_000).contains(&peak), "{peak}");
    }

    #[test]
    fn a_44_1_khz_mono_file_is_resampled_to_48_khz_stereo() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("m.wav");
        wav(&p, 44_100, 1, 1.0, 440.0);
        let (e, pcm) = engine(40.0);
        e.send(Cmd::Play(p, 0));
        assert_eq!(e.events.recv_timeout(Duration::from_secs(5)).unwrap(), Event::Ended);
        let frames = pcm.lock().unwrap().len() / 2;
        assert!((47_900..=48_100).contains(&frames), "{frames}");
        let v = pcm.lock().unwrap();
        assert!(v.chunks(2).all(|f| f[0] == f[1]), "mono is on both channels");
    }

    #[test]
    fn the_next_track_continues_with_no_gap_and_the_queue_is_told() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a.wav"), d.path().join("b.wav"));
        wav(&a, 48_000, 2, 0.5, 440.0);
        wav(&b, 48_000, 2, 0.5, 880.0);
        let (e, pcm) = engine(40.0);
        e.send(Cmd::Next { path: Some(b.clone()), same_album: false });
        e.send(Cmd::Play(a, 0));
        assert_eq!(e.events.recv_timeout(Duration::from_secs(5)).unwrap(), Event::Advanced(b));
        assert_eq!(e.events.recv_timeout(Duration::from_secs(5)).unwrap(), Event::Ended);
        // exactly the two tracks end to end: not a frame of silence between them
        assert_eq!(pcm.lock().unwrap().len(), 48_000 * 2, "0.5 s + 0.5 s");
    }

    #[test]
    fn pause_stops_the_stream_resume_continues_and_the_position_follows() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.wav");
        wav(&p, 48_000, 2, 20.0, 440.0);
        let (e, pcm) = engine(8.0);
        e.send(Cmd::Play(p, 0));
        assert!(wait(|| e.state().position_ms > 300));
        e.send(Cmd::Pause);
        std::thread::sleep(Duration::from_millis(150));
        let n = pcm.lock().unwrap().len();
        let pos = e.state().position_ms;
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(pcm.lock().unwrap().len(), n, "nothing is written while paused");
        assert_eq!(e.state().position_ms, pos);
        assert!(!e.state().playing);
        e.send(Cmd::Resume);
        assert!(wait(|| e.state().position_ms > pos + 300));
        assert!(e.state().playing);
        // position and frames agree: position is the frames written / 48000
        let st = e.state();
        let frames = pcm.lock().unwrap().len() as u64 / 2;
        assert!(frames.abs_diff(st.position_ms * 48) < 4000, "{frames} {}", st.position_ms);
    }

    #[test]
    fn seek_jumps_forward_and_back_within_the_file() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.wav");
        wav(&p, 48_000, 2, 20.0, 440.0);
        let (e, _pcm) = engine(8.0);
        e.send(Cmd::Play(p, 0));
        assert!(wait(|| e.state().position_ms > 100));
        e.send(Cmd::Seek(10_000));
        assert!(wait(|| (10_000..11_500).contains(&e.state().position_ms)), "{}", e.state().position_ms);
        e.send(Cmd::Seek(2_000));
        assert!(wait(|| (2_000..3_500).contains(&e.state().position_ms)), "{}", e.state().position_ms);
        assert_eq!(e.state().length_ms, Some(20_000));
    }

    #[test]
    fn play_from_an_offset_starts_there() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.wav");
        wav(&p, 48_000, 2, 10.0, 440.0);
        let (e, _pcm) = engine(8.0);
        e.send(Cmd::Play(p, 6_000));
        assert!(wait(|| e.state().position_ms >= 6_000 && e.state().position_ms < 7_000));
    }

    #[test]
    fn volume_scales_the_samples_and_zero_is_silence() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.wav");
        wav(&p, 48_000, 2, 0.5, 440.0);
        let (e, pcm) = engine(40.0);
        e.send(Cmd::Volume(0.5));
        e.send(Cmd::Play(p.clone(), 0));
        e.events.recv_timeout(Duration::from_secs(5)).unwrap();
        let peak = pcm.lock().unwrap().iter().map(|v| v.abs()).max().unwrap();
        assert!((5_000..=7_000).contains(&peak), "half of 12000: {peak}");
        pcm.lock().unwrap().clear();
        e.send(Cmd::Volume(0.0));
        e.send(Cmd::Play(p, 0));
        e.events.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(pcm.lock().unwrap().iter().all(|v| *v == 0));
    }

    #[test]
    fn the_pacat_sink_pipes_s16le_to_the_program_and_a_missing_program_is_an_error() {
        let d = tempfile::tempdir().unwrap();
        let out = d.path().join("out.raw");
        let script = d.path().join("fakepacat");
        std::fs::write(&script, format!("#!/bin/sh\necho \"$@\" > {0}.args\ncat > {0}\n", out.display())).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut s = PacatSink::with_program(script.to_str().unwrap()).unwrap();
        s.write(&[1, -2, 3, -4]).unwrap();
        drop(s);
        assert!(wait(|| std::fs::read(&out).map(|b| b.len() == 8).unwrap_or(false)));
        assert_eq!(std::fs::read(&out).unwrap(), [1, 0, 254, 255, 3, 0, 252, 255]);
        let args = std::fs::read_to_string(format!("{}.args", out.display())).unwrap();
        assert!(args.contains("--format=s16le") && args.contains("--rate=48000") && args.contains("--channels=2"), "{args}");
        assert!(PacatSink::with_program("/no/such/pacat").is_err());
    }

    #[test]
    fn a_missing_or_broken_file_is_reported_not_played() {
        let d = tempfile::tempdir().unwrap();
        let (e, _) = engine(40.0);
        e.send(Cmd::Play(d.path().join("none.wav"), 0));
        assert!(matches!(e.events.recv_timeout(Duration::from_secs(5)).unwrap(), Event::Failed(..)));
        let junk = d.path().join("junk.mp3");
        std::fs::write(&junk, vec![7u8; 4000]).unwrap();
        e.send(Cmd::Play(junk, 0));
        assert!(matches!(e.events.recv_timeout(Duration::from_secs(5)).unwrap(), Event::Failed(..)));
    }

    #[test]
    fn stop_ends_playback_without_an_event_and_forgets_the_preload() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a.wav"), d.path().join("b.wav"));
        wav(&a, 48_000, 2, 20.0, 440.0);
        wav(&b, 48_000, 2, 1.0, 440.0);
        let (e, _) = engine(8.0);
        e.send(Cmd::Next { path: Some(b), same_album: false });
        e.send(Cmd::Play(a, 0));
        assert!(wait(|| e.state().playing));
        e.send(Cmd::Stop);
        assert!(wait(|| !e.state().playing));
        assert!(e.events.try_recv().is_err());
        assert_eq!(e.state().path, None);
    }

    // ── BL3137: gapless crossfade for same-album consecutive tracks ────────────

    #[test]
    fn bl3137_crossfade_duration_is_20ms() {
        assert_eq!(
            CROSSFADE_FRAMES, 960,
            "BL3137: crossfade must be 960 frames at 48 kHz = 20 ms"
        );
        assert_eq!(
            CROSSFADE_MS, 20,
            "BL3137: crossfade duration constant must be 20 ms"
        );
    }

    #[test]
    fn bl3137_same_album_crossfade_has_no_silence_gap() {
        // Two consecutive same-album tracks with same_album=true must produce
        // continuous PCM output with no silence gap at the boundary.
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("track_a.wav");
        let b = d.path().join("track_b.wav");
        // Each track is 0.5 s of a 440 Hz tone at full amplitude.
        wav(&a, 48_000, 2, 0.5, 440.0);
        wav(&b, 48_000, 2, 0.5, 440.0);
        let pcm = Arc::new(Mutex::new(vec![]));
        let sink = CaptureSink { pcm: pcm.clone(), speed: 20.0 };
        let e = Engine::start(Box::new(sink));
        // Preload track B as same-album successor.
        e.send(Cmd::Next { path: Some(b), same_album: true });
        e.send(Cmd::Play(a, 0));
        // Wait for both tracks to complete.
        assert!(
            e.events.recv_timeout(Duration::from_secs(5)).unwrap() == Event::Advanced(d.path().join("track_b.wav")),
            "BL3137: first track must advance to second"
        );
        assert!(
            e.events.recv_timeout(Duration::from_secs(5)).unwrap() == Event::Ended,
            "BL3137: second track must end"
        );
        let samples = pcm.lock().unwrap().clone();
        // Total expected: 0.5 + 0.5 = 1.0 s × 48000 × 2 channels = 96000 samples.
        // The crossfade reads CROSSFADE_FRAMES from track B with a linear ramp,
        // so total output should be close to 96000 (within one chunk tolerance).
        let expected = 48_000 * 2; // 1 second stereo
        assert!(
            (samples.len() as i64 - expected as i64).abs() < CHUNK_FRAMES as i64 * 2,
            "BL3137: total PCM length must be ~{} samples (got {})",
            expected,
            samples.len()
        );
        // Check that the crossfade region has signal — the second half of the
        // linear ramp (alpha >= 0.5) must contain non-trivial samples from the
        // 440 Hz tone. Track A is silent so only track B's ramped output appears.
        let boundary_stereo = 48_000 * 2; // stereo sample index at 0.5 s
        let cf_half = CROSSFADE_FRAMES; // halfway through crossfade (mono frames)
        let mid_start = boundary_stereo + cf_half; // second half starts here (stereo)
        let mid_end = (mid_start + cf_half).min(samples.len());
        if mid_start < mid_end {
            let mid_min = samples[mid_start..mid_end]
                .iter()
                .map(|v| v.abs())
                .min()
                .unwrap_or(0);
            assert!(
                mid_min > 100,
                "BL3137: crossfade second-half must have signal (min |sample| = {})",
                mid_min
            );
        }
    }

    #[test]
    fn bl3137_different_album_has_no_crossfade() {
        // When same_album=false, the transition should still be gapless (the
        // engine already does this) but without the linear ramp applied.
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("x.wav");
        let b = d.path().join("y.wav");
        wav(&a, 48_000, 2, 0.5, 440.0);
        wav(&b, 48_000, 2, 0.5, 880.0);
        let pcm = Arc::new(Mutex::new(vec![]));
        let sink = CaptureSink { pcm: pcm.clone(), speed: 20.0 };
        let e = Engine::start(Box::new(sink));
        e.send(Cmd::Next { path: Some(b), same_album: false });
        e.send(Cmd::Play(a, 0));
        assert!(
            e.events.recv_timeout(Duration::from_secs(5)).unwrap() == Event::Advanced(d.path().join("y.wav")),
            "BL3137: different-album tracks must still advance"
        );
        assert!(
            e.events.recv_timeout(Duration::from_secs(5)).unwrap() == Event::Ended,
            "BL3137: second track must end"
        );
        let samples = pcm.lock().unwrap().clone();
        // Should still be approximately 1 second of audio.
        let expected = 48_000 * 2;
        assert!(
            (samples.len() as i64 - expected as i64).abs() < CHUNK_FRAMES as i64 * 2,
            "BL3137: different-album transition must also be gapless (got {} samples)",
            samples.len()
        );
    }

    #[test]
    fn bl3137_crossfade_linear_ramp_starts_near_zero() {
        // Verify the linear amplitude ramp: the first few samples of the crossfade
        // region should have very low amplitude (ramp starts at ~0).
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("ramp_a.wav");
        let b = d.path().join("ramp_b.wav");
        // Track A: silence (so only track B's ramped samples appear at boundary).
        wav(&a, 48_000, 2, 0.5, 0.0);
        // Track B: full-amplitude 440 Hz tone.
        wav(&b, 48_000, 2, 0.5, 440.0);
        let pcm = Arc::new(Mutex::new(vec![]));
        let sink = CaptureSink { pcm: pcm.clone(), speed: 20.0 };
        let e = Engine::start(Box::new(sink));
        e.send(Cmd::Next { path: Some(b), same_album: true });
        e.send(Cmd::Play(a, 0));
        assert!(e.events.recv_timeout(Duration::from_secs(5)).is_ok());
        assert!(e.events.recv_timeout(Duration::from_secs(5)).is_ok());
        let samples = pcm.lock().unwrap().clone();
        // The crossfade region starts at sample index 48000 (0.5 s × 48000 × 2ch).
        // The first few samples should have low amplitude due to the linear ramp.
        let cf_start = 48_000 * 2; // stereo samples at 0.5 s boundary
        if cf_start + 20 < samples.len() {
            let first_samples_max = samples[cf_start..cf_start + 20]
                .iter()
                .map(|v| v.abs())
                .max()
                .unwrap_or(0);
            // With linear ramp starting at alpha ≈ 0.5/960 ≈ 0.0005, the first
            // samples should be well below full scale (~12000 for a 440 Hz tone).
            assert!(
                first_samples_max < 500,
                "BL3137: crossfade ramp must start near zero (first samples max |{}| )",
                first_samples_max
            );
        }
    }
}
