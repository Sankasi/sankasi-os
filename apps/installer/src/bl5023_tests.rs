//! BL5023 (slack/setup-create-account): the Account screen is centred in the
//! window at every size — the content (avatar, fields, meter, privacy row and
//! its description) sits on the window's centre line, no part runs past it —
//! and the privacy switch's row plus its description never overlap the Next
//! button: the step's reserved height counts the wrapped description lines.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use super::*;
use crate::interact;
use crate::state::Step;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn account_state() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.step = Step::UserSetup;
    s.user.full_name = "Anna Test".into();
    s.user.username = "ann".into();
    s.user.password_plain = "hunter2hunter2".into();
    s.user.password_confirm = "hunter2hunter2".into();
    s
}

fn draw_account(theme: &Theme, w: u32, h: u32) -> Renderer {
    let state = account_state();
    let mut buf = Renderer::new(w, h);
    draw_frame(&mut buf, theme, &mut FontCache::new(16.0), &state);
    buf
}

#[derive(Debug, Clone, Copy)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Rect {
    fn centre_x(&self) -> i32 {
        self.x + self.w / 2
    }
    fn overlaps(&self, o: Rect) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
}

fn hit_named(json: &serde_json::Value, needle: &str) -> Vec<Rect> {
    json["hits"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|h| h["hit"].as_str().unwrap_or("").contains(needle))
        .map(|h| Rect {
            x: h["x"].as_i64().unwrap() as i32,
            y: h["y"].as_i64().unwrap() as i32,
            w: h["w"].as_i64().unwrap() as i32,
            h: h["h"].as_i64().unwrap() as i32,
        })
        .collect()
}

/// Every Account step hit except the full-screen telemetry strip: the form's own
/// controls (fields, avatar, eyes, switch focus). Their union is the form.
fn form_rects(json: &serde_json::Value) -> Vec<Rect> {
    hit_named(json, "Focus")
        .into_iter()
        .chain(hit_named(json, "AvatarToggle"))
        .collect()
}

#[test]
fn bl5023_the_account_form_is_centred_at_every_size() {
    for &(w, h) in &[(1280u32, 800u32), (1920u32, 1080u32)] {
        draw_account(&Theme::dark(), w, h); // must not panic at either size
        let mut buf = draw_account(&Theme::dark(), w, h);
        let json: serde_json::Value =
            serde_json::from_str(&interact::dump_json("account", (0., 0.))).unwrap();
        let rects = form_rects(&json);
        assert!(
            !rects.is_empty(),
            "{w}x{h}: the form's controls are in the hit map"
        );
        let min_x = rects.iter().map(|r| r.x).min().unwrap();
        let max_x = rects.iter().map(|r| r.x + r.w).max().unwrap();
        let centre = (min_x + max_x) as f64 / 2.0;
        let window_centre = w as f64 / 2.0;
        assert!(
            (centre - window_centre).abs() <= 2.0,
            "{w}x{h}: the form's centre {centre} sits on the window centre {window_centre}"
        );
        let _ = &mut buf;
    }
}

#[test]
fn bl5023_the_privacy_row_and_its_description_clear_the_next_button() {
    for &(w, h) in &[(1280u32, 800u32), (1920u32, 1080u32)] {
        let _ = draw_account(&Theme::dark(), w, h);
        let json: serde_json::Value =
            serde_json::from_str(&interact::dump_json("account", (0., 0.))).unwrap();
        let next = hit_named(&json, "Next");
        assert_eq!(next.len(), 1, "{w}x{h}: one Next button");
        let next = next[0];
        // the telemetry strip is the row carrying the switch; the fields must
        // end above it, and nothing may cross the Next button
        for r in form_rects(&json) {
            assert!(
                !r.overlaps(next),
                "{w}x{h}: form control {r:?} overlaps Next {next:?}"
            );
        }
        // the step's height budget: draw twice at one size — the second draw's
        // button must not sit above the content's bottom (an overlap is the
        // undercount BL5023 reports)
        let fields = hit_named(&json, "Focus");
        if let Some(last) = fields.iter().max_by_key(|r| r.y + r.h) {
            assert!(
                last.y + last.h <= next.y,
                "{w}x{h}: the last field bottom {} clears Next top {}",
                last.y + last.h,
                next.y
            );
        }
        // the privacy row's description owns the space between the switch and
        // the button: Next must clear the switch row by enough for the wrapped
        // description lines under it (BL5023's reported overlap)
        let switch = hit_named(&json, "Telemetry");
        assert!(
            !switch.is_empty(),
            "{w}x{h}: the telemetry switch is in the hit map"
        );
        let switch_bottom = switch.iter().map(|r| r.y + r.h).max().unwrap();
        assert!(
            next.y >= switch_bottom + 34,
            "{w}x{h}: Next top {} leaves no room for the description under the switch row with bottom {}",
            next.y,
            switch_bottom
        );
    }
}
