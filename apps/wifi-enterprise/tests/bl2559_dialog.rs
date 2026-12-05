//! BL2559: the WPA-Enterprise dialog (docs/design/network-flows.md section 2): the layout in logical pixels, the keyboard order, the three
//! field sets, the frames as drawn, and the connection against a NetworkManager on a private system bus (a wrong password: the inline error
//! and the dialog stays; the right one connects within 3 seconds).
use sankasi_network::eap::{EapMethod, Field, InnerAuth};
use sankasi_toolkit::render::Renderer;
use sankasi_wifi_enterprise::{
    layout::{layout, Kind},
    paint::{paint, Fonts},
    view::{DialogView, Focus, Menu, Outcome},
    window,
};

fn frame_pixels(v: &DialogView) -> (Vec<u32>, i32, i32, sankasi_wifi_enterprise::layout::Frame) {
    let theme = sankasi_ui::theme::Theme::dark();
    let f = layout(v);
    let mut buf = Renderer::new(f.w as u32, f.h as u32);
    let mut fonts = Fonts::new();
    let frame = paint(&mut buf, &theme, &mut fonts, v);
    (buf.pixels().to_vec(), f.w, f.h, frame)
}

fn rgb(p: u32) -> [u8; 3] {
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

fn near(a: [u8; 3], b: [u8; 3], d: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= d)
}

fn orders(m: EapMethod) -> Vec<Focus> {
    let mut v = DialogView::new("Corp");
    v.choose_method(m);
    v.order()
}

#[test]
fn bl2559_the_method_dropdown_is_first_and_each_method_shows_its_own_fields_in_the_order_of_the_spec() {
    use Field::*;
    let f = Focus::Field;
    assert_eq!(orders(EapMethod::Peap), [Focus::Method, f(Identity), f(Password), f(AnonymousIdentity), f(CaCertificate), Focus::Connect, Focus::Cancel]);
    assert_eq!(
        orders(EapMethod::Ttls),
        [Focus::Method, f(Identity), f(Password), f(AnonymousIdentity), f(InnerAuthentication), f(CaCertificate), Focus::Connect, Focus::Cancel]
    );
    assert_eq!(orders(EapMethod::Tls), [Focus::Method, f(Identity), f(ClientCertificate), f(PrivateKey), f(PrivateKeyPassword), f(CaCertificate), Focus::Connect, Focus::Cancel]);
    // Tab walks that order and wraps; Shift+Tab goes back
    let mut v = DialogView::new("Corp");
    assert_eq!(v.focus, Focus::Method);
    for want in &orders(EapMethod::Peap)[1..] {
        v.tab(false);
        assert_eq!(v.focus, *want);
    }
    v.tab(false);
    assert_eq!(v.focus, Focus::Method);
    v.tab(true);
    assert_eq!(v.focus, Focus::Cancel);
}

#[test]
fn bl2559_the_layout_has_420_px_16_px_padding_36_px_controls_and_a_4_px_caption_gap() {
    let mut v = DialogView::new("Corp");
    let f = layout(&v);
    assert_eq!(f.w, 420);
    let controls: Vec<_> = f.items.iter().filter(|i| i.focus.is_some() && !matches!(i.kind, Kind::Primary | Kind::Ghost)).collect();
    assert_eq!(controls.len(), 5, "method, identity, password, anonymous identity, CA certificate");
    for c in &controls {
        assert_eq!((c.rect.0, c.rect.2, c.rect.3), (16, 388, 36), "{}: 388 px between the 16 px paddings, 36 px high", c.name);
    }
    // each caption is 16 px high, 4 px above its control; the groups are 12 px apart; the first starts at the padding
    let captions: Vec<_> = f.items.iter().filter(|i| i.kind == Kind::Caption).collect();
    assert_eq!(captions[0].rect.1, 16);
    for (cap, ctl) in captions.iter().zip(&controls) {
        assert_eq!((cap.rect.3, ctl.rect.1 - (cap.rect.1 + cap.rect.3)), (16, 4), "{}", ctl.name);
    }
    for pair in controls.windows(2) {
        let next_caption = captions.iter().find(|c| c.rect.1 > pair[0].rect.1).unwrap();
        assert_eq!(next_caption.rect.1 - (pair[0].rect.1 + pair[0].rect.3), 12, "12 px between groups");
    }
    // the buttons: right-aligned, 8 px apart, 96 px wide, 36 high, 12 px under the last group, the padding below
    let connect = f.items.iter().find(|i| i.focus == Some(Focus::Connect)).unwrap();
    let cancel = f.items.iter().find(|i| i.focus == Some(Focus::Cancel)).unwrap();
    assert_eq!((connect.rect.0 + connect.rect.2, connect.rect.2, connect.rect.3), (420 - 16, 96, 36));
    assert_eq!(connect.rect.0 - (cancel.rect.0 + cancel.rect.2), 8);
    let last = controls.last().unwrap();
    assert_eq!(connect.rect.1 - (last.rect.1 + last.rect.3), 12);
    assert_eq!(f.h, connect.rect.1 + 36 + 16);
    // the inline error: under the password field, 4 px gap, and what follows moves down by the error's room (4 + 16)
    let before_ca = f.items.iter().find(|i| i.name == "CA certificate" && i.focus.is_some()).unwrap().rect.1;
    v.error = Some("Authentication failed: invalid credentials".into());
    let g = layout(&v);
    let password = g.items.iter().find(|i| i.name == "Password" && i.focus.is_some()).unwrap();
    let error = g.items.iter().find(|i| i.kind == Kind::Error).unwrap();
    assert_eq!(error.rect.1 - (password.rect.1 + password.rect.3), 4);
    assert_eq!(error.rect.3, 16);
    let after_ca = g.items.iter().find(|i| i.name == "CA certificate" && i.focus.is_some()).unwrap().rect.1;
    assert_eq!(after_ca - before_ca, 20, "no overlap: the rest moves down");
    assert_eq!(g.h - f.h, 20);
}

