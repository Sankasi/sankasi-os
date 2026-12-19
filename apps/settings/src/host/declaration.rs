//! BL1576: the pane declaration contract (docs/design/settings-host.md section 3).
//!
//! A pane declares exactly six things: current identity, previous identity, roam policy, search vocabulary file,
//! symbol name and enclosure colour. The declarations live in `data/panes.toml`; this module parses and validates
//! them. An invalid declaration is refused with the specific field named, never silently dropped.

use toml_edit::DocumentMut;

/// The built-in declarations, compiled in (the 21 built-in panes).
pub const BUILTIN_PANES_TOML: &str = include_str!("../../data/panes.toml");

/// The colour a declaration gets when it names none: the current accent token.
pub const DEFAULT_COLOUR: &str = "accent";

/// The six fields a declaration may carry. Anything else is refused by name.
const FIELDS: [&str; 6] = ["id", "previous", "roam", "vocabulary", "symbol", "colour"];

/// Value classes a pane may declare (section 3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoamClass {
    Preference,
    MachineFact,
    Secret,
}

impl RoamClass {
    pub fn parse(s: &str) -> Option<RoamClass> {
        match s {
            "preference" => Some(RoamClass::Preference),
            "machine-fact" => Some(RoamClass::MachineFact),
            "secret" => Some(RoamClass::Secret),
            _ => None,
        }
    }
}

/// One validated pane declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    /// Current identity.
    pub id: String,
    /// Previous identity: one only, never a chain.
    pub previous: Option<String>,
    pub roam: Vec<RoamClass>,
    /// Search vocabulary file, relative to the data directory.
    pub vocabulary: String,
    pub symbol: String,
    /// Enclosure colour, a design token name.
    pub colour: String,
}

/// A declaration refused: which pane (as far as it could be told) and which field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclError {
    pub pane: String,
    pub field: String,
    pub message: String,
}

impl std::fmt::Display for DeclError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "pane \"{}\": field `{}`: {}", self.pane, self.field, self.message)
    }
}

impl std::error::Error for DeclError {}

fn err(pane: &str, field: &str, message: impl Into<String>) -> DeclError {
    DeclError { pane: pane.to_string(), field: field.to_string(), message: message.into() }
}

/// A kebab-case token: lowercase letters, digits and single hyphens, starting with a letter.
fn is_token(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {}
        _ => return false,
    }
    s.len() <= 48 && !s.ends_with('-') && !s.contains("--") && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn string_field(pane: &str, t: &toml_edit::Table, field: &str) -> Result<Option<String>, DeclError> {
    match t.get(field) {
        None => Ok(None),
        Some(item) => match item.as_str() {
            Some(s) => Ok(Some(s.to_string())),
            None => Err(err(pane, field, "must be a single string")),
        },
    }
}

