//! BL1604: permissions view and edit. Bits per owner, group and others; the access the current person actually has is
//! worked out before editing; owner and group changes are authorised for the exact operation, never by a generic elevation.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Owner,
    Group,
    Others,
}

impl Scope {
    pub const ALL: [Scope; 3] = [Scope::Owner, Scope::Group, Scope::Others];
    pub fn label(self) -> &'static str {
        match self {
            Scope::Owner => "Owner",
            Scope::Group => "Group",
            Scope::Others => "Others",
        }
    }
    fn shift(self) -> u32 {
        match self {
            Scope::Owner => 6,
            Scope::Group => 3,
            Scope::Others => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bit {
    Read,
    Write,
    Execute,
}

impl Bit {
    pub const ALL: [Bit; 3] = [Bit::Read, Bit::Write, Bit::Execute];
    fn mask(self) -> u32 {
        match self {
            Bit::Read => 4,
            Bit::Write => 2,
            Bit::Execute => 1,
        }
    }
    pub fn label(self, is_dir: bool) -> &'static str {
        match (self, is_dir) {
            (Bit::Read, false) => "Read",
            (Bit::Read, true) => "List",
            (Bit::Write, false) => "Write",
            (Bit::Write, true) => "Change contents",
            (Bit::Execute, false) => "Run",
            (Bit::Execute, true) => "Open",
        }
    }
}

/// One cell of the permission grid. The state is words and a glyph, never colour alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub label: &'static str,
    pub granted: bool,
    pub glyph: &'static str,
    pub state_text: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub scope: Scope,
    /// "rw-" style triple.
    pub bits: String,
    pub cells: Vec<Cell>,
}

pub fn has(mode: u32, scope: Scope, bit: Bit) -> bool {
    mode & (bit.mask() << scope.shift()) != 0
}

pub fn with_bit(mode: u32, scope: Scope, bit: Bit, on: bool) -> u32 {
    let m = bit.mask() << scope.shift();
    if on {
        mode | m
    } else {
        mode & !m
    }
}

/// "rw-r-----" for the low nine bits.
pub fn mode_string(mode: u32) -> String {
    let mut s = String::new();
    for sc in Scope::ALL {
        s.push(if has(mode, sc, Bit::Read) { 'r' } else { '-' });
        s.push(if has(mode, sc, Bit::Write) { 'w' } else { '-' });
        s.push(if has(mode, sc, Bit::Execute) { 'x' } else { '-' });
    }
    s
}

/// Parse "rw-r-----" back into mode bits.
pub fn parse_mode_string(s: &str) -> Option<u32> {
    let b: Vec<char> = s.chars().collect();
    if b.len() != 9 {
        return None;
    }
    let mut mode = 0;
    for (i, c) in b.iter().enumerate() {
        let want = ['r', 'w', 'x'][i % 3];
        match *c {
            '-' => {}
            c if c == want => mode |= 1 << (8 - i),
            _ => return None,
        }
    }
    Some(mode)
}

/// The three bit groups with their cells, for display and editing.
pub fn rows(mode: u32, is_dir: bool) -> Vec<Row> {
    Scope::ALL
        .iter()
        .map(|&sc| {
            let cells = Bit::ALL
                .iter()
                .map(|&b| {
                    let g = has(mode, sc, b);
                    Cell { label: b.label(is_dir), granted: g, glyph: if g { "\u{2713}" } else { "\u{2715}" }, state_text: if g { "allowed" } else { "not allowed" } }
                })
                .collect();
            let t = mode_string(mode);
            let i = match sc {
                Scope::Owner => 0,
                Scope::Group => 3,
                Scope::Others => 6,
            };
            Row { scope: sc, bits: t[i..i + 3].to_string(), cells }
        })
        .collect()
}

/// Who is asking, for working out effective access.
#[derive(Clone, Debug)]
pub struct Who {
    pub uid: u32,
    pub gids: Vec<u32>,
}

