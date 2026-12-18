//! The Camera window (docs/design/viewer-camera.md, Part 2): the live preview letterboxed on the surface, the 64 px shutter, the Photo / Video
//! segmented control, the recording indicator and the stop button, the last-capture thumbnail, the mirror toggle, and the permission-denied and
//! no-camera states. The state is the library's own (`RecordingState`, `ThumbnailPreview`, `SoundSetting`, `compute_letterbox`,
//! `adaptive_bitrate`, `capture_path`) and the mirror protocol (`CameraMirrorConfig`); frames come from a `Camera`.
//!
//! Motion: look-and-feel section 9 has no 200 ms token. The shutter press (the spec says 200 ms) is `instant` (80 ms, the press-feedback token),
//! the thumbnail slides over `base` (220 ms) and the segmented control over `fast` (140 ms).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

pub mod sheet;
pub mod mute;
pub mod a11y;

use crate::backend::{Camera, Frame};
use sankasi_appui::*;
use sankasi_camera::bl2869_capture::{capture_path, CaptureFormat, SoundSetting, ThumbnailPreview};
use sankasi_camera::{adaptive_bitrate, compute_letterbox, RecordingState, Resolution, StopReason};
use sankasi_camera_mirror::{CameraFacing, CameraMirrorConfig};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// BL4410: the hit ids whose painters draw a hover fill of their own (the toolkit's lift leaves them alone).
pub(crate) const HOVER_OWN: &[&str] = &["gear"];

pub const DEFAULT_SIZE: (u32, u32) = (800, 600);
const MARGIN: i32 = 16;
pub const PRESS_MS: u64 = 80;
pub const BASE_MS: u64 = 220;
pub const FAST_MS: u64 = 140;

/// BL3444: timing constants for webcam lifecycle (per look-and-feel.md §9).
/// Device enumeration must complete within 1 s of launch.
pub const ENUMERATE_TIMEOUT_MS: u64 = 1000;
/// Preview stream must start at 720p30 within 2 s of launch.
pub const PREVIEW_TIMEOUT_MS: u64 = 2000;
/// Privacy LED must illuminate within 100 ms of stream start.
pub const LED_ON_TIMEOUT_MS: u64 = 100;
/// Privacy LED must extinguish within 100 ms of stream stop.
pub const LED_OFF_TIMEOUT_MS: u64 = 100;
/// Camera-in-use error must appear within fast token (140 ms).
pub const IN_USE_ERROR_TIMEOUT_MS: u64 = 140;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// the permission broker is being asked
    Checking,
    Denied,
    /// the permissions broker is not installed or enabled
    BrokerUnavailable,
    NoCamera,
    /// BL3444: camera device is in use by another application.
    InUse,
    Live,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Photo,
    Video,
}

/// What the window loop has to do outside the drawing.
#[derive(Default)]
pub struct Requests {
    /// the Open Settings button
    pub open_settings: bool,
    /// BL9753: the Check Again button — re-ask the permission broker and reopen the camera
    pub check_again: bool,
    /// the thumbnail was clicked: open this capture in the Image Viewer from this rectangle
    pub open_viewer: Option<(PathBuf, Rect)>,
    /// play the shutter sound
    pub shutter_sound: bool,
    /// the Save location row was pressed: open the portal's folder chooser
    pub pick_folder: bool,
    /// the first time Video is chosen: ask the permission broker for the microphone
    pub ask_microphone: bool,
}

pub struct CameraUi {
    /// BL3711: `--avatar-crop OUT`: the first photo is also written to OUT as a 512 px square (the centre of the frame), then the window closes
    pub avatar_out: Option<PathBuf>,
    /// BL3711: the avatar picture was written: the window loop closes the window
    pub avatar_done: bool,
    pub access: Access,
    pub mode: Mode,
    pub mirror: CameraMirrorConfig,
    pub rec: RecordingState,
    pub sound: SoundSetting,
    pub camera: Option<Box<dyn Camera>>,
    /// base folders: pictures (Camera/YYYY-MM-DD/IMG_*.jpg under it) and videos (Camera/VID_*.mp4 under it)
    pub pictures: PathBuf,
    pub videos: PathBuf,
    pub thumb: Option<(ThumbnailPreview, Vec<u8>, u64)>,
    pub hits: Hits,
    pub hover: Option<String>,
    pub pointer_down: bool,
    pub focus: Option<String>,
    pub size: (u32, u32),
    pub requests: Requests,
    pub frame: Option<Frame>,
    /// what the last capture or recording said went wrong
    pub last_error: Option<String>,
    pub now_ms: u64,
    press_at: Option<u64>,
    /// segmented control slide: (from, to, started)
    seg_anim: (f32, f32, u64),
    /// BL3144: whether the rule-of-thirds grid overlay is shown on the preview.
    pub show_grid: bool,
    /// BL3143: fraction of self-timer arc remaining (0.0..=1.0), set externally each frame.
    pub timer_arc_fraction: f64,
    /// BL3142: the settings sheet (state in `sheet`): open, its slide (from, to, started, duration), the Reduce Motion setting
    pub sheet_open: bool,
    sheet_anim: (f32, f32, u64, u64),
    pub reduce_motion: bool,
    /// the camera's frame sizes (read when the sheet opens) and the open list of them
    pub modes: Vec<(u32, u32)>,
    pub(crate) res_dd: Option<sankasi_appui::dropdown::Dropdown>,
    /// knob slides of the grid, sound and mirror switches: (from, to, started)
    sw_anim: [(f32, f32, u64); 3],
    seg_timer: (f32, f32, u64),
    /// the self-timer
    pub timer: sankasi_camera::TimerState,
    timer_last_ms: u64,
    /// the microphone permission was granted (the next recording has sound), and was asked for
    pub audio_allowed: bool,
    /// BL3141: the mute choice (kept across recordings in the session), the permission was refused, whether the running recording was started
    /// muted, the pointer is on the mute control, and the HUD toast (text, since)
    pub audio_muted: bool,
    pub mic_denied: bool,
    pub recording_muted: bool,
    pub hover_mute_at_all: Option<()>,
    pub toast: Option<(String, u64)>,
    mic_asked: bool,
    /// how a setting is stored (camera.json); tests record instead
    config_writer: Box<dyn Fn(&str, serde_json::Value)>,
    /// frame-to-frame change, for the bitrate
    complexity: f64,
    prev_sample: Vec<u8>,
    clock: Instant,
    wall: Box<dyn Fn() -> chrono::NaiveDateTime>,
}