fn parse_one(index: usize, t: &toml_edit::Table) -> Result<Declaration, DeclError> {
    let label = match t.get("id").and_then(|i| i.as_str()) {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => format!("#{}", index + 1),
    };
    let pane = label.as_str();

    for (key, _) in t.iter() {
        if !FIELDS.contains(&key) {
            return Err(err(pane, key, format!("not a declaration field (a pane declares exactly: {})", FIELDS.join(", "))));
        }
    }

    let id = string_field(pane, t, "id")?.ok_or_else(|| err(pane, "id", "missing"))?;
    if !is_token(&id) {
        return Err(err(pane, "id", format!("\"{id}\" is not a lowercase hyphenated identifier")));
    }

    let previous = string_field(pane, t, "previous")?;
    if let Some(p) = &previous {
        if !is_token(p) {
            return Err(err(pane, "previous", format!("\"{p}\" is not a lowercase hyphenated identifier")));
        }
        if *p == id {
            return Err(err(pane, "previous", "the previous identity equals the current identity"));
        }
    }

    let roam_item = t.get("roam").ok_or_else(|| err(pane, "roam", "missing"))?;
    let roam_arr = roam_item.as_array().ok_or_else(|| err(pane, "roam", "must be a list of value classes"))?;
    let mut roam = Vec::new();
    for v in roam_arr.iter() {
        let s = v.as_str().ok_or_else(|| err(pane, "roam", "entries must be strings"))?;
        let class = RoamClass::parse(s).ok_or_else(|| err(pane, "roam", format!("unknown value class \"{s}\" (preference, machine-fact, secret)")))?;
        if roam.contains(&class) {
            return Err(err(pane, "roam", format!("value class \"{s}\" listed twice")));
        }
        roam.push(class);
    }

    let vocabulary = string_field(pane, t, "vocabulary")?.ok_or_else(|| err(pane, "vocabulary", "missing"))?;
    if vocabulary.is_empty()
        || !vocabulary.ends_with(".toml")
        || vocabulary.starts_with('/')
        || vocabulary.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(err(pane, "vocabulary", format!("\"{vocabulary}\" must be a relative .toml file path without `..`")));
    }

    let symbol = string_field(pane, t, "symbol")?.ok_or_else(|| err(pane, "symbol", "missing"))?;
    if !is_token(&symbol) {
        return Err(err(pane, "symbol", format!("\"{symbol}\" is not a symbol name (lowercase, hyphenated)")));
    }

    let colour = match string_field(pane, t, "colour")? {
        None => DEFAULT_COLOUR.to_string(),
        Some(c) => {
            if !is_token(&c) {
                return Err(err(pane, "colour", format!("\"{c}\" is not a design token name")));
            }
            c
        }
    };

    Ok(Declaration { id, previous, roam, vocabulary, symbol, colour })
}

/// The validated set of declarations, in file order.
#[derive(Debug, Clone)]
pub struct PaneSet {
    panes: Vec<Declaration>,
}

impl PaneSet {
    /// Parse and validate a declarations file. The first invalid declaration is the error.
    pub fn parse(src: &str) -> Result<PaneSet, DeclError> {
        let doc: DocumentMut = src.parse().map_err(|e| err("(file)", "toml", format!("{e}")))?;
        let tables = match doc.get("pane") {
            None => return Ok(PaneSet { panes: Vec::new() }),
            Some(item) => item.as_array_of_tables().ok_or_else(|| err("(file)", "pane", "must be [[pane]] tables"))?,
        };
        let mut panes: Vec<Declaration> = Vec::new();
        for (i, t) in tables.iter().enumerate() {
            let d = parse_one(i, t)?;
            for other in &panes {
                if other.id == d.id {
                    return Err(err(&d.id, "id", format!("duplicate identity \"{}\"", d.id)));
                }
                if other.previous.as_deref() == Some(d.id.as_str()) {
                    return Err(err(&d.id, "id", format!("\"{}\" is already the previous identity of pane \"{}\"", d.id, other.id)));
                }
                if let Some(p) = &d.previous {
                    if *p == other.id {
                        return Err(err(&d.id, "previous", format!("\"{p}\" is the current identity of pane \"{}\"", other.id)));
                    }
                    if other.previous.as_deref() == Some(p.as_str()) {
                        return Err(err(&d.id, "previous", format!("duplicate previous identity \"{p}\" (also declared by \"{}\")", other.id)));
                    }
                }
            }
            panes.push(d);
        }
        Ok(PaneSet { panes })
    }

    /// The 21 built-in declarations. They are shipped data, so a refusal here is a build defect.
    pub fn builtin() -> PaneSet {
        PaneSet::parse(BUILTIN_PANES_TOML).unwrap_or_else(|e| panic!("built-in pane declarations are invalid: {e}"))
    }

    /// The declarations `keep` accepts, in file order.
    pub fn filtered(&self, keep: impl Fn(&Declaration) -> bool) -> PaneSet {
        PaneSet { panes: self.panes.iter().filter(|d| keep(d)).cloned().collect() }
    }

    pub fn panes(&self) -> &[Declaration] {
        &self.panes
    }

    pub fn len(&self) -> usize {
        self.panes.len()
    }

