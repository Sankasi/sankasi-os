//! Live Sound-pane feedback. Audio samples are reduced to peaks in memory;
//! capture and playback processes belong to this pane and stop when it leaves.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::sound::SoundState;
use sankasi_toolkit::controls::Tween;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    io::Read,
    process::{Child, Stdio},
    sync::{mpsc, Arc, Mutex},
    thread::JoinHandle,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Playback {
    Idle,
    Playing,
    Finished,
    Stopped,
    Failed,
}
struct OwnedChild(Child);
impl OwnedChild {
    fn stop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}
impl Drop for OwnedChild {
    fn drop(&mut self) {
        self.stop();
    }
}
#[derive(Default)]
pub(crate) struct PcmPeak {
    tail: Vec<u8>,
    peak: f32,
    samples: usize,
}
impl PcmPeak {
    /// Decode float32 little-endian mono in 50ms windows, preserving partial
    /// samples across pipe reads. Gain is deliberately not a meter input.
    pub(crate) fn feed(&mut self, bytes: &[u8], mut emit: impl FnMut(u8)) {
        self.tail.extend_from_slice(bytes);
        let complete = self.tail.len() / 4 * 4;
        #[allow(clippy::manual_is_multiple_of)]
        for sample in self.tail[..complete].as_chunks::<4>().0 {
            let value = f32::from_le_bytes(*sample);
            if value.is_finite() {
                self.peak = self.peak.max(value.abs().min(1.0));
            }
            self.samples += 1;
            if self.samples == 800 {
                emit((self.peak * 100.0).round() as u8);
                self.samples = 0;
                self.peak = 0.0;
            }
        }
        self.tail.drain(..complete);
    }
}
struct Capture {
    child: OwnedChild,
    reader: Option<JoinHandle<()>>,
    peak: Arc<Mutex<Option<(u8, Instant)>>>,
    /// BL9615: the acknowledged device id this capture was started against.
    /// The runtime only starts a capture from the backend-acknowledged default
    /// and restarts it when that changes, so the recorded source always
    /// identifies the same device as the selection marker.
    target: Option<String>,
}
impl Capture {
    /// BL4889: `monitor` captures the default sink's monitor (what plays) instead of
    /// the default source (the microphone); the stream is named accordingly so the
    /// per-app volume list can exclude it.
    fn start(monitor: bool, target: Option<String>) -> Result<Self, String> {
        let name = if monitor { crate::sound::OUTPUT_METER_NAME } else { crate::sound::INPUT_METER_NAME };
        // BL2117: PipeWire's own recorder when parec (pipewire-pulse) is not installed; it records the default source too
        let mut command = if crate::service_cli::available("parec") {
            let mut c = crate::service_cli::command("parec");
            c.args([
                "--raw",
                "--format=float32le",
                "--rate=16000",
                "--channels=1",
                if monitor { "--device=@DEFAULT_MONITOR@" } else { "--device=@DEFAULT_SOURCE@" },
                "--latency-msec=50",
            ])
            .arg(format!("--client-name={name}"))
            .arg(format!("--stream-name={name}"));
            c
        } else {
            let mut c = crate::service_cli::command("pw-record");
            c.args(["--raw", "--format", "f32", "--latency", "50ms"]);
            if monitor {
                // BL4889: the sink's monitor is the capture target; the placeholder resolves on the server side
                c.arg("--target=@DEFAULT_AUDIO_SINK@");
            }
            // BL9768: -P must sit right before its properties: after `-P --target=...` pw-record took --target as the
            // properties and wrote the sink monitor to a file named "{ application.name=... }" in the working directory
            c.arg("-P").arg(format!("{{ application.name=\"{n}\" node.name=\"{n}\" }}", n = name))
                .arg("-");
            c
        };
        // BL9778: the recorder dies with Settings however Settings ends (an exit or a crash runs no Drop): PC5 had a
        // "Sankasi Settings output meter" pw-record running 3 h after Settings had gone, keeping the sink's monitor busy.
        // Started from the UI thread, which lives as long as the process.
        {
            use std::os::unix::process::CommandExt;
            let parent = std::process::id() as libc::pid_t;
            unsafe {
                command.pre_exec(move || {
                    libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                    if libc::getppid() != parent {
                        libc::_exit(0);
                    }
                    Ok(())
                });
            }
        }
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut stdout = child.stdout.take().unwrap();
        let peak = Arc::new(Mutex::new(None));
        let peak_out = peak.clone();
        let reader = std::thread::spawn(move || {
            let mut decoder = PcmPeak::default();
            let mut bytes = [0u8; 3200];
            loop {
                match stdout.read(&mut bytes) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => decoder.feed(&bytes[..n], |value| {
                        *peak_out.lock().unwrap() = Some((value, Instant::now()))
                    }),
                }
            }
        });
        Ok(Self {
            child: OwnedChild(child),
            reader: Some(reader),
            peak,
            target,
        })
    }
    fn level(&self, now: Instant) -> u8 {
        self.peak
            .lock()
            .unwrap()
            .filter(|(_, at)| now.saturating_duration_since(*at) < Duration::from_millis(150))
            .map(|(value, _)| value)
            .unwrap_or(0)
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.child.stop();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}
struct Runtime {
    active: bool,
    state: Option<SoundState>,
    revision: u64,
    reading: Option<(u64, mpsc::Receiver<SoundState>)>,
    next_read: Option<Instant>,
    capture: Option<Capture>,
    input: Option<String>,
    retry_capture: Option<Instant>,
    /// BL4889: the default sink's monitor capture, for the output level meter.
    output_capture: Option<Capture>,
    output_retry: Option<Instant>,
    player: Option<OwnedChild>,
    fallback: bool,
    playback: Playback,
    clear_status: Option<Instant>,
    /// BL1969: when the tone ends on a fake sink (a real player is a child that exits)
    tone_until: Option<Instant>,
    /// BL1969: why the last test tone failed, in words
    error: Option<String>,
    /// BL9168: which channel (0=left, 1=right) is currently playing, if any.
    active_channel: Option<u8>,
    /// BL9485: mic test lifecycle — when the current test started (None = idle).
    mic_test_started: Option<Instant>,
    /// BL9485: peak input level observed during the current mic test run.
    mic_test_peak: u8,
    /// BL9485: result of the most recently completed mic test (cleared on next start).
    mic_test_result: Option<MicTestResult>,
    /// BL9485: when to clear the mic test result display (2 s after stop).
    mic_test_clear: Option<Instant>,
    /// BL9615: the input device the person clicked, waiting for the audio
    /// service to confirm it as the default (id, when requested). The marker,
    /// the Input Volume control and the capture stay on the acknowledged
    /// device until the backend read reports this id.
    input_pending: Option<(String, Instant)>,
    /// BL9615: the last input selection that failed or was never confirmed
    /// (device id, reason) — the row shows it as an 11 px error line.
    input_error: Option<(String, String)>,
}