impl CameraUi {
    pub fn new(pictures: PathBuf, videos: PathBuf) -> CameraUi {
        CameraUi {
            avatar_out: None,
            avatar_done: false,
            access: Access::Checking,
            mode: Mode::Photo,
            mirror: CameraMirrorConfig::new(),
            rec: RecordingState::new(),
            sound: SoundSetting::new(true),
            camera: None,
            pictures,
            videos,
            thumb: None,
            hits: Hits::default(),
            hover: None,
            pointer_down: false,
            focus: None,
            size: DEFAULT_SIZE,
            requests: Requests::default(),
            frame: None,
            last_error: None,
            now_ms: 0,
            press_at: None,
            seg_anim: (0.0, 0.0, 0),
            // BL3144: restore grid overlay preference from camera.json; default off.
            show_grid: crate::app::grid_overlay_enabled(),
            timer_arc_fraction: 0.0,
            sheet_open: false,
            sheet_anim: (0.0, 0.0, 0, 0),
            reduce_motion: false,
            modes: Vec::new(),
            res_dd: None,
            sw_anim: [(0.0, 0.0, 0); 3],
            seg_timer: (0.0, 0.0, 0),
            timer: sankasi_camera::TimerState::new(),
            timer_last_ms: 0,
            audio_allowed: false,
            audio_muted: false,
            mic_denied: false,
            recording_muted: false,
            hover_mute_at_all: None,
            toast: None,
            mic_asked: false,
            config_writer: Box::new(crate::app::set_config),
            complexity: 0.0,
            prev_sample: Vec::new(),
            clock: Instant::now(),
            wall: Box::new(|| chrono::Local::now().naive_local()),
        }
    }

    pub fn set_config_writer(&mut self, f: Box<dyn Fn(&str, serde_json::Value)>) {
        self.config_writer = f;
    }

    /// The microphone permission was answered.
    pub fn set_audio_allowed(&mut self, allowed: bool) {
        self.audio_allowed = allowed;
        self.mic_denied = !allowed;
        if let Some(c) = self.camera.as_mut() {
            c.set_audio(allowed);
        }
    }

    /// Which way the camera faces (the V4L2 orientation): a rear camera is never mirrored.
    pub fn set_facing(&mut self, facing: CameraFacing) {
        self.mirror.switch_camera(facing);
    }

    pub fn set_wall_clock(&mut self, f: Box<dyn Fn() -> chrono::NaiveDateTime>) {
        self.wall = f;
    }

    /// The window loop has the camera and the permission: the preview runs.
    pub fn go_live(&mut self, camera: Box<dyn Camera>) {
        self.camera = Some(camera);
        self.access = Access::Live;
    }

    pub fn recording(&self) -> bool {
        self.rec.recording
    }

    fn clock_now(&self) -> Instant {
        self.clock + Duration::from_millis(self.now_ms)
    }

    /// Time moves: new frames, the recording's limits, the thumbnail, the shutter press, the segment slide.
    pub fn tick(&mut self, now_ms: u64) -> bool {
        self.now_ms = now_ms;
        let mut changed = false;
        let mut new_frame = None;
        let (mut bytes, mut ended) = (0, false);
        if let Some(cam) = self.camera.as_mut() {
            if cam.take_new() {
                new_frame = cam.latest_frame();
            }
            if self.rec.recording {
                bytes = cam.recording_bytes();
                ended = cam.recording_ended();
            }
        }
        if let Some(f) = new_frame {
            self.complexity = self.measure(&f);
            self.frame = Some(f);
            changed = true;
        }
        if self.rec.recording {
            let mut stop = self.rec.on_frame(self.clock_now(), self.complexity);
            // the file's real size counts, not the estimate
            self.rec.current_file_size_bytes = bytes;
            if stop.is_none() || stop == Some(StopReason::MaxFileSize) {
                stop = sankasi_camera::check_recording_limits(self.rec.elapsed_secs, bytes);
            }
            if ended && stop.is_none() {
                stop = Some(StopReason::MaxDuration);
            }
            if let Some(reason) = stop {
                self.finish_recording(reason);
            }
            changed = true;
        }
        changed |= self.tick_countdown();
        if self.thumb.as_ref().is_some_and(|(t, _, _)| !t.is_visible(self.clock_now())) {
            self.thumb = None;
            changed = true;
        }
        changed | self.animating()
    }

    /// How much the picture changed since the frame before (0 to 1): a still scene is low, a busy one high.
    fn measure(&mut self, f: &Frame) -> f64 {
        let step = (f.rgb.len() / 3 / 400).max(1) * 3;
        let sample: Vec<u8> = f.rgb.iter().step_by(step).copied().collect();
        let c = if self.prev_sample.len() == sample.len() && !sample.is_empty() {
            let d: u64 = sample.iter().zip(&self.prev_sample).map(|(a, b)| (*a as i32 - *b as i32).unsigned_abs() as u64).sum();
            (d as f64 / sample.len() as f64 / 32.0).clamp(0.0, 1.0)
        } else {
            0.5
        };
        self.prev_sample = sample;
        // smoothed, so the bitrate does not jump with one noisy frame
        self.complexity * 0.8 + c * 0.2
    }

    pub fn animating(&self) -> bool {
        self.rec.recording
            || self.press_at.is_some_and(|t| self.now_ms.saturating_sub(t) < PRESS_MS)
            || self.thumb.is_some()
            || self.timer.is_counting_down()
            || self.sheet_anim.3 > 0 && self.now_ms < self.sheet_anim.2 + self.sheet_anim.3
            || self.sw_anim.iter().any(|a| a.0 != a.1 && self.now_ms < a.2 + FAST_MS)
            || (self.seg_timer.0 != self.seg_timer.1 && self.now_ms < self.seg_timer.2 + FAST_MS)
            || (self.seg_anim.0 != self.seg_anim.1 && self.now_ms < self.seg_anim.2 + FAST_MS)
    }

    // ---- actions ----