    pub fn get(&self, id: &str) -> Option<&Declaration> {
        self.panes.iter().find(|d| d.id == id)
    }
}

#[cfg(feature = "panes")]
pub use super::glue::{id_of, panel_for, BUILTIN_BINDINGS};

#[cfg(test)]
mod tests {
    use super::*;
    

    const GOOD: &str = r#"
[[pane]]
id = "alpha"
roam = ["preference"]
vocabulary = "vocab/alpha.toml"
symbol = "star"
colour = "accent"
"#;

    fn with(extra: &str) -> String {
        format!("{GOOD}\n{extra}")
    }

    fn refused(src: &str) -> DeclError {
        PaneSet::parse(src).expect_err("declaration must be refused")
    }

    /// BL9883: Wi-Fi is declared as its own pane with a vocabulary the deep links can read.
    #[test]
    fn loads_38_valid_builtin_declarations() {
        let set = PaneSet::builtin();
        assert_eq!(set.len(), 41); // BL9909: Login Items & Extensions; BL10090: Paired Computers; BL9914: General; BL10004: Storage; BL9900: Trackpad; BL9940: Desktop & Dock, BL3526: Biometrics, BL2780: Focus, BL9896-BL9969 panes; BL9891: Spotlight; BL9883: Wi-Fi
        for d in set.panes() {
            assert!(panel_for(&d.id).is_some(), "declaration {} binds to no pane", d.id);
        }
    }

    #[test]
    fn missing_symbol_names_the_symbol_field() {
        let e = refused(&with("[[pane]]\nid = \"beta\"\nroam = []\nvocabulary = \"vocab/beta.toml\"\ncolour = \"accent\"\n"));
        assert_eq!((e.pane.as_str(), e.field.as_str()), ("beta", "symbol"));
        assert!(e.to_string().contains("`symbol`"), "{e}");
    }

    #[test]
    fn bad_colour_names_the_colour_field() {
        let e = refused(&with("[[pane]]\nid = \"beta\"\nroam = []\nvocabulary = \"vocab/beta.toml\"\nsymbol = \"star\"\ncolour = \"#ff00zz\"\n"));
        assert_eq!(e.field, "colour");
        assert_eq!(e.pane, "beta");
    }

    #[test]
    fn duplicate_identity_names_the_id_field() {
        let e = refused(&with("[[pane]]\nid = \"alpha\"\nroam = []\nvocabulary = \"vocab/x.toml\"\nsymbol = \"star\"\n"));
        assert_eq!(e.field, "id");
        assert!(e.message.contains("duplicate"), "{e}");
    }

    #[test]
    fn colour_defaults_to_the_current_token_when_omitted() {
        let set = PaneSet::parse("[[pane]]\nid = \"a\"\nroam = []\nvocabulary = \"v.toml\"\nsymbol = \"star\"\n").unwrap();
        assert_eq!(set.panes()[0].colour, DEFAULT_COLOUR);
    }

    #[test]
    fn each_other_field_is_named_when_wrong() {
        let base = |line: &str| format!("[[pane]]\nid = \"a\"\n{line}\n");
        // roam missing, roam unknown class, vocabulary escaping the data dir, a seventh field.
        let e = refused(&base("vocabulary = \"v.toml\"\nsymbol = \"s\""));
        assert_eq!(e.field, "roam");
        let e = refused(&base("roam = [\"everything\"]\nvocabulary = \"v.toml\"\nsymbol = \"s\""));
        assert_eq!(e.field, "roam");
        let e = refused(&base("roam = []\nvocabulary = \"../etc/passwd.toml\"\nsymbol = \"s\""));
        assert_eq!(e.field, "vocabulary");
        let e = refused(&base("roam = []\nvocabulary = \"v.toml\"\nsymbol = \"s\"\ntitle = \"Nope\""));
        assert_eq!(e.field, "title");
        let e = refused("[[pane]]\nroam = []\n");
        assert_eq!(e.field, "id");
    }

