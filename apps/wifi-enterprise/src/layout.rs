//! Where everything is on the 420 px dialog (network-flows.md 2.1 to 2.7): 16 px padding, 12 px between the groups, a 16 px caption
//! 4 px above each 36 px control, the error 4 px under the password field, the buttons 12 px under the last group.
use crate::view::{DialogView, Focus, Menu, WIDTH};
use sankasi_network::eap::{visible_fields, EapMethod, Field, InnerAuth};

pub type Rect = (i32, i32, i32, i32);

pub const PAD: i32 = 16;
pub const GAP: i32 = 12;
pub const CAPTION_H: i32 = 16;
pub const CAPTION_GAP: i32 = 4;
pub const CONTROL_H: i32 = sankasi_network::eap::FIELD_HEIGHT_PX as i32;
pub const BUTTON_W: i32 = 96;
pub const BUTTON_GAP: i32 = 8;
pub const ERROR_GAP: i32 = 4;
pub const ERROR_H: i32 = 16;
pub const MENU_ROW_H: i32 = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Caption,
    Input { secret: bool },
    Dropdown,
    FileButton,
    Error,
    Primary,
    Ghost,
    Menu,
    MenuRow { highlighted: bool },
}

#[derive(Clone, Debug)]
pub struct Item {
    pub kind: Kind,
    pub rect: Rect,
    pub focus: Option<Focus>,
    /// What it shows.
    pub label: String,
    /// What a screen reader says.
    pub name: String,
    /// For a menu row: which entry.
    pub index: usize,
}

pub struct Frame {
    pub w: i32,
    pub h: i32,
    pub items: Vec<Item>,
}

pub fn caption(f: Field) -> &'static str {
    match f {
        Field::Identity => "Identity",
        Field::AnonymousIdentity => "Anonymous identity",
        Field::Password => "Password",
        Field::InnerAuthentication => "Inner authentication",
        Field::CaCertificate => "CA certificate",
        Field::ClientCertificate => "User certificate",
        Field::PrivateKey => "Private key",
        Field::PrivateKeyPassword => "Private key password",
    }
}

/// The text of a file button: the file's name once chosen, otherwise the invitation (2.5).
fn file_label(v: &DialogView, f: Field) -> String {
    match v.path(f) {
        Some(p) => p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string()),
        None => format!("Choose {}\u{2026}", caption(f)),
    }
}

pub fn layout(v: &DialogView) -> Frame {
    let mut items = Vec::new();
    let mut y = PAD;
    let w = WIDTH - 2 * PAD;
    let group = |items: &mut Vec<Item>, y: &mut i32, cap: &str, kind: Kind, focus: Focus, label: String| -> Rect {
        items.push(Item { kind: Kind::Caption, rect: (PAD, *y, w, CAPTION_H), focus: None, label: cap.to_string(), name: cap.to_string(), index: 0 });
        let rect = (PAD, *y + CAPTION_H + CAPTION_GAP, w, CONTROL_H);
        items.push(Item { kind, rect, focus: Some(focus), label, name: cap.to_string(), index: 0 });
        *y = rect.1 + CONTROL_H;
        rect
    };
    let method_rect = group(&mut items, &mut y, "EAP method", Kind::Dropdown, Focus::Method, v.cfg.method.label().to_string());
    y += GAP;
    let mut inner_rect = None;
    for f in visible_fields(v.cfg.method) {
        let (kind, label) = match f {
            Field::Identity => (Kind::Input { secret: false }, v.cfg.identity.clone()),
            Field::AnonymousIdentity => (Kind::Input { secret: false }, v.cfg.anonymous_identity.clone()),
            Field::Password => (Kind::Input { secret: true }, v.cfg.password.clone()),
            Field::PrivateKeyPassword => (Kind::Input { secret: true }, v.cfg.private_key_password.clone()),
            Field::InnerAuthentication => (Kind::Dropdown, v.cfg.inner_auth.label().to_string()),
            Field::CaCertificate | Field::ClientCertificate | Field::PrivateKey => (Kind::FileButton, file_label(v, *f)),
        };
        let rect = group(&mut items, &mut y, caption(*f), kind, Focus::Field(*f), label);
        if *f == Field::InnerAuthentication {
            inner_rect = Some(rect);
        }
        // 2.6: the refusal of the credentials, directly under the password field; what follows moves down
        if *f == Field::Password {
            if let Some(e) = &v.error {
                items.push(Item { kind: Kind::Error, rect: (PAD, y + ERROR_GAP, w, ERROR_H), focus: None, label: e.clone(), name: e.clone(), index: 0 });
                y += ERROR_GAP + ERROR_H;
            }
        }
        y += GAP;
    }
    // 2.7: right-aligned, Cancel then Connect, 8 px apart
    let connect = (WIDTH - PAD - BUTTON_W, y, BUTTON_W, CONTROL_H);
    let cancel = (connect.0 - BUTTON_GAP - BUTTON_W, y, BUTTON_W, CONTROL_H);
    items.push(Item { kind: Kind::Ghost, rect: cancel, focus: Some(Focus::Cancel), label: "Cancel".into(), name: "Cancel".into(), index: 0 });
    items.push(Item { kind: Kind::Primary, rect: connect, focus: Some(Focus::Connect), label: if v.busy { "Connecting\u{2026}".into() } else { "Connect".into() }, name: "Connect".into(), index: 0 });
    let h = y + CONTROL_H + PAD;
    // an open menu lies over what is under its control
    if let Some(m) = v.menu {
        let (rect, labels): (Rect, Vec<&str>) = match m {
            Menu::Method => (method_rect, EapMethod::ALL.iter().map(|x| x.label()).collect()),
            Menu::Inner => (inner_rect.unwrap_or(method_rect), InnerAuth::ALL.iter().map(|x| x.label()).collect()),
        };
        let top = rect.1 + rect.3 + 2;
        items.push(Item { kind: Kind::Menu, rect: (rect.0, top, rect.2, labels.len() as i32 * MENU_ROW_H + 8), focus: None, label: String::new(), name: String::new(), index: 0 });
        for (i, l) in labels.iter().enumerate() {
            items.push(Item { kind: Kind::MenuRow { highlighted: i == v.menu_at }, rect: (rect.0 + 4, top + 4 + i as i32 * MENU_ROW_H, rect.2 - 8, MENU_ROW_H), focus: None, label: l.to_string(), name: l.to_string(), index: i });
        }
    }
    Frame { w: WIDTH, h, items }
}