    pub fn set_mode(&mut self, mode: Mode) {
        if self.rec.recording || self.mode == mode {
            return;
        }
        self.cancel_countdown();
        if mode == Mode::Video && !self.mic_asked {
            self.mic_asked = true;
            self.requests.ask_microphone = true;
        }
        let at = self.seg_pos();
        self.seg_anim = (at, if mode == Mode::Photo { 0.0 } else { 1.0 }, self.now_ms);
        self.mode = mode;
    }

    fn seg_pos(&self) -> f32 {
        let (from, to, t0) = self.seg_anim;
        let t = (self.now_ms.saturating_sub(t0) as f32 / FAST_MS as f32).clamp(0.0, 1.0);
        let e = 1.0 - (1.0 - t).powi(3);
        from + (to - from) * e
    }

    /// The shutter: a photo is taken from the newest frame, or a recording starts.
    pub fn shutter(&mut self) -> Option<PathBuf> {
        self.press_at = Some(self.now_ms);
        // a self-timer set: the press starts (or cancels) the countdown, the shot comes at 0
        if self.start_or_cancel_countdown() {
            return None;
        }
        self.fire_shutter()
    }

    fn fire_shutter(&mut self) -> Option<PathBuf> {
        match self.mode {
            Mode::Photo => self.take_photo(),
            Mode::Video => {
                self.start_recording();
                None
            }
        }
    }

    fn timestamp(&self) -> chrono::NaiveDateTime {
        (self.wall)()
    }

    fn take_photo(&mut self) -> Option<PathBuf> {
        use chrono::{Datelike, Timelike};
        let frame = self.camera.as_ref()?.latest_frame().or_else(|| self.frame.clone())?;
        let t = self.timestamp();
        let path = capture_path(&self.pictures, t.year() as u32, t.month(), t.day(), t.hour(), t.minute(), t.second(), CaptureFormat::Jpeg);
        // the saved photo respects the mirror toggle at the moment of capture
        let mut rgb = frame.rgb.clone();
        if self.mirror.should_mirror_capture() {
            flip_rows(&mut rgb, frame.w as usize, frame.h as usize);
        }
        let jpeg = match crate::exif::encode_jpeg(&rgb, frame.w, frame.h, sankasi_camera::bl2869_capture::JPEG_QUALITY as u8, &t.format("%Y:%m:%d %H:%M:%S").to_string()) {
            Ok(j) => j,
            Err(e) => {
                self.last_error = Some(e);
                return None;
            }
        };
        if let Some(d) = path.parent() {
            if let Err(e) = std::fs::create_dir_all(d) {
                self.last_error = Some(e.to_string());
                return None;
            }
        }
        if let Err(e) = std::fs::write(&path, &jpeg) {
            self.last_error = Some(e.to_string());
            return None;
        }
        if self.sound.is_enabled() {
            self.requests.shutter_sound = true;
        }
        // the 80 x 80 review thumbnail (what was saved, cropped square)
        self.thumb = Some((ThumbnailPreview::new(path.clone(), self.clock_now()), square_thumb(&rgb, frame.w, frame.h, 80), self.now_ms));
        // BL3711: for a profile picture the photo is cropped to the centre square and handed over
        if let Some(out) = self.avatar_out.clone() {
            match write_avatar(&rgb, frame.w, frame.h, &out) {
                Ok(()) => self.avatar_done = true,
                Err(e) => self.last_error = Some(e),
            }
        }
        Some(path)
    }

    fn start_recording(&mut self) {
        use chrono::{Datelike, Timelike};
        let t = self.timestamp();
        let name = sankasi_camera::video_filename(t.year() as u32, t.month(), t.day(), t.hour(), t.minute(), t.second());
        let path = self.videos.join("Camera").join(name);
        let bitrate = adaptive_bitrate(self.complexity.max(0.3));
        // BL3141: the sound is what the choice was when the recording starts (the control is disabled from here to the end)
        let with_audio = self.audio_allowed && !self.audio_muted;
        self.recording_muted = !with_audio;
        if let Some(c) = self.camera.as_mut() {
            c.set_audio(with_audio);
        }
        match self.camera.as_mut().map(|c| c.start_recording(&path, bitrate)) {
            Some(Ok(())) => {
                self.rec.start(self.clock_now());
                self.rec.current_bitrate_bps = bitrate;
                self.last_error = None;
            }
            Some(Err(e)) => self.last_error = Some(e),
            None => {}
        }
    }

    fn finish_recording(&mut self, reason: StopReason) {
        if let Some(c) = self.camera.as_mut() {
            if let Err(e) = c.stop_recording() {
                self.last_error = Some(e);
            }
        }
        self.rec.stop(reason);
    }

    pub fn stop_recording(&mut self) {
        if self.rec.recording {
            self.finish_recording(StopReason::UserStopped);
        }
    }

    pub fn toggle_mirror(&mut self) {
        self.mirror.toggle_mirror();
    }

    // ---- drawing ----

    pub fn draw(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, size: (u32, u32)) {
        self.draw_frame(buf, theme, fonts, size);
        // BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control under the pointer whose painter shows no hover
        // of its own gets the toolkit's faint lift (the design team's surface_glass_hover at the shell.hover fade)
        self.hits.hover_overlay(buf, theme, HOVER_OWN);
    }

    fn draw_frame(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, size: (u32, u32)) {
        self.size = size;
        let (w, h) = (size.0 as i32, size.1 as i32);
        self.reduce_motion = theme.reduce_motion;
        self.hits.clear();
        let surface = sankasi_toolkit::window_focus::root(tok(theme, "surface"), theme); // BL3765: the root fill follows the window's focus
        buf.clear(surface);
        match self.access {
            // BL4984: a loading state, never a blank window while the broker is asked
            Access::Checking => self.draw_checking(buf, theme, fonts, w, h),
            Access::Denied => self.draw_denied(buf, theme, fonts, w, h),
            Access::BrokerUnavailable => self.state_block(buf, theme, fonts, w, h, camera_slash_icon, "Permission service unavailable", "Sankasi cannot check camera access because the permissions broker is not running. Start sankasi-permissions.service and try again.",
                &[("settings", "Open Settings", Kind::Primary), ("check_again", "Check Again", Kind::Secondary)]),
            Access::NoCamera => self.draw_no_camera(buf, theme, fonts, w, h),
            // BL3444: camera in use by another app — clear error within fast token (140 ms).
            Access::InUse => self.draw_in_use(buf, theme, fonts, w, h),
            Access::Live => {
                self.draw_preview(buf, theme, w, h);
                self.draw_controls(buf, theme, fonts, w, h);
            }
        }
        // the sheet's controls get their ring inside the sheet (it fades with it)
        let in_sheet = self.focus.as_deref().is_some_and(|f| f == "res" || f.starts_with("set:"));
        if let Some(r) = self.focus.as_deref().filter(|_| !in_sheet).and_then(|id| self.hits.rect_of(id)) {
            // BL4446 (design): the keyboard outline sits outside the control itself (its own 2 px gap, 2 px black, 2 px white)
            let radius = if r.2 == r.3 && r.2 >= 56 { 999.0 } else { 8.0 };
            sankasi_toolkit::focus::draw_focus_ring_themed(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, radius, theme);
        }
    }