    #[test]
    fn previous_is_one_identity_not_a_list() {
        let e = refused(&format!("{GOOD}\n[[pane]]\nid = \"b\"\nprevious = [\"x\", \"y\"]\nroam = []\nvocabulary = \"v.toml\"\nsymbol = \"s\"\n"));
        assert_eq!(e.field, "previous");
        let e = refused(&format!("{GOOD}\n[[pane]]\nid = \"b\"\nprevious = \"b\"\nroam = []\nvocabulary = \"v.toml\"\nsymbol = \"s\"\n"));
        assert_eq!(e.field, "previous");
    }

    #[test]
    fn builtin_panes_keep_their_labels_and_icons() {
        let expected = [
            ("display", "Display", "desktop"),
            ("network", "Network", "wifi"),
            // BL9883: Wi-Fi with its own pane.
            ("wifi", "Wi-Fi", "wifi"),
            ("bluetooth", "Bluetooth", "bluetooth"),
            ("sound", "Sound", "volume-high"),
            ("power", "Power", "battery-full"),
            ("users", "Users", "user"),
            ("wallpaper", "Wallpaper", "image"),
            ("keyboard", "Keyboard", "keyboard"),
            ("appearance", "Appearance", "palette"),
            ("mouse-touchpad", "Mouse & Touchpad", "mouse"),
            ("mouse", "Mouse", "mouse"),
            ("trackpad", "Trackpad", "mouse"),
            ("date-time", "Date & Time", "clock"),
            ("notifications", "Notifications", "bell"),
            ("privacy-security", "Privacy & Security", "shield"),
            ("sankasi-assistant", "Sankasi Assistant", "assistant"),
            // BL10090: Paired Computers, in the order panes.toml declares it.
            ("paired-computers", "Paired Computers", "globe"),
            ("screen-time", "Screen Time", "clock"),
            // BL9991: our own name (BL9905 mapped AirDrop to Sankasi Nearby Sharing).
            ("airdrop-handoff", "Nearby Sharing & Continuity", "share"),
            // BL9991: the declaration's symbol is the tile's name; the sidebar's icon_name() is the toolkit glyph name.
            ("autofill-passwords", "Autofill & Passwords", "autofill"),
            ("sharing", "Sharing", "share"),
            ("backups", "Backups", "backup"),
            ("startup-disk", "Startup Disk", "settings"),
            // BL9991: the declaration's symbol is the tile's name; icon_name() stays the toolkit glyph name.
            ("transfer-reset", "Transfer & Reset", "transfer"),
            ("login-items-extensions", "Login Items & Extensions", "settings"),
            ("lock-screen", "Lock Screen", "lock"),
            ("default-apps", "Default Apps", "settings"),
            ("apps", "Apps", "shopping-bag"),
            ("startup", "Startup", "play"),
            ("desktop-dock", "Desktop & Dock", "desktop"),
            ("printers", "Printers", "printer"),
            ("region-language", "Region & Language", "globe"),
            ("accessibility", "Accessibility", "accessibility"),
            ("about", "About", "info"),
            ("updates", "Updates", "refresh"),
            // BL9991: the tile's file name (settings-fingerprint.svg).
            ("biometrics", "Biometrics", "fingerprint"),
            ("focus", "Focus", "moon"),
            ("spotlight", "Spotlight", "search"),
            // BL10004: Storage as a pane of its own.
            // BL9991: the tile's file name is the freedesktop name the toolkit carries.
            ("storage", "Storage", "hard-drive"),
            // BL9914: the General hub the About sub-page sits on.
            ("general", "General", "settings"),
        ];
        let set = PaneSet::builtin();
        assert_eq!(set.len(), expected.len());
        for (d, (id, label, icon)) in set.panes().iter().zip(expected.iter()) {
            assert_eq!(d.id, *id);
            let p = panel_for(&d.id).unwrap();
            assert_eq!(p.label(), *label, "label of {id} changed");
            assert_eq!(d.symbol, *icon, "symbol of {id} differs from the icon the sidebar draws");
            assert_eq!(id_of(p), *id);
        }
    }
}
