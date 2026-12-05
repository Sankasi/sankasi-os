//! S14: what the consent question looks like and how it reaches the display. See `crate::consent`.
//!
//! The colours and the font are fixed here, not the theme's: a theme is a file a program of the user can write, and a
//! theme with white on white must not hide what is being asked. The frame is made once from the desktop, dimmed; after
//! that only the panel and the cursor change, so a question costs nothing while nobody moves, however busy the apps are.
use super::system_dialog::{
    draw as sd_draw, layout as sd_layout, paint_rect, Interaction, Roles, Spec,
};
use super::{
    capture_no_cursor, copy_rect, cursor_rect, draw_cursor_vector, draw_remote_bar,
    remote_bar_scale, union_rect, Damage, FrameCache,
};
use crate::consent::{ConsentSurface, PanelLayout, Question};
use crate::state::{CompositorState, OutputConfig, Rect};
use ab_glyph::{Font, ScaleFont};

/// The look, as platform data (`trusted_surface.json`): Graphite Dark roles, the 10 px radius, the words around a question.
pub(super) fn look() -> &'static serde_json::Value {
    static V: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    // Built at build time from `trusted_surface.json` (build.rs): the compositor parses no JSON text of its own (CG6), and a
    // look that went through the decoder could be unreadable at the moment a security question is shown.
    V.get_or_init(|| include!(concat!(env!("OUT_DIR"), "/trusted_surface_look.rs")))
}

fn colour(name: &str) -> [u8; 3] {
    let h = look()["colours"][name]
        .as_str()
        .unwrap_or("#ff00ff")
        .trim_start_matches('#');
    let n = u32::from_str_radix(h, 16).unwrap_or(0xff00ff);
    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}

fn num(name: &str) -> f32 {
    look()[name].as_f64().unwrap_or(0.0) as f32
}

fn word(name: &str) -> &'static str {
    look()["words"][name].as_str().unwrap_or("")
}

/// The width of `text` at `size`, as draw_aa_text lays it out.
pub(super) fn width(font: &ab_glyph::FontRef<'_>, size: f32, text: &str) -> f32 {
    let s = font.as_scaled(size);
    text.chars().map(|c| s.h_advance(s.glyph_id(c))).sum()
}

/// What may be drawn of a string that came from elsewhere: one line, no control characters and no format characters that
/// reorder text.
pub(super) fn plain(s: &str) -> String {
    s.chars()
        .map(|c| {
            let bidi = matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
            if c.is_control() || bidi {
                '\u{fffd}'
            } else {
                c
            }
        })
        .collect()
}

