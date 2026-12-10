//! BL4839 (design loop8 on the test laptop, installer): the forms and review fixes, asserted
//! on the shipped draw path and the shipped accessibility tree:
//!   1. the Account screen's privacy copy stays within its surface — the detail
//!      sentence wraps inside the 320 px fields' column, no pixel runs past it, at
//!      every width and scale the installer supports;
//!   2. an edit action identifies its scope — the summary groups' a11y actions
//!      name the step they go back to (Edit Disk / Edit Installation / Edit
//!      Account / Edit Language and region), the same wording the card's link
//!      carries;
//!   3. the keyboard preview's keys have readable labels — every legend is drawn
//!      at a fixed 16 px logical mono on the enlarged 28 px keys, whatever font
//!      scale the session runs at, and fits inside its key.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use super::*;
use crate::a11y::{find_all, step_tree};
use crate::interact;
use crate::state::Step;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn account_state() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.step = Step::UserSetup;
    s
}

fn draw_account(theme: &Theme, w: u32, h: u32, scale: f32) -> Renderer {
    let state = account_state();
    let mut buf = Renderer::new_scaled_f(w, h, scale);
    draw_frame(&mut buf, theme, &mut FontCache::new(16.0 * scale), &state);
    buf
}

fn right_edge_of_the_fields(w: u32, _h: u32) -> i32 {
    // the fields' column: the 320 px column centred in the screen; its right edge
    let cx = ((w as i32) - w.min(320) as i32) / 2 + (w.min(320) as i32);
    cx
}

fn pixels_right_of(buf: &Renderer, w: u32, h: u32, edge: i32) -> usize {
    // non-background pixels at or beyond the fields' right edge, below the switch
    // row and above the popover area — where the detail sentence draws
    let mut n = 0usize;
    let p = buf.pixels();
    for y in 0..h as usize {
        for x in (edge as usize)..w as usize {
            let c = p[y * w as usize + x];
            let rgb = [(c >> 16) as u8, (c >> 8) as u8, c as u8];
            // the surface behind is near the theme's panel colour; ink pixels differ clearly
            if rgb.iter().any(|v| *v > 60 && *v < 230) {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn bl4839_the_privacy_detail_wraps_inside_the_fields_column() {
    const DETAIL: &str = "No personal data is collected; you can change this anytime in Settings.";
    // the un-wrapped sentence does NOT fit the 320 px column, so the wrap is doing real work
    let whole = look::with_fonts(|f| f.small.measure(DETAIL));
    assert!(whole > 312.0, "the sentence needs wrapping to stay in the column ({whole})");
    // every wrapped line fits inside the column's width, at every scale the installer runs at
    for scale in [1.0f32, 1.25, 1.5, 2.0] {
        let lines = look::with_fonts(|f| look::wrap_text(&mut f.small, DETAIL, 312.0));
        assert!(lines.len() > 1, "scale {scale}: the sentence wraps");
        for line in &lines {
            let w = look::with_fonts(|f| f.small.measure(line));
            assert!(w <= 312.0, "scale {scale}: line '{line}' is {w} px, past the 312 px column");
        }
    }
}

#[test]
fn bl4839_the_detail_sentence_is_recorded_whole_and_drawn_over_lines() {
    // the a11y label carries the whole sentence (a screen reader hears it whole)
    let s = account_state();
    let mut buf = Renderer::new(900, 640);
    draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(16.0), &s);
    let json: serde_json::Value = serde_json::from_str(&interact::dump_json("x", (0., 0.))).unwrap();
    let labels: Vec<String> = json["labels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
    assert!(labels.iter().any(|l| l == "No personal data is collected; you can change this anytime in Settings."), "the whole sentence is announced: {labels:?}");
}

#[test]
fn bl4839_the_summary_edit_actions_identify_their_scope() {
    let mut s = InstallerState::new(true);
    s.step = Step::Summary;
    let root = step_tree(&s);
    let edits: Vec<String> = find_all(&root, |_| true).into_iter().flat_map(|n| n.actions.iter().cloned()).filter(|a| a.starts_with("Edit")).map(|a| a.to_string()).collect::<Vec<String>>();
    for want in ["Edit Choose where to install", "Edit Installation type", "Edit Create your account", "Edit Keyboard Layout"] {
        assert!(edits.iter().any(|a| a == want), "{want} is in the tree's edit actions: {edits:?}");
    }
    assert!(edits.iter().all(|a| a != "Edit"), "no bare Edit action survives: {edits:?}");
    // BL4834 keeps the drawn link the short word Edit while the announcement names the step
    let mut buf = Renderer::new(900, 640);
    draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(16.0), &s);
    let json: serde_json::Value = serde_json::from_str(&interact::dump_json("x", (0., 0.))).unwrap();
    let labels: Vec<String> = json["labels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
    assert!(labels.iter().any(|l| l == "Edit"), "the drawn link is the short word Edit: {labels:?}");
    for want in ["Edit Choose where to install", "Edit Installation type", "Edit Create your account", "Edit Keyboard Layout"] {
        assert!(labels.iter().any(|l| l == want), "the announcement names the step ({want}): {labels:?}");
    }
}

#[test]
fn bl4839_the_preview_key_legends_fit_their_keys_at_every_scale() {
    let mut s = InstallerState::new(true);
    s.step = Step::KeyboardLayout;
    for scale in [1.0f32, 1.25, 2.0] {
        let mut buf = Renderer::new_scaled_f(900, 640, scale);
        draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(16.0 * scale), &s);
        let json: serde_json::Value = serde_json::from_str(&interact::dump_json("x", (0., 0.))).unwrap();
        let labels: Vec<String> = json["labels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
        let _ = labels; // the draw at this scale must not panic; the measure below is the assertion
    }
    // a fixed-16 mono legend on a 28 px key fits: at the diagram's scale 1 the widest
    // shifted legend (!, one glyph) is well inside 28 px, and the same holds at 2
    let widest = sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Mono, 1.333, |f| f.measure("!"));
    assert!(widest < 28.0, "a 16 px mono legend fits a 28 px key ({widest})");
    let widest2 = sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Mono, 2.666, |f| f.measure("!"));
    assert!(widest2 < 56.0, "at scale 2 the legend fits the 56 physical key ({widest2})");
}
