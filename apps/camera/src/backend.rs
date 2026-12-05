//! The camera behind the window: frames for the preview, and video recording. `FfmpegCamera` drives a V4L2 device through ffmpeg (JPEG frames
//! on a pipe for the preview; when recording, one process writes the H.264 baseline + AAC MP4 and the same pipe for the preview); `Camera` is
//! the seam the window uses, so tests give it a fake.

use crate::v4l2;
use sankasi_camera::AudioCaptureConfig;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

/// One preview frame, RGB.
#[derive(Clone)]
pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub rgb: Vec<u8>,
}

pub trait Camera {
    /// The newest preview frame (None until the first arrives).
    fn latest_frame(&self) -> Option<Frame>;
    /// A frame arrived since the last call to `take_new` (the window redraws).
    fn take_new(&mut self) -> bool;
    /// Start writing an MP4 to `path` at about `bitrate_bps`; the preview goes on.
    fn start_recording(&mut self, path: &Path, bitrate_bps: u64) -> Result<(), String>;
    /// Stop and finish the file (its trailer is written).
    fn stop_recording(&mut self) -> Result<(), String>;
    /// Bytes written to the recording so far.
    fn recording_bytes(&self) -> u64;
    /// The recording ended by itself (ffmpeg reached its duration or size limit).
    fn recording_ended(&mut self) -> bool;
    /// The frame sizes the camera offers, largest first (VIDIOC_ENUM_FRAMESIZES). Empty when it does not say.
    fn modes(&self) -> Vec<(u32, u32)> {
        Vec::new()
    }
    /// The size the preview and the photos are at now.
    fn resolution(&self) -> (u32, u32) {
        (0, 0)
    }
    /// Change the size (the preview restarts). Not while recording.
    fn set_resolution(&mut self, _w: u32, _h: u32) -> Result<(), String> {
        Err("this camera has one size".into())
    }
    /// Whether the next recording captures the microphone (the permission is granted).
    fn set_audio(&mut self, _enabled: bool) {}
}

/// Cameras on this computer: the capture nodes of `/dev/video*` (the first node of each device; the others are metadata).
pub fn list_devices() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir("/dev") else { return out };
    let mut names: Vec<String> = rd.flatten().filter_map(|e| e.file_name().to_str().map(String::from)).filter(|n| n.starts_with("video")).collect();
    names.sort_by_key(|n| n[5..].parse::<u32>().unwrap_or(u32::MAX));
    for n in names {
        let index = std::fs::read_to_string(format!("/sys/class/video4linux/{n}/index")).ok().and_then(|s| s.trim().parse::<u32>().ok()).unwrap_or(0);
        if index == 0 {
            let p = PathBuf::from("/dev").join(n);
            // V4L2_CAP_VIDEO_CAPTURE: a node the driver says does not capture video is not a camera (Some(false)); one that does not
            // answer is kept (the open decides)
            if v4l2::query_captures_video(&p) != Some(false) {
                out.push(p);
            }
        }
    }
    out
}