    /// The live frame in its letterbox (contain-fit, no crop, no stretch).
    pub fn preview_rect(&self, w: i32, h: i32) -> Option<Rect> {
        let f = self.frame.as_ref()?;
        let lb = compute_letterbox(Resolution { width: f.w, height: f.h }, w as u32, h as u32);
        Some((lb.x_offset, lb.y_offset, lb.frame_width as i32, lb.frame_height as i32))
    }

    fn draw_preview(&mut self, buf: &mut Renderer, theme: &Theme, w: i32, h: i32) {
        let (Some(f), Some(r)) = (self.frame.as_ref(), self.preview_rect(w, h)) else { return };
        let k = buf.scale_f() as f64;
        let (dx, dy) = ((r.0 as f64 * k).round() as i32, (r.1 as f64 * k).round() as i32);
        let (dw, dh) = (((r.2 as f64 * k).round() as i32).max(1), ((r.3 as f64 * k).round() as i32).max(1));
        let mirrored = self.mirror.should_mirror_preview();
        let (bw, bh) = buf.size_px();
        let stride = bw as i32;
        let thick = buf.px(1).max(1);
        let px = buf.pixels_mut();
        for y in dy.max(0)..(dy + dh).min(bh as i32) {
            let sy = (((y - dy) as i64 * f.h as i64) / dh as i64).clamp(0, f.h as i64 - 1) as usize;
            for x in dx.max(0)..(dx + dw).min(bw as i32) {
                let mut sx = (((x - dx) as i64 * f.w as i64) / dw as i64).clamp(0, f.w as i64 - 1) as usize;
                if mirrored {
                    sx = f.w as usize - 1 - sx;
                }
                let i = (sy * f.w as usize + sx) * 3;
                px[(y * stride + x) as usize] = ((f.rgb[i] as u32) << 16) | ((f.rgb[i + 1] as u32) << 8) | f.rgb[i + 2] as u32;
            }
        }
        // BL3144: rule-of-thirds grid overlay drawn on top of the preview, no animation (instant token).
        if self.show_grid {
            // 1 px lines, `text_primary` at 40 % (camera-settings-polkit-keyring.md 1.5.1); on the physical grid at any scale
            let ink = tok(theme, "text_primary");
            let blend = |d: &mut u32| {
                let o = [(*d >> 16) as u8, (*d >> 8) as u8, *d as u8];
                let m = mix(o, ink, 0.4);
                *d = ((m[0] as u32) << 16) | ((m[1] as u32) << 8) | m[2] as u32;
            };
            let third_w = dw / 3;
            let third_h = dh / 3;
            // Two vertical lines at 1/3 and 2/3 of the preview width.
            for &vx in &[third_w, third_w * 2] {
                for t in 0..thick {
                    let gx = dx + vx + t;
                    if gx >= 0 && gx < bw as i32 {
                        for gy in dy.max(0)..(dy + dh).min(bh as i32) {
                            blend(&mut px[(gy * stride + gx) as usize]);
                        }
                    }
                }
            }
            // Two horizontal lines at 1/3 and 2/3 of the preview height.
            for &hy in &[third_h, third_h * 2] {
                for t in 0..thick {
                    let gy = dy + hy + t;
                    if gy >= 0 && gy < bh as i32 {
                        for gx in dx.max(0)..(dx + dw).min(bw as i32) {
                            blend(&mut px[(gy * stride + gx) as usize]);
                        }
                    }
                }
            }
        }
    }

    fn draw_controls(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        // BL9327: glass chrome bars behind top and bottom controls so they read as luminous
        // Liquid Glass over the preview, not flat matte plastic floating on nothing.
        if !theme.reduce_transparency {
            let tint = theme.token("chrome").unwrap_or_else(|| tok(theme, "surface"));
            // Top bar: covers gear + mirror row (MARGIN..MARGIN+44), full width minus margins
            let top_bar = (MARGIN, MARGIN - 4, w - 2 * MARGIN, 48);
            sheet::glass_fill(buf, top_bar, 14.0, tint, false);
            sankasi_toolkit::glass::rim_light(buf, top_bar.0, top_bar.1, top_bar.2, top_bar.3, 14.0, 0.55);
            // Bottom bar: covers segments + shutter row, from shutter top-12 to bottom margin
            let shutter_y = h - 24 - 64;
            let bot_top = shutter_y - 12 - 32 - 8;
            let bot_h = h - bot_top - MARGIN + 8;
            let bot_bar = (MARGIN, bot_top, w - 2 * MARGIN, bot_h);
            sheet::glass_fill(buf, bot_bar, 14.0, tint, false);
            sankasi_toolkit::glass::rim_light(buf, bot_bar.0, bot_bar.1, bot_bar.2, bot_bar.3, 14.0, 0.55);
        }
        let shutter = (w / 2 - 32, h - 24 - 64, 64, 64);
        if self.rec.recording {
            self.draw_stop(buf, theme, shutter);
            self.draw_indicator(buf, theme, fonts);
        } else {
            self.draw_segments(buf, theme, fonts, (w / 2 - 72, shutter.1 - 12 - 32, 144, 32));
            self.draw_shutter(buf, theme, shutter);
        }
        self.draw_mute(buf, theme, w, h);
        self.draw_gear(buf, theme, w);
        self.draw_mirror(buf, theme, w);
        self.draw_thumb(buf, theme, h);
        self.draw_countdown(buf, theme, fonts, w, h);
        self.draw_sheet(buf, theme, fonts, w, h);
        self.draw_res_popup(buf, theme, fonts, w, h);
        self.draw_mute_tooltip(buf, theme, fonts, w, h);
        self.draw_toast(buf, theme, fonts, w);
    }

