//! The Camera mute control (docs/design/store-page-camera-mute-glyphs.md Part 2, BL3141): a 28 x 28 microphone toggle 8 px left of the Record
//! button (the shutter in Video mode, the stop button while recording). The choice is honoured when a recording starts: ffmpeg cannot be muted
//! mid-run, so the control is disabled for the whole recording and a blocked attempt shows a short HUD toast.

use super::*;
use super::sheet::{glass_fill, ring_rrect};

pub const TOGGLE: i32 = 28;
pub const GAP: i32 = 8;
pub const TOAST_MS: u64 = 1500;
pub const TOAST_FADE_MS: u64 = 140;
pub const BLOCKED_TEXT: &str = "Cannot change audio during recording";

/// What the control shows and does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MuteState {
    /// the microphone is on for the next recording
    On,
    /// muted before recording
    Muted,
    /// a recording runs, audio was on at its start
    RecordingOn,
    /// a recording runs, audio was muted at its start
    RecordingMuted,
    /// microphone permission denied
    Denied,
}

impl MuteState {
    pub fn tooltip(self) -> &'static str {
        match self {
            MuteState::On => "Microphone on",
            MuteState::Muted => "Microphone muted",
            MuteState::RecordingOn => "Audio active \u{2014} mute unavailable during recording",
            MuteState::RecordingMuted => "Audio muted \u{2014} unmute unavailable during recording",
            MuteState::Denied => "Microphone access denied",
        }
    }

    pub fn interactive(self) -> bool {
        matches!(self, MuteState::On | MuteState::Muted)
    }

    pub fn slashed(self) -> bool {
        matches!(self, MuteState::Muted | MuteState::RecordingMuted | MuteState::Denied)
    }
}

/// The 24 x 24 `mic` / `mic-off` glyph (1.5 px stroke, round caps) in a 20 x 20 area centred on (cx, cy).
pub fn mic_glyph(buf: &mut Renderer, cx: f32, cy: f32, ink: Rgb, slash: bool) {
    let s = 20.0 / 24.0;
    let p = |vx: f32, vy: f32| (cx + (vx - 12.0) * s, cy + (vy - 12.0) * s);
    let w = 1.5 * s;
    // the capsule: x 9..15, y 3..13
    let (x0, y0) = p(9.0, 3.0);
    ring_rrect(buf, (x0.round() as i32, y0.round() as i32, (6.0 * s).round() as i32, (10.0 * s).round() as i32), 3.0 * s, w, ink, 1.0);
    // the pick-up arc: the lower half of the circle of radius 7 round (12, 11)
    let steps = 28;
    for i in 0..=steps {
        let a = std::f32::consts::PI * i as f32 / steps as f32;
        let (x, y) = p(12.0 + 7.0 * a.cos(), 11.0 + 7.0 * a.sin());
        sankasi_toolkit::controls::aa_circle(buf, x, y, w / 2.0, ink);
    }
    let (a, b) = (p(12.0, 18.0), p(12.0, 21.0));
    line(buf, a.0, a.1, b.0, b.1, w, ink);
    let (a, b) = (p(8.0, 21.0), p(16.0, 21.0));
    line(buf, a.0, a.1, b.0, b.1, w, ink);
    if slash {
        let (a, b) = (p(4.0, 4.0), p(20.0, 20.0));
        line(buf, a.0, a.1, b.0, b.1, w, ink);
    }
}

impl CameraUi {
    pub fn mute_state(&self) -> MuteState {
        if self.rec.recording {
            return if self.recording_muted { MuteState::RecordingMuted } else { MuteState::RecordingOn };
        }
        if self.mic_denied {
            return MuteState::Denied;
        }
        if self.audio_muted { MuteState::Muted } else { MuteState::On }
    }

    /// The control's rectangle: 8 px left of the Record button, level with it.
    pub fn mute_rect(&self, w: i32, h: i32) -> Rect {
        let shutter = (w / 2 - 32, h - 24 - 64, 64, 64);
        (shutter.0 - GAP - TOGGLE, shutter.1 + (64 - TOGGLE) / 2, TOGGLE, TOGGLE)
    }

    /// The control is part of the video controls: in Video mode and while recording.
    pub fn mute_shown(&self) -> bool {
        self.mode == Mode::Video || self.rec.recording
    }

    /// Toggle before recording; during a recording nothing changes and the toast says why; denied: nothing.
    pub fn toggle_mute(&mut self) -> bool {
        if self.rec.recording {
            self.toast = Some((BLOCKED_TEXT.to_string(), self.now_ms));
            return false;
        }
        if self.mic_denied {
            return false;
        }
        self.audio_muted = !self.audio_muted;
        true
    }