/// ffmpeg's arguments: the V4L2 device at `size`; the preview as JPEG frames (15 a second) on stdout; when `record` is `(file, bitrate)`
/// also the H.264 baseline MP4, with the microphone as AAC-LC (128 kbps, stereo, 48 kHz) when `audio` captures.
pub fn ffmpeg_args(device: &Path, size: (u32, u32), record: Option<(&Path, u64)>, audio: Option<&AudioCaptureConfig>) -> Vec<String> {
    let s = |v: &str| v.to_string();
    let mut a: Vec<String> = ["-hide_banner", "-loglevel", "error", "-f", "v4l2", "-framerate", "30", "-video_size"].iter().map(|v| s(v)).collect();
    a.push(format!("{}x{}", size.0, size.1));
    if size.0 >= 1280 {
        // raw frames at these sizes are a few a second on most USB cameras; the compressed stream keeps 30
        a.extend(["-input_format", "mjpeg"].map(s));
    }
    a.extend(["-i".to_string(), device.to_string_lossy().into_owned()]);
    let capture = audio.filter(|c| c.should_capture());
    match record {
        None => a.extend(["-vf", "fps=15", "-f", "image2pipe", "-c:v", "mjpeg", "-q:v", "6", "pipe:1"].map(s)),
        Some((path, bitrate)) => {
            if let Some(c) = capture {
                let source = if c.source == sankasi_camera::DEFAULT_PULSE_SOURCE { "default" } else { c.source.as_str() };
                a.extend(["-f", "pulse", "-i", source].map(s));
            }
            a.extend(["-filter_complex", "[0:v]split=2[r][p];[p]fps=15[pp]", "-map", "[r]", "-c:v", "libx264", "-profile:v", "baseline", "-pix_fmt", "yuv420p"].map(s));
            a.extend(["-b:v".to_string(), bitrate.to_string(), "-maxrate".to_string(), sankasi_camera::MAX_BITRATE_BPS.to_string(), "-bufsize".to_string(), sankasi_camera::MAX_BITRATE_BPS.to_string()]);
            if let Some(c) = capture {
                a.extend(["-map".to_string(), "1:a".to_string(), "-c:a".to_string(), c.codec.clone(), "-b:a".to_string(), c.bitrate_bps.to_string(), "-ar".to_string(), c.sample_rate_hz.to_string(), "-ac".to_string(), c.channels.to_string()]);
            }
            // the limits: 30 minutes, 4 GB (ffmpeg stops and writes the trailer)
            a.extend(["-t".to_string(), sankasi_camera::MAX_RECORDING_DURATION_SECS.to_string(), "-fs".to_string(), sankasi_camera::MAX_RECORDING_FILE_SIZE_BYTES.to_string()]);
            a.extend(["-f", "mp4"].map(s));
            a.push(path.to_string_lossy().into_owned());
            a.extend(["-map", "[pp]", "-f", "image2pipe", "-c:v", "mjpeg", "-q:v", "6", "pipe:1"].map(s));
        }
    }
    a
}

fn ffmpeg_program() -> String {
    std::env::var("SANKASI_FFMPEG").unwrap_or_else(|_| "ffmpeg".into())
}

/// Split JPEG frames out of a byte stream (each starts FF D8 and ends FF D9).
pub struct JpegSplitter {
    buf: Vec<u8>,
}

impl JpegSplitter {
    pub fn new() -> Self {
        JpegSplitter { buf: Vec::new() }
    }

    /// Feed bytes; the complete frames so far come back.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        self.buf.extend_from_slice(bytes);
        let mut frames = Vec::new();
        loop {
            let Some(start) = self.buf.windows(2).position(|w| w == [0xFF, 0xD8]) else {
                // a lone 0xFF at the end may be the first half of the next marker
                let keep = self.buf.last() == Some(&0xFF);
                self.buf.clear();
                if keep {
                    self.buf.push(0xFF);
                }
                break;
            };
            let Some(end) = self.buf[start + 2..].windows(2).position(|w| w == [0xFF, 0xD9]) else {
                self.buf.drain(..start);
                break;
            };
            let stop = start + 2 + end + 2;
            frames.push(self.buf[start..stop].to_vec());
            self.buf.drain(..stop);
        }
        frames
    }
}

struct Shared {
    latest: Option<Frame>,
    fresh: bool,
    /// the process behind the pipe ended
    ended: bool,
}

pub struct FfmpegCamera {
    device: PathBuf,
    shared: Arc<Mutex<Shared>>,
    child: Option<Child>,
    recording: Option<PathBuf>,
    size: (u32, u32),
    modes: Vec<(u32, u32)>,
    audio: AudioCaptureConfig,
}

impl FfmpegCamera {
    pub fn open(device: &Path) -> Result<FfmpegCamera, String> {
        let modes = v4l2::query_modes(device);
        // 1280 x 720 when the camera has it, else the largest size under it, else the smallest it has
        let size = modes.iter().copied().find(|&m| m == (1280, 720)).or_else(|| modes.iter().copied().find(|&(w, _)| w <= 1280)).or_else(|| modes.last().copied()).unwrap_or((1280, 720));
        let mut c = FfmpegCamera { device: device.to_path_buf(), shared: Arc::new(Mutex::new(Shared { latest: None, fresh: false, ended: false })), child: None, recording: None, size, modes, audio: AudioCaptureConfig::new(false) };
        c.spawn(None, 0)?;
        Ok(c)
    }

