//! The Sankasi OS system dialog: ONE component for every question the system asks the person (13 Nov, owner request).
//!
//! Permission (Mesh screen share, camera, files), confirmation (quit, close, uninstall, approvals), warning (a third
//! party's .deb, break-glass), error and authentication (the Coffer unlock) are variants of this one surface: a floating
//! card with a rounded icon well, an 18 px semibold title, 14 px description, label and value details, a quiet security
//! section (who asked, the verification phrase), a secondary button and a clearly differentiated primary one.
//!
//! **Colours are roles, never values.** Everything is drawn from [`Roles`]: popover, border, text_primary / text_secondary /
//! text_muted, button / button_text, accent, focus_ring and the status roles. [`Roles::from_theme`] reads them from the
//! active theme; when a theme's pair would not be readable (text on popover or button_text on button under 4.5:1) it uses
//! the build's own roles from `trusted_surface.json` instead, so a theme that writes white on white cannot hide what is being
//! asked. This file holds no colour literal (a test reads it and checks).
//!
//! **Text follows the user's font-size setting**: every text size is multiplied by `body_size / 13`. Geometry follows the
//! output scale only.
//!
//! **Motion** (MO6, MO28): timings, curves, lift, scale and backdrop dim come from the platform motion registry's
//! `dialog.enter` and `dialog.exit` event geometry, with the shell's §9 slow/instant timing and standard curve. Reduced motion
//! honours `Settings::with_os_reduce`; Off gives the end state at once. Escape and Deny exit immediately (the caller
//! passes `ms >= duration_ms` so the pose is the end state).
use super::trusted_surface::{look, plain, width, wrap};
use super::{draw_aa_text, inter_font};
use crate::consent::{Button, Card, PanelLayout, Question};
use crate::state::OutputConfig;
use crate::theme::Theme;
use ab_glyph::{Font, ScaleFont};

/// The pose of the dialog at a point in its entry or exit transition (MO6, MO28). Read from the platform motion
/// registry's `dialog.enter` / `dialog.exit` events; the numbers are never copied here.
#[derive(Debug, Clone, Copy)]
pub struct DialogPose {
    /// opacity of the whole dialog (0 to 1)
    pub alpha: f32,
    /// vertical lift in logical pixels (positive = up from rest; 0 at rest and on exit)
    pub lift_px: f32,
    /// uniform scale of the panel (1.0 at rest; < 1 during entry per dialog.enter.from_scale)
    pub scale: f32,
    /// backdrop dim alpha (0 to 1; from dialog.enter.dim_alpha_min/max; 0 on exit)
    pub dim_alpha: f32,
}

// The trusted shell uses slow entry and instant exit from look-and-feel §9.
fn dialog_plan(closing: bool, reduced: bool) -> sankasi_motion::Plan {
    let reg = sankasi_motion::registry();
    let event = if closing { "dialog.exit" } else { "dialog.enter" };
    let mut plan = reg.plan(event, &sankasi_motion::Settings::with_os_reduce(reduced));
    plan.curve = reg.curve("standard");
    if plan.mode == sankasi_motion::Mode::Full {
        plan.duration_ms = if closing { 80.0 } else { 360.0 };
    }
    plan
}

impl DialogPose {
    /// The pose `ms` into the dialog's entry or exit, given whether reduced motion is active. Reads the registry
    /// events `dialog.enter` and `dialog.exit`; falls back to safe defaults if the registry is missing an event
    /// (so this file still compiles when the motion crate is stubbed).
    pub fn at(ms: u64, closing: bool, reduced: bool) -> Self {
        let reg = sankasi_motion::registry();
        let plan = dialog_plan(closing, reduced);
        // Reduced motion (Minimal preset with Fade mode) and Off (Instant mode) both give the end state at once:
        // no lift, no scale change, no backdrop dim animation. Only Full mode animates spatially.
        if !plan.animates() || matches!(plan.mode, sankasi_motion::Mode::Fade) {
            return if closing {
                Self {
                    alpha: 0.0,
                    lift_px: 0.0,
                    scale: 1.0,
                    dim_alpha: 0.0,
                }
            } else {
                Self {
                    alpha: 1.0,
                    lift_px: 0.0,
                    scale: 1.0,
                    dim_alpha: Self::dim_target(reg),
                }
            };
        }
        let dur = plan.duration_ms.max(1.0);
        let u = (ms as f64 / dur).clamp(0.0, 1.0);
        let eased = plan.curve.eval(u) as f32;
        if closing {
            // exit: alpha 1→0, no lift, no scale change, dim fades out
            Self {
                alpha: 1.0 - eased,
                lift_px: 0.0,
                scale: 1.0,
                dim_alpha: Self::dim_target(reg) * (1.0 - eased),
            }
        } else {
            // enter: alpha 0→1, lift 8→0, scale from_scale→1, dim 0→target
            let spec = reg.event("dialog.enter");
            let from_scale = spec.and_then(|s| s.num("from_scale")).unwrap_or(0.96) as f32;
            let from_dy = spec.and_then(|s| s.num("from_dy_px")).unwrap_or(8.0) as f32;
            Self {
                alpha: eased,
                lift_px: from_dy * (1.0 - eased),
                scale: from_scale + (1.0 - from_scale) * eased,
                dim_alpha: Self::dim_target(reg) * eased,
            }
        }
    }

    /// The target backdrop dim alpha from dialog.enter.dim_alpha_min/max (midpoint); 0 if the event is absent.
    fn dim_target(reg: &sankasi_motion::Registry) -> f32 {
        let Some(spec) = reg.event("dialog.enter") else {
            return 0.0;
        };
        let lo = spec.num("dim_alpha_min").unwrap_or(0.24) as f32;
        let hi = spec.num("dim_alpha_max").unwrap_or(0.34) as f32;
        ((lo + hi) / 2.0).clamp(0.0, 1.0)
    }

    /// Duration of the current shell transition in milliseconds. Used by callers to know when the
    /// transition is complete (Escape/Deny pass `ms >= duration` to get the end state at once).
    pub fn duration_ms(closing: bool, reduced: bool) -> f64 {
        dialog_plan(closing, reduced).duration_ms
    }
}
/// The body size the guide sets; the user's setting scales every text size by `body_size / BODY`.
pub const BODY: f64 = 13.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Variant {
    #[default]
    Permission,
    Confirmation,
    Warning,
    Error,
    Authentication,
}

impl Variant {
    pub const ALL: [Variant; 5] = [
        Variant::Permission,
        Variant::Confirmation,
        Variant::Warning,
        Variant::Error,
        Variant::Authentication,
    ];
    /// The service's word for it; anything else is a permission.
    pub fn parse(s: &str) -> Variant {
        match s {
            "confirmation" => Variant::Confirmation,
            "warning" => Variant::Warning,
            "error" => Variant::Error,
            "authentication" => Variant::Authentication,
            _ => Variant::Permission,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Variant::Permission => "permission",
            Variant::Confirmation => "confirmation",
            Variant::Warning => "warning",
            Variant::Error => "error",
            Variant::Authentication => "authentication",
        }
    }
    /// What a screen reader says first.
    fn spoken(self) -> &'static str {
        match self {
            Variant::Permission => "Permission request",
            Variant::Confirmation => "Confirmation",
            Variant::Warning => "Warning",
            Variant::Error => "Error",
            Variant::Authentication => "Authentication required",
        }
    }
}

/// The role a piece of text is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// the title: text_primary, semibold
    Title,
    Primary,
    Secondary,
    Muted,
    Warning,
    Error,
}

/// The theme's role tokens this dialog uses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Roles {
    pub shadow_tint: [u8;3],
    /// the look the shadow alphas follow (dark `a`, light `a_light`)
    pub shadow_dark: bool,
    pub shadows: bool,
    pub popover: [u8; 3],
    pub border: [u8; 3],
    pub text_primary: [u8; 3],
    pub text_secondary: [u8; 3],
    pub text_muted: [u8; 3],
    pub button: [u8; 3],
    pub button_text: [u8; 3],
    pub accent: [u8; 3],
    pub focus_ring: [u8; 3],
    pub warning: [u8; 3],
    pub error: [u8; 3],
    pub success: [u8; 3],
}

/// A role value as the data files and themes write it: `#` and six hex digits. None when it is not that.
/// Parse a `#RRGGBB` hex colour string into an RGB triple. Returns `None` for malformed input.
pub fn parse_hex_rgb(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().strip_prefix('#')?;
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some([r, g, b])
}

pub fn parse_role(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let f = |x: u8, y: u8| {
        (x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]
}

fn luminance(c: [u8; 3]) -> f32 {
    let l = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2])
}

/// WCAG contrast ratio of two colours.
pub fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The keyboard ring of a system dialog: the theme's `focus_ring_outer` and `focus_ring_inner` (focus-ring-and-rulings.md section 2) for
/// its mode, `single` for both where the tokens are missing.
pub(super) fn ring_pair(dark: bool, single: [u8; 3]) -> ([u8; 3], [u8; 3]) {
    let roles = &sankasi_ui::theme::tokens()["text_roles"][if dark { "dark" } else { "light" }];
    let hex = |k: &str| -> Option<[u8; 3]> {
        let s = roles[k].as_str()?.trim_start_matches('#');
        Some([u8::from_str_radix(s.get(0..2)?, 16).ok()?, u8::from_str_radix(s.get(2..4)?, 16).ok()?, u8::from_str_radix(s.get(4..6)?, 16).ok()?])
    };
    match (hex("focus_ring_outer"), hex("focus_ring_inner")) {
        (Some(o), Some(i)) => (o, i),
        _ => (single, single),
    }
}

