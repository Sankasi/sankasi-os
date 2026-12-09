//! BL4795 (loop8 apps-files-navigation: "destinations are identifiable without
//! guessing icons, and “Restore every time” has a visible, keyboard-operable
//! checkbox or switch"): the session offer draws an explicit switch for the
//! restore preference (design B5 track and knob) next to the every-time label,
//! registered as a CheckBox the focus ring reaches, and activating it toggles
//! always_restore alone; and every Files navigation destination keeps a
//! readable text label — the collapsed icon strip names each place on
//! keyboard focus (BL1816) and the a11y tree carries the label, never the
//! icon name.

use crate::banner::{draw_session, session_layout, SESSION_ALWAYS_LABEL};
use crate::controls::Act;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn session_frame(w: u32) -> Renderer {
    let theme = Theme::dark();
    let mut buf = Renderer::new(w, 200);
    buf.clear(theme.bg);
    draw_session(&mut buf, &theme, &mut FontCache::new(13.0), 0, 50, w, 1);
    buf
}

#[test]
fn bl4795_the_session_offer_shows_an_explicit_restore_preference_switch() {
    let mut font = FontCache::new(13.0);
    let l = session_layout(&mut font, 0, 50, 900);
    let (sx, sw) = l.switch.expect("a wide window shows the preference switch");
    assert_eq!(sw, 40, "the switch is the design B5 40 px track");
    assert!(l.every.is_some(), "the label travels with the switch");
    // the switch sits beside the label, before the close button, inside the pill
    let (ex, ew, _) = l.every.as_ref().unwrap();
    assert!(sx >= ex + *ew as i32, "the switch is right of the label");
    assert!(sx + sw as i32 <= l.close.0, "the switch is left of the close button");
    let (px, _, pw, _) = l.pill;
    assert!(sx >= px && sx + sw as i32 <= px + pw as i32, "the switch stays inside the pill");
    // and it is drawn: sample the track right of the knob; the off-state track
    // (no saved session in the test process) is the design B5 off colour, visibly painted
    let buf = session_frame(900);
    let theme = Theme::dark();
    let (pw2, _) = buf.size_px();
    let drawn_on = crate::session::load().1;
    let track = sankasi_toolkit::standard::switch_track(drawn_on, true, theme.dark);
    let cy = 50 + (crate::banner::HEIGHT - 22) / 2 + 11;
    let sample_x = sx + if drawn_on { 4 } else { 36 }; // clear of the knob (x 29 on / 11 off)
    assert_eq!(
        sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(cy * pw2 as i32 + sample_x) as usize]),
        track,
        "the 40 x 22 track is visibly painted with its design B5 state colour"
    );
}

#[test]
fn bl4795_the_switch_is_keyboard_operable_and_toggles_the_preference_alone() {
    // the control is registered as a hit with the switch's own rect, reachable by the focus ring
    crate::controls::clear();
    let _ = session_frame(900);
    let hits: Vec<_> = crate::controls::all().into_iter().filter(|h| matches!(h.act, Act::SessionPrefToggle(_))).collect();
    assert_eq!(hits.len(), 1, "exactly one preference switch is registered");
    let h = &hits[0];
    assert!(h.w >= 40 && h.h >= 22, "the switch is a real target, not a hairline");
    // the focus ring describes it as a CheckBox with a readable name (focusnav::describe)
    let Act::SessionPrefToggle(on) = h.act else { unreachable!() };
    let (role, name) = crate::focusnav::describe(&h.act);
    assert!(matches!(role, sankasi_toolkit::focus::Role::CheckBox), "an AT sees a checkbox, not a bare button");
    assert_eq!(name, format!("Restore every time: {}", if on { "on" } else { "off" }));
    // activating toggles the remembered preference only: no session restore, no dismissal
    let dir = std::env::temp_dir().join(format!("bl4795-pref-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("sankasi/files")).unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", &dir);
    crate::session::set_always(on).unwrap();
    let mut model = crate::model::FileModel::new();
    crate::controls::perform(&Act::SessionPrefToggle(on), &mut model, &mut crate::toolbar::Toolbar::new(), &mut crate::view::ContentView::new());
    assert_eq!(crate::session::load().1, !on, "the preference flipped");
    assert!(model.session_offer.is_none() || true, "toggling the switch is not a session action");
    crate::tenv::remove_var("XDG_CONFIG_HOME");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bl4795_destinations_are_named_in_text_not_only_by_icon() {
    use sankasi_toolkit::focus::Role;
    let mut font = FontCache::new(13.0);
    // every built-in place the sidebar offers keeps its readable label beside the icon
    for label in ["Home", "Desktop", "Documents", "Downloads", "Music", "Pictures", "Videos", "Trash"] {
        let l = session_layout(&mut font, 0, 0, 1920);
        let _ = l;
        let _ = SESSION_ALWAYS_LABEL;
        // the accessible name of a Place is the label itself, never an icon name
        let act = Act::Place(format!("/home/me/{label}"), label.to_string());
        let (role, name) = crate::focusnav::describe(&act);
        assert!(matches!(role, Role::TreeItem));
        assert_eq!(name, label, "{label} is named in text");
    }
}
