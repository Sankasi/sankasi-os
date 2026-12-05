//! BL2840-BL2844: the first-use prompt on the trusted surface: the service's question carries a model, the surface lays it out and draws it
//! with the spec's dialog, the controls take presses and keys once the surface is armed, and the decision goes back whole.
use crate::consent::{Button, ConsentSurface, Question, ARM, BTN_LEFT};
use crate::shell::{permission_dialog as pd, trusted_surface};
use crate::state::{OutputConfig, SessionLockState::Unlocked};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

fn out() -> OutputConfig {
    OutputConfig { name: "T".into(), physical_size: (1280, 800), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() }
}

fn files_question() -> Question {
    let v: Value = json!({
        "id": 7, "nonce": "n7", "who": "SnapCam, from Acme, wants to", "what": "see your files", "how_long": "for this session",
        "app_id": "cam", "signer": "dev",
        "model": {"kind": "files", "app": "SnapCam", "title": "SnapCam wants to access your Pictures folder", "body": "This app needs file access.",
            "choices": [{"id": "read_only", "label": "Read only", "detail": ""}, {"id": "read_write", "label": "Read and write", "detail": ""}, {"id": "deny", "label": "Deny", "detail": ""}],
            "remember": true, "remember_words": "Remember this choice", "path_preview": "~/Pictures", "meter": null, "test_link": false, "indicator": false, "pending": 3}
    });
    Question::from_json(&v).expect("a question with a model")
}

fn armed(q: Question) -> (ConsentSurface, Instant) {
    let mut c = ConsentSurface::default();
    c.reduced_motion = true;
    c.ask(q);
    trusted_surface::ensure_layout(&mut c, &out());
    let t0 = Instant::now();
    c.tick(Unlocked, t0);
    c.tick(Unlocked, t0 + ARM + Duration::from_millis(50));
    (c, t0)
}

fn centre(r: (i32, i32, i32, i32)) -> (f64, f64) {
    ((r.0 + r.2 / 2) as f64, (r.1 + r.3 / 2) as f64)
}

fn click(c: &mut ConsentSurface, p: (f64, f64)) {
    c.pointer_moved(p.0, p.1);
    c.button(BTN_LEFT, true, p.0, p.1);
    c.button(BTN_LEFT, false, p.0, p.1);
}

#[test]
fn the_question_carries_the_model_and_the_surface_lays_the_spec_dialog_out() {
    let (c, _) = armed(files_question());
    let u = c.ui.as_ref().expect("a first-use prompt");
    assert_eq!(u.model.kind, pd::Kind::Files);
    let l = u.layout.as_ref().unwrap();
    assert_eq!(l.panel.2, 400, "400 px wide");
    let pl = c.layout.as_ref().unwrap();
    assert_eq!(pl.panel, l.panel, "the surface's hit-testing uses the dialog's own rectangles");
    assert_eq!(pl.buttons.len(), 2);
    assert!(Question::from_json(&json!({"id": 1, "nonce": "n", "who": "a", "what": "b", "how_long": "c"})).unwrap().prompt.is_none(), "an ordinary question has no model");
}

#[test]
fn allow_is_dead_until_an_option_is_chosen_then_the_whole_decision_goes_back() {
    let (mut c, _) = armed(files_question());
    let (allow, radio1, remember) = {
        let l = c.ui.as_ref().unwrap().layout.as_ref().unwrap();
        (centre(l.allow), centre(l.radios[1].row), centre(l.remember.unwrap().1))
    };
    // the pointer comes to Allow (as the surface requires), but no option is chosen: the press does nothing
    c.pointer_moved_from(Some((10.0, 10.0)), allow.0, allow.1);
    click(&mut c, allow);
    assert!(c.take_decisions().is_empty(), "Allow takes nothing before an option is chosen");
    // choose Read and write, switch Remember off, then Allow
    click(&mut c, radio1);
    click(&mut c, remember);
    c.pointer_moved_from(Some((10.0, 10.0)), allow.0, allow.1);
    click(&mut c, allow);
    let d = c.take_decisions();
    assert_eq!(d.len(), 1);
    assert_eq!((d[0].id, d[0].allow), (7, true));
    let detail = d[0].detail.clone().unwrap();
    assert_eq!((detail["allow"].clone(), detail["choice"].clone(), detail["remember"].clone()), (json!(true), json!("read_write"), json!(false)), "{detail}");
    assert!(c.ui.is_none(), "the prompt is answered and gone");
}