    fn spawn(&mut self, record: Option<&Path>, bitrate: u64) -> Result<(), String> {
        self.kill();
        let mut cmd = Command::new(ffmpeg_program());
        cmd.args(ffmpeg_args(&self.device, self.size, record.map(|p| (p, bitrate)), Some(&self.audio)));
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = cmd.spawn().map_err(|e| format!("could not start ffmpeg: {e}"))?;
        let mut out = child.stdout.take().ok_or("no pipe")?;
        let shared = self.shared.clone();
        shared.lock().unwrap().ended = false;
        std::thread::spawn(move || {
            let mut split = JpegSplitter::new();
            let mut buf = vec![0u8; 64 * 1024];
            while let Ok(n) = out.read(&mut buf) {
                if n == 0 {
                    break;
                }
                for f in split.push(&buf[..n]) {
                    if let Ok(img) = image::load_from_memory_with_format(&f, image::ImageFormat::Jpeg) {
                        let rgb = img.to_rgb8();
                        let (w, h) = rgb.dimensions();
                        let mut s = shared.lock().unwrap();
                        s.latest = Some(Frame { w, h, rgb: rgb.into_raw() });
                        s.fresh = true;
                    }
                }
            }
            shared.lock().unwrap().ended = true;
        });
        self.child = Some(child);
        Ok(())
    }

    fn kill(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Drop for FfmpegCamera {
    fn drop(&mut self) {
        if self.recording.is_some() {
            let _ = self.stop_recording();
        }
        self.kill();
    }
}

impl Camera for FfmpegCamera {
    fn latest_frame(&self) -> Option<Frame> {
        self.shared.lock().unwrap().latest.clone()
    }

    fn take_new(&mut self) -> bool {
        std::mem::take(&mut self.shared.lock().unwrap().fresh)
    }

    fn start_recording(&mut self, path: &Path, bitrate_bps: u64) -> Result<(), String> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        self.spawn(Some(path), bitrate_bps)?;
        self.recording = Some(path.to_path_buf());
        Ok(())
    }

    fn stop_recording(&mut self) -> Result<(), String> {
        let Some(mut child) = self.child.take() else { return Ok(()) };
        // "q" makes ffmpeg finish the file: the trailer is written before it exits
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(b"q\n");
        }
        let _ = child.wait();
        self.recording = None;
        let device = self.device.clone();
        let _ = device;
        // the preview goes on
        self.spawn(None, 0)
    }

