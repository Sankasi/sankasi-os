//! BL1735: configuring the wired connection's IPv4: method (Automatic or Manual), address, prefix, gateway and DNS, written
//! through NetworkManager as each field is committed (no apply step, docs/design/settings-host.md section 8.1). A field the
//! owner refuses reverts, with the reason shown.
use std::cell::RefCell;
use std::net::Ipv4Addr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Address,
    Prefix,
    Gateway,
    Dns,
}

impl Field {
    pub fn label(self) -> &'static str {
        match self {
            Field::Address => "IP address",
            Field::Prefix => "Prefix length",
            Field::Gateway => "Gateway",
            Field::Dns => "DNS servers",
        }
    }
}

/// The wired connection's IPv4 settings as the pane edits them.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Ipv4 {
    pub manual: bool,
    pub address: String,
    pub prefix: String,
    pub gateway: String,
    /// Comma-separated.
    pub dns: String,
}

impl Ipv4 {
    pub fn get(&self, f: Field) -> &str {
        match f {
            Field::Address => &self.address,
            Field::Prefix => &self.prefix,
            Field::Gateway => &self.gateway,
            Field::Dns => &self.dns,
        }
    }
    fn set(&mut self, f: Field, v: String) {
        match f {
            Field::Address => self.address = v,
            Field::Prefix => self.prefix = v,
            Field::Gateway => self.gateway = v,
            Field::Dns => self.dns = v,
        }
    }
}

/// Validate one field's text. Empty is allowed for gateway and DNS (none), never for address and prefix.
pub fn validate_field(f: Field, text: &str) -> Result<(), String> {
    let t = text.trim();
    match f {
        Field::Address => t.parse::<Ipv4Addr>().map(|_| ()).map_err(|_| "Enter an IPv4 address such as 10.10.0.50.".to_string()),
        Field::Prefix => match t.parse::<u8>() {
            Ok(p) if (1..=32).contains(&p) => Ok(()),
            _ => Err("The prefix length is a number from 1 to 32 (24 means 255.255.255.0).".to_string()),
        },
        Field::Gateway => {
            if t.is_empty() { Ok(()) } else { t.parse::<Ipv4Addr>().map(|_| ()).map_err(|_| "The gateway is an IPv4 address such as 10.10.0.1.".to_string()) }
        }
        Field::Dns => {
            for part in t.split(',').map(|p| p.trim()).filter(|p| !p.is_empty()) {
                part.parse::<Ipv4Addr>().map_err(|_| format!("\"{part}\" is not an IPv4 address; separate DNS servers with commas."))?;
            }
            Ok(())
        }
    }
}

/// A manual configuration needs an address and a prefix.
pub fn validate(cfg: &Ipv4) -> Result<(), String> {
    if cfg.manual {
        validate_field(Field::Address, &cfg.address)?;
        validate_field(Field::Prefix, &cfg.prefix)?;
    }
    validate_field(Field::Gateway, &cfg.gateway)?;
    validate_field(Field::Dns, &cfg.dns)
}

#[derive(Default)]
struct Editor {
    open: bool,
    current: Ipv4,
    editing: Option<(Field, String)>,
    /// Why the last write or edit was refused.
    error: Option<String>,
}
thread_local! { static EDITOR: RefCell<Editor> = RefCell::new(Editor::default()); }

pub fn is_open() -> bool {
    EDITOR.with(|e| e.borrow().open)
}

/// Open the editor with the connection's current settings (read through NetworkManager).
pub fn open() {
    let read = super::live::wired_blocking(super::live::WiredOp::Read);
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        e.open = true;
        e.editing = None;
        match read {
            Ok(Some(cfg)) => {
                e.current = cfg;
                e.error = None;
            }
            Ok(None) => e.error = Some("No wired connection profile to configure.".into()),
            Err(why) => e.error = Some(why),
        }
    });
}

pub fn close() {
    EDITOR.with(|e| *e.borrow_mut() = Editor::default());
}