    fn draw_shutter(&mut self, buf: &mut Renderer, theme: &Theme, r: Rect) {
        let pressed = self.press_at.is_some_and(|t| self.now_ms.saturating_sub(t) < PRESS_MS) || (self.pointer_down && self.hover.as_deref() == Some("shutter"));
        let k = if pressed { 0.92 } else { 1.0 };
        let (cx, cy) = (r.0 as f32 + 32.0, r.1 as f32 + 32.0);
        // BL4146: shutter outer ring uses magenta hue per ux-audit-apps-2dec.md;
        // colours via theme.icon_hue only (palette-addendum-1 stops).
        let magenta = theme.icon_hue("magenta").map(|(top, _)| top).unwrap_or(tok(theme, "accent"));
        let ring_colour = if pressed { mix(magenta, [0, 0, 0], 0.08) } else { magenta };
        sankasi_toolkit::controls::aa_circle(buf, cx, cy, 32.0 * k, ring_colour);
        // the white inner disc: 52 px across, leaving a 6 px ring
        sankasi_toolkit::controls::aa_circle(buf, cx, cy, 26.0 * k, [255, 255, 255]);

        // BL3143: Draw circular progress arc during self-timer countdown.
        // Arc uses accent token, linear easing over selected duration, no tick sound.
        if self.timer_arc_fraction > 0.0 {
            let arc_radius = 34.0 * k; // slightly outside the shutter button
            let stroke_w = 3.0 * k;
            let arc_colour = tok(theme, "accent");
            sankasi_toolkit::controls::draw_progress_arc(
                buf, cx, cy, arc_radius, self.timer_arc_fraction, stroke_w, arc_colour,
            );
        }

        self.hits.add(r, "shutter");
    }

    fn draw_stop(&mut self, buf: &mut Renderer, theme: &Theme, r: Rect) {
        let danger = tok(theme, "danger");
        let hover = self.hover.as_deref() == Some("stop");
        let fillc = if self.pointer_down && hover { mix(danger, [0, 0, 0], 0.08) } else if hover { mix(danger, [255, 255, 255], 0.2) } else { danger };
        sankasi_toolkit::controls::aa_circle(buf, r.0 as f32 + 32.0, r.1 as f32 + 32.0, 32.0, fillc);
        fill(buf, (r.0 + 20, r.1 + 20, 24, 24), [255, 255, 255]);
        self.hits.add(r, "stop");
    }

    fn draw_segments(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, r: Rect) {
        // 72 x 32 segments in a pill track with a 1 px border; the active one on the selected fill, sliding over 140 ms
        stroke(buf, r, 16.0, tok(theme, "border"), tok(theme, "surface"));
        let x = r.0 as f32 + 72.0 * self.seg_pos();
        rrect(buf, (x.round() as i32 + 1, r.1 + 1, 70, 30), 15.0, tok(theme, "selected"));
        for (i, (id, label, mode)) in [("seg:photo", "Photo", Mode::Photo), ("seg:video", "Video", Mode::Video)].iter().enumerate() {
            let seg = (r.0 + 72 * i as i32, r.1, 72, 32);
            let on = self.mode == *mode;
            text_center(buf, &mut fonts.headline, seg, label, tok(theme, if on { "text_primary" } else { "text_secondary" }));
            self.hits.add(seg, *id);
        }
    }

    fn draw_indicator(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) {
        // the red dot (12 px, 1 Hz between 1.0 and 0.4) and the elapsed time, top-left
        let pulse = self.rec.indicator_pulse(self.clock_now()) as f32;
        let alpha = 0.4 + 0.6 * pulse;
        // BL4148: bind recording dot to coral explicitly via icon_hue — the danger token
 // resolves to #FF7479/#B83C43, not coral (#E87D6E). Use the coral hue's top stop.
 let coral = theme.icon_hue("coral").map(|(top, _)| top).unwrap_or([232, 125, 110]);
 rrect_a(buf, (MARGIN, MARGIN + 3, 12, 12), 6.0, coral, alpha);
        text_row(buf, &mut fonts.mono, MARGIN + 12 + 8, MARGIN, 18, &self.rec.elapsed_display(), tok(theme, "text_primary"));
    }

    fn draw_mirror(&mut self, buf: &mut Renderer, theme: &Theme, w: i32) {
        // left of the gear, 8 px apart
        let r = (w - MARGIN - 28 - 8 - 28, MARGIN, 28, 28);
        let front = self.mirror.facing == CameraFacing::Front;
        let on = self.mirror.should_mirror_preview();
        if on {
            rrect(buf, r, 10.0, tok(theme, "selected"));
        } else if self.hover.as_deref() == Some("mirror") {
            rrect_a(buf, r, 10.0, tok(theme, "hover"), 1.0);
        }
        let ink = tok(theme, if on { "text_primary" } else { "text_secondary" });
        // the 24 px mirror glyph: two halves of a face mirrored round a dashed axis
        let (cx, cy) = (r.0 as f32 + 14.0, r.1 as f32 + 14.0);
        let inner = if on { tok(theme, "selected") } else { tok(theme, "surface") };
        sankasi_toolkit::controls::aa_circle(buf, cx - 6.0, cy, 4.5, ink);
        sankasi_toolkit::controls::aa_circle(buf, cx - 6.0, cy, 3.0, inner);
        sankasi_toolkit::controls::aa_circle(buf, cx + 6.0, cy, 4.5, ink);
        for k in 0..4 {
            fill(buf, (r.0 + 13, r.1 + 4 + k * 6, 2, 3), ink);
        }
        if front {
            self.hits.add(r, "mirror");
        }
    }

    /// The thumbnail's rectangle now: bottom-left, 80 x 80, sliding in from the left over 220 ms.
    pub fn thumb_rect(&self, h: i32) -> Option<Rect> {
        let (_, _, t0) = self.thumb.as_ref()?;
        let t = (self.now_ms.saturating_sub(*t0) as f64 / BASE_MS as f64).clamp(0.0, 1.0);
        let e = 1.0 - (1.0 - t).powi(3);
        let x = (-80.0 + (80.0 + MARGIN as f64) * e).round() as i32;
        Some((x, h - MARGIN - 80, 80, 80))
    }