    fn recording_bytes(&self) -> u64 {
        self.recording.as_ref().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len()).unwrap_or(0)
    }

    fn recording_ended(&mut self) -> bool {
        self.recording.is_some() && std::mem::take(&mut self.shared.lock().unwrap().ended)
    }

    fn modes(&self) -> Vec<(u32, u32)> {
        self.modes.clone()
    }

    fn resolution(&self) -> (u32, u32) {
        self.size
    }

    fn set_resolution(&mut self, w: u32, h: u32) -> Result<(), String> {
        if self.recording.is_some() {
            return Err("the size cannot change while recording".into());
        }
        if !self.modes.is_empty() && !self.modes.contains(&(w, h)) {
            return Err(format!("the camera has no {w} x {h} mode"));
        }
        let before = self.size;
        self.size = (w, h);
        // a frame of the old size must not be taken for the new one
        {
            let mut s = self.shared.lock().unwrap();
            s.latest = None;
            s.fresh = false;
        }
        self.spawn(None, 0).map_err(|e| {
            self.size = before;
            e
        })
    }

    fn set_audio(&mut self, enabled: bool) {
        self.audio.enabled = enabled;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg(w: u32, h: u32, v: u8) -> Vec<u8> {
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80).encode(&vec![v; (w * h * 3) as usize], w, h, image::ExtendedColorType::Rgb8).unwrap();
        out
    }

    #[test]
    fn jpeg_frames_are_split_out_of_a_byte_stream_in_any_chunking() {
        let a = jpeg(16, 12, 40);
        let b = jpeg(32, 24, 200);
        let mut all = a.clone();
        all.extend(&b);
        for chunk in [1usize, 7, 64, all.len()] {
            let mut s = JpegSplitter::new();
            let mut got = Vec::new();
            for c in all.chunks(chunk) {
                got.extend(s.push(c));
            }
            assert_eq!(got, vec![a.clone(), b.clone()], "chunks of {chunk}");
        }
    }

    #[test]
    fn a_camera_process_that_writes_frames_gives_the_preview_and_recording_starts_and_stops_it() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        // a stand-in ffmpeg: writes three frames to its output pipe, and when recording writes the file it was given
        let (f1, f2) = (d.path().join("f1.jpg"), d.path().join("f2.jpg"));
        std::fs::write(&f1, jpeg(64, 36, 90)).unwrap();
        std::fs::write(&f2, jpeg(64, 36, 160)).unwrap();
        let script = d.path().join("fake-ffmpeg");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nfor a in \"$@\"; do case \"$a\" in *.mp4) out=\"$a\";; esac; done\nif [ -n \"$out\" ]; then echo MP4-DATA > \"$out\"; fi\ncat {} {} {}\nread line\nexit 0\n",
                f1.display(), f2.display(), f2.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        // a freshly written script may be briefly busy: wait for it
        std::thread::sleep(std::time::Duration::from_millis(100));
        // the program is named by the environment: set before the camera is opened (single test thread uses it)
        // SAFETY: tests of this module run one at a time on this variable
        unsafe { std::env::set_var("SANKASI_FFMPEG", &script) };
        let mut cam = FfmpegCamera::open(Path::new("/dev/video0")).unwrap();
        let mut got = None;
        for _ in 0..100 {
            if cam.take_new() {
                got = cam.latest_frame();
                if got.as_ref().is_some_and(|f| f.rgb[0] > 100) {
                    break;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let f = got.expect("a preview frame");
        assert_eq!((f.w, f.h), (64, 36));
        // recording: the file appears, its bytes are counted, stopping finishes it and the preview restarts
        let path = d.path().join("Videos/Camera/VID_20261130_094107.mp4");
        cam.start_recording(&path, 8_000_000).unwrap();
        for _ in 0..100 {
            if path.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(path.exists(), "the recording file was created in its folder");
        assert!(cam.recording_bytes() > 0);
        cam.stop_recording().unwrap();
        assert_eq!(cam.recording_bytes(), 0, "no recording now");
        assert_eq!(std::fs::read_to_string(&path).unwrap().trim(), "MP4-DATA");
        unsafe { std::env::remove_var("SANKASI_FFMPEG") };
    }

    #[test]
    fn the_preview_command_is_the_device_at_the_chosen_size_and_the_recording_adds_h264_and_aac_from_the_microphone() {
        let dev = Path::new("/dev/video0");
        let has = |a: &[String], seq: &[&str]| a.windows(seq.len()).any(|w| w.iter().zip(seq).all(|(x, y)| x == y));
        let p = ffmpeg_args(dev, (1920, 1080), None, None);
        assert!(has(&p, &["-video_size", "1920x1080"]) && has(&p, &["-input_format", "mjpeg"]), "1080p is asked for compressed: {p:?}");
        assert!(!ffmpeg_args(dev, (640, 480), None, None).iter().any(|x| x == "-input_format"), "small sizes keep the driver's default");
        assert!(has(&p, &["-vf", "fps=15"]) && !p.iter().any(|x| x.contains("scale")), "full-size frames, no downscale: a photo is the preview's size");
        let mic = AudioCaptureConfig::new(true);
        let r = ffmpeg_args(dev, (1280, 720), Some((Path::new("/v/VID.mp4"), 8_000_000)), Some(&mic));
        assert!(has(&r, &["-f", "pulse", "-i", "default"]), "the default microphone: {r:?}");
        assert!(has(&r, &["-map", "1:a", "-c:a", "aac", "-b:a", "128000", "-ar", "48000", "-ac", "2"]), "AAC-LC 128 kbps stereo 48 kHz: {r:?}");
        assert!(has(&r, &["-c:v", "libx264", "-profile:v", "baseline"]) && has(&r, &["-b:v", "8000000"]));
        assert!(has(&r, &["-t", "1800"]) && r.iter().any(|x| x == "/v/VID.mp4"), "30 minutes and the file");
        assert_eq!(r.last().map(String::as_str), Some("pipe:1"), "the preview goes on");
        // no microphone permission, or muted: video only, no audio input or stream
        let mut muted = AudioCaptureConfig::new(true);
        muted.toggle_mute();
        for c in [Some(&AudioCaptureConfig::new(false)), Some(&muted), None] {
            let v = ffmpeg_args(dev, (1280, 720), Some((Path::new("/v/VID.mp4"), 8_000_000)), c);
            assert!(!v.iter().any(|x| x == "pulse" || x == "aac" || x == "1:a"), "{v:?}");
        }
    }

    #[test]
    fn video_devices_are_listed_in_order() {
        let l = list_devices();
        let mut sorted = l.clone();
        sorted.sort_by_key(|p| p.to_string_lossy()[10..].parse::<u32>().unwrap_or(u32::MAX));
        assert_eq!(l, sorted);
    }
}