/// What the pane draws: the current settings, the field being typed in (with its text) and the last error.
pub fn view() -> (Ipv4, Option<(Field, String)>, Option<String>) {
    EDITOR.with(|e| {
        let e = e.borrow();
        (e.current.clone(), e.editing.clone(), e.error.clone())
    })
}

pub fn begin_edit(f: Field) {
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        let text = e.current.get(f).to_string();
        e.editing = Some((f, text));
        e.error = None;
    });
}

fn write(cfg: &Ipv4) -> Result<(), String> {
    // validate what is there; a Manual configuration still missing its address or prefix is not sent yet (NetworkManager
    // would refuse it): it is kept as typed and goes out with the field that completes it
    validate_field(Field::Gateway, &cfg.gateway)?;
    validate_field(Field::Dns, &cfg.dns)?;
    if cfg.manual && (cfg.address.trim().is_empty() || cfg.prefix.trim().is_empty()) {
        return Ok(());
    }
    validate(cfg)?;
    super::live::wired_blocking(super::live::WiredOp::Write(cfg.clone())).map(|_| ())
}

/// Switch between Automatic and Manual; written at once. A refused write leaves the old method, with the reason.
pub fn toggle_method() -> Result<(), String> {
    let mut next = EDITOR.with(|e| e.borrow().current.clone());
    next.manual = !next.manual;
    let r = write(&next);
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        match &r {
            Ok(()) => {
                e.current = next;
                e.error = None;
            }
            Err(why) => e.error = Some(why.clone()),
        }
    });
    r
}

/// Commit the field being edited: validated, then written; on any refusal the field keeps its old value and says why.
pub fn commit() -> Result<(), String> {
    let (field, text, mut next) = EDITOR.with(|e| {
        let e = e.borrow();
        e.editing.clone().map(|(f, t)| (f, t, e.current.clone()))
    }).ok_or("Nothing is being edited")?;
    let r = validate_field(field, &text).and_then(|_| {
        next.set(field, text.trim().to_string());
        write(&next)
    });
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        match &r {
            Ok(()) => {
                e.current = next;
                e.editing = None;
                e.error = None;
            }
            Err(why) => {
                // the control reverts: the field shows its previous value again, the reason beside it
                e.editing = None;
                e.error = Some(why.clone());
            }
        }
    });
    r
}

/// Typed text while a field is being edited. True when used.
pub fn typing(ch: char) -> bool {
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        let Some((_, t)) = e.editing.as_mut() else { return false };
        if (ch.is_ascii_digit() || ch == '.' || ch == ',' || ch == ' ') && t.len() < 80 {
            t.push(ch);
        }
        true
    })
}

/// Backspace, Return and Esc while a field is being edited. True when used.
pub fn key(code: u32) -> bool {
    if EDITOR.with(|e| e.borrow().editing.is_none()) {
        return false;
    }
    match code {
        1 => EDITOR.with(|e| e.borrow_mut().editing = None),
        14 => EDITOR.with(|e| {
            if let Some((_, t)) = e.borrow_mut().editing.as_mut() {
                t.pop();
            }
        }),
        28 => {
            let _ = commit();
        }
        _ => {}
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_names_what_is_wrong() {
        assert!(validate_field(Field::Address, "10.10.0.50").is_ok());
        assert!(validate_field(Field::Address, "10.10.0").unwrap_err().contains("IPv4 address"));
        assert!(validate_field(Field::Prefix, "24").is_ok());
        for bad in ["0", "33", "abc", "", "24.5"] {
            assert!(validate_field(Field::Prefix, bad).unwrap_err().contains("1 to 32"), "{bad}");
        }
        assert!(validate_field(Field::Gateway, "").is_ok());
        assert!(validate_field(Field::Gateway, "10.10.0.256").is_err());
        assert!(validate_field(Field::Dns, "1.1.1.1, 9.9.9.9").is_ok());
        assert!(validate_field(Field::Dns, "1.1.1.1, nope").unwrap_err().contains("\"nope\""));
        let manual_without_address = Ipv4 { manual: true, ..Default::default() };
        assert!(validate(&manual_without_address).is_err());
        assert!(validate(&Ipv4::default()).is_ok(), "automatic needs nothing else");
    }
}