    pub(super) fn draw_mute(&mut self, buf: &mut Renderer, theme: &Theme, w: i32, h: i32) {
        if !self.mute_shown() {
            return;
        }
        let r = self.mute_rect(w, h);
        let st = self.mute_state();
        let (cx, cy) = (r.0 as f32 + 14.0, r.1 as f32 + 14.0);
        let bgpx = {
            let k = buf.scale_f();
            let (bw, bh) = buf.size_px();
            pixel(buf, ((cx * k) as i32).clamp(0, bw as i32 - 1), ((cy * k) as i32).clamp(0, bh as i32 - 1))
        };
        let hot = st.interactive() && self.hover.as_deref() == Some("mute");
        if hot {
            rrect_a(buf, r, 10.0, tok(theme, "hover"), 1.0);
        }
        let base = match st {
            MuteState::On | MuteState::RecordingOn => tok(theme, "text_primary"),
            MuteState::Muted | MuteState::RecordingMuted => tok(theme, "text_muted"),
            MuteState::Denied => tok(theme, "danger"),
        };
        // disabled while recording: 40 %; denied: 60 % (nothing on the page is colour alone: the slash says "off")
        let under = if hot { tok(theme, "hover") } else { bgpx };
        let ink = match st {
            MuteState::RecordingOn | MuteState::RecordingMuted => mix(under, base, 0.4),
            MuteState::Denied => mix(under, base, 0.6),
            _ => base,
        };
        mic_glyph(buf, cx, cy, ink, st.slashed());
        if st.interactive() {
            self.hits.add(r, "mute");
        }
    }

    /// The tooltip under the pointer, above the control.
    pub(super) fn draw_mute_tooltip(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        if !self.mute_shown() || self.hover_mute_at_all.is_none() {
            return;
        }
        let r = self.mute_rect(w, h);
        let text = self.mute_state().tooltip();
        let tw = text_w(&fonts.caption, text);
        let (bw, bh) = (tw + 20, 26);
        let x = (r.0 + r.2 / 2 - bw / 2).clamp(8, (w - bw - 8).max(8));
        let box_ = (x, r.1 - bh - 8, bw, bh);
        rrect_a(buf, (box_.0 - 1, box_.1 + 1, box_.2 + 2, box_.3 + 2), 9.0, [0, 0, 0], 0.3);
        rrect(buf, box_, 8.0, tok(theme, "popover"));
        ring_rrect(buf, box_, 8.0, 1.0, tok(theme, "border"), 1.0);
        text_row(buf, &mut fonts.caption, box_.0 + 10, box_.1, box_.3, text, tok(theme, "text_primary"));
    }

    /// The HUD toast: `material.hud` glass at the top, in for 140 ms, 1.5 s, out for 140 ms.
    pub(super) fn draw_toast(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32) {
        let Some((text, t0)) = self.toast.clone() else { return };
        let age = self.now_ms.saturating_sub(t0);
        if age >= TOAST_MS {
            self.toast = None;
            return;
        }
        let opacity = if self.reduce_motion {
            1.0
        } else if age < TOAST_FADE_MS {
            age as f32 / TOAST_FADE_MS as f32
        } else if age + TOAST_FADE_MS > TOAST_MS {
            (TOAST_MS - age) as f32 / TOAST_FADE_MS as f32
        } else {
            1.0
        };
        let snapshot = (opacity < 0.999).then(|| buf.pixels_mut().to_vec());
        let tw = text_w(&fonts.body, &text);
        let box_ = ((w - (tw + 40)) / 2, 56, tw + 40, 36);
        let tint = theme.token("hud").unwrap_or_else(|| tok(theme, "popover"));
        glass_fill(buf, box_, 12.0, tint, theme.reduce_transparency);
        // BL4939 (ux/glass-window-media-apps): the HUD is a glass card with the rim light.
        if !theme.reduce_transparency {
            sankasi_toolkit::glass::rim_light(buf, box_.0, box_.1, box_.2, box_.3, 12.0, 0.45);
        }
        ring_rrect(buf, box_, 12.0, 1.0, tok(theme, "border"), 1.0);
        text_row(buf, &mut fonts.body, box_.0 + 20, box_.1, box_.3, &text, tok(theme, "text_primary"));
        if let Some(snap) = snapshot {
            for (d, s) in buf.pixels_mut().iter_mut().zip(snap) {
                if *d != s {
                    let m = mix([(s >> 16) as u8, (s >> 8) as u8, s as u8], [(*d >> 16) as u8, (*d >> 8) as u8, *d as u8], opacity);
                    *d = ((m[0] as u32) << 16) | ((m[1] as u32) << 8) | m[2] as u32;
                }
            }
        }
    }
}
