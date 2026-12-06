//! BL2841: real microphone samples for the prompt's level meter. The host that draws the dialog (not the app) opens the default
//! input only while the dialog is visible, reads 16-bit mono samples, and turns every 50 ms block into a level with
//! `first_use::meter_level`. Closing the dialog stops the recorder, so the input is open for no longer than the question.
//!
//! The recorder is `parec` (pipewire-pulse) or PipeWire's own `pw-record`, the same two tools Settings' Sound pane meters with;
//! tests start any program that writes raw s16le samples to stdout.
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};

/// The input level 0..1 of a block of 16-bit samples: RMS in decibels, -60 dB (and below) is 0 and full scale is 1.
pub fn meter_level(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let ms = samples.iter().map(|s| (*s as f64 / 32768.0).powi(2)).sum::<f64>() / samples.len() as f64;
    if ms <= 0.0 {
        return 0.0;
    }
    let db = 10.0 * ms.log10();
    (((db + 60.0) / 60.0).clamp(0.0, 1.0)) as f32
}

/// The accent fill's width inside a track `track_w` px wide.
pub fn meter_fill_px(level: f32, track_w: u32) -> u32 {
    (level.clamp(0.0, 1.0) * track_w as f32).round() as u32
}

/// The meter runs only while the dialog is visible: hidden, it takes no samples and the input stays closed.
#[derive(Debug, Default)]
pub struct MicMeter {
    visible: bool,
}

impl MicMeter {
    pub fn show(&mut self) {
        self.visible = true;
    }
    pub fn hide(&mut self) {
        self.visible = false;
    }
    /// True while the capture stream feeding the meter should be open.
    pub fn listening(&self) -> bool {
        self.visible
    }
    pub fn feed(&mut self, samples: &[i16]) -> Option<f32> {
        self.visible.then(|| meter_level(samples))
    }
}

/// Samples per level reading: 50 ms at 16 kHz.
pub const BLOCK_SAMPLES: usize = 800;

/// A running recorder and the levels it produced.
pub struct MicInput {
    child: Child,
    rx: Receiver<f32>,
    latest: Arc<Mutex<Option<f32>>>,
}

impl MicInput {
    /// Start any program that writes raw little-endian 16-bit mono samples to stdout.
    pub fn start(program: &str, args: &[&str]) -> Result<MicInput, String> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("{program}: {e}"))?;
        let mut out = child.stdout.take().ok_or("no recorder output")?;
        let (tx, rx) = channel();
        let latest = Arc::new(Mutex::new(None));
        let seen = latest.clone();
        std::thread::Builder::new()
            .name("mic-meter".into())
            .spawn(move || {
                let mut bytes = vec![0u8; BLOCK_SAMPLES * 2];
                loop {
                    // one block at a time: a short read waits for the rest, the end of the stream ends the thread
                    if out.read_exact(&mut bytes).is_err() {
                        break;
                    }
                    let samples: Vec<i16> = bytes.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
                    let level = meter_level(&samples);
                    *seen.lock().unwrap() = Some(level);
                    if tx.send(level).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(MicInput { child, rx, latest })
    }

    /// The default source through `parec`, or `pw-record` when pipewire-pulse is not installed.
    pub fn start_default() -> Result<MicInput, String> {
        let have = |p: &str| Command::new(p).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
        if have("parec") {
            MicInput::start("parec", &["--raw", "--format=s16le", "--rate=16000", "--channels=1", "--device=@DEFAULT_SOURCE@", "--latency-msec=50"])
        } else {
            MicInput::start("pw-record", &["--raw", "--format", "s16", "--rate", "16000", "--channels", "1", "--latency", "50ms", "-"])
        }
    }

    /// The newest level since the last call, if any block came in.
    pub fn level(&self) -> Option<f32> {
        let mut last = None;
        while let Ok(l) = self.rx.try_recv() {
            last = Some(l);
        }
        last.or(*self.latest.lock().unwrap())
    }

    /// Wait up to `ms` for the next level.
    pub fn next_level(&self, ms: u64) -> Option<f32> {
        self.rx.recv_timeout(std::time::Duration::from_millis(ms)).ok()
    }

    /// Stop the recorder and wait for it to exit.
    pub fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// True while the recorder process runs.
    pub fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for MicInput {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The prompt's meter end to end: the input is open exactly while the dialog is visible.
impl std::fmt::Debug for MicPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "MicPreview({})", if self.listening() { "listening" } else { "closed" })
    }
}