#[test]
fn nothing_answers_before_the_surface_is_armed_and_escape_denies_once_it_is() {
    let mut c = ConsentSurface::default();
    c.reduced_motion = true;
    c.ask(files_question());
    trusted_surface::ensure_layout(&mut c, &out());
    let radio0 = centre(c.ui.as_ref().unwrap().layout.as_ref().unwrap().radios[0].row);
    let t0 = Instant::now();
    c.tick(Unlocked, t0);
    click(&mut c, radio0);
    assert_eq!(c.ui.as_ref().unwrap().state.selected, None, "a press in the first 750 ms is not taken");
    c.tick(Unlocked, t0 + ARM + Duration::from_millis(50));
    c.key(1, true);
    let d = c.take_decisions();
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].allow, false, "Escape is a no");
    assert_eq!(d[0].detail.as_ref().unwrap()["allow"], json!(false));
}

#[test]
fn keys_walk_the_options_and_enter_on_a_chosen_allow_answers_but_enter_alone_does_not() {
    let (mut c, _) = armed(files_question());
    c.key(28, true);
    assert!(c.take_decisions().is_empty(), "Enter with nothing chosen does nothing");
    c.key(15, true); // Tab: the first option
    c.key(108, true); // Down: the second, chosen
    assert_eq!(c.ui.as_ref().unwrap().state.selected, Some(1));
    for _ in 0..4 {
        c.key(15, true); // Tab through the options' end, Remember, Deny, Allow
    }
    assert_eq!(c.ui.as_ref().unwrap().state.focus, Some(pd::Focus::Allow));
    c.key(28, true);
    let d = c.take_decisions();
    assert_eq!(d.len(), 1);
    assert_eq!((d[0].allow, d[0].detail.as_ref().unwrap()["choice"].clone()), (true, json!("read_write")));
}

#[test]
fn the_screen_prompt_picker_grows_the_dialog_when_one_window_is_chosen_and_the_pick_is_kept() {
    let mut v = json!({
        "id": 8, "nonce": "n8", "who": "w", "what": "x", "how_long": "y",
        "model": {"kind": "screen", "app": "Meet", "title": "Meet wants to record your screen", "body": "This app will be able to see everything on your display.",
            "choices": [{"id": "entire", "label": "Entire screen", "detail": ""}, {"id": "window", "label": "Single window", "detail": ""}, {"id": "deny", "label": "Deny", "detail": ""}],
            "remember": false, "remember_words": "Remember for this session", "warning": "w", "indicator": true, "pending": 1}
    });
    v["model"]["meter"] = Value::Null;
    let mut q = Question::from_json(&v).unwrap();
    q.prompt.as_mut().unwrap().windows = (0..4).map(|i| pd::WindowThumb { title: format!("Window {i}"), picture: None }).collect();
    let (mut c, _) = armed(q);
    let before = c.ui.as_ref().unwrap().layout.as_ref().unwrap().panel.3;
    let radio = centre(c.ui.as_ref().unwrap().layout.as_ref().unwrap().radios[1].row);
    click(&mut c, radio);
    trusted_surface::ensure_layout(&mut c, &out());
    let l = c.ui.as_ref().unwrap().layout.as_ref().unwrap();
    assert!(l.panel.3 > before + 60, "the picker grew the dialog: {} -> {}", before, l.panel.3);
    assert_eq!(l.grid.len(), 4);
    let thumb = centre(l.grid[2]);
    let allow = centre(l.allow);
    click(&mut c, thumb);
    c.pointer_moved_from(Some((10.0, 10.0)), allow.0, allow.1);
    click(&mut c, allow);
    let d = c.take_decisions();
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].detail.as_ref().unwrap()["choice"], json!("window"));
    assert_eq!(c.window_pick, Some(2), "the capture door learns which window");
    let _ = Button::Allow;
}