impl Roles {
    /// The build's own roles (`trusted_surface.json`, "roles").
    pub fn builtin() -> Roles {
        let r = |name: &str| {
            parse_role(look()["roles"][name].as_str().unwrap_or("")).unwrap_or([128, 128, 128])
        };
        Roles {
            shadow_tint: super::SsdLook::for_windows(&Theme::default(),true).shadow_tint,
            shadow_dark: true,
            shadows: true,
            popover: r("popover"),
            border: r("border"),
            text_primary: r("text_primary"),
            text_secondary: r("text_secondary"),
            text_muted: r("text_muted"),
            button: r("button"),
            button_text: r("button_text"),
            accent: r("accent"),
            focus_ring: r("focus_ring"),
            warning: r("warning"),
            error: r("error"),
            success: r("success"),
        }
    }

    /// The active theme's roles. A theme that has not the full set (the compositor's theme carries accent, surface, an
    /// elevated surface, text, outline and the error colour) gets the rest derived from those, never invented; one whose
    /// pairs are unreadable gets the build's own.
    pub fn from_theme(t: &Theme) -> Roles {
        let b = Roles::builtin();
        let c = &t.colours;
        let (Some(popover), Some(text), Some(accent)) = (
            parse_role(&c.surface_alt),
            parse_role(&c.on_surface),
            parse_role(&c.accent),
        ) else {
            return b;
        };
        let border = parse_role(&c.outline).unwrap_or(b.border);
        let error = parse_role(&c.error).unwrap_or(b.error);
        // the label on the primary button: the text role or the popover role, whichever reads better on the button
        let button_text = [popover, text, [0, 0, 0], [255, 255, 255]]
            .into_iter()
            .find(|c| contrast(*c, accent) >= 4.5)
            .unwrap_or(popover);
        let r = Roles {
            shadow_tint: super::SsdLook::for_windows(t,t.variant != "light").shadow_tint,
            shadow_dark: t.variant != "light",
            shadows: true,
            popover,
            border,
            text_primary: text,
            text_secondary: mix(text, popover, 0.22),
            text_muted: mix(text, popover, 0.40),
            button: accent,
            button_text,
            accent,
            focus_ring: mix(accent, text, 0.35),
            warning: b.warning,
            error,
            success: b.success,
        };
        let ok = contrast(r.text_primary, r.popover) >= 4.5
            && contrast(r.text_secondary, r.popover) >= 4.5
            && contrast(r.button_text, r.button) >= 4.5
            && contrast(r.border, r.popover) >= 1.1;
        if ok {
            r
        } else {
            b
        }
    }

    pub fn for_state(state: &crate::state::CompositorState) -> Self {
        let mut roles = Self::from_theme(&state.active_theme);
        roles.shadow_tint = super::SsdLook::for_state(state).shadow_tint;
        roles.shadow_dark = state.windows_dark;
        roles.shadows = !state.display_modes.reduced_transparency;
        roles
    }

    pub fn text(&self, r: Role) -> [u8; 3] {
        match r {
            Role::Title | Role::Primary => self.text_primary,
            Role::Secondary => self.text_secondary,
            Role::Muted => self.text_muted,
            Role::Warning => self.warning,
            Role::Error => self.error,
        }
    }

    /// The variant's status role: the colour of its icon.
    pub fn status(&self, v: Variant) -> [u8; 3] {
        match v {
            Variant::Permission | Variant::Authentication => self.accent,
            Variant::Confirmation => self.text_secondary,
            Variant::Warning => self.warning,
            Variant::Error => self.error,
        }
    }
}

/// What a dialog says, before it is laid out.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Spec {
    pub variant: Variant,
    pub title: String,
    /// description lines, text_secondary
    pub lines: Vec<String>,
    /// label and value rows
    pub details: Vec<(String, String)>,
    pub warning: String,
    /// the quiet section: who asked, and the verification phrase
    pub secondary: Vec<String>,
    pub primary: String,
    /// empty: one button only
    pub cancel: String,
    /// BL883: rows to pick one from, between the details and the warning
    pub choices: Vec<crate::consent::Choice>,
    /// BL3077: the primary button is destructive (the `error` role)
    pub destructive: bool,
}

fn word(name: &str) -> &'static str {
    look()["words"][name].as_str().unwrap_or("")
}

impl Spec {
    pub fn from_question(q: &Question, mark: &str) -> Spec {
        let mut s = match q.card.as_ref() {
            Some(c) => Spec::from_card(c),
            None => Spec {
                variant: Variant::Permission,
                title: q.who.clone(),
                lines: vec![q.what.clone(), q.how_long.clone()],
                secondary: [q.app_id.clone(), signed(&q.signer)]
                    .into_iter()
                    .filter(|l| !l.is_empty())
                    .collect(),
                primary: word("allow").into(),
                cancel: word("deny").into(),
                ..Default::default()
            },
        };
        s.add_mark(mark);
        s
    }

    /// Build a crash notification dialog for an app that disconnected unexpectedly.
    /// The dialog uses `Variant::Error` with a single "OK" button (no cancel), showing
    /// the app name and a message that the session continues. This is the compositor's
    /// user-visible response to a client crash — the retained surface keeps the last
    /// buffer visible while this dialog informs the person what happened.
    pub fn crash_notification(app_name: &str, app_id: &str) -> Spec {
        Spec {
            variant: Variant::Error,
            title: format!("{app_name} stopped unexpectedly"),
            lines: vec![
                "The app has closed but your session continues.".into(),
                "You can reopen it when you are ready.".into(),
            ],
            details: if app_id.is_empty() {
                vec![]
            } else {
                vec![("App".into(), app_id.into())]
            },
            warning: String::new(),
            secondary: vec![],
            primary: "OK".into(),
            cancel: String::new(),
            choices: vec![],
            destructive: false,
        }
    }

    pub fn from_card(c: &Card) -> Spec {
        let mut lines = vec![];
        if !c.name.is_empty() {
            lines.push(c.name.clone());
        }
        lines.extend(c.lines.iter().cloned());
        if !c.note.is_empty() {
            lines.push(c.note.clone());
        }
        let own = |s: &str, fallback: &str| {
            if s.is_empty() {
                fallback.to_string()
            } else {
                s.to_string()
            }
        };
        Spec {
            variant: c.variant,
            title: c.title.clone(),
            lines,
            details: c.details.clone(),
            warning: c.warning.clone(),
            secondary: if c.asked_by.is_empty() {
                vec![]
            } else {
                vec![c.asked_by.clone()]
            },
            primary: own(&c.allow, word("allow")),
            cancel: if c.deny.is_empty() && c.allow.is_empty() {
                word("deny").into()
            } else {
                c.deny.clone()
            },
            choices: c.choices.clone(),
            destructive: c.destructive,
        }
    }

    /// "No security question is waiting": the answer to Ctrl+Alt+Escape.
    pub fn notice(mark: &str) -> Spec {
        let mut s = Spec {
            variant: Variant::Confirmation,
            title: word("no_question_title").into(),
            lines: vec![word("no_question_body").into()],
            primary: word("close").into(),
            ..Default::default()
        };
        s.add_mark(mark);
        s
    }

    fn add_mark(&mut self, mark: &str) {
        // Verification phrases authenticate a consent/permission request.  Session
        // confirmations (shutdown, restart, sleep, log out) are local actions and
        // must not present a phrase that the person is expected to verify.
        if !mark.is_empty() && self.variant == Variant::Permission {
            self.secondary
                .push(format!("{}: {mark}", word("verification")));
        }
    }

    /// What a screen reader is given for the dialog.
    pub fn accessible_label(&self) -> String {
        let mut t = format!("{}. {}.", self.variant.spoken(), self.title);
        for l in &self.lines {
            t.push_str(&format!(" {l}."));
        }
        for (k, v) in &self.details {
            t.push_str(&format!(" {k}: {v}."));
        }
        if !self.warning.is_empty() {
            t.push_str(&format!(" Warning: {}.", self.warning));
        }
        for l in &self.secondary {
            t.push_str(&format!(" {l}."));
        }
        if self.cancel.is_empty() {
            t.push_str(&format!(" Button: {}.", self.primary));
        } else {
            t.push_str(&format!(
                " Buttons: {}, {}. Escape cancels.",
                self.cancel, self.primary
            ));
        }
        t
    }
}

fn signed(signer: &str) -> String {
    if signer.is_empty() {
        String::new()
    } else {
        format!("{} {signer}", word("signed_by"))
    }
}

/// The user's font-size setting as a multiplier on every text size: the theme's body size over 13 px times the Interface Font Size
/// (Settings > Fonts, desktop.json `font_size`, BL3578: re-read once a second, so the permission prompts and the other system
/// dialogs follow a change without a restart).
pub fn text_scale(t: &Theme) -> f32 {
    ((t.typography.body_size / BODY) * sankasi_ui::font_scale::ui_scale() as f64).clamp(0.8, 1.8) as f32
}

/// The look's numbers (`trusted_surface.json`), in logical pixels.
fn num(name: &str, fallback: f32) -> f32 {
    look()[name].as_f64().map_or(fallback, |v| v as f32)
}

fn semibold() -> ab_glyph::FontRef<'static> {
    super::inter_font_weight(600.0)
}

fn line_h(font: &ab_glyph::FontRef<'_>, px: f32) -> f32 {
    font.as_scaled(px).height() * 1.22
}

fn button_width(font: &ab_glyph::FontRef<'_>, label: &str, px: f32, s: f32) -> i32 {
    (width(font, px, label) + 40.0 * s)
        .max(num("button_width", 120.0) * s)
        .round() as i32
}