impl Who {
    pub fn current() -> Self {
        let uid = unsafe { libc::geteuid() };
        let mut gids = vec![unsafe { libc::getegid() }];
        let n = unsafe { libc::getgroups(0, std::ptr::null_mut()) };
        if n > 0 {
            let mut v = vec![0 as libc::gid_t; n as usize];
            let got = unsafe { libc::getgroups(n, v.as_mut_ptr()) };
            if got > 0 {
                gids.extend(v.into_iter().take(got as usize));
            }
        }
        Who { uid, gids }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    pub read: bool,
    pub write: bool,
    pub execute: bool,
    /// Which class decided it.
    pub via: Scope,
}

/// The access `who` really has to a file with this owner, group and mode (ACLs are not considered).
pub fn effective_access(mode: u32, owner: u32, group: u32, who: &Who, is_dir: bool) -> Access {
    if who.uid == 0 {
        let any_x = mode & 0o111 != 0;
        return Access { read: true, write: true, execute: is_dir || any_x, via: Scope::Owner };
    }
    let via = if who.uid == owner {
        Scope::Owner
    } else if who.gids.contains(&group) {
        Scope::Group
    } else {
        Scope::Others
    };
    Access { read: has(mode, via, Bit::Read), write: has(mode, via, Bit::Write), execute: has(mode, via, Bit::Execute), via }
}

impl Access {
    /// "You can read and write (as owner)." with a plain fallback when nothing is allowed.
    pub fn sentence(&self, is_dir: bool) -> String {
        let mut parts = Vec::new();
        if self.read {
            parts.push(Bit::Read.label(is_dir).to_lowercase());
        }
        if self.write {
            parts.push(Bit::Write.label(is_dir).to_lowercase());
        }
        if self.execute {
            parts.push(Bit::Execute.label(is_dir).to_lowercase());
        }
        let via = match self.via {
            Scope::Owner => "as owner",
            Scope::Group => "through the group",
            Scope::Others => "as someone else",
        };
        match parts.len() {
            0 => format!("You have no access ({via})."),
            1 => format!("You can {} ({via}).", parts[0]),
            _ => format!("You can {} and {} ({via}).", parts[..parts.len() - 1].join(", "), parts.last().unwrap()),
        }
    }
}

/// Read mode, owner and effective access for the current person: what the dialog shows before any edit.
pub struct PermView {
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub is_dir: bool,
    pub access: Access,
}

pub fn view(path: &Path, who: &Who) -> std::io::Result<PermView> {
    let m = std::fs::metadata(path)?;
    let mode = m.permissions().mode() & 0o7777;
    Ok(PermView { mode, uid: m.uid(), gid: m.gid(), is_dir: m.is_dir(), access: effective_access(mode, m.uid(), m.gid(), who, m.is_dir()) })
}

/// Set the permission bits (chmod). The file's other mode bits (setuid, sticky) are kept unless `mode` names them.
pub fn set_mode(path: &Path, mode: u32) -> Result<u32, String> {
    if mode > 0o7777 {
        return Err(format!("mode {mode:o} exceeds maximum 7777"));
    }
    crate::safefs::chmod_path(path, mode).map_err(|e| format!("chmod failed: {e}"))?;
    std::fs::metadata(path).map(|m| m.permissions().mode() & 0o7777).map_err(|e| e.to_string())
}

/// The exact operation being asked for; authorisation is for this and nothing else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChownRequest {
    pub path: PathBuf,
    pub new_uid: Option<u32>,
    pub new_gid: Option<u32>,
}