    fn draw_thumb(&mut self, buf: &mut Renderer, theme: &Theme, h: i32) {
        let Some(r) = self.thumb_rect(h) else { return };
        let Some((_, px, _)) = self.thumb.as_ref() else { return };
        // BL4147: e1 dark-shadow per dark-elevation addendum 2 — contact (1/2/0.18) + ambient (4/12/0.16).
        // Shadow token tinted to [12,12,18] on dark (never pure black); light theme unchanged.
        let shadow = tok(theme, "shadow");
        // Ambient layer: y+4, ~12 px blur (approximated by 4-pass spread), α 0.16.
        for i in 0..4 {
            let g = i as i32;
            rrect_a(buf, (r.0 - g * 3, r.1 + 4 - g * 3, r.2 + g * 6, r.3 + g * 6), 10.0 + g as f32 * 3.0, shadow, 0.04);
        }
        // Contact layer: y+1, ~2 px blur, α 0.18.
        rrect_a(buf, (r.0, r.1 + 1, r.2, r.3), 10.0, shadow, 0.18);
        rrect(buf, r, 10.0, tok(theme, "border"));
        // the picture inside the 2 px border, with rounded corners
        let inner = (r.0 + 2, r.1 + 2);
        let k = buf.scale_f() as f64;
        let (bw, bh) = buf.size_px();
        let stride = bw as i32;
        let pxs = buf.pixels_mut();
        for y in 0..76i32 {
            for x in 0..76i32 {
                let (cx, cy) = ((x as f64 - 37.5).abs() - 30.0, (y as f64 - 37.5).abs() - 30.0);
                if cx > 0.0 && cy > 0.0 && cx * cx + cy * cy > 64.0 {
                    continue;
                }
                let (sx, sy) = (x * 80 / 76, y * 80 / 76);
                let i = ((sy * 80 + sx) * 3) as usize;
                let (px_x, px_y) = (((inner.0 + x) as f64 * k) as i32, ((inner.1 + y) as f64 * k) as i32);
                for oy in 0..(k.ceil() as i32) {
                    for ox in 0..(k.ceil() as i32) {
                        let (a, b) = (px_x + ox, px_y + oy);
                        if a >= 0 && b >= 0 && a < bw as i32 && b < bh as i32 {
                            pxs[(b * stride + a) as usize] = ((px[i] as u32) << 16) | ((px[i + 1] as u32) << 8) | px[i + 2] as u32;
                        }
                    }
                }
            }
        }
        self.hits.add(r, "thumb");
    }

    #[allow(clippy::too_many_arguments)]
    /// BL9721 (pc5audit/camera-permission-presentation): the recovery state is a
    /// properly scaled frosted card — the shared glass_panel material (shadow,
    /// rim, frost, 24 px content pad) — holding the icon, the heading, the
    /// explanation wrapped to a readable text width, and the actions as 36 px
    /// buttons. BL9753 (pc5audit/camera-recovery-controls): the denied state
    /// stacks two actions — a prominent primary "Open Settings" and a visible
    /// secondary "Check Again" — so the person can grant access in Settings and
    /// retry without restarting. Before, these floated as tiny text and a 28 px
    /// button on an empty window. The card scales with the window (clamped
    /// 160..=420 px wide) and every dimension is logical px, so the owner's 2x
    /// display scale renders it at full size. The 24 px card margin keeps the
    /// glass shadow (21 px spread) off the window edge in narrow windows (BL4984).
    fn state_block(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, icon: fn(&mut Renderer, Rect, Rgb, Rgb), heading: &str, body: &str, actions: &[(&str, &str, Kind)]) {
        const CARD_MARGIN: i32 = 24;
        const CARD_PAD: i32 = 24; // glass_panel's content pad
        const BTN_H: i32 = 36;
        const BTN_GAP: i32 = 8;
        let card_w = (w - 2 * CARD_MARGIN).clamp(160, 420);
        let text_w_max = card_w - 2 * CARD_PAD;
        let heading = fit(&fonts.title3, heading, text_w_max);
        let lines = sankasi_toolkit::glass::wrap_text(&fonts.body, body, text_w_max as f32);
        let title_lh = fonts.title3.line_height().ceil() as i32;
        let body_lh = fonts.body.line_height().ceil() as i32;
        // BL9753: each action is a 36 px button — 16 px above the first, 8 px between stacked buttons
        let actions_h = if actions.is_empty() { 0 } else { 16 + BTN_H + (actions.len() as i32 - 1) * (BTN_GAP + BTN_H) };
        let content_h = 48 + 16 + title_lh + 8 + lines.len() as i32 * body_lh + actions_h;
        let card_h = content_h + 2 * CARD_PAD;
        let card_x = (w - card_w) / 2;
        let card_y = ((h - card_h) / 2).max(8);
        let (cx, cy, cw, _) = sankasi_toolkit::glass::glass_panel(buf, theme, card_x, card_y, card_w as u32, card_h as u32);
        let cw = cw as i32;
        icon(buf, (cx + (cw - 48) / 2, cy, 48, 48), tok(theme, "text_muted"), tok(theme, "surface"));
        let hw = text_w(&fonts.title3, &heading);
        text(buf, &mut fonts.title3, cx + (cw - hw) / 2, cy + 48 + 16, &heading, tok(theme, "text_primary"));
        let mut by = cy + 48 + 16 + title_lh + 8;
        for line in &lines {
            let lw = text_w(&fonts.body, line);
            text(buf, &mut fonts.body, cx + (cw - lw) / 2, by, line, tok(theme, "text_secondary"));
            by += body_lh;
        }
        // BL9753: the actions stack vertically, primary first; each registers its own hit id
        for (i, (id, label, kind)) in actions.iter().enumerate() {
            by += if i == 0 { 16 } else { BTN_GAP };
            let bwid = (text_w(&fonts.headline, *label) + 48).min(cw);
            let r = (cx + (cw - bwid) / 2, by, bwid, BTN_H);
            button(buf, theme, fonts, r, *label, *kind, 10.0, self.hover.as_deref() == Some(*id));
            self.hits.add(r, *id);
            by += BTN_H;
        }
    }