#[test]
fn the_prompt_is_drawn_on_the_trusted_frame() {
    let (mut c, _) = armed(files_question());
    let (w, h) = (1280u32, 800u32);
    // dimmed while no option is chosen: Allow does not look live
    let mut dim = vec![60u8; (w * h * 4) as usize];
    let roles = crate::shell::system_dialog::Roles::builtin();
    let pose = crate::shell::system_dialog::DialogPose { alpha: 1.0, lift_px: 0.0, scale: 1.0, dim_alpha: 0.0 };
    trusted_surface::draw_panel(&mut dim, w, h, &c, &roles, pose);
    let a = c.ui.as_ref().unwrap().layout.as_ref().unwrap().allow;
    let i = (((a.1 + 4) as u32 * w + (a.0 + 4) as u32) * 4) as usize;
    assert_ne!([dim[i], dim[i + 1], dim[i + 2]], roles.accent, "Allow is dimmed until an option is chosen");
    c.ui.as_mut().unwrap().state.selected = Some(0);
    let mut px = vec![60u8; (w * h * 4) as usize];
    let roles = crate::shell::system_dialog::Roles::builtin();
    let pose = crate::shell::system_dialog::DialogPose { alpha: 1.0, lift_px: 0.0, scale: 1.0, dim_alpha: 0.0 };
    trusted_surface::draw_panel(&mut px, w, h, &c, &roles, pose);
    let l = c.ui.as_ref().unwrap().layout.as_ref().unwrap();
    let a = l.allow;
    let i = (((a.1 + 4) as u32 * w + (a.0 + 4) as u32) * 4) as usize;
    assert_eq!([px[i], px[i + 1], px[i + 2]], roles.accent, "Allow is the accent fill on the real surface");
}

#[test]
fn the_picker_lists_the_compositors_windows_with_their_snapshots_and_leaves_out_protected_ones() {
    use crate::state::{ClientBufferPixels, CompositorState, Rect, WindowId};
    let mut st = CompositorState::new(out());
    let at = Rect { x: 100, y: 100, width: 400, height: 300 };
    crate::windows::add_window(&mut st, WindowId(1), "Editor".into(), at, "org.sankasi.text".into());
    crate::windows::add_window(&mut st, WindowId(2), "Passwords".into(), at, "org.sankasi.vault".into());
    for id in [1, 2] {
        let ws = st.windows.get_mut(&WindowId(id)).unwrap();
        ws.chrome = true;
        ws.client_pixels = Some(ClientBufferPixels { width: 200, height: 100, scale: 1, pixels: [200u8, 20, 30, 255].repeat(200 * 100) });
    }
    st.windows.get_mut(&WindowId(2)).unwrap().protection = crate::or10::Protection::Protected;
    let v: Value = json!({
        "id": 9, "nonce": "n9", "who": "w", "what": "x", "how_long": "y",
        "model": {"kind": "screen", "app": "Meet", "title": "Meet wants to record your screen", "body": "b",
            "choices": [{"id": "entire", "label": "Entire screen", "detail": ""}, {"id": "window", "label": "Single window", "detail": ""}, {"id": "deny", "label": "Deny", "detail": ""}],
            "remember": false, "remember_words": "Remember for this session", "warning": "w", "indicator": true, "pending": 1}
    });
    st.consent.reduced_motion = true;
    st.consent.ask(Question::from_json(&v).unwrap());
    crate::consent::step(&mut st, None, Instant::now());
    let u = st.consent.ui.as_ref().unwrap();
    assert_eq!(u.window_ids, vec![WindowId(1)], "a protected window is not offered, as in a screencast");
    assert_eq!(u.model.windows.len(), 1);
    assert_eq!(u.model.windows[0].title, "Editor");
    let (w, h, px) = u.model.windows[0].picture.clone().expect("the window's own snapshot");
    assert_eq!((w, h), (96, 72), "made for the 96 x 72 tile at scale 1");
    let mid = ((36 * 96 + 48) * 4) as usize;
    assert_eq!(&px[mid..mid + 4], &[200, 20, 30, 255], "its colours");
}