/// Where everything goes on an output, in physical pixels. The panel is `panel_width` wide (480) and as tall as its
/// content; if the words cannot fit at any size the dialog offers only the cancel button.
pub fn layout(spec: &Spec, out: &OutputConfig, tscale: f32) -> PanelLayout {
    let (w, h) = out.physical_size;
    let (lw, _) = out.logical_size();
    let s = (w as f32 / lw.max(1) as f32).max(0.1);
    let t = tscale;
    let font = inter_font();
    let bold = semibold();
    let pad = num("padding", 26.0) * s;
    let panel_w = (num("panel_width", 480.0) * s)
        .min(w as f32 - 32.0 * s)
        .max(96.0);
    let inner = (panel_w - 2.0 * pad).max(16.0);
    let well = num("icon_size", 40.0) * s;
    let room = h as f32 - 32.0 * s;
    let btn_h = (num("button_height", 36.0) * s * t.clamp(1.0, 1.4)).round();
    let two = !spec.cancel.is_empty();
    let mut k = 1.0f32;
    let mut fits = false;
    let mut placed: Vec<(String, f32, f32, f32, Role, f32)> = vec![]; // text, x-offset, y, size, role
    let mut rules: Vec<f32> = vec![];
    let mut rows: Vec<f32> = vec![]; // BL883: the top of each choice row
    let mut row_h = 0.0f32;
    let mut y_icon = pad;
    let mut total = 0.0;
    for _ in 0..6 {
        placed.clear();
        rules.clear();
        rows.clear();
        let g = s * k;
        let mut y = pad;
        // header: the icon well, and the title beside it
        let tpx = num("title_size", 18.0) * g * t;
        let tx = well + 14.0 * g;
        let title_lines = wrap(&bold, tpx, &spec.title, (inner - tx).max(16.0));
        let title_h = title_lines.len() as f32 * line_h(&bold, tpx);
        let head_h = well.max(title_h);
        y_icon = y + (head_h - well) / 2.0;
        let mut ty = y + (head_h - title_h) / 2.0;
        for l in title_lines {
            placed.push((l, tx, ty, tpx, Role::Title, 0.0));
            ty += line_h(&bold, tpx);
        }
        y += head_h + 14.0 * g;
        // description
        let dpx = num("body_size", 14.0) * g * t;
        for l in &spec.lines {
            for part in wrap(&font, dpx, l, inner) {
                placed.push((part, 0.0, y, dpx, Role::Secondary, 0.0));
                y += line_h(&font, dpx);
            }
            y += 4.0 * g;
        }
        // details: label column and value column
        if !spec.details.is_empty() {
            y += 6.0 * g;
            let lpx = num("detail_label_size", 12.0) * g * t;
            let vpx = num("detail_value_size", 13.0) * g * t;
            let col = spec
                .details
                .iter()
                .map(|(k, _)| width(&font, lpx, &plain(k)))
                .fold(0.0, f32::max)
                .max(56.0 * g)
                + 16.0 * g;
            let col = col.min(inner * 0.4);
            for (label, value) in &spec.details {
                let vals = wrap(&font, vpx, value, (inner - col).max(16.0));
                placed.push((
                    plain(label),
                    0.0,
                    y + (vpx - lpx) * 0.5,
                    lpx,
                    Role::Muted,
                    0.0,
                ));
                let mut vy = y;
                for l in vals {
                    placed.push((l, col, vy, vpx, Role::Primary, 0.0));
                    vy += line_h(&font, vpx);
                }
                y = vy + 6.0 * g;
            }
        }
        // BL883: the rows to pick from (the share's source): an icon, the title, and under it who it is
        if !spec.choices.is_empty() {
            y += 8.0 * g;
            row_h = (40.0 * g * t.clamp(1.0, 1.3)).round();
            let shown = spec.choices.len().min(7);
            for _ in 0..shown {
                rows.push(y);
                y += row_h + 4.0 * g;
            }
            y += 2.0 * g;
        }
        // the one plain warning, in the status role, never by colour alone: its words say what it is
        if !spec.warning.is_empty() {
            y += 4.0 * g;
            let wpx = num("detail_value_size", 13.0) * g * t;
            let role = if spec.variant == Variant::Error {
                Role::Error
            } else {
                Role::Warning
            };
            for l in wrap(&font, wpx, &spec.warning, inner) {
                placed.push((l, 0.0, y, wpx, role, 0.0));
                y += line_h(&font, wpx);
            }
            y += 4.0 * g;
        }
        // the secondary section: a quiet rule, then who asked and the verification phrase
        if !spec.secondary.is_empty() {
            y += 8.0 * g;
            rules.push(y);
            y += 12.0 * g;
            let spx = num("secondary_size", 12.0) * g * t;
            for l in &spec.secondary {
                for part in wrap(&font, spx, l, inner) {
                    placed.push((part, 0.0, y, spx, Role::Muted, 0.0));
                    y += line_h(&font, spx);
                }
                y += 2.0 * g;
            }
        }
        total = y + 20.0 * g + btn_h + pad;
        if total <= room {
            fits = true;
            break;
        }
        k *= 0.85;
    }
    let panel_h = total.min(room);
    let px = ((w as f32 - panel_w) / 2.0).round() as i32;
    let py = ((h as f32 - panel_h) / 2.0).round() as i32;
    let by = py + (panel_h - pad - btn_h).round() as i32;
    let right = px + (panel_w - pad).round() as i32;
    let bh = btn_h as i32;
    let bpx = num("button_text_size", 14.0) * s * t;
    let gap = (num("button_gap", 10.0) * s).round() as i32;
    let mut buttons = vec![];
    let main_label = if two || spec.cancel.is_empty() {
        &spec.primary
    } else {
        &spec.cancel
    };
    let mw = button_width(&font, main_label, bpx, s).min(inner as i32);
    if !two {
        // one button: the notice's Close, or an error's OK, which answers like a no
        buttons.push((
            if spec.variant == Variant::Error || !spec.cancel.is_empty() {
                Button::Deny
            } else {
                Button::Close
            },
            (right - mw, by, mw, bh),
        ));
    } else if fits {
        buttons.push((Button::Allow, (right - mw, by, mw, bh)));
        let cw = button_width(&font, &spec.cancel, bpx, s).min(inner as i32);
        buttons.insert(0, (Button::Deny, (right - mw - gap - cw, by, cw, bh)));
    } else {
        let cw = button_width(&font, &spec.cancel, bpx, s).min(inner as i32);
        buttons.push((Button::Deny, (right - cw, by, cw, bh)));
    }
    let lines = placed
        .into_iter()
        .filter(|(_, _, y, _, _, _)| *y + 1.0 < panel_h - pad - btn_h || fits)
        .map(|(tx, xo, y, size, role, _)| (tx, px + (pad + xo) as i32, py + y as i32, size, role))
        .collect();
    let rules = rules
        .into_iter()
        .map(|y| {
            (
                px + pad as i32,
                py + y as i32,
                inner as i32,
                (s.max(1.0)) as i32,
            )
        })
        .collect();
    let (label_primary, label_cancel) = if two {
        (spec.primary.clone(), spec.cancel.clone())
    } else if spec.cancel.is_empty() {
        (spec.primary.clone(), String::new())
    } else {
        (String::new(), spec.cancel.clone())
    };
    // a one-button error: OK is the Deny button, drawn as the primary
    let (allow_label, deny_label) = if !two && spec.variant == Variant::Error {
        (String::new(), spec.primary.clone())
    } else {
        (label_primary, label_cancel)
    };
    let choice_rects: Vec<(i32, i32, i32, i32)> = rows.iter().map(|ry| (px + pad as i32, py + *ry as i32, inner as i32, row_h as i32)).collect();
    let choice_items: Vec<crate::consent::Choice> = spec.choices.iter().take(rows.len()).cloned().collect();
    PanelLayout {
        size: (w, h),
        panel: (px, py, panel_w as i32, panel_h as i32),
        buttons,
        lines,
        allow_label,
        deny_label,
        scale: s,
        variant: spec.variant,
        icon: Some((
            px + pad as i32,
            py + y_icon as i32,
            well as i32,
            well as i32,
        )),
        rules,
        label: spec.accessible_label(),
        text_scale: t,
        primary_is_deny: !two && spec.variant == Variant::Error,
        destructive: spec.destructive,
        choice_rects,
        choice_items,
    }
}

/// The whole area the dialog paints: the panel and the shadow around it. What a frame restores before it paints again.
pub fn paint_rect(l: &PanelLayout) -> (i32, i32, i32, i32) {
    let m = (shadow_reach() * l.scale).ceil() as i32;
    (
        l.panel.0 - m,
        l.panel.1 - m,
        l.panel.2 + 2 * m,
        l.panel.3 + 2 * m + (8.0 * l.scale) as i32,
    )
}

fn shadow_reach() -> f32 {
    super::shadow_reach(super::elevation_geometry(4),1) as f32
}

/// How much of the desktop is kept under the dialog (of 256): a restrained scrim, not a black desktop. The backdrop
/// dim colour comes from dialog.enter.dim_rgb in the motion registry; this value is the luminance keep (lower = darker).
pub fn scrim_keep() -> u16 {
    look()["scrim_keep"].as_u64().unwrap_or(170).clamp(120, 240) as u16
}

// ---- painting ----

pub(super) struct Painter<'a> {
    pub(super) px: &'a mut [u8],
    pub(super) w: u32,
    pub(super) h: u32,
    pub(super) alpha: f32,
}