impl ChownRequest {
    /// Owner changes and group changes are different actions.
    pub fn action_id(&self) -> &'static str {
        match (self.new_uid.is_some(), self.new_gid.is_some()) {
            (true, true) => "org.sankasi.files.change-owner-and-group",
            (true, false) => "org.sankasi.files.change-owner",
            _ => "org.sankasi.files.change-group",
        }
    }
    /// Details handed to the authoriser so the prompt names exactly what will happen.
    pub fn details(&self) -> Vec<(String, String)> {
        let mut d = vec![("path".to_string(), self.path.to_string_lossy().to_string())];
        if let Some(u) = self.new_uid {
            d.push(("new_uid".into(), u.to_string()));
        }
        if let Some(g) = self.new_gid {
            d.push(("new_gid".into(), g.to_string()));
        }
        d
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthDecision {
    Yes,
    No,
    /// The person dismissed the authentication prompt.
    Cancelled,
}

pub trait Authorizer {
    /// True only when this exact action with these exact details is authorised.
    fn authorize(&self, action_id: &str, details: &[(String, String)]) -> bool;
    /// Yes, No or Cancelled; implementations that cannot tell a refusal from a dismissal use the default.
    fn decide(&self, action_id: &str, details: &[(String, String)]) -> AuthDecision {
        if self.authorize(action_id, details) {
            AuthDecision::Yes
        } else {
            AuthDecision::No
        }
    }
}

/// polkit through `pkcheck`. The real prompt comes from the session's polkit agent; a missing action, helper or agent
/// means "not authorised". `path` overrides PATH for the lookup of `pkcheck` (tests put a mock first).
#[derive(Default)]
pub struct PolkitAuthorizer {
    pub path: Option<std::ffi::OsString>,
}

impl PolkitAuthorizer {
    pub fn with_path(path: impl Into<std::ffi::OsString>) -> Self {
        Self { path: Some(path.into()) }
    }

    /// BL3573: the default authoriser picks up a lookup override from
    /// `SANKASI_PKCHECK_PATH` (through the tenv layer, which tests use) so the
    /// shipped perform() dispatch path can be driven with a mock pkcheck;
    /// production runs with the real PATH.
    pub fn default_for_dispatch() -> Self {
        match crate::tenv::var("SANKASI_PKCHECK_PATH") {
            Ok(p) => Self { path: Some(p.into()) },
            Err(_) => Self { path: None },
        }
    }
}

impl Authorizer for PolkitAuthorizer {
    fn authorize(&self, action_id: &str, details: &[(String, String)]) -> bool {
        self.decide(action_id, details) == AuthDecision::Yes
    }
    /// pkcheck exits 0 when authorised, 3 when the person dismissed the dialog, anything else is a refusal.
    fn decide(&self, action_id: &str, details: &[(String, String)]) -> AuthDecision {
        // BL3573: a PATH override replaces the lookup itself — Command::new resolves
        // via the parent's PATH, so setting the child env alone never finds a mock.
        // The override is a directory holding a pkcheck binary; run that binary
        // directly with the parent's environment.
        let mut c = match &self.path {
            Some(p) => std::process::Command::new(std::path::Path::new(p).join("pkcheck")),
            None => std::process::Command::new("pkcheck"),
        };
        c.args(["--action-id", action_id, "--process", &std::process::id().to_string(), "--allow-user-interaction"]);
        for (k, v) in details {
            c.args(["--detail", k, v]);
        }
        match c.status().map(|s| s.code()) {
            Ok(Some(0)) => AuthDecision::Yes,
            Ok(Some(3)) => AuthDecision::Cancelled,
            _ => AuthDecision::No,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ChownError {
    /// Authorisation for this exact operation was not given; nothing was changed.
    Denied,
    /// The authentication prompt was dismissed; nothing was changed.
    Cancelled,
    Failed(String),
}

/// Change owner and/or group, after the exact operation was authorised.
pub fn chown(req: &ChownRequest, auth: &dyn Authorizer) -> Result<(), ChownError> {
    match auth.decide(req.action_id(), &req.details()) {
        AuthDecision::Yes => {}
        AuthDecision::No => return Err(ChownError::Denied),
        AuthDecision::Cancelled => return Err(ChownError::Cancelled),
    }
    // BL1763: anchored on the parent folder, a link is never followed
    crate::safefs::chown_path(&req.path, req.new_uid, req.new_gid).map_err(|e| ChownError::Failed(e.to_string()))
}

/// Changing permission bits on something the person does not own: its own action, authorised the same way.
pub const CHMOD_ACTION: &str = "org.sankasi.files.change-permissions";

pub fn chmod_authorised(path: &Path, mode: u32, auth: &dyn Authorizer) -> Result<u32, ChownError> {
    let owned = std::fs::metadata(path).map(|m| m.uid() == unsafe { libc::geteuid() }).unwrap_or(false);
    if !owned {
        let d = vec![("path".to_string(), path.to_string_lossy().to_string()), ("new_mode".to_string(), format!("{mode:o}"))];
        match auth.decide(CHMOD_ACTION, &d) {
            AuthDecision::Yes => {}
            AuthDecision::No => return Err(ChownError::Denied),
            AuthDecision::Cancelled => return Err(ChownError::Cancelled),
        }
    }
    set_mode(path, mode).map_err(ChownError::Failed)
}

/// How the permission-related actions are labelled: text plus an icon name, never colour alone.
pub fn action_label(a: &str) -> Option<(&'static str, &'static str)> {
    match a {
        "chmod" => Some(("Change permissions", "key")),
        "chown" => Some(("Change owner (needs authorisation)", "shield")),
        "chgrp" => Some(("Change group (needs authorisation)", "shield")),
        "recursive" => Some(("Apply to enclosed items", "warning")),
        _ => None,
    }
}
