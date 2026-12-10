//! BL1772: NFS and WebDAV next to SMB and SFTP (files-browser-ux.txt p.18). All four go through GVFS mounts; this
//! module is what Files knows about each provider: the scheme it accepts, an explicit `CapabilitySet`, how a failed
//! mount is read (credentials needed, offline, other), the NFS option parser, and the secret-service store credentials
//! live in. A password is only ever handed to the mount helper on its standard input and to the secret service; it is
//! never put on a command line or in a log line (`redact` guards the error texts that are logged).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Smb,
    Sftp,
    Nfs,
    WebDav,
}

/// What a provider can do, stated rather than assumed (the UI greys out what a place cannot do).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapabilitySet {
    pub list: bool,
    pub read: bool,
    pub write: bool,
    pub rename: bool,
    pub delete: bool,
    pub symlinks: bool,
    pub unix_permissions: bool,
    pub xattrs: bool,
    /// Change notifications from the server (inotify does not see remote changes).
    pub watch: bool,
    pub needs_credentials: bool,
}

impl Provider {
    pub fn from_scheme(s: &str) -> Option<Provider> {
        match s {
            "smb" => Some(Provider::Smb),
            "sftp" => Some(Provider::Sftp),
            "nfs" => Some(Provider::Nfs),
            "dav" | "davs" => Some(Provider::WebDav),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Provider::Smb => "SMB",
            Provider::Sftp => "SFTP",
            Provider::Nfs => "NFS",
            Provider::WebDav => "WebDAV",
        }
    }

    pub fn capabilities(self) -> CapabilitySet {
        let base = CapabilitySet { list: true, read: true, write: true, rename: true, delete: true, symlinks: false, unix_permissions: false, xattrs: false, watch: false, needs_credentials: true };
        match self {
            Provider::Smb => base,
            Provider::Sftp => CapabilitySet { symlinks: true, unix_permissions: true, ..base },
            // NFS keeps Unix semantics and relies on host-level trust (no password prompt)
            Provider::Nfs => CapabilitySet { symlinks: true, unix_permissions: true, xattrs: true, needs_credentials: false, ..base },
            // WebDAV has no rename-over, permissions or links; changes are discovered by listing again
            Provider::WebDav => base,
        }
    }
}

/// The addresses the "Connect to server" box accepts, for its hint text.
pub const HINT: &str = "smb://server/share, sftp://user@server/path, ftp://server/path, nfs://server/export or dav(s)://server/path";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MountError {
    /// The server asked for (other) credentials.
    NeedsCredentials,
    /// The server could not be reached.
    Offline,
    Other(String),
}

pub fn classify(stderr: &str) -> MountError {
    let t = stderr.to_lowercase();
    if t.contains("authentication") || t.contains("password") || t.contains("401") || t.contains("permission denied (publickey") || t.contains("logon failure") {
        MountError::NeedsCredentials
    } else if t.contains("connection refused") || t.contains("no route") || t.contains("timed out") || t.contains("did not respond") || t.contains("host is down") || t.contains("name or service not known") || t.contains("unreachable") {
        MountError::Offline
    } else {
        MountError::Other(stderr.trim().to_string())
    }
}

/// Hide every occurrence of `secret` in a text that is about to be shown or logged.
pub fn redact(text: &str, secret: &str) -> String {
    if secret.is_empty() { text.to_string() } else { text.replace(secret, "\u{2022}\u{2022}\u{2022}\u{2022}") }
}

// ---- NFS mount options -------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NfsOptions {
    pub version: Option<String>,
    pub proto: Option<String>,
    pub read_only: bool,
    pub port: Option<u16>,
    pub rsize: Option<u32>,
    pub wsize: Option<u32>,
    pub soft: bool,
    pub timeo: Option<u32>,
    /// Options Files understands nothing about (kept, shown, never dropped silently).
    pub other: Vec<String>,
}

/// Parse `vers=4.2,proto=tcp,ro,port=2049,rsize=1048576,soft,timeo=600` into typed options.
pub fn parse_nfs_options(text: &str) -> Result<NfsOptions, String> {
    let mut o = NfsOptions::default();
    for item in text.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let (k, v) = item.split_once('=').map(|(k, v)| (k, Some(v))).unwrap_or((item, None));
        let num = |v: Option<&str>| -> Result<u32, String> { v.ok_or_else(|| format!("{k} needs a number"))?.parse().map_err(|_| format!("{k} must be a number")) };
        match k {
            "vers" | "nfsvers" => {
                let v = v.ok_or("vers needs a version")?;
                if !matches!(v, "3" | "4" | "4.0" | "4.1" | "4.2") {
                    return Err(format!("NFS version {v} is not supported (use 3, 4, 4.1 or 4.2)"));
                }
                o.version = Some(v.to_string());
            }
            "proto" => {
                let v = v.ok_or("proto needs tcp or udp")?;
                if !matches!(v, "tcp" | "udp" | "rdma") {
                    return Err(format!("unknown NFS transport {v}"));
                }
                o.proto = Some(v.to_string());
            }
            "ro" => o.read_only = true,
            "rw" => o.read_only = false,
            "soft" => o.soft = true,
            "hard" => o.soft = false,
            "port" => o.port = Some(num(v)?.try_into().map_err(|_| "port is out of range".to_string())?),
            "rsize" => o.rsize = Some(num(v)?),
            "wsize" => o.wsize = Some(num(v)?),
            "timeo" => o.timeo = Some(num(v)?),
            _ => o.other.push(item.to_string()),
        }
    }
    Ok(o)
}