pub struct MicPreview {
    meter: MicMeter,
    input: Option<MicInput>,
    open: Box<dyn Fn() -> Result<MicInput, String> + Send>,
}

impl MicPreview {
    /// `open` starts the recorder (`MicInput::start_default` in production).
    pub fn new(open: impl Fn() -> Result<MicInput, String> + Send + 'static) -> MicPreview {
        MicPreview { meter: MicMeter::default(), input: None, open: Box::new(open) }
    }

    /// The dialog is on screen: open the input. An input that will not open leaves the meter at nothing, never an error dialog.
    pub fn show(&mut self) {
        self.meter.show();
        if self.input.is_none() {
            self.input = (self.open)().ok();
        }
    }

    /// The dialog is gone: the recorder is stopped and the input is closed.
    pub fn hide(&mut self) {
        self.meter.hide();
        self.input = None;
    }

    pub fn listening(&self) -> bool {
        self.meter.listening() && self.input.is_some()
    }

    /// The level to draw now (0 to 1): None while hidden or when nothing has been heard yet.
    pub fn level(&self) -> Option<f32> {
        if !self.meter.listening() {
            return None;
        }
        self.input.as_ref().and_then(|i| i.level())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAP: u64 = 1000;

    #[test]
    fn silence_reads_zero_and_noise_reads_loud_within_one_block_of_samples() {
        let mut quiet = MicInput::start("sh", &["-c", "head -c 640000 /dev/zero"]).unwrap();
        assert_eq!(quiet.next_level(CAP), Some(0.0));
        quiet.stop();
        let mut loud = MicInput::start("sh", &["-c", "head -c 640000 /dev/urandom"]).unwrap();
        let level = loud.next_level(CAP).expect("a level within a second");
        assert!(level > 0.9, "white noise is near full scale: {level}");
        loud.stop();
    }

    #[test]
    fn a_missing_recorder_is_an_error_and_stop_ends_the_process() {
        assert!(MicInput::start("/nonexistent/recorder", &[]).is_err());
        let mut m = MicInput::start("sh", &["-c", "cat /dev/zero"]).unwrap();
        assert!(m.running());
        m.stop();
        assert!(!m.running(), "stop ended the recorder");
    }

    #[test]
    fn the_input_is_open_only_while_the_dialog_is_visible() {
        let opened = Arc::new(Mutex::new(0u32));
        let count = opened.clone();
        let mut p = MicPreview::new(move || {
            *count.lock().unwrap() += 1;
            MicInput::start("sh", &["-c", "cat /dev/urandom"])
        });
        assert!(!p.listening() && p.level().is_none(), "hidden: no input, no level");
        assert_eq!(*opened.lock().unwrap(), 0);
        p.show();
        p.show();
        assert_eq!(*opened.lock().unwrap(), 1, "shown twice, opened once");
        assert!(p.listening());
        let t0 = std::time::Instant::now();
        let mut level = None;
        while level.is_none() && t0.elapsed() < std::time::Duration::from_secs(2) {
            level = p.level();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(level.unwrap_or(0.0) > 0.9, "the meter follows the sound: {level:?}");
        p.hide();
        assert!(!p.listening() && p.level().is_none(), "hidden: the recorder is closed");
        // an input that will not open leaves a silent meter, not a failure
        let mut broken = MicPreview::new(|| MicInput::start("/nonexistent/recorder", &[]));
        broken.show();
        assert!(!broken.listening() && broken.level().is_none());
    }
}