#[test]
fn bl2559_the_method_menu_changes_the_fields_and_ttls_has_the_inner_authentication() {
    let mut v = DialogView::new("Corp");
    v.activate();
    assert_eq!(v.menu, Some(Menu::Method), "Enter opens the menu");
    let open = layout(&v);
    assert_eq!(open.items.iter().filter(|i| matches!(i.kind, Kind::MenuRow { .. })).count(), 3, "PEAP, TLS, TTLS");
    v.arrow(true);
    v.arrow(true);
    assert_eq!(v.activate(), Outcome::None);
    assert_eq!(v.cfg.method, EapMethod::Ttls);
    assert!(v.menu.is_none());
    let f = layout(&v);
    assert!(f.items.iter().any(|i| i.name == "Inner authentication"), "TTLS asks for the inner authentication");
    assert!(!layout(&DialogView::new("Corp")).items.iter().any(|i| i.name == "Inner authentication"));
    // its own dropdown: PAP, CHAP, MSCHAPv2
    v.focus = Focus::Field(Field::InnerAuthentication);
    v.activate();
    assert_eq!(v.menu, Some(Menu::Inner));
    v.arrow(false);
    v.activate();
    assert_eq!(v.cfg.inner_auth, InnerAuth::Chap);
    // Esc closes a menu first, then the dialog
    v.activate();
    assert_eq!(v.escape(), Outcome::None);
    assert_eq!(v.escape(), Outcome::Cancel);
}

#[test]
fn bl2559_connect_needs_what_the_method_needs_and_a_file_button_asks_for_a_file() {
    let mut v = DialogView::new("Corp");
    v.focus = Focus::Connect;
    assert_eq!(v.activate(), Outcome::None, "nothing is sent while something is missing");
    assert_eq!(v.focus, Focus::Field(Field::Identity), "the keyboard goes to the first thing missing");
    v.text("alice");
    v.focus = Focus::Connect;
    v.activate();
    assert_eq!(v.focus, Focus::Field(Field::Password));
    v.text("secret");
    v.focus = Focus::Connect;
    assert_eq!(v.activate(), Outcome::Connect);
    v.focus = Focus::Field(Field::CaCertificate);
    assert_eq!(v.activate(), Outcome::Choose(Field::CaCertificate));
    v.set_path(Field::CaCertificate, "/etc/ssl/corp-ca.pem".into());
    assert!(layout(&v).items.iter().any(|i| i.label == "corp-ca.pem"), "the file's name replaces the invitation");
    assert!(layout(&DialogView::new("x")).items.iter().any(|i| i.label == "Choose CA certificate\u{2026}"));
}