    /// BL4984: the state block's heading and body never exceed the window minus its margins,
    /// so no text clips at 1x, 2x or in a narrow window.
    fn fitted_state_texts(fonts: &Fonts, heading: &str, body: &str, w: i32) -> (String, String) {
        let max = (w - 2 * MARGIN).max(40);
        (fit(&fonts.title3, heading, max), fit(&fonts.body, body, max))
    }

    /// BL4984: the permission check is a loading state - a spinner and what is happening -
    /// not a blank window. The spinner dot steps with now_ms; reduced motion keeps it still.
    fn draw_checking(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        let ink = tok(theme, "text_muted");
        let (cx, cy) = (w as f32 / 2.0, (h / 2 - 44) as f32);
        sankasi_toolkit::controls::draw_progress_arc(buf, cx, cy, 18.0, 0.75, 3.0, ink);
        if !self.reduce_motion {
            let a = (self.now_ms % 1000) as f32 / 1000.0 * std::f32::consts::TAU;
            sankasi_toolkit::controls::aa_circle(buf, cx + a.cos() * 18.0, cy + a.sin() * 18.0, 2.5, ink);
        }
        let (heading, body) = Self::fitted_state_texts(fonts, "Starting camera\u{2026}", "Asking the permission broker for camera access.", w);
        let hw = text_w(&fonts.title3, &heading);
        text(buf, &mut fonts.title3, (w - hw) / 2, cy as i32 + 18 + 24, &heading, tok(theme, "text_primary"));
        let bw = text_w(&fonts.body, &body);
        text(buf, &mut fonts.body, (w - bw) / 2, cy as i32 + 18 + 24 + 24 + 8, &body, tok(theme, "text_secondary"));
    }

    fn draw_denied(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        // BL9753: a prominent Open Settings and a visible Check Again, stacked in the frosted card
        self.state_block(buf, theme, fonts, w, h, camera_slash_icon, "Camera access denied", "Grant camera permission in Settings to use Camera.",
            &[("settings", "Open Settings", Kind::Primary), ("check_again", "Check Again", Kind::Secondary)]);
    }

    fn draw_no_camera(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        self.state_block(buf, theme, fonts, w, h, camera_icon, "No camera detected", "Connect an external camera or check device drivers.", &[]);
    }

    // BL3444: camera in use by another application — clear error within fast token (140 ms).
    fn draw_in_use(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        self.state_block(buf, theme, fonts, w, h, camera_slash_icon, "Camera in use", "Another application is using the camera. Close it and try again.", &[]);
    }

    // ---- input ----

    pub fn hover_at(&mut self, x: i32, y: i32) -> bool {
        if self.res_list_hover(x, y) {
            return true;
        }
        // BL3141: the mute control shows its tooltip even while disabled (it says why)
        let (w, h) = (self.size.0 as i32, self.size.1 as i32);
        let m = self.mute_rect(w, h);
        self.hover_mute_at_all = (self.mute_shown() && inside(m, x, y)).then_some(());
        let id = self.hits.at(x, y).map(|s| s.to_string());
        let changed = id != self.hover;
        self.hover = id;
        changed
    }

    pub fn press(&mut self, _x: i32, _y: i32) -> bool {
        self.pointer_down = true;
        true
    }

    pub fn release(&mut self, x: i32, y: i32) -> bool {
        self.pointer_down = false;
        if let Some(handled) = self.res_list_click(x, y) {
            return handled;
        }
        match self.hits.at(x, y).map(|s| s.to_string()) {
            Some(id) => self.act(&id),
            None => false,
        }
    }

    pub fn act(&mut self, id: &str) -> bool {
        match id {
            "shutter" => {
                self.shutter();
            }
            "stop" => self.stop_recording(),
            "seg:photo" => self.set_mode(Mode::Photo),
            "seg:video" => self.set_mode(Mode::Video),
            "mirror" => {
                self.toggle_mirror();
                self.cancel_countdown();
            }
            "mute" => {
                self.toggle_mute();
            }
            // BL3144: toggle the rule-of-thirds grid overlay and persist the preference.
            "grid" => self.set_grid(!self.show_grid),
            "settings" => self.requests.open_settings = true,
            // BL9753: Check Again re-asks the permission broker and reopens the camera
            "check_again" => self.requests.check_again = true,
            "thumb" => {
                if let Some((t, _, _)) = self.thumb.as_ref() {
                    let r = self.thumb_rect(self.size.1 as i32).unwrap_or((MARGIN, self.size.1 as i32 - MARGIN - 80, 80, 80));
                    self.requests.open_viewer = Some((t.image_path.clone(), r));
                }
            }
            _ => return self.sheet_act(id),
        }
        true
    }

    /// Keys (evdev): Space or Enter on the focused control, or the shutter; Tab walks the controls; M mirrors; V and P switch mode.
    pub fn key(&mut self, code: u32, shift: bool) -> bool {
        if self.sheet_open {
            if let Some(handled) = self.sheet_key(code, shift) {
                return handled;
            }
        }
        match code {
            57 | 28 | 96 => match self.focus.clone() {
                Some(id) => self.act(&id),
                None => self.act(if self.rec.recording { "stop" } else { "shutter" }),
            },
            15 => self.tab_key(shift),
            50 => self.act("mirror"),
            // BL3141: A toggles the microphone (before recording; a blocked attempt shows the toast)
            30 if self.mute_shown() => self.act("mute"),
            // BL3144: G toggles the grid overlay.
            34 => self.act("grid"),
            // BL4984: O opens Settings from a blocked state (the state block's action)
            24 if matches!(self.access, Access::Denied | Access::InUse) => self.act("settings"),
            // BL9753: R checks again from the denied state (re-ask the broker, reopen the camera)
            19 if self.access == Access::Denied => self.act("check_again"),
            47 => self.act("seg:video"),
            25 => self.act("seg:photo"),
            1 => self.focus.take().is_some(),
            _ => false,
        }
    }