/// BL9485: outcome of a mic test run — distinguishes detected input from silence.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MicTestResult {
    /// Input was detected above the silence threshold during the test.
    Detected,
    /// No significant input was detected; the microphone may be muted or absent.
    Silence,
}

impl Default for Runtime {
    fn default() -> Self {
        Self {
            active: false,
            state: None,
            revision: 0,
            reading: None,
            next_read: None,
            capture: None,
            input: None,
            retry_capture: None,
            output_capture: None,
            output_retry: None,
            player: None,
            fallback: false,
            playback: Playback::Idle,
            clear_status: None,
            tone_until: None,
            error: None,
            active_channel: None,
            mic_test_started: None,
            mic_test_peak: 0,
            mic_test_result: None,
            mic_test_clear: None,
            input_pending: None,
            input_error: None,
        }
    }
}
impl Runtime {
    fn invalidate(&mut self) {
        self.revision += 1;
        self.next_read = None;
    }
    fn stop(&mut self) {
        *self = Self::default();
    }
    fn poll(&mut self, visible: bool, now: Instant) {
        if !visible {
            self.stop();
            return;
        }
        self.active = true;
        #[cfg(test)]
        if let Some(fake) = crate::sound::fake_backend() {
            self.state = Some(fake.get_state());
        }
        if let Some((revision, rx)) = &self.reading {
            match rx.try_recv() {
                Ok(state) => {
                    if *revision == self.revision {
                        self.state = Some(state);
                    }
                    self.reading = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.reading = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let use_worker = {
            #[cfg(test)]
            {
                crate::sound::fake_backend().is_none()
            }
            #[cfg(not(test))]
            {
                true
            }
        };
        if use_worker && self.reading.is_none() && self.next_read.is_none_or(|at| now >= at) {
            let (tx, rx) = mpsc::channel();
            #[cfg(test)]
            let env = crate::service_cli::test_env();
            std::thread::spawn(move || {
                #[cfg(test)]
                crate::service_cli::set_test_env(env);
                let _ = tx.send(crate::sound::get_state());
            });
            self.reading = Some((self.revision, rx));
            self.next_read = Some(now + Duration::from_millis(200));
        }
        // BL9615: a pending input selection is acknowledged only when the
        // backend read reports it as the default. Until then the marker, the
        // Input Volume control and the capture stay on the acknowledged device;
        // a request the service never confirms becomes an error line, not a
        // silent lie.
        if let Some((pending_id, since)) = self.input_pending.clone() {
            let acked = self.state.as_ref().and_then(|s| s.default_input.clone());
            if acked.as_deref() == Some(pending_id.as_str()) {
                self.input_pending = None;
                self.input_error = None;
            } else if now.saturating_duration_since(since) >= Duration::from_secs(2) {
                self.input_pending = None;
                self.input_error = Some((pending_id, "the audio service did not confirm the selection".into()));
            }
        }
        // an error clears itself once the backend reports that device as the default
        if let Some((err_id, _)) = &self.input_error {
            if self.state.as_ref().and_then(|s| s.default_input.as_deref()) == Some(err_id.as_str()) {
                self.input_error = None;
            }
        }
        let input = self.state.as_ref().and_then(|s| s.default_input.clone());
        if input != self.input {
            self.capture = None;
            self.input = input;
            self.retry_capture = None;
        }
        if let Some(capture) = self.capture.as_mut() {
            if capture.child.0.try_wait().ok().flatten().is_some()
                || capture.reader.as_ref().is_some_and(|r| r.is_finished())
            {
                self.capture = None;
                self.retry_capture = Some(now + Duration::from_secs(2));
            }
        }
        let capture_allowed = {
            #[cfg(test)]
            {
                crate::tenv::var("SANKASI_TEST_SERVICE_PAREC").is_ok() || crate::service_cli::has_test_env()
            }
            #[cfg(not(test))]
            {
                true
            }
        };
        if capture_allowed
            && self.input.is_some()
            && self.capture.is_none()
            && self.retry_capture.is_none_or(|at| now >= at)
        {
            self.capture = Capture::start(false, self.input.clone()).ok();
            self.retry_capture = Some(now + Duration::from_secs(2));
        }
        // BL4889: the output meter listens to the default sink's monitor; it starts
        // when a sink exists and restarts like the input meter when it dies.
        let output_allowed = {
            #[cfg(test)]
            {
                crate::tenv::var("SANKASI_TEST_SERVICE_PAREC").is_ok() || crate::service_cli::has_test_env()
            }
            #[cfg(not(test))]
            {
                true
            }
        };
        let has_output = self.state.as_ref().is_some_and(|s| s.default_output.is_some());
        if let Some(out) = self.output_capture.as_mut() {
            if out.child.0.try_wait().ok().flatten().is_some()
                || out.reader.as_ref().is_some_and(|r| r.is_finished())
            {
                self.output_capture = None;
                self.output_retry = Some(now + Duration::from_secs(2));
            }
        }
        if output_allowed
            && has_output
            && self.output_capture.is_none()
            && self.output_retry.is_none_or(|at| now >= at)
        {
            self.output_capture = Capture::start(true, None).ok();
            self.output_retry = Some(now + Duration::from_secs(2));
        }
        if let Some(player) = self.player.as_mut() {
            match player.0.try_wait() {
                Ok(Some(status)) if status.success() => self.finish(Playback::Finished, now),
                Ok(Some(_)) | Err(_) if !self.fallback => {
                    self.player = None;
                    self.fallback = true;
                    match spawn_player(true) {
                        Ok(child) => self.player = Some(child),
                        Err(_) => self.finish(Playback::Failed, now),
                    }
                }
                Ok(Some(_)) | Err(_) => {
                    self.error = Some("the audio player stopped with an error".into());
                    self.finish(Playback::Failed, now)
                }
                Ok(None) => {}
            }
        }
        if self.tone_until.is_some_and(|at| now >= at) {
            self.tone_until = None;
            self.finish(Playback::Finished, now);
        }
        if self.clear_status.is_some_and(|at| now >= at) {
            self.playback = Playback::Idle;
            self.clear_status = None;
            self.error = None;
        }
    }
    fn finish(&mut self, state: Playback, now: Instant) {
        self.player = None;
        self.playback = state;
        // BL9168: clear active channel when playback ends so buttons return to inactive.
        self.active_channel = None;
        self.clear_status = if self.playback == Playback::Failed {
            None
        } else {
            Some(now + Duration::from_secs(2))
        };
    }
    fn test_sound(&mut self, now: Instant) -> Result<(), String> {
        // BL1969: the button is disabled while the tone runs: a second click does nothing
        if self.playback == Playback::Playing {
            return Ok(());
        }
        self.error = None;
        #[cfg(test)]
        if let Some(fake) = crate::sound::fake_backend() {
            if let Err(e) = fake.play_test_sound() {
                let why = e.to_string();
                self.error = Some(why.clone());
                self.finish(Playback::Failed, now);
                return Err(why);
            }
            if crate::tenv::var("SANKASI_TEST_SERVICE_PAPLAY").is_err() {
                self.playback = Playback::Playing;
                self.clear_status = None;
                self.tone_until = Some(now + TONE);
                return Ok(());
            }
        }
        self.fallback = false;
        self.clear_status = None;
        let player = spawn_player(false).or_else(|_| {
            self.fallback = true;
            spawn_player(true)
        });
        match player {
            Ok(child) => {
                self.player = Some(child);
                self.playback = Playback::Playing;
                Ok(())
            }
            Err(error) => {
                self.error = Some(error.clone());
                self.finish(Playback::Failed, now);
                Err(error)
            }
        }
    }
}
fn spawn_player(fallback: bool) -> Result<OwnedChild, String> {
    // BL2132: PipeWire's own player when the PulseAudio one is not installed (pipewire-pulse is optional; pw-play is part of PipeWire)
    let player = if fallback { "speaker-test" } else if crate::service_cli::available("paplay") { "paplay" } else { "pw-play" };
    let mut cmd = crate::service_cli::command(player);
    if fallback {
        cmd.args(["-t", "sine", "-f", "440", "-l", "1", "-s", "1"]);
    } else {
        cmd.arg("/usr/share/sounds/freedesktop/stereo/dialog-information.oga");
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(OwnedChild)
        .map_err(|e| e.to_string())
}
thread_local! {
    static RUNTIME: RefCell<Runtime> = RefCell::new(Runtime::default());
    static VISUALS: RefCell<HashMap<String,Tween>> = RefCell::new(HashMap::new());
    static FRAME: Cell<Option<Instant>> = const {Cell::new(None)};
}
pub(crate) fn begin_frame(now: Instant) {
    FRAME.with(|f| f.set(Some(now)));
}
pub(crate) fn now() -> Instant {
    FRAME.with(|f| f.get()).unwrap_or_else(Instant::now)
}
pub(crate) fn poll(visible: bool, now: Instant) -> bool {
    RUNTIME.with(|r| r.borrow_mut().poll(visible, now));
    if !visible {
        VISUALS.with(|v| v.borrow_mut().clear());
    }
    visible // live meters and child completion are sampled at 25ms while visible
}
pub(crate) fn snapshot() -> SoundState {
    RUNTIME.with(|r| {
        let r = r.borrow();
        if r.active {
            return r
                .state
                .clone()
                .unwrap_or_else(crate::sound::empty_sound_state);
        }
        #[cfg(test)]
        {
            crate::sound::get_state()
        }
        #[cfg(not(test))]
        {
            crate::sound::empty_sound_state()
        }
    })
}
thread_local! {
    /// BL2083: sliders being dragged right now: their thumb shows the new value on the next frame, not eased towards it.
    static DIRECT: RefCell<std::collections::HashSet<String>> = RefCell::new(std::collections::HashSet::new());
}
pub(crate) fn direct(key: &str) {
    DIRECT.with(|d| d.borrow_mut().insert(key.to_string()));
}
pub(crate) fn level(key: &str, target: u8, reduced: bool) -> u32 {
    if !RUNTIME.with(|r| r.borrow().active) {
        return target as u32;
    }
    VISUALS.with(|v| {
        let mut v = v.borrow_mut();
        let target = target as f32;
        let tween = v.entry(key.into()).or_insert_with(|| Tween::new(target));
        if reduced || DIRECT.with(|d| d.borrow_mut().remove(key)) {
            *tween = Tween::new(target);
        }
        tween.set_target(target, now());
        tween.value(now()).round().clamp(0.0, 100.0) as u32
    })
}

/// BL3092: direct.track level for the input meter bar — no tween smoothing,
/// the displayed value tracks the raw peak directly (response 0.15 equivalent).
/// This gives pointer-like responsiveness per fluid.md Appendix B.
pub(crate) fn level_direct(_key: &str, target: u8, _reduced: bool) -> u32 {
    (target as u32).clamp(0, 100)
}
pub(crate) fn meter() -> (u8, &'static str) {
    RUNTIME.with(|r| {
        let mut r = r.borrow_mut();
        match &r.capture {
            Some(c) => {
                let peak = c.level(now());
                // BL9485: feed input peaks to the active mic test tracker so
                // stop can evaluate detected input vs silence.
                if r.mic_test_started.is_some() {
                    r.mic_test_peak = r.mic_test_peak.max(peak);
                }
                (peak, "Input level - listening")
            }
            None if r.input.is_some() => (0, "Input meter unavailable"),
            None => (0, "Input meter unavailable"), // BL1860: whether a device exists is decided by SoundState::input_availability
        }
    })
}
/// BL4889: the output level meter's peak and caption — what plays on the default
/// sink right now, measured from its monitor stream.
pub(crate) fn output_meter() -> (u8, &'static str) {
    RUNTIME.with(|r| {
        let r = r.borrow();
        match &r.output_capture {
            Some(c) => (c.level(now()), "Output level - what is playing"),
            None => (0, "Output meter unavailable"),
        }
    })
}
pub(crate) fn playback() -> Playback {
    RUNTIME.with(|r| r.borrow().playback.clone())
}
/// BL1969: how long a test tone runs on a sink that is not a child process (the fake PipeWire sink of the tests).
const TONE: Duration = Duration::from_millis(1000);

pub(crate) fn playback_text() -> String {
    match playback() {
        Playback::Idle => String::new(),
        Playback::Playing => "Playing test sound…".into(),
        Playback::Finished => "Test sound finished".into(),
        Playback::Stopped => "Test stopped".into(),
        // BL1969: the failure names its reason
        Playback::Failed => match RUNTIME.with(|r| r.borrow().error.clone()) {
            Some(why) => format!("Could not play test sound: {why}"),
            None => "Could not play test sound".into(),
        },
    }
}

/// BL1969: the Test Sound button's label: Test Sound, then Playing while the tone runs, then Done briefly, then Test Sound again
/// (a failure leaves it at Test Sound with the reason beside it).
pub(crate) fn test_button_label() -> &'static str {
    match playback() {
        Playback::Playing => "Playing",
        Playback::Finished => "Done",
        _ => "Test Sound",
    }
}

/// The button is disabled while the tone plays.
pub(crate) fn test_button_enabled() -> bool {
    playback() != Playback::Playing
}

pub(crate) fn test_sound() -> Result<String, String> {
    test_sound_at(Instant::now())
}

/// BL9168: which channel (0=left, 1=right) is currently playing, if any.
pub(crate) fn active_channel() -> Option<u8> {
    RUNTIME.with(|r| r.borrow().active_channel)
}

/// BL4964: a channel test on the default output: 0 = left, 1 = right. The same
/// pipeline as `test_sound`; the reply names the channel under test.
/// BL9168: records which channel is active so the UI can highlight it.
pub(crate) fn test_channel(channel: u8) -> Result<String, String> {
    let side = if channel == 0 { "left" } else { "right" };
    RUNTIME.with(|r| r.borrow_mut().active_channel = Some(channel));
    test_sound_at(Instant::now())?;
    Ok(format!("{side} channel test"))
}

/// `test_sound` on an injected clock.
pub(crate) fn test_sound_at(now: Instant) -> Result<String, String> {
    RUNTIME.with(|r| r.borrow_mut().test_sound(now)).map(|_| "test sound".into())
}

/// BL9485: current mic test state exposed to the UI renderer.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MicTestState {
    /// No mic test is running and no result is displayed.
    Idle,
    /// A mic test is actively recording; carries the start instant for elapsed time.
    Running(Instant),
    /// A mic test just completed; carries the result and when to clear it.
    Result(MicTestResult, Instant),
}

/// BL9485: query the current mic test lifecycle state for rendering.
pub(crate) fn mic_test_state() -> MicTestState {
    let now = now();
    RUNTIME.with(|r| {
        let r = r.borrow();
        if let Some(started) = r.mic_test_started {
            return MicTestState::Running(started);
        }
        if let (Some(result), Some(clear)) = (&r.mic_test_result, r.mic_test_clear) {
            if now < clear {
                return MicTestState::Result(result.clone(), clear);
            }
        }
        MicTestState::Idle
    })
}

/// BL9485: begin a mic test run — resets peak tracking and records start time.
/// The input capture must already be active (has_input == true) for meaningful results.
pub(crate) fn mic_test_start() {
    let now = now();
    RUNTIME.with(|r| {
        let mut r = r.borrow_mut();
        r.mic_test_started = Some(now);
        r.mic_test_peak = 0;
        r.mic_test_result = None;
        r.mic_test_clear = None;
    });
}

/// BL9485: stop the current mic test run — evaluates peak against silence threshold
/// and records the result with a 2-second display timer.
pub(crate) fn mic_test_stop() {
    let now = now();
    // Silence threshold: peaks below 5% are considered silence (background noise floor).
    const SILENCE_THRESHOLD: u8 = 5;
    RUNTIME.with(|r| {
        let mut r = r.borrow_mut();
        let peak = r.mic_test_peak;
        r.mic_test_started = None;
        r.mic_test_result = Some(if peak >= SILENCE_THRESHOLD {
            MicTestResult::Detected
        } else {
            MicTestResult::Silence
        });
        r.mic_test_clear = Some(now + Duration::from_secs(2));
    });
}

/// BL9485: feed a new input peak sample into the active mic test's peak tracker.
/// Called from the capture pipeline while a mic test is running.
pub(crate) fn mic_test_feed_peak(peak: u8) {
    RUNTIME.with(|r| {
        let mut r = r.borrow_mut();
        if r.mic_test_started.is_some() {
            r.mic_test_peak = r.mic_test_peak.max(peak);
        }
    });
}

pub(crate) fn changed(act: &crate::panels::hits::Act, x: i32) {
    use crate::panels::hits::{track_fraction, Act};
    RUNTIME.with(|r| {
        let mut r = r.borrow_mut();
        let (tx, tw) = match act {
            Act::Volume { track_x, track_w }
            | Act::InputVolume { track_x, track_w }
            | Act::AppVolume {
                track_x, track_w, ..
            } => (*track_x, *track_w),
            _ => return,
        };
        let value = (track_fraction(x, tx, tw) * 100.0).round() as u8;
        if let Some(state) = &mut r.state {
            match act {
                Act::Volume { .. } => state.volume_percent = value,
                Act::InputVolume { .. } => state.input_level = value,
                Act::AppVolume { id, .. } => {
                    if let Some(app) = state.app_volumes.iter_mut().find(|a| &a.id == id) {
                        app.volume_percent = value;
                    }
                }
                _ => {}
            }
        }
        r.invalidate();
    });
}
pub(crate) fn device_changed(id: &str) {
    RUNTIME.with(|r| {
        let mut r = r.borrow_mut();
        let input = r
            .state
            .as_ref()
            .is_some_and(|s| s.inputs.iter().any(|d| d.id == id));
        if input && r.input.as_deref() != Some(id) {
            r.capture = None;
        }
        if let Some(s) = &mut r.state {
            let devices = if input { &mut s.inputs } else { &mut s.outputs };
            for device in devices {
                device.is_default = device.id == id;
            }
            if input {
                s.default_input = Some(id.into());
            } else {
                s.default_output = Some(id.into());
            }
        }
        r.invalidate();
    });
}
/// BL9615: the shipped device-row click. Outputs keep the request-and-mark
/// flow; inputs request the default change and wait for the audio service to
/// ACKNOWLEDGE it: the marker, the Input Volume control and the capture stay
/// on the acknowledged device until a backend read confirms the clicked id.
/// A failed request (or one never confirmed) leaves the marker where it was
/// and shows the reason as an 11 px error line on that row.
pub(crate) fn select_device(id: &str) -> Result<String, String> {
    let is_input = RUNTIME
        .with(|r| r.borrow().state.as_ref().map(|s| s.inputs.iter().any(|d| d.id == id)))
        .unwrap_or_else(|| crate::sound::get_state().inputs.iter().any(|d| d.id == id));
    if !is_input {
        return crate::sound::set_default_device(id)
            .map(|_| {
                device_changed(id);
                format!("default device {id}")
            })
            .map_err(|e| e.to_string());
    }
    if let Err(e) = crate::sound::set_default_device(id) {
        let why = e.to_string();
        RUNTIME.with(|r| {
            let mut r = r.borrow_mut();
            r.input_pending = None;
            r.input_error = Some((id.into(), why.clone()));
        });
        return Err(why);
    }
    RUNTIME.with(|r| {
        let mut r = r.borrow_mut();
        r.input_pending = Some((id.into(), now()));
        r.input_error = None;
        // stop the current capture at once (as before); the next poll restarts
        // it against the acknowledged id — immediately, without waiting out
        // the death-retry delay, so the meter keeps listening while pending
        r.capture = None;
        r.retry_capture = None;
        r.invalidate();
    });
    Ok(format!("default device {id}"))
}

/// BL9615: the input device the person clicked that the audio service has not
/// confirmed yet — its row shows an 11 px "Selecting…" line.
pub(crate) fn input_pending_id() -> Option<String> {
    RUNTIME.with(|r| r.borrow().input_pending.as_ref().map(|(id, _)| id.clone()))
}

/// BL9615: the last input selection that failed or was never confirmed
/// (device id, reason) — its row shows an 11 px error line.
pub(crate) fn input_select_error() -> Option<(String, String)> {
    RUNTIME.with(|r| r.borrow().input_error.clone())
}

/// BL9615: the acknowledged default input — the backend-reported id the
/// selection marker, the Input Volume control and the capture are bound to.
/// Never the clicked-but-unconfirmed id. Falls back to a fresh backend read
/// when the pane runtime is not active.
pub(crate) fn acknowledged_input() -> Option<String> {
    RUNTIME
        .with(|r| {
            let r = r.borrow();
            if r.active {
                r.state.as_ref().and_then(|s| s.default_input.clone())
            } else {
                None
            }
        })
        .or_else(|| crate::sound::get_state().default_input)
}

/// BL9615: the device id the running input capture records — always the
/// acknowledged default the runtime started it against.
pub(crate) fn capture_target() -> Option<String> {
    RUNTIME.with(|r| r.borrow().capture.as_ref().and_then(|c| c.target.clone()))
}

pub(crate) fn shutdown() {
    RUNTIME.with(|r| r.borrow_mut().stop());
    VISUALS.with(|v| v.borrow_mut().clear());
}
pub(crate) struct OnExit;
impl Drop for OnExit {
    fn drop(&mut self) {
        shutdown();
    }
}
#[cfg(test)]
pub(crate) fn reset() {
    shutdown();
    FRAME.with(|f| f.set(None));
}

pub(crate) fn mute_changed(muted: bool) {
    RUNTIME.with(|r| {
        let mut r = r.borrow_mut();
        if let Some(s) = &mut r.state {
            s.muted = muted;
        }
        r.invalidate();
    });
}
#[cfg(test)]
#[path = "bl1268_tests.rs"]
mod tests;

pub(crate) fn loading() -> bool {
    RUNTIME.with(|r| {
        let r = r.borrow();
        #[cfg(test)]
        {
            r.active && r.state.is_none()
        }
        #[cfg(not(test))]
        {
            r.state.is_none()
        }
    })
}