// ---- credentials -------------------------------------------------------------------------------------------------

/// Where passwords are kept: the user's secret service (libsecret), never a Files file.
pub trait SecretStore {
    fn store(&self, server: &str, user: &str, password: &str) -> Result<(), String>;
    fn lookup(&self, server: &str, user: &str) -> Option<String>;
}

/// `secret-tool` (libsecret): the password goes in on stdin, never on the command line.
pub struct SecretService;

impl SecretStore for SecretService {
    fn store(&self, server: &str, user: &str, password: &str) -> Result<(), String> {
        use std::io::Write;
        let mut c = Command::new("secret-tool")
            .args(["store", "--label", &format!("Files: {user}@{server}"), "application", "sankasi-files", "server", server, "user", user])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("The secret service is not available: {e}"))?;
        c.stdin.take().ok_or("no stdin")?.write_all(password.as_bytes()).map_err(|e| e.to_string())?;
        let st = c.wait().map_err(|e| e.to_string())?;
        if st.success() { Ok(()) } else { Err("The secret service refused to store the password.".into()) }
    }

    fn lookup(&self, server: &str, user: &str) -> Option<String> {
        let o = Command::new("secret-tool").args(["lookup", "application", "sankasi-files", "server", server, "user", user]).output().ok()?;
        (o.status.success() && !o.stdout.is_empty()).then(|| String::from_utf8_lossy(&o.stdout).into_owned())
    }
}

#[cfg(test)]
pub struct MemorySecrets(pub std::cell::RefCell<Vec<(String, String, String)>>);

#[cfg(test)]
impl SecretStore for MemorySecrets {
    fn store(&self, server: &str, user: &str, password: &str) -> Result<(), String> {
        self.0.borrow_mut().push((server.into(), user.into(), password.into()));
        Ok(())
    }
    fn lookup(&self, server: &str, user: &str) -> Option<String> {
        self.0.borrow().iter().rev().find(|(s, u, _)| s == server && u == user).map(|t| t.2.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_provider_states_its_capabilities() {
        for (scheme, p) in [("smb", Provider::Smb), ("sftp", Provider::Sftp), ("nfs", Provider::Nfs), ("dav", Provider::WebDav), ("davs", Provider::WebDav)] {
            assert_eq!(Provider::from_scheme(scheme), Some(p));
            let c = p.capabilities();
            assert!(c.list && c.read && c.write && c.rename && c.delete, "{} browses and edits", p.name());
        }
        assert!(Provider::Nfs.capabilities().unix_permissions && Provider::Nfs.capabilities().xattrs && !Provider::Nfs.capabilities().needs_credentials);
        assert!(!Provider::WebDav.capabilities().symlinks && !Provider::WebDav.capabilities().unix_permissions && Provider::WebDav.capabilities().needs_credentials);
        assert!(Provider::Sftp.capabilities().symlinks && !Provider::Sftp.capabilities().xattrs);
        assert_eq!(Provider::from_scheme("ftp"), None);
        assert_eq!(Provider::WebDav.name(), "WebDAV");
    }

    #[test]
    fn nfs_mount_options_parse_into_typed_fields_and_reject_nonsense() {
        let o = parse_nfs_options("vers=4.2,proto=tcp,ro,port=2049,rsize=1048576,wsize=65536,soft,timeo=600,sec=sys").unwrap();
        assert_eq!((o.version.as_deref(), o.proto.as_deref(), o.read_only, o.port, o.rsize, o.wsize, o.soft, o.timeo), (Some("4.2"), Some("tcp"), true, Some(2049), Some(1048576), Some(65536), true, Some(600)));
        assert_eq!(o.other, ["sec=sys"], "unknown options are kept, not dropped");
        assert_eq!(parse_nfs_options("").unwrap(), NfsOptions::default());
        assert_eq!(parse_nfs_options("rw,hard").unwrap(), NfsOptions::default());
        assert!(parse_nfs_options("vers=2").unwrap_err().contains("not supported"));
        assert!(parse_nfs_options("proto=smtp").unwrap_err().contains("unknown NFS transport"));
        assert!(parse_nfs_options("port=99999").unwrap_err().contains("out of range"));
        assert!(parse_nfs_options("rsize=big").unwrap_err().contains("must be a number"));
    }

    #[test]
    fn mount_errors_are_told_apart_and_secrets_are_redacted() {
        assert_eq!(classify("Authentication failed. Check system credentials."), MountError::NeedsCredentials);
        assert_eq!(classify("HTTP error: 401 Unauthorized"), MountError::NeedsCredentials);
        assert_eq!(classify("Connection refused"), MountError::Offline);
        assert_eq!(classify("The server did not respond in time. Check the address"), MountError::Offline);
        assert_eq!(classify("Something odd\n"), MountError::Other("Something odd".into()));
        assert_eq!(redact("login hunter2 failed for hunter2", "hunter2"), "login \u{2022}\u{2022}\u{2022}\u{2022} failed for \u{2022}\u{2022}\u{2022}\u{2022}");
        assert_eq!(redact("nothing", ""), "nothing");
        let s = MemorySecrets(Default::default());
        s.store("dav.example", "ann", "pw1").unwrap();
        s.store("dav.example", "ann", "pw2").unwrap();
        assert_eq!(s.lookup("dav.example", "ann").as_deref(), Some("pw2"));
        assert_eq!(s.lookup("dav.example", "bob"), None);
    }
}