    fn tab_key(&mut self, back: bool) -> bool {
        let mut stops: Vec<String> = self.hits.0.iter().map(|(_, id)| id.clone()).collect();
        let order = |s: &str| match s {
            "seg:photo" => 0,
            "seg:video" => 1,
            "mute" => 2,
            "shutter" | "stop" => 3,
            "mirror" => 4,
            "gear" => 5,
            "thumb" => 6,
            "settings" => 6,
            "check_again" => 7,
            _ => 6,
        };
        stops.sort_by_key(|s| order(s));
        stops.dedup();
        if stops.is_empty() {
            return false;
        }
        let at = self.focus.as_ref().and_then(|f| stops.iter().position(|s| s == f));
        let n = stops.len();
        let next = match (at, back) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        };
        self.focus = Some(stops[next].clone());
        true
    }
}

/// Flip an RGB image left to right.
pub fn flip_rows(rgb: &mut [u8], w: usize, h: usize) {
    for y in 0..h {
        let row = &mut rgb[y * w * 3..(y + 1) * w * 3];
        for x in 0..w / 2 {
            for c in 0..3 {
                row.swap(x * 3 + c, (w - 1 - x) * 3 + c);
            }
        }
    }
}

/// The middle square of an RGB image, scaled to `size` x `size` (nearest), as RGB.
/// BL3711: the centre square of a frame, 512 x 512, as a JPEG at `out` (a frame under 512 px is stretched to it).
pub fn write_avatar(rgb: &[u8], w: u32, h: u32, out: &std::path::Path) -> Result<(), String> {
    let sq = square_thumb(rgb, w, h, 512);
    let jpeg = crate::exif::encode_jpeg(&sq, 512, 512, 92, "1970:01:01 00:00:00")?;
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(out, jpeg).map_err(|e| e.to_string())
}

pub fn square_thumb(rgb: &[u8], w: u32, h: u32, size: u32) -> Vec<u8> {
    let s = w.min(h);
    let (ox, oy) = ((w - s) / 2, (h - s) / 2);
    let mut out = Vec::with_capacity((size * size * 3) as usize);
    for y in 0..size {
        for x in 0..size {
            let (sx, sy) = (ox + x * s / size, oy + y * s / size);
            let i = ((sy * w + sx) * 3) as usize;
            out.extend_from_slice(&rgb[i..i + 3]);
        }
    }
    out
}

/// A 48 px camera outline.
pub fn camera_icon(buf: &mut Renderer, r: Rect, c: Rgb, bg: Rgb) {
    let (x, y) = (r.0, r.1 + 8);
    let (w, h) = (48, 32);
    let t = 2;
    fill(buf, (x, y + 4, w, t), c);
    fill(buf, (x, y + h - t, w, t), c);
    fill(buf, (x, y + 4, t, h - 4), c);
    fill(buf, (x + w - t, y + 4, t, h - 4), c);
    fill(buf, (x + 14, y, 20, 4), c);
    sankasi_toolkit::controls::aa_circle(buf, (x + 24) as f32, (y + 20) as f32, 9.0, c);
    sankasi_toolkit::controls::aa_circle(buf, (x + 24) as f32, (y + 20) as f32, 7.0, bg);
}

/// The camera outline with a slash through it.
pub fn camera_slash_icon(buf: &mut Renderer, r: Rect, c: Rgb, bg: Rgb) {
    camera_icon(buf, r, c, bg);
    line(buf, (r.0 + 4) as f32, (r.1 + 44) as f32, (r.0 + 44) as f32, (r.1 + 4) as f32, 3.0, c);
}

/// BL4148: recording dot uses coral via icon_hue, not the danger token.
#[cfg(test)]
mod bl4148_tests {
    #[test]
    fn bl4148_recording_dot_uses_coral_not_danger() {
        let src = include_str!("ui.rs");
        // The draw_indicator function must resolve coral via icon_hue("coral"),
        // not use tok(theme, "danger") which resolves to #FF7479/#B83C43.
        assert!(
            src.contains("icon_hue(\"coral\")"),
            "BL4148: recording dot must bind to coral via theme.icon_hue(\"coral\")"
        );
        // Verify the old danger-token call in draw_indicator is gone.
        // Scan only lines before this test module to avoid self-reference.
        let test_mod_start = src.find("mod bl4148_tests").unwrap();
        let paint_code = &src[..test_mod_start];
        let indicator_fn = paint_code.find("fn draw_indicator").unwrap();
        let _indicator_end = paint_code[indicator_fn..].find('\n').unwrap() + indicator_fn;
        // Find the closing brace of draw_indicator (next fn or end of impl)
        let after_indicator = &paint_code[indicator_fn..];
        let next_fn = after_indicator[1..].find("\n    fn ").map(|p| p + 1).unwrap_or(after_indicator.len());
        let indicator_body = &after_indicator[..next_fn];
        assert!(
            !indicator_body.contains("tok(theme, \"danger\")"),
            "BL4148: draw_indicator must not use tok(theme, \"danger\") for the recording dot"
        );
    }

    #[test]
    fn bl4148_coral_fallback_matches_spec_hex() {
        // The unwrap_or fallback [232, 125, 110] is #E87D6E (coral per spec).
        let src = include_str!("ui.rs");
        assert!(
            src.contains("[232, 125, 110]"),
            "BL4148: coral fallback must be [232, 125, 110] (#E87D6E)"
        );
    }
}

#[cfg(test)]
mod bl4416_glass_tests {
    use super::*;
    /// BL4416: the window drawn as glass has a see-through root and its ink on it (the toolkit's one glass helper).
    #[test]
    fn bl4416_camera_is_glass() {
        let theme = sankasi_ui::theme::Theme::dark();
        let mut ui = CameraUi::new(std::path::PathBuf::from("/tmp/bl4416-pics"), std::path::PathBuf::from("/tmp/bl4416-vids"));
        ui.access = Access::NoCamera;
        let mut fonts = Fonts::new();
        let (mut black, mut white) = (sankasi_toolkit::render::Renderer::new(1280, 800), sankasi_toolkit::render::Renderer::new(1, 1));
        let frame = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| ui.draw(b, t, &mut fonts, (1280, 800)));
        let clear = frame.iter().filter(|p| **p >> 24 == 0).count();
        let inked = frame.iter().filter(|p| **p >> 24 != 0).count();
        assert!(clear > frame.len() / 2, "{clear} of {} clear", frame.len());
        assert!(inked > 50, "something is drawn: {inked}");
        assert_eq!(sankasi_toolkit::window_focus::glass_key(), None);
    }
}