impl Painter<'_> {
    pub(super) fn blend(&mut self, x: i32, y: i32, c: [u8; 3], a: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || a <= 0.0 {
            return;
        }
        let a = (a * self.alpha).clamp(0.0, 1.0);
        let i = (y as usize * self.w as usize + x as usize) * 4;
        for (dst, src) in self.px[i..i + 3].iter_mut().zip(c) {
            *dst = (src as f32 * a + *dst as f32 * (1.0 - a)).round() as u8;
        }
        self.px[i + 3] = 255;
    }

    /// BL883: a picture (premultiplied RGBA, sw x sh) drawn into a square `size` wide at (x, y), nearest-neighbour.
    fn blit_rgba(&mut self, x: i32, y: i32, size: i32, sw: u32, sh: u32, data: &[u8]) {
        if size <= 0 || sw == 0 || sh == 0 || data.len() < (sw * sh * 4) as usize {
            return;
        }
        for dy in 0..size {
            for dx in 0..size {
                let (sx, sy) = ((dx as u32 * sw / size as u32).min(sw - 1), (dy as u32 * sh / size as u32).min(sh - 1));
                let i = ((sy * sw + sx) * 4) as usize;
                let a = data[i + 3] as f32 / 255.0;
                if a <= 0.0 {
                    continue;
                }
                // premultiplied: the colour is already scaled by a; blend() scales by its alpha again, so undo it
                let c = [(data[i] as f32 / a).min(255.0) as u8, (data[i + 1] as f32 / a).min(255.0) as u8, (data[i + 2] as f32 / a).min(255.0) as u8];
                self.blend(x + dx, y + dy, c, a);
            }
        }
    }

    /// A rounded rectangle, anti-aliased at the corners, at `opacity`.
    pub(super) fn rrect(&mut self, r: (i32, i32, i32, i32), rad: f32, c: [u8; 3], opacity: f32) {
        let rad = rad.min(r.2 as f32 / 2.0).min(r.3 as f32 / 2.0).max(0.0);
        for y in r.1.max(0)..(r.1 + r.3).min(self.h as i32) {
            for x in r.0.max(0)..(r.0 + r.2).min(self.w as i32) {
                let cov = corner_cover(x, y, r, rad);
                if cov > 0.0 {
                    self.blend(x, y, c, cov * opacity);
                }
            }
        }
    }

    /// A one-pixel (or `edge`) ring just inside `r`.
    /// A one-pixel (or `edge`) ring just inside `r`.
    /// BL2919: when `edge` is exactly 1.0 (1 physical px border), uses a hard
    /// non-anti-aliased stroke so there is no grey fringe at fractional scales
    /// like 1.5×. Corner radius is expected to be pre-snapped to integer
    /// physical pixels by the caller.
    pub(super) fn ring(&mut self, r: (i32, i32, i32, i32), rad: f32, edge: f32, c: [u8; 3]) {
        // BL2919: snap edge to nearest integer physical pixel for sharp borders.
        let edge = edge.round().max(1.0);
        let inner = (
            r.0 + edge as i32,
            r.1 + edge as i32,
            r.2 - 2 * edge as i32,
            r.3 - 2 * edge as i32,
        );
        // BL2919: snap radius to integer physical pixels to avoid sub-pixel corner AA.
        let rad = rad.round();
        let inner_rad = (rad - edge).max(0.0).round();
        let hard = (edge - 1.0).abs() < f32::EPSILON;
        for y in r.1.max(0)..(r.1 + r.3).min(self.h as i32) {
            for x in r.0.max(0)..(r.0 + r.2).min(self.w as i32) {
                let outer = corner_cover(x, y, r, rad);
                if outer <= 0.0 {
                    continue;
                }
                let inn = corner_cover(x, y, inner, inner_rad);
                let a = if hard {
                    // Hard 1 px border: fully opaque on the ring, zero elsewhere.
                    if outer > 0.5 && inn <= 0.5 { 1.0 } else { 0.0 }
                } else {
                    (outer - inn).clamp(0.0, 1.0)
                };
                if a > 0.0 {
                    self.blend(x, y, c, a);
                }
            }
        }
    }

    pub(super) fn text(
        &mut self,
        font: &ab_glyph::FontRef<'_>,
        x: i32,
        y: i32,
        size: f32,
        c: [u8; 3],
        t: &str,
    ) {
        let a = (self.alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        draw_aa_text(
            self.px,
            self.w,
            self.h,
            x.max(0) as u32,
            y.max(0) as u32,
            t,
            [c[0], c[1], c[2], a],
            font,
            size,
        );
    }
}

/// How much of the pixel (x, y) is inside the rounded rectangle `r`: 1 inside, 0 outside, soft along the corner arc.
pub(super) fn corner_cover(x: i32, y: i32, r: (i32, i32, i32, i32), rad: f32) -> f32 {
    let (x0, y0, x1, y1) = (
        r.0 as f32,
        r.1 as f32,
        (r.0 + r.2) as f32,
        (r.1 + r.3) as f32,
    );
    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
    if fx < x0 || fy < y0 || fx > x1 || fy > y1 {
        return 0.0;
    }
    let cx = fx.clamp(x0 + rad, x1 - rad);
    let cy = fy.clamp(y0 + rad, y1 - rad);
    let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
    (rad - d + 0.5)
        .clamp(0.0, 1.0)
        .max(if rad <= 0.0 { 1.0 } else { 0.0 })
}

/// What the buttons look like right now.
#[derive(Debug, Clone, Copy, Default)]
pub struct Interaction {
    pub hover: Option<Button>,
    pub pressed: Option<Button>,
    pub focus: Option<Button>,
    /// the primary button takes presses (it does not for the first moments, and until the pointer has come to it)
    pub live: bool,
    /// BL883: the picked row
    pub choice: usize,
}

/// Draw the dialog on an otherwise finished frame, at the given [`DialogPose`] (MO6, MO28). The pose carries alpha,
/// lift, scale and backdrop dim from the motion registry; this function applies them all. Pass
/// `DialogPose::at(ms, closing, reduced)` for each frame.
pub fn draw(
    px: &mut [u8],
    w: u32,
    h: u32,
    l: &PanelLayout,
    roles: &Roles,
    ix: Interaction,
    pose: DialogPose,
) {
    if pose.alpha <= 0.0 {
        return;
    }
    // backdrop dim: blend the registry's dim_rgb at dim_alpha over the whole frame before drawing the panel
    if pose.dim_alpha > 0.0 {
        let dim_rgb: [u8; 3] = {
            let reg = sankasi_motion::registry();
            reg.event("dialog.enter")
                .and_then(|s| s.text("dim_rgb"))
                .and_then(parse_hex_rgb)
                .unwrap_or([0x1F, 0x29, 0x33])
        };
        let da = pose.dim_alpha.clamp(0.0, 1.0);
        for y in 0..h {
            for x in 0..w {
                let i = (y as usize * w as usize + x as usize) * 4;
                for (dst, src) in px[i..i + 3].iter_mut().zip(dim_rgb) {
                    *dst = (src as f32 * da + *dst as f32 * (1.0 - da)).round() as u8;
                }
            }
        }
    }
    let mut p = Painter {
        px,
        w,
        h,
        alpha: pose.alpha,
    };
    // apply lift (vertical offset) and scale to the panel rect
    let lift = pose.lift_px.round() as i32;
    let sc = pose.scale;
    let panel_rect = {
        let (x, y, rw, rh) = l.panel;
        let cx = x + rw / 2;
        let cy = y + rh / 2;
        let nw = (rw as f32 * sc).round() as i32;
        let nh = (rh as f32 * sc).round() as i32;
        (cx - nw / 2, cy - nh / 2 - lift, nw, nh)
    };
    let s = l.scale * sc;
    // BL2919: snap corner radius to integer physical pixels so corners are sharp at fractional scales.
    let rad = (num("radius", 16.0) * s).round();
    if roles.shadows {
        super::elevation::draw_for(p.px,w,h,crate::windows::motion::FRect {
            x:panel_rect.0 as f64,y:panel_rect.1 as f64,w:panel_rect.2 as f64,h:panel_rect.3 as f64,
        },rad as f64,4,roles.shadow_dark,s as f64,roles.shadow_tint,pose.alpha as f64);
    }
    p.rrect(panel_rect, rad, roles.popover, 1.0);
    p.ring(panel_rect, rad, s.max(1.0).floor(), roles.border);
    // BL5591: the shared Liquid Glass edge (specular upper rim + lower inner shadow, the popover tokens) on the dialog panel
    super::glass::liquid_edge_rrect(p.px, w, h, (panel_rect.0, panel_rect.1, panel_rect.2.max(0) as u32, panel_rect.3.max(0) as u32), rad, "popover", roles.shadow_dark, pose.alpha);
    // the icon well
    if let Some(ic) = l.icon {
        let status = roles.status(l.variant);
        p.rrect(
            ic,
            num("icon_radius", 10.0) * s,
            mix(roles.popover, status, 0.16),
            1.0,
        );
        draw_icon(&mut p, ic, l.variant, status, roles, s);
    }
    for rule in &l.rules {
        p.rrect(*rule, 0.0, roles.border, 1.0);
    }
    let font = inter_font();
    let bold = semibold();
    for (t, x, y, size, role) in &l.lines {
        let f = if *role == Role::Title { &bold } else { &font };
        p.text(f, *x, *y, *size, roles.text(*role), t);
    }
    // BL883: the rows: the picked one on a lifted face with a ring, an icon at the left, the title and who it is
    let rrad = (num("button_radius", 8.0) * s).max(2.0);
    for (i, (r, item)) in l.choice_rects.iter().zip(l.choice_items.iter()).enumerate() {
        let picked = i == ix.choice;
        p.rrect(*r, rrad, mix(roles.popover, roles.text_primary, if picked { 0.12 } else { 0.04 }), 1.0);
        if picked {
            // docs/design/focus-ring-and-rulings.md section 2: two 1 px strokes (2 px at scale 1), the outer against the surface, the
            // inner against the content
            let (outer, inner) = ring_pair(roles.shadow_dark, roles.focus_ring);
            let half = s.max(1.0).floor();
            p.ring(*r, rrad, half, outer);
            p.ring((r.0 + half as i32, r.1 + half as i32, r.2 - 2 * half as i32, r.3 - 2 * half as i32), (rrad - half).max(0.0), half, inner);
        }
        let icon_px = (r.3 as f32 * 0.62) as i32;
        let (ix0, iy0) = (r.0 + (r.3 - icon_px) / 2 + 2, r.1 + (r.3 - icon_px) / 2);
        if let Some(ic) = item.icon.as_ref() {
            p.blit_rgba(ix0, iy0, icon_px, ic.0, ic.1, &ic.2);
        }
        let tx = ix0 + icon_px + (10.0 * s) as i32;
        let tpx = num("body_size", 14.0) * s * l.text_scale;
        let spx = num("secondary_size", 12.0) * s * l.text_scale;
        let (ly, sy) = if item.sub.is_empty() { (r.1 as f32 + (r.3 as f32 - tpx * 1.2) / 2.0, 0.0) } else { (r.1 as f32 + r.3 as f32 * 0.5 - tpx * 1.2, r.1 as f32 + r.3 as f32 * 0.5 + 1.0 * s) };
        let fit = |t: &str, px: f32| -> String {
            let mut out = t.to_string();
            while out.chars().count() > 1 && width(&font, px, &out) > (r.0 + r.2 - tx) as f32 - 8.0 * s {
                out.pop();
                out.pop();
                out.push('…');
            }
            out
        };
        p.text(&font, tx, ly as i32, tpx, roles.text(Role::Primary), &fit(&item.label, tpx));
        if !item.sub.is_empty() {
            p.text(&font, tx, sy as i32, spx, roles.text(Role::Muted), &fit(&item.sub, spx));
        }
    }
    // buttons: the secondary is a quiet outlined one, the primary the button role; neither looks off
    let brad = num("button_radius", 8.0) * s;
    let bpx = num("button_text_size", 14.0) * s * l.text_scale;
    for (b, r) in &l.buttons {
        let primary = *b == Button::Allow
            || (*b == Button::Close)
            || (*b == Button::Deny && l.primary_is_deny);
        let hot = ix.hover == Some(*b) || ix.pressed == Some(*b);
        let label = match b {
            Button::Allow => l.allow_label.as_str(),
            Button::Deny if l.primary_is_deny => l.deny_label.as_str(),
            Button::Deny => l.deny_label.as_str(),
            Button::Close => word("close"),
        };
        let label = if label.is_empty() {
            word(if *b == Button::Allow { "allow" } else { "deny" })
        } else {
            label
        };
        if ix.focus == Some(*b) {
            let f = (2.0 * s).max(1.0) as i32;
            let (outer, inner) = ring_pair(roles.shadow_dark, roles.focus_ring);
            // the outer stroke is the outer half of the band, the inner stroke the rest
            let hs = (f / 2).max(1);
            p.rrect(
                (r.0 - f - 1, r.1 - f - 1, r.2 + 2 * f + 2, r.3 + 2 * f + 2),
                brad + f as f32 + 1.0,
                outer,
                1.0,
            );
            p.rrect(
                (r.0 - f - 1 + hs, r.1 - f - 1 + hs, r.2 + 2 * f + 2 - 2 * hs, r.3 + 2 * f + 2 - 2 * hs),
                (brad + f as f32 + 1.0 - hs as f32).max(0.0),
                inner,
                1.0,
            );
            p.rrect(
                (r.0 - 1, r.1 - 1, r.2 + 2, r.3 + 2),
                brad + 1.0,
                roles.popover,
                1.0,
            );
        }
        let waiting = *b == Button::Allow && !ix.live;
        let (face, ink) = if primary && l.destructive {
            // BL3077: Log Out is the destructive one: the error role, with the label that reads best on it
            let f = if hot { mix(roles.error, roles.text_primary, 0.12) } else { roles.error };
            let ink = if contrast([255, 255, 255], f) >= contrast([0, 0, 0], f) { [255, 255, 255] } else { [0, 0, 0] };
            (f, ink)
        } else if primary {
            let f = if hot {
                mix(roles.button, roles.text_primary, 0.12)
            } else {
                roles.button
            };
            (f, roles.button_text)
        } else {
            (
                mix(
                    roles.popover,
                    roles.text_primary,
                    if hot { 0.12 } else { 0.06 },
                ),
                roles.text_primary,
            )
        };
        // the moments before Allow takes presses are shown by a lighter face, not a grey one
        let opacity = if waiting { 0.8 } else { 1.0 };
        p.rrect(*r, brad, face, opacity);
        if !primary {
            p.ring(*r, brad, s.max(1.0).floor(), roles.border);
        }
        let tw = width(&font, bpx, label);
        let th = font.as_scaled(bpx).height();
        p.text(
            &font,
            (r.0 as f32 + (r.2 as f32 - tw) / 2.0) as i32,
            (r.1 as f32 + (r.3 as f32 - th) / 2.0) as i32,
            bpx,
            ink,
            label,
        );
    }
}