/// `text` in lines no wider than `max`. Every character is kept: a word too long for a line is broken.
pub fn wrap(font: &ab_glyph::FontRef<'_>, size: f32, text: &str, max: f32) -> Vec<String> {
    let mut lines = vec![];
    let mut line = String::new();
    for word in plain(text).split(' ') {
        let candidate = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if width(font, size, &candidate) <= max {
            line = candidate;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        for c in word.chars() {
            let next = format!("{line}{c}");
            if width(font, size, &next) > max && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                line.push(c);
            } else {
                line = next;
            }
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Where everything goes on an output: the system dialog's layout (`system_dialog::layout`) for this question, or the
/// "nothing is asking" notice when there is none. `tscale` is the user's font-size multiplier.
pub fn layout(q: Option<&Question>, mark: &str, out: &OutputConfig) -> PanelLayout {
    layout_scaled(q, mark, out, 1.0)
}

pub fn layout_scaled(
    q: Option<&Question>,
    mark: &str,
    out: &OutputConfig,
    tscale: f32,
) -> PanelLayout {
    let spec = match q {
        Some(q) => Spec::from_question(q, mark),
        None => Spec::notice(mark),
    };
    sd_layout(&spec, out, tscale)
}

/// The layout the surface's question needs on this output, kept until either changes.
pub fn ensure_layout(c: &mut ConsentSurface, out: &OutputConfig) {
    if c.closing() {
        return;
    }
    if c.question().is_none() && !c.notice() {
        c.layout = None;
        return;
    }
    let ts = if c.text_scale > 0.0 {
        c.text_scale
    } else {
        1.0
    };
    if c.layout
        .as_ref()
        .is_some_and(|l| l.size == out.physical_size && l.text_scale == ts)
    {
        return;
    }
    let mark = c.mark().to_string();
    // BL2840-BL2844: a first-use prompt has its own layout (docs/design/permission-prompts.md); the buttons are the same two
    if let Some(u) = c.ui.as_mut() {
        let (w, h) = out.physical_size;
        let (lw, _) = out.logical_size();
        let s = (w as f32 / lw.max(1) as f32).max(0.1);
        let pl = super::permission_dialog::layout(&u.model, &u.state, (w, h), s, ts);
        let mut l = PanelLayout { size: out.physical_size, panel: pl.panel, scale: s, text_scale: ts, label: u.model.title.clone(), ..Default::default() };
        l.buttons.push((crate::consent::Button::Deny, pl.deny));
        l.buttons.push((crate::consent::Button::Allow, pl.allow));
        u.layout = Some(pl);
        c.layout = Some(l);
        c.rev += 1;
        return;
    }
    let l = layout_scaled(c.question(), &mark, out, ts);
    c.layout = Some(l);
    c.rev += 1;
}

fn in_round(x: i32, y: i32, r: (i32, i32, i32, i32), rad: i32) -> bool {
    let (x0, y0, x1, y1) = (r.0, r.1, r.0 + r.2 - 1, r.1 + r.3 - 1);
    if x < x0 || y < y0 || x > x1 || y > y1 {
        return false;
    }
    let cx = x.clamp(x0 + rad, x1 - rad);
    let cy = y.clamp(y0 + rad, y1 - rad);
    (x - cx).pow(2) + (y - cy).pow(2) <= rad * rad
}

pub(super) fn fill_round(
    px: &mut [u8],
    w: u32,
    h: u32,
    r: (i32, i32, i32, i32),
    rad: i32,
    c: [u8; 3],
) {
    let rad = rad.min(r.2 / 2).min(r.3 / 2).max(0);
    for y in r.1.max(0)..(r.1 + r.3).min(h as i32) {
        for x in r.0.max(0)..(r.0 + r.2).min(w as i32) {
            if in_round(x, y, r, rad) {
                let i = (y as usize * w as usize + x as usize) * 4;
                px[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
    }
}

/// The panel, on an otherwise finished frame: the folder picker's own, or the system dialog at its current opacity.
pub fn draw_panel(
    px: &mut [u8],
    w: u32,
    h: u32,
    c: &ConsentSurface,
    roles: &Roles,
    pose: super::system_dialog::DialogPose,
) {
    if let Some(p) = c.picker.as_ref() {
        if let Some(l) = p.layout.as_ref() {
            super::folder_picker::draw(px, w, h, &p.fp, l, p.hover);
        }
        return;
    }
    let Some(l) = c.layout.as_ref() else { return };
    if let Some(u) = c.ui.as_ref() {
        if let Some(pl) = u.layout.as_ref() {
            // the entry's scale 0.96 to 1.0: the dialog laid out again at that scale, so every control scales with it
            let scaled;
            let pl = if (pose.scale - 1.0).abs() > 0.001 {
                scaled = super::permission_dialog::layout(&u.model, &u.state, (w, h), pl.scale * pose.scale, l.text_scale.max(1.0));
                &scaled
            } else {
                pl
            };
            super::permission_dialog::draw(px, w, h, pl, &u.model, &u.state, roles, roles.shadow_dark, roles.shadows, None, pose);
        }
        return;
    }
    let ix = Interaction {
        hover: c.hover,
        pressed: c.pressed,
        focus: c.focus,
        live: c.allow_live(),
        choice: c.choice,
    };
    sd_draw(px, w, h, l, roles, ix, pose);
}

/// The desktop under a dialog: kept at `scrim_keep` of 256, a restrained scrim and not a black screen.
fn dim(px: &mut [u8]) {
    let keep = super::system_dialog::scrim_keep() as u32;
    for c in px.as_chunks_mut::<4>().0 {
        c[0] = ((c[0] as u32 * keep) >> 8) as u8;
        c[1] = ((c[1] as u32 * keep) >> 8) as u8;
        c[2] = ((c[2] as u32 * keep) >> 8) as u8;
        c[3] = 255;
    }
}

fn as_rect(r: (i32, i32, i32, i32), w: u32, h: u32) -> Option<Rect> {
    let (x0, y0) = (r.0.max(0), r.1.max(0));
    let (x1, y1) = ((r.0 + r.2).min(w as i32), (r.1 + r.3).min(h as i32));
    (x1 > x0 && y1 > y0).then_some(Rect {
        x: x0,
        y: y0,
        width: (x1 - x0) as u32,
        height: (y1 - y0) as u32,
    })
}

/// The frame while a question is up. Never holds a client's buffer as a live source: the desktop is copied in once.
#[derive(Default)]
pub struct TrustedFrame {
    base: Vec<u8>,
    /// what the base was made for: output size and whether the Mesh bar was on it
    key: Option<(u32, u32, bool)>,
    drawn_rev: u64,
    /// what the panel last painted: the panel and its shadow. Restored from the base before the next paint, whatever the
    /// next panel's size, so a dialog that changes size (a new question, a text-size change) leaves nothing of the old one
    last_paint: Option<(i32, i32, i32, i32)>,
    last_roles: Option<Roles>,
    last_alpha_step: i32,
}

impl TrustedFrame {
    /// Compose into `fc`, the frame the display copies from. Returns what changed.
    pub fn compose(
        &mut self,
        state: &CompositorState,
        fc: &mut FrameCache,
        drawn: &ConsentSurface,
    ) -> Damage {
        let (w, h) = state.output.physical_size;
        let (lw, lh) = state.output.logical_size();
        let k = state.output.buffer_scale().max(1);
        let (fx, fy) = (w as f64 / lw.max(1) as f64, h as f64 / lh.max(1) as f64);
        let cursor = (state.cursor_position.0 * fx, state.cursor_position.1 * fy);
        let rect_at = |c: (f64, f64)| cursor_rect(c.0 / k as f64, c.1 / k as f64, k, w, h);
        let key = (w, h, state.remote_session.is_some());
        let roles = Roles::for_state(state);
        let pose = drawn.pose(std::time::Instant::now());
        let alpha_step = (pose.alpha * 16.0).round() as i32;
        let draw_cursor = |fc: &mut FrameCache| {
            fc.cursor = state.cursor_position;
            fc.under_rect = rect_at(cursor);
            if let Some(r) = fc.under_rect {
                fc.under.resize((r.width * r.height * 4) as usize, 0);
                let mut under = std::mem::take(&mut fc.under);
                copy_rect(&fc.pixels, &mut under, w, r, true);
                fc.under = under;
            }
            draw_cursor_vector(
                &mut fc.pixels,
                w,
                h,
                cursor.0 as f32,
                cursor.1 as f32,
                k as f32,
            );
        };
        // (a frame cache whose pixels were emptied by someone else, as on the test machine with the GPU path on, is rebuilt too: restoring the panel's
        // rows from the base into an empty cache panicked the compositor when a screen-share question came up)
        if self.key != Some(key) || self.base.len() != (w * h * 4) as usize || fc.pixels.len() != self.base.len() {
            // once per question: the desktop as it was, dimmed. If it cannot be composed the question still shows.
            self.base = capture_no_cursor(state)
                .ok()
                .filter(|b| b.len() == (w as usize) * (h as usize) * 4)
                .unwrap_or_else(|| vec![0; (w as usize) * (h as usize) * 4]);
            dim(&mut self.base);
            if let Some(session) = &state.remote_session {
                draw_remote_bar(
                    &mut self.base,
                    w,
                    h,
                    remote_bar_scale(state),
                    session,
                    &state.active_theme,
                );
            }
            self.key = Some(key);
            fc.pixels.clear();
            fc.pixels.extend_from_slice(&self.base);
            fc.size = (w, h);
            draw_panel(&mut fc.pixels, w, h, drawn, &roles, pose);
            self.drawn_rev = drawn.rev;
            self.last_roles = Some(roles);
            self.last_alpha_step = alpha_step;
            self.last_paint = drawn.layout.as_ref().map(paint_rect);
            draw_cursor(fc);
            return Damage::Full;
        }
        let panel_changed = self.drawn_rev != drawn.rev
            || self.last_roles != Some(roles)
            || self.last_alpha_step != alpha_step;
        let cursor_changed = fc.cursor != state.cursor_position;
        if !panel_changed && !cursor_changed {
            return Damage::None;
        }
        let mut damage: Option<Rect> = None;
        let mut add = |r: Rect| damage = Some(damage.map_or(r, |d| union_rect(d, r)));
        if let Some(r) = fc.under_rect.take() {
            let under = std::mem::take(&mut fc.under);
            copy_rect(&under, &mut fc.pixels, w, r, false);
            fc.under = under;
            add(r);
        }
        if panel_changed {
            // restore the desktop under the panel as it WAS painted and as it will be: the old rectangle too, or a dialog
            // that changed size would leave the top and bottom of the old one on the screen as stacked bars
            let now_paint = drawn.layout.as_ref().map(paint_rect).or_else(|| {
                drawn
                    .picker
                    .as_ref()
                    .and_then(|p| p.layout.as_ref().map(|l| l.panel))
            });
            for rect in [self.last_paint.take(), now_paint].into_iter().flatten() {
                let Some(r) = as_rect(rect, w, h) else {
                    continue;
                };
                for y in 0..r.height as usize {
                    let at = ((r.y as usize + y) * w as usize + r.x as usize) * 4;
                    let n = r.width as usize * 4;
                    let (base, dst) = (&self.base[at..at + n], &mut fc.pixels[at..at + n]);
                    dst.copy_from_slice(base);
                }
                add(r);
            }
            draw_panel(&mut fc.pixels, w, h, drawn, &roles, pose);
            self.last_paint = now_paint;
            self.last_roles = Some(roles);
            self.last_alpha_step = alpha_step;
            self.drawn_rev = drawn.rev;
        }
        draw_cursor(fc);
        if let Some(r) = fc.under_rect {
            add(r);
        }
        damage.map_or(Damage::None, Damage::Rect)
    }
}

/// The frame cache holds the question's pixels: forget them, so the next ordinary frame is composed whole.
pub fn forget(fc: &mut FrameCache) {
    fc.sig = None;
    fc.at = None;
    fc.under_rect = None;
    fc.pixels.fill(0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consent::Button;
    use crate::shell::inter_font;
    use crate::shell::system_dialog::{contrast, Role, Variant};

    fn q(who: &str) -> Question {
        Question {
            prompt: None,
            id: 1,
            nonce: "n".into(),
            who: who.into(),
            what: "use your camera".into(),
            how_long: "for this session".into(),
            app_id: "com.acme.notes".into(),
            signer: "abcd".into(),
            card: None,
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

    #[test]
    fn who_what_and_how_long_are_all_on_the_panel_at_every_scale() {
        for (w, h, s) in [(1280, 800, 1.0), (3840, 2160, 2.0), (2880, 1800, 1.5)] {
            let l = layout(
                Some(&q("Notes, from Acme, wants to")),
                "a b c",
                &out(w, h, s),
            );
            let all: Vec<&str> = l.lines.iter().map(|x| x.0.as_str()).collect();
            for want in [
                "Notes, from Acme, wants to",
                "use your camera",
                "for this session",
            ] {
                assert!(all.contains(&want), "{want} on {all:?}");
            }
            assert!(all.iter().any(|t| t.contains("a b c")), "the mark");
            assert!(l.buttons.iter().any(|(b, _)| *b == Button::Allow));
            let p = l.panel;
            assert!(p.0 >= 0 && p.1 >= 0 && p.0 + p.2 <= w as i32 && p.1 + p.3 <= h as i32);
            for (_, r) in &l.buttons {
                assert!(
                    r.0 >= p.0 && r.1 >= p.1 && r.0 + r.2 <= p.0 + p.2 && r.1 + r.3 <= p.1 + p.3
                );
            }
        }
    }

    /// What the service sends for a Chrome install (platform/permissions: a_chrome_install_question_is_a_card_a_person_can_read).
    fn chrome() -> Question {
        let v = serde_json::json!({"id": 7, "nonce": "n", "who": "Store, from Sankasi OS, wants to",
            "what": "install google-chrome-stable 157.0.8103.38-1 by Chrome Linux Team, 380 MB when installed.",
            "how_long": "just this once", "app_id": "org.sankasi.store", "signer": "platform",
            "card": {"title": "Install Google Chrome?", "glyph": "G", "name": "Google Chrome",
                     "lines": ["Publisher: Google LLC", "Version 157.0.8103.38 \u{b7} 380 MB"],
                     "warning": "This app is not from Sankasi OS. Its installer can change system files.", "note": "",
                     "asked_by": "Asked by Store, from Sankasi OS", "allow": "Install", "deny": "Cancel",
                     "variant": "warning"}});
        Question::from_json(&v).unwrap()
    }

    #[test]
    fn a_chrome_install_is_drawn_as_a_readable_warning_dialog_at_every_scale() {
        for (w, h, s) in [(1280, 800, 1.0), (3840, 2160, 2.0), (2880, 1800, 1.5)] {
            let l = layout(Some(&chrome()), "ember lotus ginger", &out(w, h, s));
            let seen: Vec<&str> = l.lines.iter().map(|x| x.0.as_str()).collect();
            assert_eq!(
                seen,
                [
                    "Install Google Chrome?",
                    "Google Chrome",
                    "Publisher: Google LLC",
                    "Version 157.0.8103.38 \u{b7} 380 MB",
                    "This app is not from Sankasi OS. Its installer can change system files.",
                    "Asked by Store, from Sankasi OS",
                    "Verification phrase: ember lotus ginger",
                ],
                "scale {s}"
            );
            assert_eq!(l.variant, Variant::Warning);
            assert!(l.icon.is_some());
            assert_eq!(
                (l.allow_label.as_str(), l.deny_label.as_str()),
                ("Install", "Cancel")
            );
            // hierarchy: the title is the largest text, the secondary section the smallest
            let size = |t: &str| l.lines.iter().find(|x| x.0 == t).unwrap().3;
            assert!(size("Install Google Chrome?") > size("Google Chrome"));
            assert!(size("Google Chrome") > size("Verification phrase: ember lotus ginger"));
            let role = |t: &str| l.lines.iter().find(|x| x.0 == t).unwrap().4;
            assert_eq!(role("Install Google Chrome?"), Role::Title);
            assert_eq!(
                role("This app is not from Sankasi OS. Its installer can change system files."),
                Role::Warning
            );
            assert_eq!(role("Verification phrase: ember lotus ginger"), Role::Muted);
            // lines go down the panel in order and stay inside it
            let ys: Vec<i32> = l.lines.iter().map(|x| x.2).collect();
            assert!(ys.windows(2).all(|w| w[0] < w[1]), "{ys:?}");
            let p = l.panel;
            assert!(ys.iter().all(|y| *y >= p.1 && *y < p.1 + p.3));
            assert!(l.buttons.iter().any(|(b, _)| *b == Button::Allow));
        }
    }

    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn the_card_is_rendered_in_the_roles_with_its_own_button_words() {
        let (w, h) = (1280u32, 800u32);
        let o = out(w, h, 1.0);
        let roles = Roles::builtin();
        let mut c = ConsentSurface::default();
        c.reduced_motion = true;
        c.ask(chrome());
        ensure_layout(&mut c, &o);
        let mut px = vec![30u8; (w * h * 4) as usize];
        draw_panel(
            &mut px,
            w,
            h,
            &c,
            &roles,
            crate::shell::system_dialog::DialogPose {
                alpha: 1.0,
                lift_px: 0.0,
                scale: 1.0,
                dim_alpha: 0.0,
            },
        );
        let l = c.layout.as_ref().unwrap();
        let p = l.panel;
        let at = |x: i32, y: i32| {
            let i = ((y as u32 * w + x as u32) * 4) as usize;
            [px[i], px[i + 1], px[i + 2]]
        };
        assert_eq!(at(p.0 + p.2 - 12, p.1 + p.3 / 2), roles.popover);
        let allow = l
            .buttons
            .iter()
            .find(|(b, _)| *b == Button::Allow)
            .unwrap()
            .1;
        assert_ne!(at(allow.0 + 2, allow.1 + allow.3 / 2), roles.popover);
        // the old sentence layout is still what an older service gets
        let l = layout(Some(&q("Notes, from Acme, wants to")), "a b c", &o);
        assert_eq!(l.allow_label, "Allow");
        let seen: Vec<&str> = l.lines.iter().map(|x| x.0.as_str()).collect();
        assert!(seen.contains(&"Verification phrase: a b c"), "{seen:?}");
    }

    #[test]
    fn a_frame_cache_that_was_emptied_under_a_question_is_rebuilt_not_indexed() {
        // the test machine, 26 Nov: the cache's pixels were empty when the panel changed (a key press moved the focus ring) and restoring the
        // old panel's rows from the base into it panicked the compositor ("range start index out of range for slice of length 0")
        let (w, h) = (1280u32, 800u32);
        let mut state = CompositorState::new(out(w, h, 1.0));
        state.consent.reduced_motion = true;
        let mut fc = FrameCache::default();
        let mut f = TrustedFrame::default();
        state.consent.ask(chrome());
        crate::consent::step(&mut state, None, std::time::Instant::now());
        f.compose(&state, &mut fc, &state.consent);
        fc.pixels.clear();
        state.consent.focus = Some(Button::Deny);
        state.consent.touch_for_test();
        crate::consent::step(&mut state, None, std::time::Instant::now());
        f.compose(&state, &mut fc, &state.consent);
        assert_eq!(fc.pixels.len(), (w * h * 4) as usize, "the cache is whole again");
    }

    #[test]
    fn a_dialog_that_changes_size_leaves_nothing_of_the_old_one_on_the_frame() {
        // the owner PC defect: a Mesh question replaced a taller layout and the old panel's top and bottom stayed on the
        // screen as doubled grey bars, because only the new panel's rectangle was restored from the base
        let (w, h) = (1280u32, 800u32);
        let mut state = CompositorState::new(out(w, h, 1.0));
        state.consent.reduced_motion = true;
        let mut fc = FrameCache::default();
        let mut f = TrustedFrame::default();
        state.consent.ask(chrome());
        crate::consent::step(&mut state, None, std::time::Instant::now());
        f.compose(&state, &mut fc, &state.consent);
        let first = state.consent.layout.as_ref().unwrap().panel;
        // a different, shorter question replaces it
        state.consent.withdraw();
        state.consent.ask(Question {
            prompt: None,
            id: 9,
            ..q("Notes, from Acme, wants to")
        });
        crate::consent::step(&mut state, None, std::time::Instant::now());
        f.compose(&state, &mut fc, &state.consent);
        let second = state.consent.layout.as_ref().unwrap().panel;
        assert_ne!(first.3, second.3, "the two panels differ in height");
        // every pixel of the old panel outside the new one's paint area is the dimmed base again, in every row
        let roles = Roles::from_theme(&state.active_theme);
        let paint = paint_rect(state.consent.layout.as_ref().unwrap());
        let inside = |x: i32, y: i32| {
            x >= paint.0 && x < paint.0 + paint.2 && y >= paint.1 && y < paint.1 + paint.3
        };
        let at = |x: i32, y: i32| {
            let i = ((y as u32 * w + x as u32) * 4) as usize;
            [fc.pixels[i], fc.pixels[i + 1], fc.pixels[i + 2]]
        };
        let corner = at(2, 2);
        for y in first.1..first.1 + first.3 {
            for x in first.0..first.0 + first.2 {
                if !inside(x, y) {
                    assert_eq!(
                        at(x, y),
                        corner,
                        "stale pixel at {x},{y} (roles {:?})",
                        roles.border
                    );
                }
            }
        }
    }

    #[test]
    fn the_scrim_is_restrained_not_black() {
        let mut px = vec![200u8, 200, 200, 255];
        dim(&mut px);
        assert!(px[0] >= 120, "a light desktop stays visible: {}", px[0]);
        let mut dark = vec![60u8, 60, 60, 255];
        dim(&mut dark);
        assert!(
            dark[0] >= 38,
            "a dark desktop is not crushed to black: {}",
            dark[0]
        );
    }

    #[test]
    fn a_long_name_is_wrapped_whole_and_loses_no_character() {
        let f = inter_font();
        let long = "x".repeat(400);
        let lines = wrap(&f, 16.0, &format!("Start {long} end"), 200.0);
        assert!(lines.len() > 3);
        assert_eq!(lines.concat().matches('x').count(), 400);
        assert!(lines.iter().all(|l| width(&f, 16.0, l) <= 200.0 + 16.0));
        let l = layout(
            Some(&q(&format!("{long}, wants to"))),
            "",
            &out(1280, 800, 1.0),
        );
        assert!(
            l.buttons.iter().any(|(b, _)| *b == Button::Allow),
            "it fits"
        );
    }

    #[test]
    fn words_that_cannot_fit_take_allow_off_the_panel() {
        let huge = "wants ".repeat(4000);
        let l = layout(Some(&q(&huge)), "", &out(1280, 800, 1.0));
        assert!(l.buttons.iter().all(|(b, _)| *b != Button::Allow));
        assert!(l.buttons.iter().any(|(b, _)| *b == Button::Deny));
        assert!(l.panel.3 <= 800);
    }

    #[test]
    fn nothing_in_a_name_can_reorder_or_break_the_lines() {
        let f = inter_font();
        let lines = wrap(&f, 16.0, "evil\u{202e}gnp.exe\nAllow", 2000.0);
        assert_eq!(lines.len(), 1);
        assert!(!lines[0].contains('\u{202e}') && !lines[0].contains('\n'));
    }

    #[test]
    fn the_look_is_platform_data_with_16px_corners_and_readable_roles() {
        assert_eq!(num("radius"), 16.0);
        assert_eq!(num("panel_width"), 480.0);
        let r = Roles::builtin();
        for (fg, bg) in [
            (r.text_primary, r.popover),
            (r.text_secondary, r.popover),
            (r.text_muted, r.popover),
            (r.button_text, r.button),
            (r.warning, r.popover),
            (r.error, r.popover),
        ] {
            assert!(
                contrast(fg, bg) >= 4.5,
                "{fg:?} on {bg:?}: {}",
                contrast(fg, bg)
            );
        }
        for w in [
            "intro",
            "allow",
            "deny",
            "close",
            "signed_by",
            "verification",
        ] {
            assert!(!word(w).is_empty(), "{w}");
        }
    }
}