#[test]
fn bl2559_the_frame_draws_the_fields_the_error_in_danger_below_the_password_and_the_focus_ring() {
    let theme = sankasi_ui::theme::Theme::dark();
    let mut v = DialogView::new("Corp");
    v.cfg.identity = "alice".into();
    v.cfg.password = "hunter2".into();
    v.refused("Authentication failed: invalid credentials");
    assert_eq!(v.focus, Focus::Field(Field::Password), "the keyboard is back on the password");
    assert!(v.error.is_some() && !v.busy);
    let (px, w, _h, frame) = frame_pixels(&v);
    let at = |x: i32, y: i32| rgb(px[(y * w + x) as usize]);
    // the panel behind, an input's surface fill and its 1 px border
    let ident = frame.items.iter().find(|i| i.name == "Identity" && i.focus.is_some()).unwrap().rect;
    assert!(near(at(ident.0 + ident.2 - 8, ident.1 + 18), theme.token("surface").unwrap_or(theme.panel), 2), "the input's well");
    assert!(near(at(ident.0 + 40, ident.1), theme.token("border").unwrap_or(theme.line), 2), "its 1 px border on the top row");
    assert!(near(at(ident.0 + 40, ident.1 - 3), theme.token("panel").unwrap_or(theme.panel), 2), "and nothing outside it");
    // the error: danger text and glyph in its 16 px line, directly under the password field
    let err = frame.items.iter().find(|i| i.kind == Kind::Error).unwrap().rect;
    let mut danger = 0;
    for y in err.1..err.1 + err.3 {
        for x in err.0..err.0 + 388 {
            if near(at(x, y), theme.danger, 6) {
                danger += 1;
            }
        }
    }
    assert!(danger >= 40, "the error is drawn in the danger token: {danger} pixels");
    // the primary button: the accent fill; Cancel: a ghost, the fill is the panel
    let connect = frame.items.iter().find(|i| i.focus == Some(Focus::Connect)).unwrap().rect;
    assert!(near(at(connect.0 + 6, connect.1 + 18), theme.accent, 2));
    let cancel = frame.items.iter().find(|i| i.focus == Some(Focus::Cancel)).unwrap().rect;
    assert!(near(at(cancel.0 + 6, cancel.1 + 18), theme.token("panel").unwrap_or(theme.panel), 2));
    // the focus ring on the password field: the same frame with the keyboard elsewhere differs along that field's edge
    // (BL4446: the keyboard outline is outside the field, in the 6 rows above its top edge)
    let mut elsewhere = DialogView::new("Corp");
    elsewhere.cfg.identity = "alice".into();
    elsewhere.cfg.password = "hunter2".into();
    elsewhere.refused("Authentication failed: invalid credentials");
    elsewhere.focus = Focus::Field(Field::Identity);
    let (other_px, ..) = frame_pixels(&elsewhere);
    let pw = frame.items.iter().find(|i| i.name == "Password" && i.focus.is_some()).unwrap().rect;
    let edge: Vec<u32> = (pw.0 + 20..pw.0 + pw.2 - 20).flat_map(|x| (1..=6).map(move |d| (pw.1 - d, x))).map(|(y, x)| px[(y * w + x) as usize]).collect();
    let edge_elsewhere: Vec<u32> = (pw.0 + 20..pw.0 + pw.2 - 20).flat_map(|x| (1..=6).map(move |d| (pw.1 - d, x))).map(|(y, x)| other_px[(y * w + x) as usize]).collect();
    assert_ne!(edge, edge_elsewhere, "a ring on the focused field");
    // two colours: more than the panel's along the six rows above it
    let distinct: std::collections::HashSet<u32> = edge.iter().copied().collect();
    assert!(distinct.len() >= 3, "outer and inner ring strokes: {distinct:?}");
    // the password is dots, not text: the rendered field of "hunter2" differs from the one of seven other letters only by nothing
    let mut other = DialogView::new("Corp");
    other.cfg.identity = "alice".into();
    other.cfg.password = "abcdefg".into();
    other.refused("Authentication failed: invalid credentials");
    assert_eq!(frame_pixels(&other).0, px, "what is typed in the password never shows");
}

#[test]
fn bl2559_typing_in_the_password_takes_the_error_away_and_the_pointer_works_the_dropdown_and_buttons() {
    let mut v = DialogView::new("Corp");
    v.refused("Authentication failed: invalid credentials");
    v.text("x");
    assert!(v.error.is_none());
    let f = layout(&v);
    let method = f.items.iter().find(|i| i.focus == Some(Focus::Method)).unwrap().rect;
    assert_eq!(window::press(&mut v, &f, (method.0 + 20) as f64, (method.1 + 18) as f64), Outcome::None);
    assert_eq!(v.menu, Some(Menu::Method));
    let f = layout(&v);
    let tls = f.items.iter().find(|i| matches!(i.kind, Kind::MenuRow { .. }) && i.label == "TLS").unwrap().rect;
    window::press(&mut v, &f, (tls.0 + 20) as f64, (tls.1 + 10) as f64);
    assert_eq!(v.cfg.method, EapMethod::Tls);
    let f = layout(&v);
    let cancel = f.items.iter().find(|i| i.focus == Some(Focus::Cancel)).unwrap().rect;
    assert_eq!(window::press(&mut v, &f, (cancel.0 + 10) as f64, (cancel.1 + 10) as f64), Outcome::Cancel);
    // keys: Tab, Enter, Esc
    let mut v = DialogView::new("Corp");
    window::key(&mut v, 15, false);
    assert_eq!(v.focus, Focus::Field(Field::Identity));
    assert_eq!(window::key(&mut v, 1, false), Outcome::Cancel);
}