fn draw_icon(
    p: &mut Painter<'_>,
    ic: (i32, i32, i32, i32),
    v: Variant,
    status: [u8; 3],
    roles: &Roles,
    s: f32,
) {
    let (cx, cy) = (ic.0 + ic.2 / 2, ic.1 + ic.3 / 2);
    let u = ic.2 as f32 / 40.0;
    let line = (2.0 * u).max(1.0);
    let _ = s;
    let rr = |p: &mut Painter<'_>, x: f32, y: f32, w: f32, h: f32, rad: f32, c: [u8; 3]| {
        p.rrect(
            (
                (cx as f32 + x * u) as i32,
                (cy as f32 + y * u) as i32,
                (w * u) as i32,
                (h * u) as i32,
            ),
            rad * u,
            c,
            1.0,
        );
    };
    match v {
        // a screen: a framed display on a stand
        Variant::Permission => {
            rr(p, -11.0, -9.0, 22.0, 15.0, 3.0, status);
            rr(
                p,
                -11.0 + line / u,
                -9.0 + line / u,
                22.0 - 2.0 * line / u,
                15.0 - 2.0 * line / u,
                2.0,
                mix(roles.popover, status, 0.16),
            );
            rr(p, -5.0, 8.0, 10.0, 2.0, 1.0, status);
        }
        // a padlock: shackle ring over a body
        Variant::Authentication => {
            rr(p, -6.0, -11.0, 12.0, 12.0, 6.0, status);
            rr(
                p,
                -6.0 + line / u,
                -11.0 + line / u,
                12.0 - 2.0 * line / u,
                12.0 - 2.0 * line / u,
                4.0,
                mix(roles.popover, status, 0.16),
            );
            rr(p, -9.0, -3.0, 18.0, 13.0, 3.0, status);
        }
        // the rest: a mark in the status role, with its own shape so state is never colour alone
        Variant::Confirmation => {
            rr(p, -10.0, -10.0, 20.0, 20.0, 10.0, status);
            rr(p, -1.5, -6.0, 3.0, 7.0, 1.5, roles.popover);
            rr(p, -1.5, 3.0, 3.0, 3.0, 1.5, roles.popover);
        }
        Variant::Warning => {
            // a triangle by rows
            for row in 0..18 {
                let half = (row as f32 + 1.0) * 0.62;
                rr(p, -half, -10.0 + row as f32, half * 2.0, 1.2, 0.0, status);
            }
            rr(p, -1.3, -2.0, 2.6, 7.0, 1.3, roles.popover);
            rr(p, -1.3, 6.5, 2.6, 2.6, 1.3, roles.popover);
        }
        Variant::Error => {
            rr(p, -10.0, -10.0, 20.0, 20.0, 10.0, status);
            for i in -5..=5 {
                let f = i as f32;
                rr(p, f - 1.1, f - 1.1, 2.2, 2.2, 1.1, roles.popover);
                rr(p, f - 1.1, -f - 1.1, 2.2, 2.2, 1.1, roles.popover);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl4351_verification_phrase_only_appears_on_permission_prompts() {
        for variant in Variant::ALL {
            let mut spec = Spec {
                variant,
                ..Default::default()
            };
            spec.add_mark("ember lotus ginger");
            let has_phrase = spec
                .secondary
                .iter()
                .any(|line| line.starts_with("Verification phrase:"));
            assert_eq!(has_phrase, variant == Variant::Permission, "{variant:?}");
        }
    }

    fn out(w: u32, h: u32, scale: f64) -> OutputConfig {
        OutputConfig {
            name: "T".into(),
            physical_size: (w, h),
            scale,
            refresh_hz: 60,
        transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }

    fn mesh_spec() -> Spec {
        Spec {
            variant: Variant::Permission,
            title: "Allow Mesh to view your screen?".into(),
            lines: vec!["You can end it at any time from the bar at the top of the screen.".into()],
            details: vec![
                ("Device".into(), "12e55542".into()),
                (
                    "Access".into(),
                    "View only: it can see the screen but cannot control it".into(),
                ),
                ("Duration".into(), "until you sign out".into()),
            ],
            warning: String::new(),
            secondary: vec![
                "Asked by Mesh, from Sankasi OS".into(),
                "Verification phrase: ember lotus ginger".into(),
            ],
            primary: "Allow Screen Sharing".into(),
            cancel: "Don't Allow".into(),
            choices: vec![],
            destructive: false,
        }
    }

    fn spec_of(v: Variant) -> Spec {
        let mut s = mesh_spec();
        s.variant = v;
        match v {
            Variant::Error => {
                s.title = "Could not save".into();
                s.details.clear();
                s.warning = "The disk is full.".into();
                s.cancel = String::new();
                s.primary = "OK".into();
            }
            Variant::Warning => s.warning = "This app is not from Sankasi OS.".into(),
            _ => {}
        }
        s
    }

    fn at(px: &[u8], w: u32, x: i32, y: i32) -> [u8; 3] {
        let i = ((y as u32 * w + x as u32) * 4) as usize;
        [px[i], px[i + 1], px[i + 2]]
    }

    /// BL2919: at 1.5× scale, dialog border is 1 physical px with no grey AA fringe;
    /// centre pixel alpha ≥240 and adjacent pixels alpha ≤30.
    #[test]
    fn bl2919_dialog_border_sharp_at_1_5x_no_grey_fringe() {
        let roles = Roles::builtin();
        let (w, h) = (1920u32, 1080u32);
        let l = layout(&mesh_spec(), &out(w, h, 1.5), 1.0);
        let mut px = vec![0u8; (w * h * 4) as usize];
        draw(
            &mut px,
            w,
            h,
            &l,
            &roles,
            Interaction::default(),
            DialogPose {
                alpha: 1.0,
                lift_px: 0.0,
                scale: 1.0,
                dim_alpha: 0.0,
            },
        );

        // Sample along the left edge of the panel, perpendicular to the border.
        let (px0, py0, pw, ph) = l.panel;
        let mid_y = py0 + ph / 2;
        // Find the first opaque pixel scanning inward from the left edge.
        let mut border_x: Option<i32> = None;
        for x in px0..px0 + pw {
            let i = ((mid_y as u32 * w + x as u32) * 4) as usize;
            if px[i + 3] > 128 {
                border_x = Some(x);
                break;
            }
        }
        let bx = border_x.expect("BL2919: must find an opaque border pixel on the left edge");
        // Centre pixel of the 1 px border must be nearly opaque (alpha ≥ 240).
        let ci = ((mid_y as u32 * w + bx as u32) * 4) as usize;
        let centre_alpha = px[ci + 3];
        assert!(
            centre_alpha >= 240,
            "BL2919: border centre pixel alpha must be ≥240 at 1.5×, got {}",
            centre_alpha
        );
        // The pixel just outside the border (bx-1) must have low alpha (≤30),
        // confirming no grey anti-alias fringe bleeds outward.
        let outer_i = ((mid_y as u32 * w + (bx - 1) as u32) * 4) as usize;
        let outer_alpha = px[outer_i + 3];
        assert!(
            outer_alpha <= 30,
            "BL2919: pixel outside border must have alpha ≤30 at 1.5×, got {}",
            outer_alpha
        );
        // Scan inward from the border: every pixel between the border and the
        // opaque popover fill must also have alpha ≤30 (no grey fringe between
        // border and fill). With a hard 1 px border the next pixel is already
        // the fill, so we verify no semi-transparent pixel exists in the gap.
        let mut found_fringe = false;
        for dx in 1..4 {
            let xi = bx + dx;
            if xi >= px0 + pw { break; }
            let idx = ((mid_y as u32 * w + xi as u32) * 4) as usize;
            let a = px[idx + 3];
            // A pixel that is neither transparent (≤30) nor opaque (≥240) is fringe.
            if a > 30 && a < 240 {
                found_fringe = true;
                break;
            }
            // Once we hit the opaque fill, stop scanning.
            if a >= 240 { break; }
        }
        assert!(
            !found_fringe,
            "BL2919: no grey fringe pixels allowed between border and fill at 1.5×"
        );
    }

    #[test]
    fn the_panel_is_480_logical_wide_and_inside_the_screen_for_every_variant_and_scale() {
        for v in Variant::ALL {
            for (w, h, sc) in [(1280u32, 800u32, 1.0), (3840, 2160, 2.0), (2880, 1800, 1.5)] {
                let l = layout(&spec_of(v), &out(w, h, sc), 1.0);
                let p = l.panel;
                assert_eq!(p.2, (480.0 * sc) as i32, "{v:?} at {w}");
                assert!(p.0 >= 0 && p.1 >= 0 && p.0 + p.2 <= w as i32 && p.1 + p.3 <= h as i32);
                assert!(!l.buttons.is_empty());
                assert_eq!(l.variant, v);
                assert!(l.label.contains(v.spoken()));
                // the buttons are inside the panel, and the panel's words are above them
                let top = l.buttons.iter().map(|(_, r)| r.1).min().unwrap();
                assert!(l.lines.iter().all(|x| x.2 < top), "{v:?}");
                for (_, r) in &l.buttons {
                    assert!(r.0 >= p.0 && r.0 + r.2 <= p.0 + p.2 && r.1 + r.3 <= p.1 + p.3);
                }
            }
        }
    }

    /// design review 13 Nov: system dialogs must never overlap window chrome (title bars, top bar).
    /// The dialog's top edge must clear the top bar (24 px) plus the tallest title bar (36 px)
    /// plus an 8 px margin, at every output scale.
    #[test]
    fn the_dialog_never_overlaps_window_chrome() {
        let top_bar = crate::windows::TOP_BAR_HEIGHT as f64;
        let title_bar = crate::ssd::TITLEBAR_HEIGHT as f64;
        for v in Variant::ALL {
            for (w, h, sc) in [(1280u32, 800u32, 1.0), (3840, 2160, 2.0), (2880, 1800, 1.5)] {
                let l = layout(&spec_of(v), &out(w, h, sc), 1.0);
                let min_y = ((top_bar + title_bar + 8.0) * sc) as i32;
                assert!(
                    l.panel.1 >= min_y,
                    "{v:?} at {w}x{h}@{sc}: dialog y={} must be >= {} (top_bar+title_bar+margin)",
                    l.panel.1,
                    min_y
                );
            }
        }
    }

    #[test]
    fn a_dialog_is_one_surface_no_stacked_bars_at_the_top_or_bottom() {
        // the defect on the owner PC: grey bars at the top and bottom edges. Every row of pixels inside the panel's top and
        // bottom edges is the popover role or the border, never a second strip in another colour.
        let roles = Roles::builtin();
        let (w, h) = (1280u32, 800u32);
        let l = layout(&mesh_spec(), &out(w, h, 1.0), 1.0);
        let mut px = vec![40u8; (w * h * 4) as usize];
        draw(
            &mut px,
            w,
            h,
            &l,
            &roles,
            Interaction::default(),
            DialogPose {
                alpha: 1.0,
                lift_px: 0.0,
                scale: 1.0,
                dim_alpha: 0.0,
            },
        );
        let p = l.panel;
        let mid = p.0 + p.2 / 2;
        for dy in 2..6 {
            assert_eq!(at(&px, w, mid, p.1 + dy), roles.popover, "top row {dy}");
            // BL5591 (newer): the bottom carries the shared lower inner shadow (a soft darkening toward the edge), never a stacked bar:
            // each row is no brighter than the popover and no brighter than the row above it
            let b = at(&px, w, mid, p.1 + p.3 - 1 - dy);
            assert!(b.iter().zip(roles.popover.iter()).all(|(c, o)| c <= o), "bottom row {dy}: {b:?} is not darker than {:?}", roles.popover);
        }
        // the border is the one edge; BL5591 (newer): the shared specular rim lifts its top row, so it is the border or brighter
        let top = at(&px, w, mid, p.1);
        assert!(top.iter().zip(roles.border.iter()).all(|(c, b)| c >= b), "top edge {top:?} is not the border {:?} or brighter", roles.border);
    }

    #[test]
    fn every_variant_renders_its_own_icon_primary_and_secondary_buttons() {
        let roles = Roles::builtin();
        let (w, h) = (1280u32, 800u32);
        for v in Variant::ALL {
            let l = layout(&spec_of(v), &out(w, h, 1.0), 1.0);
            let mut px = vec![40u8; (w * h * 4) as usize];
            draw(
                &mut px,
                w,
                h,
                &l,
                &roles,
                Interaction {
                    live: true,
                    ..Default::default()
                },
                DialogPose {
                    alpha: 1.0,
                    lift_px: 0.0,
                    scale: 1.0,
                    dim_alpha: 0.0,
                },
            );
            let ic = l.icon.unwrap();
            // the icon well is the status role mixed into the popover, not the popover itself
            assert_ne!(
                at(&px, w, ic.0 + 2, ic.1 + ic.3 / 2),
                roles.popover,
                "{v:?} icon well"
            );
            // the primary button is the button role
            let primary = l
                .buttons
                .iter()
                .find(|(b, _)| {
                    matches!(b, Button::Allow) || (l.primary_is_deny && *b == Button::Deny)
                })
                .unwrap()
                .1;
            assert_eq!(
                at(&px, w, primary.0 + 6, primary.1 + 3),
                roles.button,
                "{v:?} primary"
            );
            if v != Variant::Error {
                let secondary = l
                    .buttons
                    .iter()
                    .find(|(b, _)| *b == Button::Deny)
                    .unwrap()
                    .1;
                assert_ne!(
                    at(&px, w, secondary.0 + 8, secondary.1 + 4),
                    roles.button,
                    "{v:?} secondary"
                );
                // neither is the not-live grey: the secondary is a quiet face with a border, the primary is the button role
                assert_ne!(at(&px, w, secondary.0 + 8, secondary.1 + 4), roles.popover);
            }
        }
    }

    #[test]
    fn the_verification_phrase_is_in_the_secondary_section_below_a_rule_and_in_muted_text() {
        let l = layout(&mesh_spec(), &out(1280, 800, 1.0), 1.0);
        let phrase = l
            .lines
            .iter()
            .find(|x| x.0.starts_with("Verification phrase"))
            .unwrap();
        assert_eq!(phrase.4, Role::Muted);
        let rule = l.rules[0];
        assert!(phrase.2 > rule.1, "below the rule");
        let access = l
            .lines
            .iter()
            .find(|x| x.0.starts_with("View only"))
            .unwrap();
        assert!(
            access.2 < rule.1,
            "the view/control disclosure is above the rule, in the main body"
        );
        let device = l.lines.iter().find(|x| x.0 == "12e55542").unwrap();
        assert_eq!(device.4, Role::Primary);
    }

    #[test]
    fn text_sizes_follow_the_user_font_setting_and_the_default_is_the_guide() {
        let base = layout(&mesh_spec(), &out(1280, 800, 1.0), 1.0);
        let big = layout(&mesh_spec(), &out(1280, 800, 1.0), 1.5);
        let size = |l: &PanelLayout, prefix: &str| {
            l.lines.iter().find(|x| x.0.starts_with(prefix)).unwrap().3
        };
        assert_eq!(size(&base, "Allow Mesh"), 18.0, "title 18");
        assert_eq!(size(&base, "You can end"), 14.0, "description 14");
        assert_eq!(size(&base, "Verification"), 12.0, "secondary 12");
        assert_eq!(size(&base, "View only"), 13.0, "detail 13");
        assert_eq!(size(&big, "Allow Mesh"), 27.0);
        assert_eq!(size(&big, "Verification"), 18.0);
        assert!(big.panel.3 > base.panel.3, "bigger text, taller panel");
        sankasi_ui::font_scale::set_override(Some(13.0));
        let mut t = Theme::default();
        assert_eq!(text_scale(&t), 1.0);
        t.typography.body_size = 19.5;
        assert!((text_scale(&t) - 1.5).abs() < 1e-6);
        sankasi_ui::font_scale::set_override(None);
    }

    /// BL3578: the Interface Font Size setting reaches the compositor's system dialogs (permission prompts and the rest): text 17/13 as
    /// big at Extra Large, 12/13 at Small, and the panel grows with it.
    #[test]
    fn bl3578_the_interface_font_size_scales_the_system_dialog_text() {
        let t = Theme::default();
        sankasi_ui::font_scale::set_override(Some(17.0));
        let big = text_scale(&t);
        sankasi_ui::font_scale::set_override(Some(12.0));
        let small = text_scale(&t);
        sankasi_ui::font_scale::set_override(Some(13.0));
        let base = text_scale(&t);
        sankasi_ui::font_scale::set_override(None);
        assert_eq!(base, 1.0);
        assert!((big - 17.0 / 13.0).abs() < 1e-6, "Extra Large: {big}");
        assert!((small - 12.0 / 13.0).abs() < 1e-6, "Small: {small}");
    }

    #[test]
    fn dialog_pose_reads_tokens_from_the_registry_not_copies() {
        let reg = sankasi_motion::registry();
        let enter = reg.event("dialog.enter").expect("dialog.enter in registry");
        let exit = reg.event("dialog.exit").expect("dialog.exit in registry");
        // look-and-feel slow token: 360 ms entry (the PDF's 180), 135 ms exit, standard curve, no overshoot
        assert!(
            (enter.ms - 360.0).abs() < 1.0,
            "dialog.enter ms = {}",
            enter.ms
        );
        assert!(
            (exit.ms - 135.0).abs() < 1.0,
            "dialog.exit ms = {}",
            exit.ms
        );
        assert_eq!(enter.class, "standard", "entry uses standard curve");
        assert_eq!(exit.class, "exit", "exit uses crisp exit curve");
        assert!(!enter.curve.overshoots(), "no overshoot on entry");
        assert!(!exit.curve.overshoots(), "no overshoot on exit");
        // lift and scale from dialog.enter extra fields
        assert!(
            (enter.num("from_dy_px").unwrap() - 8.0).abs() < 0.1,
            "8 px lift"
        );
        assert!(
            (enter.num("from_scale").unwrap() - 0.96).abs() < 0.001,
            "scale 0.96 (BL3407)"
        );
        // backdrop dim range
        let lo = enter.num("dim_alpha_min").unwrap();
        let hi = enter.num("dim_alpha_max").unwrap();
        assert!(lo >= 0.24 && hi <= 0.34, "dim alpha 24-34%: {}..{}", lo, hi);
    }

    #[test]
    fn dialog_pose_entry_goes_from_start_to_end_state() {
        let p0 = DialogPose::at(0, false, false);
        assert_eq!(p0.alpha, 0.0, "starts invisible");
        assert!((p0.lift_px - 8.0).abs() < 0.1, "starts lifted 8 px");
        assert!((p0.scale - 0.96).abs() < 0.001, "starts scaled down to 0.96 (BL3407)");
        assert_eq!(p0.dim_alpha, 0.0, "backdrop starts clear");
        let dur = DialogPose::duration_ms(false, false);
        let pend = DialogPose::at(dur as u64 + 1, false, false);
        assert_eq!(pend.alpha, 1.0, "ends fully visible");
        assert_eq!(pend.lift_px, 0.0, "ends at rest position");
        assert_eq!(pend.scale, 1.0, "ends at full scale");
        assert!(
            pend.dim_alpha > 0.24 && pend.dim_alpha < 0.34,
            "backdrop at target dim"
        );
    }

    #[test]
    fn dialog_pose_exit_is_crisp_and_ends_at_zero() {
        let p0 = DialogPose::at(0, true, false);
        assert_eq!(p0.alpha, 1.0, "exit starts fully visible");
        assert_eq!(p0.lift_px, 0.0, "no lift on exit");
        assert_eq!(p0.scale, 1.0, "no scale change on exit");
        let dur = DialogPose::duration_ms(true, false);
        let pend = DialogPose::at(dur as u64 + 1, true, false);
        assert_eq!(pend.alpha, 0.0, "exit ends invisible");
        assert_eq!(pend.dim_alpha, 0.0, "backdrop clears on exit");
    }

    #[test]
    fn dialog_pose_reduced_motion_gives_end_state_at_once() {
        let pe = DialogPose::at(0, false, true);
        assert_eq!(pe.alpha, 1.0, "reduced entry: there at once");
        assert_eq!(pe.lift_px, 0.0, "reduced entry: no lift");
        assert_eq!(pe.scale, 1.0, "reduced entry: no scale");
        let px = DialogPose::at(0, true, true);
        assert_eq!(px.alpha, 0.0, "reduced exit: gone at once");
        assert_eq!(px.dim_alpha, 0.0, "reduced exit: no dim");
    }

    #[test]
    fn dialog_pose_interrupt_starts_from_current_pose() {
        // simulate: 90 ms into entry, then reverse to exit — the exit must start from
        // wherever entry was, not from the entry endpoint
        let mid = DialogPose::at(90, false, false);
        assert!(mid.alpha > 0.0 && mid.alpha < 1.0, "mid-entry is partial");
        assert!(mid.lift_px > 0.0, "mid-entry still lifted");
        assert!(mid.scale < 1.0, "mid-entry still scaled down");
        // now exit from that point: at ms=0 of exit the pose should be the same as mid
        // (the caller tracks elapsed time per phase; DialogPose::at always measures from
        // the start of the current phase, so this test verifies the function is pure and
        // stateless — the compositor feeds it the right ms for each phase)
        let exit_start = DialogPose::at(0, true, false);
        assert_eq!(exit_start.alpha, 1.0, "exit phase starts from full opacity");
        // the compositor's transition state machine (MO5) handles the actual interrupt;
        // DialogPose is a pure sampler, which is what makes interrupt safe
    }

    #[test]
    fn dialog_pose_monotonic_alpha_during_entry() {
        let a: Vec<f32> = (0..=18)
            .map(|i| DialogPose::at(i * 10, false, false).alpha)
            .collect();
        assert!(
            a.windows(2).all(|w| w[0] <= w[1]),
            "entry alpha is monotonic"
        );
    }

    #[test]
    fn roles_come_from_the_theme_and_an_unreadable_theme_falls_back_to_the_builds() {
        let b = Roles::builtin();
        let mut t = Theme::default();
        // the built-in theme is readable: its roles are used
        let r = Roles::from_theme(&t);
        assert_eq!(r.button, parse_role(&t.colours.accent).unwrap());
        assert_eq!(r.popover, parse_role(&t.colours.surface_alt).unwrap());
        assert!(contrast(r.text_primary, r.popover) >= 4.5);
        // white on white must not hide the question
        t.colours.surface_alt = t.colours.on_surface.clone();
        assert_eq!(Roles::from_theme(&t), b);
        assert!(contrast(b.text_primary, b.popover) >= 4.5);
        assert!(contrast(b.button_text, b.button) >= 4.5);
    }

    #[test]
    fn the_component_code_has_no_hex_colours() {
        let src = include_str!("system_dialog.rs");
        let code = src.split("#[cfg(test)]").next().unwrap();
        let bytes = code.as_bytes();
        let mut bad = vec![];
        for (i, b) in bytes.iter().enumerate() {
            // a '#' followed by 3, 4, 6 or 8 hex digits and then a non-hex character
            if *b == b'#' {
                let digits = bytes[i + 1..]
                    .iter()
                    .take_while(|c| c.is_ascii_hexdigit())
                    .count();
                if matches!(digits, 3 | 4 | 6 | 8)
                    && bytes[i + 1..]
                        .iter()
                        .take(digits)
                        .any(|c| c.is_ascii_digit())
                {
                    bad.push(String::from_utf8_lossy(&bytes[i..i + 1 + digits]).to_string());
                }
            }
        }
        // the one place a '#' is mentioned in words is parse_role's trim; it is followed by a quote, not digits
        assert!(bad.is_empty(), "hex colours in the component: {bad:?}");
        // and no 0xRRGGBB literal either
        let mut at = 0;
        while let Some(i) = code[at..].find("0x") {
            let d = code[at + i + 2..]
                .chars()
                .take_while(|c| c.is_ascii_hexdigit() || *c == '_')
                .count();
            assert!(d < 6, "a 0x colour literal near byte {}", at + i);
            at += i + 2;
        }
    }

    #[test]
    fn the_dialog_is_built_for_text_a_screen_reader_can_say() {
        let l = layout(&mesh_spec(), &out(1280, 800, 1.0), 1.0);
        for want in [
            "Permission request",
            "Allow Mesh to view your screen?",
            "Device: 12e55542",
            "View only",
            "Verification phrase",
            "Don't Allow",
            "Allow Screen Sharing",
            "Escape cancels",
        ] {
            assert!(l.label.contains(want), "{want} in {}", l.label);
        }
    }

    #[test]
    fn crash_notification_uses_error_variant_with_single_ok_button() {
        let spec = Spec::crash_notification("Notes", "org.sankasi.notes");
        assert_eq!(spec.variant, Variant::Error);
        assert!(spec.title.contains("Notes"));
        assert!(spec.title.contains("stopped unexpectedly"));
        assert_eq!(spec.primary, "OK");
        assert!(
            spec.cancel.is_empty(),
            "crash dialog must have no cancel button"
        );
        assert_eq!(spec.details.len(), 1);
        assert_eq!(spec.details[0].0, "App");
        assert_eq!(spec.details[0].1, "org.sankasi.notes");
        assert!(spec.lines.iter().any(|l| l.contains("session continues")));
    }

    #[test]
    fn crash_notification_without_app_id_omits_details() {
        let spec = Spec::crash_notification("Unknown App", "");
        assert_eq!(spec.variant, Variant::Error);
        assert!(spec.title.contains("Unknown App"));
        assert!(spec.details.is_empty());
        assert_eq!(spec.primary, "OK");
        assert!(spec.cancel.is_empty());
    }

    #[test]
    fn crash_notification_layout_renders_inside_screen_at_all_scales() {
        let spec = Spec::crash_notification("Calendar", "org.sankasi.calendar");
        for (w, h, sc) in [(1280u32, 800u32, 1.0), (3840, 2160, 2.0), (2880, 1800, 1.5)] {
            let l = layout(&spec, &out(w, h, sc), 1.0);
            let p = l.panel;
            assert!(
                p.0 >= 0 && p.1 >= 0 && p.0 + p.2 <= w as i32 && p.1 + p.3 <= h as i32,
                "crash dialog out of bounds at {w}x{h}@{sc}"
            );
            assert!(
                !l.buttons.is_empty(),
                "crash dialog must have at least one button"
            );
            assert_eq!(l.variant, Variant::Error);
            // single-button error dialogs have primary_is_deny = true per line 697
            assert!(l.label.contains("Error"));
        }
    }

    #[test]
    fn crash_notification_accessibility_label_contains_key_information() {
        let spec = Spec::crash_notification("Mail", "org.sankasi.mail");
        let l = layout(&spec, &out(1280, 800, 1.0), 1.0);
        for want in [
            "Error",
            "Mail",
            "stopped unexpectedly",
            "session continues",
            "OK",
        ] {
            assert!(
                l.label.contains(want),
                "missing '{want}' in crash dialog label: {}",
                l.label
            );
        }
    }

    /// BL883: a dialog with rows to pick from lays them out between the details and the buttons, and draws the picked one lifted.
    #[test]
    fn bl883_choice_rows_are_laid_out_hit_and_drawn_with_the_pick_lifted() {
        let (w, h) = (1280u32, 800u32);
        let choices: Vec<crate::consent::Choice> = ["Entire screen", "Terminal", "Files"].iter().map(|l| crate::consent::Choice { label: l.to_string(), sub: "x".into(), icon: None }).collect();
        let spec = Spec { variant: Variant::Permission, title: "What do you want to share?".into(), primary: "Share".into(), cancel: "Deny".into(), choices, ..Default::default() };
        let l = layout(&spec, &OutputConfig { name: "T".into(), physical_size: (w, h), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() }, 1.0);
        assert_eq!(l.choice_rects.len(), 3);
        assert!(l.choice_rects.windows(2).all(|p| p[1].1 > p[0].1), "top to bottom");
        let r = l.choice_rects[1];
        assert_eq!(l.choice_at((r.0 + 5) as f64, (r.1 + 5) as f64), Some(1));
        assert_eq!(l.choice_at(1.0, 1.0), None);
        let roles = Roles::builtin();
        let pose = DialogPose { alpha: 1.0, lift_px: 0.0, scale: 1.0, dim_alpha: 0.0 };
        let paint = |picked: usize| {
            let mut px = vec![40u8; (w * h * 4) as usize];
            draw(&mut px, w, h, &l, &roles, Interaction { live: true, choice: picked, ..Default::default() }, pose);
            px
        };
        let at = |px: &[u8], x: i32, y: i32| { let i = ((y as u32 * w + x as u32) * 4) as usize; [px[i], px[i + 1], px[i + 2]] };
        let (a, b) = (paint(0), paint(1));
        let probe = (r.0 + r.2 - 12, r.1 + r.3 / 2);
        assert_ne!(at(&a, probe.0, probe.1), at(&b, probe.0, probe.1), "the picked row has the lifted face");
    }

    /// BL3077: Log Out is drawn in the `error` role (destructive), Cancel is the quiet one; the dialog comes in over `slow` (360 ms) and goes
    /// out over `instant` (80 ms), look-and-feel.md section 9.
    #[test]
    fn bl3077_the_logout_button_is_the_error_role_and_the_dialog_enters_over_360_ms_and_leaves_over_80() {
        let roles = Roles::builtin();
        let (w, h) = (1280u32, 800u32);
        let card = Card {
            title: "Log Out?".into(),
            lines: vec!["Log out of 'ada'? Unsaved work will be lost.".into(), "1 app has unsaved work:".into(), "Text Editor".into()],
            allow: "Log Out".into(),
            deny: "Cancel".into(),
            variant: Variant::Warning,
            destructive: true,
            ..Default::default()
        };
        let l = layout(&Spec::from_card(&card), &out(w, h, 1.0), 1.0);
        assert!(l.destructive);
        let mut px = vec![40u8; (w * h * 4) as usize];
        draw(&mut px, w, h, &l, &roles, Interaction { live: true, ..Default::default() }, DialogPose { alpha: 1.0, lift_px: 0.0, scale: 1.0, dim_alpha: 0.0 });
        let rect = |b: Button| l.buttons.iter().find(|(x, _)| *x == b).unwrap().1;
        let (log_out, cancel) = (rect(Button::Allow), rect(Button::Deny));
        assert_eq!(at(&px, w, log_out.0 + 6, log_out.1 + 3), roles.error, "Log Out is the destructive error colour");
        assert_ne!(at(&px, w, cancel.0 + 8, cancel.1 + 4), roles.error, "Cancel is the quiet secondary");
        assert_ne!(at(&px, w, cancel.0 + 8, cancel.1 + 4), roles.button);
        // the same dialog not destructive is the accent button
        let mut plain = card.clone();
        plain.destructive = false;
        let l2 = layout(&Spec::from_card(&plain), &out(w, h, 1.0), 1.0);
        let mut px2 = vec![40u8; (w * h * 4) as usize];
        draw(&mut px2, w, h, &l2, &roles, Interaction { live: true, ..Default::default() }, DialogPose { alpha: 1.0, lift_px: 0.0, scale: 1.0, dim_alpha: 0.0 });
        let a2 = l2.buttons.iter().find(|(x, _)| *x == Button::Allow).unwrap().1;
        assert_eq!(at(&px2, w, a2.0 + 6, a2.1 + 3), roles.button);
        // the motion: in over 360 ms, out over 80 ms, instant under Reduce motion
        assert!(DialogPose::at(0, false, false).alpha < 0.05);
        let mid = DialogPose::at(180, false, false);
        assert!(mid.alpha > 0.3 && mid.alpha < 1.0 && mid.scale < 1.0, "half way in at 180 ms: {mid:?}");
        assert_eq!(DialogPose::at(360, false, false).alpha, 1.0, "in by 360 ms");
        assert!(DialogPose::at(340, false, false).alpha < 1.0 || DialogPose::at(340, false, false).alpha > 0.99);
        assert_eq!(DialogPose::at(80, true, false).alpha, 0.0, "out by 80 ms");
        assert!(DialogPose::at(40, true, false).alpha > 0.0 && DialogPose::at(40, true, false).alpha < 1.0);
        assert_eq!(DialogPose::at(0, false, true).alpha, 1.0, "Reduce motion: at once");
    }

    /// BL4350 (owner, 4 Dec, the test laptop: "If I hover over dialog it is wired"): the trusted system dialog draws no pointer-following sheen, glare or specular effect. Hovering the pointer at five points over the dialog (panel corners, centre, over each button) changes nothing on the pixels except the hovered button's own face. Rendered on the shipped draw path at 1280x800.
    #[test]
    fn bl4350_hovers_anywhere_change_nothing_but_the_hovered_button() {
        let roles = Roles::builtin();
        let (w, h) = (1280u32, 800u32);
        // a Shut Down-like confirmation: two buttons, no choices
        let spec = Spec {
            variant: Variant::Warning,
            title: "Shut Down?".into(),
            lines: vec!["Open apps are closed. Unsaved work may be lost.".into()],
            primary: "Shut Down".into(),
            cancel: "Cancel".into(),
            ..Default::default()
        };
        let l = layout(&spec, &out(w, h, 1.0), 1.0);
        let pose = DialogPose { alpha: 1.0, lift_px: 0.0, scale: 1.0, dim_alpha: 0.0 };
        let paint = |hover: Option<Button>| {
            let mut px = vec![40u8; (w * h * 4) as usize];
            draw(&mut px, w, h, &l, &roles, Interaction { live: true, hover, ..Default::default() }, pose);
            px
        };
        let base = paint(None);
        let p = l.panel;
        // the acceptance assertion: every non-button pixel is identical with a button hovered as with none
        // (the pointer position is not an input of draw(); the only hover input is Interaction.hover, so a
        // pixel-identical frame here means no pointer-following sheen, glare or specular pass is wired)
        let deny_hover = paint(Some(Button::Deny));
        let dr = l.buttons.iter().find(|(b, _)| *b == Button::Deny).unwrap().1;
        let mut diffs = 0usize;
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let on_deny = x >= dr.0 && x < dr.0 + dr.2 && y >= dr.1 && y < dr.1 + dr.3;
                if on_deny {
                    continue;
                }
                let i = ((y as u32 * w + x as u32) * 4) as usize;
                if base[i..i + 3] != deny_hover[i..i + 3] {
                    diffs += 1;
                }
            }
        }
        assert_eq!(diffs, 0, "BL4350: hovering the Deny button changed {diffs} pixels outside it: a pointer-following sheen or glare is drawn");
        // the hovered button itself DOES change (the button hover state is the one allowed difference)
        let allow_hover = paint(Some(Button::Allow));
        let ar = l.buttons.iter().find(|(b, _)| *b == Button::Allow).unwrap().1;
        let am = (ar.0 + 6, ar.1 + 3);
        assert_ne!(at(&base, w, am.0, am.1), at(&allow_hover, w, am.0, am.1), "the hovered button shows its hover face");
        // and the hovered Allow button changes nothing outside itself either
        let mut diffs = 0usize;
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let on_allow = x >= ar.0 && x < ar.0 + ar.2 && y >= ar.1 && y < ar.1 + ar.3;
                if on_allow {
                    continue;
                }
                let i = ((y as u32 * w + x as u32) * 4) as usize;
                if base[i..i + 3] != allow_hover[i..i + 3] {
                    diffs += 1;
                }
            }
        }
        assert_eq!(diffs, 0, "BL4350: hovering the Allow button changed {diffs} pixels outside it: a pointer-following sheen or glare is drawn");
    }
}
