//! The dialog's state and what the keyboard and pointer do to it.
use sankasi_network::eap::{visible_fields, EapConfig, EapMethod, Field, InnerAuth};
use std::path::PathBuf;

pub const WIDTH: i32 = 420;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Method,
    Field(Field),
    Connect,
    Cancel,
}

/// A dropdown that is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Method,
    Inner,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    None,
    /// Connect with the form as it is.
    Connect,
    Cancel,
    /// A file button was used: the person is to choose a file for this field.
    Choose(Field),
}

pub struct DialogView {
    pub ssid: String,
    pub cfg: EapConfig,
    pub focus: Focus,
    pub menu: Option<Menu>,
    /// Which entry of the open menu is highlighted.
    pub menu_at: usize,
    /// The inline error under the password field.
    pub error: Option<String>,
    /// A connection attempt is running.
    pub busy: bool,
}

impl DialogView {
    pub fn new(ssid: &str) -> Self {
        Self { ssid: ssid.to_string(), cfg: EapConfig::new(EapMethod::Peap), focus: Focus::Method, menu: None, menu_at: 0, error: None, busy: false }
    }

    /// The keyboard order (network-flows.md 2.8): the method, the method's fields, Connect, Cancel.
    pub fn order(&self) -> Vec<Focus> {
        let mut v = vec![Focus::Method];
        v.extend(visible_fields(self.cfg.method).iter().map(|f| Focus::Field(*f)));
        v.push(Focus::Connect);
        v.push(Focus::Cancel);
        v
    }

    pub fn tab(&mut self, back: bool) {
        self.menu = None;
        let order = self.order();
        let at = order.iter().position(|f| *f == self.focus).unwrap_or(0);
        self.focus = order[if back { (at + order.len() - 1) % order.len() } else { (at + 1) % order.len() }];
    }

    pub fn is_text(&self, f: Field) -> bool {
        matches!(f, Field::Identity | Field::AnonymousIdentity | Field::Password | Field::PrivateKeyPassword)
    }

    pub fn is_file(&self, f: Field) -> bool {
        matches!(f, Field::CaCertificate | Field::ClientCertificate | Field::PrivateKey)
    }

    fn text_mut(&mut self, f: Field) -> Option<&mut String> {
        Some(match f {
            Field::Identity => &mut self.cfg.identity,
            Field::AnonymousIdentity => &mut self.cfg.anonymous_identity,
            Field::Password => &mut self.cfg.password,
            Field::PrivateKeyPassword => &mut self.cfg.private_key_password,
            _ => return None,
        })
    }

    pub fn path(&self, f: Field) -> Option<&PathBuf> {
        match f {
            Field::CaCertificate => self.cfg.ca_certificate.as_ref(),
            Field::ClientCertificate => self.cfg.client_certificate.as_ref(),
            Field::PrivateKey => self.cfg.private_key.as_ref(),
            _ => None,
        }
    }

    pub fn set_path(&mut self, f: Field, p: PathBuf) {
        match f {
            Field::CaCertificate => self.cfg.ca_certificate = Some(p),
            Field::ClientCertificate => self.cfg.client_certificate = Some(p),
            Field::PrivateKey => self.cfg.private_key = Some(p),
            _ => {}
        }
    }

    /// Typed text goes to the focused text field; typing in the password field takes the error away.
    pub fn text(&mut self, s: &str) {
        if self.busy {
            return;
        }
        if let Focus::Field(f) = self.focus {
            if let Some(t) = self.text_mut(f) {
                t.extend(s.chars().filter(|c| !c.is_control()));
                if f == Field::Password {
                    self.error = None;
                }
            }
        }
    }

    pub fn backspace(&mut self) {
        if let Focus::Field(f) = self.focus {
            if let Some(t) = self.text_mut(f) {
                t.pop();
                if f == Field::Password {
                    self.error = None;
                }
            }
        }
    }

    pub fn choose_method(&mut self, m: EapMethod) {
        self.cfg.method = m;
        self.menu = None;
        if !self.order().contains(&self.focus) {
            self.focus = Focus::Method;
        }
    }

    pub fn choose_inner(&mut self, i: InnerAuth) {
        self.cfg.inner_auth = i;
        self.menu = None;
    }

    pub fn open_menu(&mut self, m: Menu) {
        self.menu_at = match m {
            Menu::Method => EapMethod::ALL.iter().position(|x| *x == self.cfg.method).unwrap_or(0),
            Menu::Inner => InnerAuth::ALL.iter().position(|x| *x == self.cfg.inner_auth).unwrap_or(0),
        };
        self.menu = Some(m);
    }

    /// Up or down in an open menu.
    pub fn arrow(&mut self, down: bool) {
        let n = match self.menu {
            Some(Menu::Method) => EapMethod::ALL.len(),
            Some(Menu::Inner) => InnerAuth::ALL.len(),
            None => return,
        };
        self.menu_at = if down { (self.menu_at + 1) % n } else { (self.menu_at + n - 1) % n };
    }

    /// Enter or Space on the focused control.
    pub fn activate(&mut self) -> Outcome {
        if let Some(m) = self.menu {
            match m {
                Menu::Method => self.choose_method(EapMethod::ALL[self.menu_at]),
                Menu::Inner => self.choose_inner(InnerAuth::ALL[self.menu_at]),
            }
            return Outcome::None;
        }
        match self.focus {
            Focus::Method => {
                self.open_menu(Menu::Method);
                Outcome::None
            }
            Focus::Field(Field::InnerAuthentication) => {
                self.open_menu(Menu::Inner);
                Outcome::None
            }
            Focus::Field(f) if self.is_file(f) => Outcome::Choose(f),
            Focus::Field(_) => self.connect(),
            Focus::Connect => self.connect(),
            Focus::Cancel => Outcome::Cancel,
        }
    }

    /// Connect: with something missing the keyboard goes to the first thing that is (nothing is sent); busy: nothing.
    pub fn connect(&mut self) -> Outcome {
        if self.busy {
            return Outcome::None;
        }
        if let Some((f, _)) = self.cfg.problems().first() {
            self.focus = Focus::Field(*f);
            return Outcome::None;
        }
        Outcome::Connect
    }

    /// Esc closes an open menu, otherwise cancels.
    pub fn escape(&mut self) -> Outcome {
        if self.menu.take().is_some() {
            Outcome::None
        } else {
            Outcome::Cancel
        }
    }

    /// The attempt ended in the refusal of the credentials: the error shows under the password, the dialog stays and the keyboard is
    /// back on the password.
    pub fn refused(&mut self, message: &str) {
        self.busy = false;
        self.error = Some(message.to_string());
        if self.order().contains(&Focus::Field(Field::Password)) {
            self.focus = Focus::Field(Field::Password);
        }
    }
}
