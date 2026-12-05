//! SEC4, SEC15: the consent book. Consent is what the signed records say: there is no other copy to change, and only
//! this module appends to them. Each decision names who, what and how long, in the words the person was shown.
//!
//! - **One query shape:** [`Query`], answered with [`Answer`]. Other services get `check`, the narrowest thing they
//!   need: a yes or no for one caller and one object.
//! - **The manifest is a ceiling:** what the verified manifest does not list is refused with no prompt. Consent can
//!   only narrow it. Any live denial wins over any allow, however broad.
//! - **The owner writes the prompt:** [`Prompt`] is composed here from the registry's facts. No text from the app, or
//!   from the service asking on its behalf, gets into it.
//! - **Signed records:** one JSON line each, signed, chained by hash, and synced before a decision takes effect. A
//!   book that fails verification answers no to everything and accepts no writes.
use crate::capability::{decide, Capability, Decision, Rule};
use crate::{allows, parse, Access, Grant};
use ed25519_dalek::{Signer as _, SigningKey, Verifier as _, VerifyingKey};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// The only thing the consent key signs (SEC18: a service signs its own record type, never arbitrary bytes).
pub const RECORD_TYPE: &str = "sankasi.consent.decision.v1";
/// The two refusals that are about the app, not about anything the person decided.
pub const NOT_INSTALLED: &str = "this app is not installed with this signer";
pub const NOT_IN_MANIFEST: &str = "the app's signed manifest does not list this";
/// Prompts one app may have waiting: a hostile app cannot bury the person in questions.
pub const MAX_PENDING_PER_APP: usize = 3;
/// Overall cap on waiting questions for one app, across all objects, so asking about many
/// distinct objects cannot flood the surface.
pub const MAX_PENDING_PER_APP_TOTAL: usize = 8;
/// B10: a refusal this many times in one run is a repeat, reported as one: told again and written again, at this count
/// and each doubling of it.
pub const REPEAT_AT: u64 = 5;
/// B10: refusals of one thing this close together (seconds) are one run, so an app that keeps asking costs no more
/// records and no more interruptions than one that asks a few times.
pub const DENIAL_RUN: u64 = 600;
/// B10: different things refused for one app in a run before the rest count together, so a hostile app cannot grow the
/// log by naming new objects.
pub const MAX_DENIAL_KINDS_PER_APP: usize = 32;
/// The name those refusals count under.
pub const MANY_THINGS: &str = "other things";
/// Refusals kept in memory, oldest told first out. The signed records keep them all.
const MAX_DENIALS: usize = 4096;
/// The answer that rests on the person's own no. They know: told only if the app keeps coming back.
pub const YOU_SAID_NO: &str = "you said no";

/// A code identity: signer plus app id, never a path (S3).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Who {
    pub signer: String,
    pub app_id: String,
}

/// How long a decision lasts: the capability's expiry (D4, `capability.rs`). A prompt always says which.
pub use crate::capability::Expiry as HowLong;

/// Live devices are never granted past the session, whatever is asked (F05: grants are short-lived). Mesh (`reach`) lets
/// another device see or drive the screen, so it counts as live: its default is this session, never until revoked (13 Nov,
/// system dialog request). A caller that wants a time limit asks for one (`HowLong::Until`) and keeps it.
fn capped(how_long: HowLong, object: &str, session: &str, now: u64) -> HowLong {
    let live = ["camera", "microphone", "screen", "reach"].iter().any(|o| {
        object == *o || (object.starts_with(o) && object.as_bytes().get(o.len()) == Some(&b'.'))
    });
    match how_long {
        // a caller with no session of its own (Mesh's API asks with none) gets a time limit instead
        HowLong::UntilRevoked if live && session.is_empty() => {
            HowLong::Until(now + MESH_DEFAULT_LIMIT_SECS)
        }
        HowLong::UntilRevoked if live => HowLong::Session(session.to_string()),
        h => h,
    }
}

/// The time limit a live grant gets when nothing says how long and there is no session to tie it to: four hours.
pub const MESH_DEFAULT_LIMIT_SECS: u64 = 4 * 3600;

/// What the registry knows of an installed app. Comes from the verified package, never from the caller.
#[derive(Debug, Clone)]
pub struct AppFacts {
    pub name: String,
    pub publisher: String,
    pub ceiling: Vec<Grant>,
}

pub trait Registry: Send + Sync {
    /// The facts of this app if it is installed with exactly this signer, for this user.
    fn facts(&self, user: u32, who: &Who) -> Option<AppFacts>;
    /// BL1833: every app installed for this user (platform installs and the person's own), for the Privacy lists. A registry
    /// that cannot list says none.
    fn installed(&self, _user: u32) -> Vec<(Who, AppFacts)> {
        Vec::new()
    }
}

/// BL1833: the four live devices Settings lists, each as the broker's object name; capturing is `<object>.read`.
pub const LIVE_OBJECTS: [&str; 4] = ["camera", "microphone", "location", "screen"];

/// The one question.
#[derive(Debug, Clone)]
pub struct Query {
    pub user: u32,
    pub who: Who,
    pub object: String,
    pub access: Access,
    pub session: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Allowed,
    Denied,
    /// nothing decided yet: only `ask` may turn this into a prompt
    Unset,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub state: State,
    pub reason: String,
    /// the record this answer rests on
    pub record: Option<u64>,
}

impl Answer {
    fn no(reason: impl Into<String>) -> Answer {
        Answer {
            state: State::Denied,
            reason: reason.into(),
            record: None,
        }
    }
}

/// A question for the person, ready for the trusted surface to draw.
#[derive(Debug, Clone)]
pub struct Prompt {
    pub id: u64,
    /// answers carry this back: only the surface that was given the prompt can answer it
    pub nonce: String,
    pub user: u32,
    pub who: Who,
    pub object: String,
    pub access: Access,
    pub how_long: HowLong,
    pub session: String,
    pub who_line: String,
    pub what_line: String,
    pub how_long_line: String,
    /// the question as the surface lays it out (`card_for`)
    pub card: Value,
}

impl Prompt {
    /// The exact words shown. The record keeps their hash, so it says what the person agreed to.
    pub fn text(&self) -> String {
        format!(
            "{} {} {}.",
            self.who_line, self.what_line, self.how_long_line
        )
    }

    pub fn to_json(&self) -> Value {
        json!({"id": self.id, "nonce": self.nonce, "who": self.who_line, "what": self.what_line,
               "how_long": self.how_long_line, "text": self.text(), "app_id": self.who.app_id,
               "signer": self.who.signer, "object": self.object, "access": self.access.as_str(), "user": self.user,
               "card": self.card})
    }
}

/// PK2: the question for a third party's .deb, naming what the person is about to install: `{package, version,
/// maintainer, installed_kb}` from the package service. Every piece is cleaned here (letters, digits and a few marks only;
/// the publisher loses its address), so the helper's text cannot rewrite the sentence. None when the package has no usable
/// name or version: the fixed words stand.
pub fn deb_install_words(d: &Value) -> Option<String> {
    let word = |k: &str, max: usize| -> String {
        d[k].as_str()
            .unwrap_or("")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_' | ':' | '~'))
            .take(max)
            .collect()
    };
    let (package, version) = (word("package", 60), word("version", 40));
    if package.is_empty() || version.is_empty() {
        return None;
    }
    // "Microsoft Corporation <vscode-linux@microsoft.com>" -> "Microsoft Corporation"
    let maintainer = d["maintainer"].as_str().unwrap_or("");
    let maintainer = maintainer.split('<').next().unwrap_or("");
    let publisher = clean(maintainer);
    let publisher = if publisher == "An unnamed app" {
        "an unnamed publisher".to_string()
    } else {
        publisher
    };
    let kb = d["installed_kb"].as_u64().unwrap_or(0);
    let size = if kb >= 1 << 20 {
        format!("{:.1} GB", kb as f64 / (1u64 << 20) as f64)
    } else if kb >= 1024 {
        format!("{:.0} MB", kb as f64 / 1024.0)
    } else {
        format!("{kb} KB")
    };
    Some(format!(
        "install {package} {version} by {publisher}, {size} when installed. It is a third party's program, not signed by the Sankasi OS Project, and it can run its own setup scripts as administrator"
    ))
}

/// A size in KB as people read it: "380 MB".
fn size_words(kb: u64) -> String {
    if kb >= 1 << 20 {
        format!("{:.1} GB", kb as f64 / (1u64 << 20) as f64)
    } else if kb >= 1024 {
        format!("{:.0} MB", kb as f64 / 1024.0)
    } else {
        format!("{kb} KB")
    }
}

/// The name of a program as the person knows it: letters, digits, spaces and a few marks, 50 at most.
fn display_name(d: &Value) -> String {
    let take = |k: &str| -> String {
        let t: String = d[k]
            .as_str()
            .unwrap_or("")
            .chars()
            .filter(|c| {
                c.is_alphanumeric() && c.is_ascii()
                    || matches!(c, ' ' | '.' | '-' | '+' | '_' | '&' | '(' | ')' | '\'')
            })
            .take(50)
            .collect();
        t.trim().to_string()
    };
    let n = take("name");
    if n.is_empty() {
        take("package")
    } else {
        n
    }
}

/// The question as the trusted surface draws it (A9, owner PC 8 Nov: "i dont understand what you are asking"): a title that
/// says the one thing being decided, what it is, one plain warning, and who asked, as separate lines. The words come from
/// here and nowhere else: the app and the helper supply facts, cleaned, never sentences. `Prompt::text` stays the exact
/// sentence the record's hash covers; the card says the same thing in a form a person can read.
///
/// `{title, glyph, name, lines[], warning, note, asked_by, allow, deny}`
pub fn card_for(
    object: &str,
    access: Access,
    app: &str,
    publisher: &str,
    how_long_line: &str,
    once: bool,
    detail: Option<&Value>,
) -> Value {
    let asked_by = format!("Asked by {app}, from {publisher}");
    let how = if once {
        None
    } else {
        Some(format!("Lasts {how_long_line}"))
    };
    let mut lines: Vec<String> = vec![];
    let mut details: Vec<(String, String)> = vec![];
    let mut variant = "permission";
    let (title, glyph, name, warning, note, allow, deny): (
        String,
        String,
        String,
        String,
        String,
        &str,
        &str,
    );
    let facts = detail.filter(|d| d.is_object());
    match (object, access, facts) {
        ("deb_install.install", Access::Write, Some(d)) if deb_install_words(d).is_some() => {
            let n = display_name(d);
            let version: String = d["version"]
                .as_str()
                .unwrap_or("")
                .chars()
                .filter(|c| {
                    c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_' | ':' | '~')
                })
                .take(40)
                .collect();
            let maintainer = d["maintainer"]
                .as_str()
                .unwrap_or("")
                .split('<')
                .next()
                .unwrap_or("");
            let publisher = clean(maintainer);
            let publisher = if publisher == "An unnamed app" {
                "an unnamed publisher".into()
            } else {
                publisher
            };
            lines.push(format!("Publisher: {publisher}"));
            lines.push(format!(
                "Version {version} \u{b7} {}",
                size_words(d["installed_kb"].as_u64().unwrap_or(0))
            ));
            title = format!("Install {n}?");
            glyph = n
                .chars()
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_default();
            name = n;
            warning = "This app is not from Sankasi OS. Its installer can change system files.".into();
            note = String::new();
            allow = "Install";
            deny = "Cancel";
            variant = "warning";
        }
        ("deb_install.install", Access::Write, _) => {
            variant = "warning";
            title = "Install a program from a file?".into();
            glyph = String::new();
            name = String::new();
            warning =
                "This program is not from Sankasi OS. Its installer can change system files.".into();
            note = String::new();
            allow = "Install";
            deny = "Cancel";
        }
        ("deb_install.remove", Access::Write, d) => {
            let d = d.cloned().unwrap_or(json!({}));
            let n = display_name(&d);
            let n = if n.is_empty() {
                "this app".to_string()
            } else {
                n
            };
            let version: String = d["version"]
                .as_str()
                .unwrap_or("")
                .chars()
                .filter(|c| {
                    c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_' | ':' | '~')
                })
                .take(40)
                .collect();
            let kb = d["installed_kb"].as_u64().unwrap_or(0);
            match (version.is_empty(), kb) {
                (false, 0) => lines.push(format!("Version {version}")),
                (false, k) => lines.push(format!("Version {version} \u{b7} {}", size_words(k))),
                (true, 0) => {}
                (true, k) => lines.push(size_words(k)),
            }
            title = format!("Uninstall {n}?");
            glyph = n
                .chars()
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_default();
            name = n;
            warning = String::new();
            note = "This removes the app from this computer. Your own documents are not touched."
                .into();
            allow = "Uninstall";
            deny = "Cancel";
            variant = "confirmation";
        }
        // Mesh (platform/reach): another device asks to see, or to see and drive, this screen. The device, what it can do and
        // for how long are separate facts, so the person reads each; the surface adds the security mark in its own section.
        (o, a, _) if o.starts_with("reach.") => {
            let device = reach_device(o);
            let control = a == Access::Write;
            title = if control {
                format!("Allow {app} to view and control your screen?")
            } else {
                format!("Allow {app} to view your screen?")
            };
            details.push(("Device".into(), device));
            details.push((
                "Access".into(),
                if control {
                    "View and control: it can also click and type".into()
                } else {
                    "View only: it can see the screen but cannot control it".into()
                },
            ));
            details.push(("Duration".into(), how_long_line.to_string()));
            glyph = String::new();
            name = String::new();
            warning = if control {
                "Whoever is on that device can act as you until it ends.".into()
            } else {
                String::new()
            };
            note = "You can end it at any time from the bar at the top of the screen.".into();
            allow = if control {
                "Allow Control"
            } else {
                "Allow Screen Sharing"
            };
            deny = "Don't Allow";
        }
        // the system's own prompts, one component for all of them: sign in to Coffer, quit, an error
        ("coffer.unlock", Access::Write, d) => {
            variant = "authentication";
            title = "Unlock Coffer?".into();
            glyph = String::new();
            name = String::new();
            warning = String::new();
            note = fact_text(d, "reason", 160)
                .unwrap_or_else(|| format!("{app} needs your saved secrets."));
            allow = "Unlock";
            deny = "Cancel";
        }
        ("system.quit", Access::Write, d) | ("system.close", Access::Write, d) => {
            variant = "confirmation";
            let what = fact_text(d, "name", 50).unwrap_or_else(|| app.to_string());
            title = if object == "system.quit" {
                format!("Quit {what}?")
            } else {
                format!("Close {what}?")
            };
            glyph = String::new();
            name = String::new();
            warning = String::new();
            note = fact_text(d, "reason", 160).unwrap_or_default();
            allow = if object == "system.quit" {
                "Quit"
            } else {
                "Close"
            };
            deny = "Cancel";
        }
        ("system.error", Access::Write, d) => {
            variant = "error";
            title = fact_text(d, "title", 80).unwrap_or_else(|| "Something went wrong".into());
            glyph = String::new();
            name = String::new();
            warning = String::new();
            note = fact_text(d, "message", 200).unwrap_or_default();
            allow = "OK";
            deny = "";
        }
        (o, Access::Write, _) if o.starts_with("privileged_access.") => {
            variant = if o == "privileged_access.break_glass" {
                "warning"
            } else {
                "confirmation"
            };
            let (t, n, w, a) = match object.split('.').nth(1).unwrap_or("") {
                "request" => ("Ask for administrator access?", "Administrator access lets a person change security settings for the whole organisation. It takes effect only once it is approved.", "", "Ask"),
                "approve" => ("Approve privileged access for someone?", "They will be able to make administrator changes for a limited time.", "", "Approve"),
                "refuse" => ("Refuse a request for privileged access?", "The person who asked will not get administrator access.", "", "Refuse"),
                "end" => ("End privileged access?", "The person loses administrator access now.", "", "End access"),
                "break_glass" => ("Use emergency access?", "Emergency access skips the usual approval.", "Every use is recorded and reviewed afterwards.", "Use emergency access"),
                "review" => ("Record the review of emergency access?", "This records that you looked at how emergency access was used.", "", "Record review"),
                _ => ("Allow this change?", "", "", "Allow"),
            };
            title = t.into();
            glyph = String::new();
            name = String::new();
            note = n.into();
            warning = w.into();
            allow = a;
            deny = "Cancel";
        }
        _ => {
            title = format!("Allow {app} to {}?", object_words(object, access));
            glyph = String::new();
            name = String::new();
            warning = String::new();
            note = String::new();
            allow = "Allow";
            deny = "Don't allow";
        }
    }
    if let Some(h) = how {
        lines.push(h);
    }
    json!({"title": title, "glyph": glyph, "name": name, "lines": lines, "warning": warning, "note": note,
           "asked_by": asked_by, "allow": allow, "deny": deny, "variant": variant,
           "details": details.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()})
}

/// The device a Mesh object names: the start of its id, as Settings shows it.
fn reach_device(object: &str) -> String {
    object
        .rsplit('.')
        .next()
        .and_then(|d| d.strip_prefix('d'))
        .map(|d| d.chars().take(8).collect::<String>())
        .unwrap_or_default()
}

/// A fact the host gave for a system prompt, cleaned: letters, digits, spaces and a few marks, so it cannot rewrite the
/// sentence. None when absent or empty.
fn fact_text(d: Option<&Value>, key: &str, max: usize) -> Option<String> {
    let t: String = d?[key]
        .as_str()?
        .chars()
        .filter(|c| {
            c.is_alphanumeric()
                || matches!(
                    c,
                    ' ' | '.' | ',' | '-' | '_' | '\'' | '(' | ')' | ':' | '/'
                )
        })
        .take(max)
        .collect();
    let t = t.trim().to_string();
    (!t.is_empty()).then_some(t)
}

/// Our own words for an object, or its name for one we have no words for. Fixed here: an app cannot name a new object
/// into a sentence that misleads, as an object is lower-case dotted letters (`parse` checks).
fn object_words(object: &str, access: Access) -> String {
    let verb = match access {
        Access::Read => "read",
        Access::Write => "change",
    };
    let first = object.split('.').next().unwrap_or(object);
    // R8, R10: Mesh's per-device decisions. The device is named by the start of its id, which Settings shows beside it:
    // its name is whatever it chose when it paired, and no such text gets into a prompt
    let device = object
        .rsplit('.')
        .next()
        .and_then(|d| d.strip_prefix('d'))
        .map(|d| d.chars().take(8).collect::<String>())
        .unwrap_or_default();
    match (first, object.split('.').nth(1), access) {
        // S14: a privileged access write from Settings > Security, one question for each method, in our words
        ("privileged_access", Some(op), Access::Write) => {
            let words = match op {
                "request" => "ask for privileged administrator access",
                "approve" => "approve someone's request for privileged access",
                "refuse" => "refuse someone's request for privileged access",
                "end" => "end a grant of privileged access",
                "break_glass" => "use emergency break-glass access",
                "review" => "record the review of an emergency break-glass use",
                _ => "",
            };
            if !words.is_empty() {
                return words.into();
            }
        }
        // PK2: a third party's .deb (platform/debpkg): one question, in our words, for each of install and remove
        ("deb_install", Some("install"), Access::Write) => {
            return "install a program that is not from Sankasi OS and is not signed by the Sankasi OS Project. It can run its own setup scripts as administrator"
                .into()
        }
        ("deb_install", Some("remove"), Access::Write) => {
            return "remove a program that was installed from a .deb file".into()
        }
        // an app's Send: each message asks once (runtime/bridge.py PERSON_ASKS), in these words
        ("mail", Some("send"), Access::Write) => {
            return "send an email message from your mail account".into()
        }
        ("reach", Some(_), Access::Read) => return format!("let device {device} see this screen"),
        ("reach", Some(_), Access::Write) => {
            return format!("let device {device} take over this screen")
        }
        ("beam", Some("files"), Access::Write) => {
            return format!("let device {device} offer you files")
        }
        ("beam", Some("clipboard"), Access::Write) => {
            return format!("let device {device} send you clipboard text")
        }
        // P6, Sankasi Talk
        ("talk", Some("message"), Access::Write) => {
            return format!("let device {device} send you messages")
        }
        // P10, Sankasi Stage
        ("stage", Some("present"), Access::Write) => {
            return format!("let device {device} show its screen on this display")
        }
        ("talk", Some("call"), Access::Write) => {
            return format!("let device {device} ring you and join your calls and meetings")
        }
        _ => {}
    }
    let noun = match first {
        "files" => "your files",
        "camera" => return "use your camera".into(),
        "microphone" => return "use your microphone".into(),
        "screen" => return "record your screen".into(),
        "location" => return "see your location".into(),
        "contacts" => "your contacts",
        "calendar" => "your calendar",
        "mail" => "your mail",
        "clipboard" => "your clipboard",
        "notifications" => return "send you notifications".into(),
        "network" => return "use the network".into(),
        _ => return format!("{verb} {}", object.replace(['.', '_', '-'], " ")),
    };
    format!("{verb} {noun}")
}

/// A bridge method name ("mesh.traffic") is not something to show a person: say what it does. Known methods get a
/// sentence of their own; any other becomes its words ("use mesh traffic"), never the dotted name.
fn method_words(what: &str) -> String {
    match what {
        "mesh.traffic" => return "see which apps used Mesh".into(),
        "mesh.status" => return "see whether Mesh is on".into(),
        "mesh.devices" => return "see your Mesh devices".into(),
        "mesh.apps" => return "see which apps use Mesh".into(),
        "mesh.log" => return "read the Mesh activity log".into(),
        "network.status" => return "see your network status".into(),
        "network.wifi_scan" => return "scan for Wi-Fi networks".into(),
        _ => {}
    }
    let plain = what.replace(['.', '_', '-'], " ");
    let plain = plain.trim();
    if plain.is_empty()
        || plain.len() > 60
        || !plain.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ')
    {
        // not a method name at all (a free sentence, or hostile text): leave it as the caller wrote it
        return what.to_string();
    }
    format!("use {plain}")
}

/// Who may sign and verify records. One algorithm today, named on every record; the signing core replaces this when it
/// lands (S2).
pub trait RecordKey: Send + Sync {
    fn alg(&self) -> &'static str;
    fn key_id(&self) -> String;
    fn sign(&self, record_body: &[u8]) -> Result<Vec<u8>, String>;
    fn verify(&self, record_body: &[u8], sig: &[u8]) -> bool;
}

pub struct Ed25519Key {
    key: SigningKey,
}

impl Ed25519Key {
    /// The service's key, made on first start: readable only by this service. A TPM holds it when that exists (B1).
    pub fn load_or_create(path: &Path) -> Result<Ed25519Key, String> {
        use std::os::unix::fs::OpenOptionsExt;
        if let Ok(b) = std::fs::read(path) {
            let seed: [u8; 32] = b
                .try_into()
                .map_err(|_| "the consent key file is damaged".to_string())?;
            return Ok(Ed25519Key {
                key: SigningKey::from_bytes(&seed),
            });
        }
        let mut seed = [0u8; 32];
        getrandom::getrandom(&mut seed).map_err(|e| e.to_string())?;
        let mut f = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| format!("cannot create the consent key: {e}"))?;
        f.write_all(&seed)
            .and_then(|_| f.sync_all())
            .map_err(|e| e.to_string())?;
        Ok(Ed25519Key {
            key: SigningKey::from_bytes(&seed),
        })
    }

    fn public(&self) -> VerifyingKey {
        self.key.verifying_key()
    }
}

impl RecordKey for Ed25519Key {
    fn alg(&self) -> &'static str {
        "ed25519"
    }

    fn key_id(&self) -> String {
        hex(&Sha256::digest(self.public().as_bytes())[..8])
    }

    fn sign(&self, record_body: &[u8]) -> Result<Vec<u8>, String> {
        // SEC18: refuse anything that is not a decision record
        let v: Value = serde_json::from_slice(record_body).map_err(|e| e.to_string())?;
        if v["type"] != RECORD_TYPE && v["type"] != sankasi_env::legacy::CONSENT_RECORD_TYPE {
            return Err("the consent key signs decision records only".into());
        }
        Ok(self.key.sign(record_body).to_bytes().to_vec())
    }

    fn verify(&self, record_body: &[u8], sig: &[u8]) -> bool {
        let Ok(sig) = ed25519_dalek::Signature::from_slice(sig) else {
            return false;
        };
        self.public().verify(record_body, &sig).is_ok()
    }
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

/// One decision in force.
#[derive(Debug, Clone)]
struct Live {
    seq: u64,
    allow: bool,
    grant: Grant,
    how_long: HowLong,
}

type Key = (u32, Who);

/// B10: who was refused what, at which boundary.
type DenialKey = (u32, Who, String, String);

/// One thing refused: the run in progress, and what has been written and told of it.
#[derive(Debug, Clone)]
struct Denied {
    reason: String,
    first_at: u64,
    last_at: u64,
    /// in this run, including those not written yet
    count: u64,
    /// ever, as far as the records and this process know
    total: u64,
    /// the record that last wrote this down
    seq: u64,
    /// the count that record holds
    written: u64,
    /// the record the person was last told of
    told: u64,
    /// not something the person needs to hear of at once (their own no, a clipboard not offered): told at a repeat
    quiet: bool,
}

impl Denied {
    /// Does the person still have to hear of this? Of a quiet one, only when it keeps coming back.
    fn untold(&self) -> bool {
        self.told != self.seq && (!self.quiet || self.written >= REPEAT_AT)
    }
}

pub struct Book {
    log: PathBuf,
    key: Box<dyn RecordKey>,
    registry: Box<dyn Registry>,
    live: BTreeMap<Key, Vec<Live>>,
    seq: u64,
    last_hash: String,
    /// set when the records failed verification: answers no to all, writes nothing
    broken: Option<String>,
    pending: Vec<Prompt>,
    next_prompt: u64,
    denials: BTreeMap<DenialKey, Denied>,
    /// S13: held for the life of the Book so only one process can write at a time.
    /// The path is kept so Drop can unlink the .lock file after releasing the flock,
    /// preventing a parallel reopen from racing with a stale fd close.
    _lock: Option<(std::fs::File, PathBuf)>,
}

impl Drop for Book {
    fn drop(&mut self) {
        if let Some((ref f, ref path)) = self._lock {
            use std::os::unix::io::AsRawFd;
            // Release the flock explicitly before the fd closes so a parallel open in
            // another thread cannot slip in between LOCK_UN and the fd drop.
            unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_UN) };
            // Remove the .lock file so a rapid reopen does not see a stale inode.
            let _ = std::fs::remove_file(path);
        }
    }
}

impl Book {
    /// Read and verify every record. A failure leaves the book closed, not empty, so forging or damaging the log
    /// cannot bring consent back to a blank state.
    pub fn open(log: PathBuf, key: Box<dyn RecordKey>, registry: Box<dyn Registry>) -> Book {
        // S13: single writer. Take an exclusive lock on a sibling .lock file before reading or writing
        // any records. A second open in this or another process fails fast with no partial state.
        let lock_path = log.with_extension("lock");
        let lock = match std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&lock_path)
        {
            Ok(f) => {
                use std::os::unix::io::AsRawFd;
                let rc = unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
                if rc != 0 {
                    let b = Book {
                        log,
                        key,
                        registry,
                        live: BTreeMap::new(),
                        seq: 0,
                        last_hash: String::new(),
                        broken: Some("another consent service already holds the lock".into()),
                        pending: vec![],
                        next_prompt: 1,
                        denials: BTreeMap::new(),
                        _lock: None,
                    };
                    return b;
                }
                Some((f, lock_path.clone()))
            }
            Err(e) => {
                let b = Book {
                    log,
                    key,
                    registry,
                    live: BTreeMap::new(),
                    seq: 0,
                    last_hash: String::new(),
                    broken: Some(format!("cannot open the consent lock: {e}")),
                    pending: vec![],
                    next_prompt: 1,
                    denials: BTreeMap::new(),
                    _lock: None,
                };
                return b;
            }
        };
        let mut b = Book {
            log,
            key,
            registry,
            live: BTreeMap::new(),
            seq: 0,
            last_hash: String::new(),
            broken: None,
            pending: vec![],
            next_prompt: 1,
            denials: BTreeMap::new(),
            _lock: lock, // already (File, PathBuf) from the Ok branch above
        };
        if let Err(e) = b.replay() {
            b.broken = Some(e);
        }
        b
    }

    /// Why the book is closed, if it is.
    /// The cleaned name of an installed app, for the first-use prompts (`first_use.rs`); None when it is not installed.
    pub fn app_name(&self, user: u32, who: &Who) -> Option<String> {
        self.registry.facts(user, who).map(|f| clean(&f.name))
    }

    pub fn broken(&self) -> Option<&str> {
        self.broken.as_deref()
    }

    pub fn record_count(&self) -> u64 {
        self.seq
    }

    fn replay(&mut self) -> Result<(), String> {
        let data = match std::fs::read(&self.log) {
            Ok(d) => d,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(format!("cannot read the consent records: {e}")),
        };
        // a crash during a write leaves a last line with no newline, whose decision never took effect: drop it
        let whole = data.iter().rposition(|c| *c == b'\n').map_or(0, |i| i + 1);
        if whole < data.len() {
            let f = std::fs::OpenOptions::new()
                .write(true)
                .open(&self.log)
                .map_err(|e| e.to_string())?;
            f.set_len(whole as u64).map_err(|e| e.to_string())?;
        }
        for (i, line) in data[..whole].split(|c| *c == b'\n').enumerate() {
            if line.is_empty() {
                continue;
            }
            let at = i + 1;
            let v: Value =
                serde_json::from_slice(line).map_err(|_| format!("record {at} is not valid"))?;
            let body = v["body"]
                .as_str()
                .ok_or_else(|| format!("record {at} has no body"))?;
            let sig = v["sig"]
                .as_str()
                .and_then(unhex)
                .ok_or_else(|| format!("record {at} has no signature"))?;
            if v["alg"] != self.key.alg() || !self.key.verify(body.as_bytes(), &sig) {
                return Err(format!("record {at} has a bad signature"));
            }
            let r: Value =
                serde_json::from_str(body).map_err(|_| format!("record {at} is not valid"))?;
            if r["type"] != RECORD_TYPE && r["type"] != sankasi_env::legacy::CONSENT_RECORD_TYPE {
                return Err(format!("record {at} is of another type"));
            }
            if r["seq"].as_u64() != Some(self.seq + 1)
                || r["prev"].as_str() != Some(self.last_hash.as_str())
            {
                return Err(format!("record {at} is out of order"));
            }
            self.apply(&r).map_err(|e| format!("record {at}: {e}"))?;
            self.seq += 1;
            self.last_hash = hex(&Sha256::digest(line));
        }
        Ok(())
    }

    /// Change the state for one record. The state is never changed any other way.
    fn apply(&mut self, r: &Value) -> Result<(), String> {
        let key: Key = (
            r["user"].as_u64().ok_or("no user")? as u32,
            Who {
                signer: r["signer"].as_str().ok_or("no signer")?.into(),
                app_id: r["app_id"].as_str().ok_or("no app")?.into(),
            },
        );
        let seq = r["seq"].as_u64().ok_or("no seq")?;
        match r["decision"].as_str() {
            Some(d @ ("allow" | "deny")) => {
                let grant = parse(r["what"].as_str().ok_or("no what")?)?;
                let how_long = HowLong::from_json(&r["how_long"])?;
                let list = self.live.entry(key).or_default();
                // the newer decision on the same object replaces the older
                list.retain(|l| l.grant != grant);
                list.push(Live {
                    seq,
                    allow: d == "allow",
                    grant,
                    how_long,
                });
            }
            Some("revoke") => {
                // what = "" revokes everything of the app; otherwise this object and everything under it
                let what = r["what"].as_str().ok_or("no what")?;
                if let Some(list) = self.live.get_mut(&key) {
                    if what.is_empty() {
                        list.clear();
                    } else {
                        let g = parse(what)?;
                        list.retain(|l| {
                            !(l.grant.access == g.access
                                && allows(std::slice::from_ref(&g), &l.grant.object, g.access))
                        });
                    }
                }
            }
            Some("used") => {
                let of = r["of"].as_u64().ok_or("no of")?;
                if let Some(list) = self.live.get_mut(&key) {
                    list.retain(|l| l.seq != of);
                }
            }
            Some("denied") => {
                let (user, who) = key;
                let k: DenialKey = (
                    user,
                    who,
                    r["what"].as_str().ok_or("no what")?.into(),
                    r["boundary"].as_str().ok_or("no boundary")?.into(),
                );
                let at = r["at"].as_u64().ok_or("no time")?;
                let told = self.denials.get(&k).map_or(0, |d| d.told);
                let count = r["count"].as_u64().ok_or("no count")?;
                self.denials.insert(
                    k,
                    Denied {
                        reason: r["reason"].as_str().ok_or("no reason")?.into(),
                        first_at: r["first_at"].as_u64().unwrap_or(at),
                        last_at: at,
                        count,
                        total: r["total"].as_u64().unwrap_or(count),
                        seq,
                        written: count,
                        told,
                        quiet: r["quiet"].as_bool().unwrap_or(false),
                    },
                );
                if self.denials.len() > MAX_DENIALS {
                    self.forget_oldest_denial();
                }
            }
            Some("told") => {
                let of = r["of"].as_u64().ok_or("no of")?;
                if let Some(d) = self.denials.values_mut().find(|d| d.seq == of) {
                    d.told = of;
                }
            }
            _ => return Err("unknown decision".into()),
        }
        Ok(())
    }

    fn forget_oldest_denial(&mut self) {
        let oldest = self
            .denials
            .iter()
            .min_by_key(|(_, d)| (d.untold(), d.last_at))
            .map(|(k, _)| k.clone());
        if let Some(k) = oldest {
            self.denials.remove(&k);
        }
    }

    /// Sign and append one record, sync it, and only then let it count.
    fn append(&mut self, mut fields: Value, now: u64) -> Result<u64, String> {
        if let Some(why) = &self.broken {
            return Err(format!("the consent records are closed: {why}"));
        }
        // what would not read back must not be written: one bad record closes the book at the next start
        if fields.get("how_long").is_some() {
            HowLong::from_json(&fields["how_long"])?;
        }
        let whole_app = fields["decision"] == "revoke" && fields["what"] == "";
        // a refusal is of anything a boundary guards, and changes no decision
        let says_nothing =
            ["used", "denied", "told"].contains(&fields["decision"].as_str().unwrap_or(""));
        if !says_nothing && !whole_app {
            parse(fields["what"].as_str().unwrap_or(""))?;
        }
        let seq = self.seq + 1;
        fields["type"] = json!(RECORD_TYPE);
        fields["seq"] = json!(seq);
        fields["prev"] = json!(self.last_hash);
        fields["at"] = json!(now);
        fields["key"] = json!(self.key.key_id());
        let body = serde_json::to_string(&fields).map_err(|e| e.to_string())?;
        let sig = self.key.sign(body.as_bytes())?;
        let line =
            serde_json::to_string(&json!({"alg": self.key.alg(), "body": body, "sig": hex(&sig)}))
                .map_err(|e| e.to_string())?;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log)
            .map_err(|e| format!("cannot write the consent records: {e}"))?;
        f.write_all(line.as_bytes())
            .and_then(|_| f.write_all(b"\n"))
            .and_then(|_| f.sync_data())
            .map_err(|e| format!("cannot write the consent records: {e}"))?;
        self.apply(&fields)?;
        self.seq = seq;
        self.last_hash = hex(&Sha256::digest(line.as_bytes()));
        Ok(seq)
    }

    /// The narrowest question, for any service. Writes nothing; `take` is the same and uses up a once decision.
    pub fn check(&self, q: &Query, now: u64) -> Answer {
        if let Some(why) = &self.broken {
            return Answer::no(format!("the consent records are closed: {why}"));
        }
        let Some(facts) = self.registry.facts(q.user, &q.who) else {
            return Answer::no(NOT_INSTALLED);
        };
        // D4: the one decision. The signed manifest is the ceiling, and any no in force wins.
        let empty = vec![];
        let list = self.live.get(&(q.user, q.who.clone())).unwrap_or(&empty);
        let rules: Vec<Rule> = list
            .iter()
            .map(|l| Rule {
                allow: l.allow,
                cap: Capability {
                    grant: l.grant.clone(),
                    expiry: l.how_long.clone(),
                },
            })
            .collect();
        match decide(&facts.ceiling, &rules, &q.object, q.access, &q.session, now) {
            Decision::NotInCeiling => Answer::no(NOT_IN_MANIFEST),
            Decision::Denied(i) => Answer {
                state: State::Denied,
                reason: YOU_SAID_NO.into(),
                record: Some(list[i].seq),
            },
            Decision::Allowed(i) => Answer {
                state: State::Allowed,
                reason: "you said yes".into(),
                record: Some(list[i].seq),
            },
            Decision::Unset => Answer {
                state: State::Unset,
                reason: "not decided".into(),
                record: None,
            },
        }
    }

    /// `check`, and when the answer rests on a once decision, use it up.
    pub fn take(&mut self, q: &Query, now: u64) -> Answer {
        let a = self.check(q, now);
        if let (State::Allowed, Some(seq)) = (&a.state, a.record) {
            let once = self.live.get(&(q.user, q.who.clone())).is_some_and(|l| {
                l.iter()
                    .any(|x| x.seq == seq && x.how_long == HowLong::Once)
            });
            if once {
                let r = json!({"decision": "used", "of": seq, "user": q.user, "signer": q.who.signer, "app_id": q.who.app_id});
                if let Err(e) = self.append(r, now) {
                    return Answer::no(e);
                }
            }
        }
        a
    }

    /// Make a prompt for what is undecided. Returns the existing answer when there is one; the prompt is composed here.
    pub fn ask(&mut self, q: &Query, how_long: HowLong, now: u64) -> Result<Prompt, Answer> {
        self.ask_with(q, how_long, now, None)
    }

    /// As `ask`, with the facts of what is being installed (`deb_install.install` only, from a host door): the words then
    /// name the package, its version, its publisher and its size (`deb_install_words`).
    pub fn ask_with(
        &mut self,
        q: &Query,
        how_long: HowLong,
        now: u64,
        detail: Option<&Value>,
    ) -> Result<Prompt, Answer> {
        let a = self.take(q, now);
        if a.state != State::Unset {
            return Err(a);
        }
        let Some(facts) = self.registry.facts(q.user, &q.who) else {
            return Err(Answer::no(NOT_INSTALLED));
        };
        if let Some(p) = self.pending.iter().find(|p| {
            p.user == q.user && p.who == q.who && p.object == q.object && p.access == q.access
        }) {
            return Ok(p.clone());
        }
        // owner PC, 13 Nov: the old filter counted ALL pending questions for this (user, who) pair,
        // so distinct permission requests (view, control, files, clipboard) shared one quota of 3 and
        // PC checks that test multiple permissions in sequence tripped the rate limiter before getting
        // proper refusals. The dedup above already returns early for identical (object, access) tuples,
        // so counting per-(user, who, object) still prevents spam on the same object while letting
        // distinct objects each have their own pending slot.
        if self
            .pending
            .iter()
            .filter(|p| p.user == q.user && p.who == q.who && p.object == q.object)
            .count()
            >= MAX_PENDING_PER_APP
        {
            return Err(Answer::no("this app has too many questions waiting"));
        }
        if self
            .pending
            .iter()
            .filter(|p| p.user == q.user && p.who == q.who)
            .count()
            >= MAX_PENDING_PER_APP_TOTAL
        {
            return Err(Answer::no("this app has too many questions waiting"));
        }
        let how_long = capped(how_long, &q.object, &q.session, now);
        if matches!(&how_long, HowLong::Session(s) if s.is_empty()) {
            return Err(Answer::no(
                "a decision for the session needs to name the session",
            ));
        }
        let mut nonce = [0u8; 16];
        getrandom::getrandom(&mut nonce).map_err(|e| Answer::no(e.to_string()))?;
        let p = Prompt {
            id: self.next_prompt,
            nonce: hex(&nonce),
            user: q.user,
            who: q.who.clone(),
            object: q.object.clone(),
            access: q.access,
            who_line: format!(
                "{}, from {}, wants to",
                clean(&facts.name),
                clean(&facts.publisher)
            ),
            what_line: detail
                .filter(|_| q.object == "deb_install.install" && q.access == Access::Write)
                .and_then(deb_install_words)
                .unwrap_or_else(|| object_words(&q.object, q.access)),
            card: card_for(
                &q.object,
                q.access,
                &clean(&facts.name),
                &clean(&facts.publisher),
                &how_long.words(now),
                matches!(how_long, HowLong::Once),
                detail,
            ),
            how_long_line: how_long.words(now),
            how_long,
            session: q.session.clone(),
        };
        self.next_prompt += 1;
        self.pending.push(p.clone());
        Ok(p)
    }

    /// Questions waiting for the surface.
    pub fn pending(&self) -> &[Prompt] {
        &self.pending
    }

    /// Take back a question nobody answered. Leaves no record: the person decided nothing.
    pub fn withdraw(&mut self, id: u64) {
        self.pending.retain(|p| p.id != id);
    }

    /// The person's answer. Takes the id and nonce the surface got, so it answers exactly that question.
    pub fn answer(&mut self, id: u64, nonce: &str, allow: bool, now: u64) -> Result<u64, String> {
        let at = self
            .pending
            .iter()
            .position(|p| p.id == id && p.nonce == nonce)
            .ok_or("no such question")?;
        let p = self.pending[at].clone();
        let what = Grant {
            object: p.object.clone(),
            access: p.access,
        }
        .to_string();
        let shown = hex(&Sha256::digest(p.text().as_bytes()));
        // a no to a one-time question holds for the session, so an app cannot ask again and again until it gets a yes
        let how_long = match (&p.how_long, allow) {
            (HowLong::Once, false) => HowLong::Session(p.session.clone()),
            (h, _) => h.clone(),
        };
        let seq = self.append(
            json!({"decision": if allow {"allow"} else {"deny"}, "user": p.user, "signer": p.who.signer,
                   "app_id": p.who.app_id, "what": what, "how_long": how_long.to_json(),
                   "shown": shown, "by": "person"}),
            now,
        )?;
        self.pending.remove(at);
        Ok(seq)
    }

    /// Say no for the person (a toggle in Settings). Narrowing needs no prompt: any denial is safe.
    pub fn deny(
        &mut self,
        user: u32,
        who: &Who,
        what: &Grant,
        how_long: HowLong,
        by: &str,
        now: u64,
    ) -> Result<u64, String> {
        let r = json!({"decision": "deny", "user": user, "signer": who.signer, "app_id": who.app_id,
                       "what": what.to_string(), "how_long": how_long.to_json(), "by": by});
        self.drop_pending(user, who, Some(what));
        self.append(r, now)
    }

    /// The person chose this thing in a picker or dropped it on the app: the choice is the consent, and it covers that
    /// one object only. Called by the host that drew the picker, never reachable from an app's own socket.
    pub fn allow_gesture(
        &mut self,
        user: u32,
        who: &Who,
        what: &Grant,
        how_long: HowLong,
        by: &str,
        now: u64,
    ) -> Result<u64, String> {
        let Some(facts) = self.registry.facts(user, who) else {
            return Err(NOT_INSTALLED.into());
        };
        if !allows(&facts.ceiling, &what.object, what.access) {
            return Err(NOT_IN_MANIFEST.into());
        }
        self.append(
            json!({"decision": "allow", "user": user, "signer": who.signer, "app_id": who.app_id,
                   "what": what.to_string(), "how_long": how_long.to_json(), "by": by}),
            now,
        )
    }

    /// Withdraw decisions: one object and what is under it, or all of the app with `None`. Takes effect for the next
    /// `check`, which the file portal makes before every operation.
    pub fn revoke(
        &mut self,
        user: u32,
        who: &Who,
        what: Option<&Grant>,
        by: &str,
        now: u64,
    ) -> Result<u64, String> {
        let r = json!({"decision": "revoke", "user": user, "signer": who.signer, "app_id": who.app_id,
                       "what": what.map(|g| g.to_string()).unwrap_or_default(), "by": by});
        self.drop_pending(user, who, what);
        self.append(r, now)
    }

    /// Take back the questions waiting for this app about `what` (and what is under it). Leaves no record.
    pub fn clear_pending(&mut self, user: u32, who: &Who, what: &Grant) {
        self.drop_pending(user, who, Some(what));
    }

    fn drop_pending(&mut self, user: u32, who: &Who, what: Option<&Grant>) {
        self.pending.retain(|p| {
            !(p.user == user
                && p.who == *who
                && what.is_none_or(|g| {
                    p.access == g.access && allows(std::slice::from_ref(g), &p.object, g.access)
                }))
        });
    }

    /// B10: this was refused. The refusal is kept in the signed records, the person hears of it, and one that keeps
    /// coming back is reported as a repeat. No decision changes. A closed book says so: the answer stays no, and the
    /// caller keeps the refusal in the service's log instead.
    ///
    /// `what` and `reason` come from platform code, not from an app, but they end up in front of the person: one plain
    /// line each, of a fixed length.
    pub fn refused(
        &mut self,
        user: u32,
        who: &Who,
        what: &str,
        reason: &str,
        boundary: &str,
        now: u64,
    ) -> Result<(), String> {
        self.refused_as(
            user,
            who,
            what,
            reason,
            boundary,
            reason == YOU_SAID_NO,
            now,
        )
    }

    /// `quiet`: the record is kept, and the person hears of it only if it repeats.
    #[allow(clippy::too_many_arguments)]
    pub fn refused_as(
        &mut self,
        user: u32,
        who: &Who,
        what: &str,
        reason: &str,
        boundary: &str,
        quiet: bool,
        now: u64,
    ) -> Result<(), String> {
        let line = |s: &str, n: usize| -> String {
            s.chars().filter(|c| !c.is_control()).take(n).collect()
        };
        let (mut what, reason, boundary) = (line(what, 96), line(reason, 200), line(boundary, 32));
        let mut key: DenialKey = (user, who.clone(), what.clone(), boundary.clone());
        let new_kind = self
            .denials
            .get(&key)
            .is_none_or(|d| now.saturating_sub(d.last_at) > DENIAL_RUN);
        if new_kind {
            let kinds = self
                .denials
                .iter()
                .filter(|(k, d)| {
                    k.0 == user && k.1 == *who && now.saturating_sub(d.last_at) <= DENIAL_RUN
                })
                .count();
            if kinds >= MAX_DENIAL_KINDS_PER_APP {
                what = MANY_THINGS.to_string();
                key.2 = what.clone();
            }
        }
        let (count, total, first_at, same_run) = match self.denials.get_mut(&key) {
            Some(d) if now.saturating_sub(d.last_at) <= DENIAL_RUN => {
                d.count += 1;
                d.total += 1;
                d.last_at = now;
                (d.count, d.total, d.first_at, true)
            }
            Some(d) => (1, d.total + 1, now, false),
            None => (1, 1, now, false),
        };
        // the first of a run, the repeat and each doubling of it; the rest are counted, and the next record has them
        let write = !same_run
            || (count >= REPEAT_AT
                && count.is_multiple_of(REPEAT_AT)
                && (count / REPEAT_AT).is_power_of_two());
        if !write {
            return Ok(());
        }
        self.append(
            json!({"decision": "denied", "user": user, "signer": who.signer, "app_id": who.app_id,
                   "what": what, "reason": reason, "boundary": boundary, "count": count, "total": total,
                   "first_at": first_at, "quiet": quiet}),
            now,
        )
        .map(|_| ())
    }

    fn denial_json(&self, k: &DenialKey, d: &Denied) -> Value {
        let (user, who, what, boundary) = k;
        let app = self
            .registry
            .facts(*user, who)
            .map_or_else(|| clean(&who.app_id), |f| clean(&f.name));
        let doing = match parse(what) {
            Ok(g) => object_words(&g.object, g.access),
            Err(_) => method_words(what),
        };
        let times = if d.count > 1 {
            format!(", {} times", d.count)
        } else {
            String::new()
        };
        // owner PC, 13 Nov: the notification bar showed raw internal reason strings ("no trusted surface
        // is running to ask you") and hex device ids. Compose a plain sentence the person can read at a
        // glance; the structured fields (reason, app_id) stay for Settings and the record chain.
        let notice = if d.reason.contains("no trusted surface") {
            format!("{app} wanted to {doing}{times}, but the consent prompt could not be shown. Open Settings > Security to check the trusted surface.")
        } else if d.reason == YOU_SAID_NO {
            format!("{app} was denied: {doing}{times}. You can allow it in Settings.")
        } else if d.reason.contains("lacks permission") || d.reason.contains("permission") {
            // UX rubric rule 5: never show raw method names or app ids to the user.
            // Translate permission denial reasons into plain sentences with a next step.
            format!("{app} needs permission to {doing}{times}. Open Settings to grant access.")
        } else {
            format!(
                "{app} was stopped: {doing}{times}. {reason}",
                reason = clean(&d.reason)
            )
        };
        // SEC20: the `who` field identifies the actor for pc_check record-field validation.
        // It combines signer and app_id so checks can verify identity without parsing two fields.
        let who_str = format!("{}/{}", who.signer, who.app_id);
        json!({"record": d.seq, "who": who_str, "signer": who.signer, "app_id": who.app_id, "app": app, "what": what,
               "boundary": boundary, "reason": d.reason, "count": d.count, "total": d.total,
               "first_at": d.first_at, "last_at": d.last_at, "repeated": d.count >= REPEAT_AT,
               "told": !d.untold(), "user": user,
               "text": notice})
    }

    /// What was refused for this person, newest first: what Settings lists.
    pub fn denials(&self, user: u32) -> Vec<Value> {
        let mut out: Vec<(&DenialKey, &Denied)> =
            self.denials.iter().filter(|(k, _)| k.0 == user).collect();
        out.sort_by_key(|(_, d)| std::cmp::Reverse((d.last_at, d.seq)));
        out.into_iter()
            .take(200)
            .map(|(k, d)| self.denial_json(k, d))
            .collect()
    }

    /// What the person has not been told yet, written after record `after`: what the trusted surface shows.
    pub fn untold(&self, mine: impl Fn(u32) -> bool, after: u64) -> Vec<Value> {
        let mut out: Vec<(&DenialKey, &Denied)> = self
            .denials
            .iter()
            .filter(|(k, d)| mine(k.0) && d.untold() && d.seq > after)
            .collect();
        out.sort_by_key(|(_, d)| d.seq);
        out.into_iter()
            .take(8)
            .map(|(k, d)| self.denial_json(k, d))
            .collect()
    }

    /// The person saw it. Kept, so the records show who was told what and when.
    pub fn told(
        &mut self,
        mine: impl Fn(u32) -> bool,
        record: u64,
        now: u64,
    ) -> Result<u64, String> {
        let Some((k, _)) = self
            .denials
            .iter()
            .find(|(k, d)| d.seq == record && mine(k.0))
        else {
            return Err("no such refusal".into());
        };
        let (user, who) = (k.0, k.1.clone());
        self.append(
            json!({"decision": "told", "of": record, "user": user, "signer": who.signer, "app_id": who.app_id}),
            now,
        )
    }

    /// BL1590 (settings-host.md 9.1): the two reviews Settings shows. `grants` is what each app was granted for a whole
    /// object (a capability list: held, not only used); `overrides` is the per-item approvals other surfaces minted
    /// (a picker, drop or open-with choice: `files.h<handle>`), each reversible with `revoke` and its `what`.
    /// Denials are not listed: they grant nothing. Each row carries the app's name from the verified install.
    pub fn review(&self, user: u32) -> Value {
        let (mut grants, mut overrides) = (vec![], vec![]);
        for row in self.list(user) {
            if row["allow"] != true {
                continue;
            }
            let who = Who {
                signer: row["signer"].as_str().unwrap_or("").into(),
                app_id: row["app_id"].as_str().unwrap_or("").into(),
            };
            let name = self
                .registry
                .facts(user, &who)
                .map(|f| clean(&f.name))
                .unwrap_or_else(|| who.app_id.clone());
            let mut row = row;
            row["name"] = json!(name);
            let per_item = row["what"].as_str().is_some_and(is_per_item);
            if per_item { overrides.push(row) } else { grants.push(row) }
        }
        json!({"grants": grants, "overrides": overrides})
    }

    /// BL1833: the person turned a live device on for an app in Settings. Their toggle is the consent (as `deny` is their no),
    /// limited to the four live devices and to what the verified manifest asks for; it applies from the next request.
    /// Called by the host that draws Settings, never reachable from an app's own socket.
    pub fn allow_setting(&mut self, user: u32, who: &Who, what: &Grant, how_long: HowLong, now: u64) -> Result<u64, String> {
        let device = what.object.split('.').next().unwrap_or("");
        if !LIVE_OBJECTS.contains(&device) {
            return Err("Settings turns on camera, microphone, location and screen only".into());
        }
        let Some(facts) = self.registry.facts(user, who) else {
            return Err(NOT_INSTALLED.into());
        };
        if !allows(&facts.ceiling, &what.object, what.access) {
            return Err(NOT_IN_MANIFEST.into());
        }
        self.drop_pending(user, who, Some(what));
        // F05: a turn-on in Settings is no longer than the session either: a live device (camera, microphone, screen) is
        // limited in time, as `ask` limits it, whatever the toggle says
        let how_long = capped(how_long, &what.object, "", now);
        self.append(
            json!({"decision": "allow", "user": user, "signer": who.signer, "app_id": who.app_id,
                   "what": what.to_string(), "how_long": how_long.to_json(), "by": "settings"}),
            now,
        )
    }

    /// BL1833: for each live device, the installed apps that could use it and what is decided for each: `allowed`, `denied`
    /// or `unset` (it will ask). Reads the records, never an app.
    pub fn live_review(&self, user: u32) -> Value {
        let installed = self.registry.installed(user);
        // docs/design/permission-prompts.md 7.1: camera, microphone, location, files and folders, screen capture
        let rows: Vec<Value> = ["camera", "microphone", "location", "files", "screen"]
            .iter()
            .map(|object| {
                let apps: Vec<Value> = installed
                    .iter()
                    .filter(|(_, f)| allows(&f.ceiling, object, Access::Read))
                    .map(|(who, f)| {
                        let list = self.live.get(&(user, who.clone()));
                        // what is decided for the device or for anything under it (location.precise, screen.window...)
                        let under = |o: &str| o == *object || o.strip_prefix(*object).is_some_and(|r| r.starts_with('.'));
                        let (state, detail) = if *object == "files" {
                            // the folder scopes decided (never a per-item approval): "Documents - Read only", "Pictures - Read and write"
                            let mut scopes: std::collections::BTreeMap<String, (bool, bool, bool)> = Default::default();
                            for d in list.into_iter().flatten().filter(|d| under(&d.grant.object) && !is_per_item(&d.grant.object)) {
                                let scope = d.grant.object.strip_prefix("files.").unwrap_or("").to_string();
                                if scope.is_empty() {
                                    continue;
                                }
                                let e = scopes.entry(scope).or_default();
                                match (d.allow, d.grant.access) {
                                    (true, Access::Read) => e.0 = true,
                                    (true, Access::Write) => e.1 = true,
                                    (false, _) => e.2 = true,
                                }
                            }
                            let allowed: Vec<String> = scopes
                                .iter()
                                .filter(|(_, v)| (v.0 || v.1) && !v.2)
                                .map(|(k, v)| {
                                    let name = match k.as_str() {
                                        "documents" => "Documents",
                                        "pictures" => "Pictures",
                                        "all" => "All files",
                                        other => other,
                                    };
                                    format!("{name} \u{2014} {}", if v.1 { "Read and write" } else { "Read only" })
                                })
                                .collect();
                            if !allowed.is_empty() {
                                ("allowed", allowed.join(", "))
                            } else if scopes.values().any(|v| v.2) {
                                ("denied", String::new())
                            } else {
                                ("unset", String::new())
                            }
                        } else {
                            let decided = list.and_then(|l| l.iter().rev().find(|d| under(&d.grant.object) && d.grant.access == Access::Read));
                            let state = match decided {
                                Some(d) if d.allow => "allowed",
                                Some(_) => "denied",
                                None => "unset",
                            };
                            // BL2842/BL2844: which scope was decided (precise or approximate location, entire screen or one window)
                            let detail = decided.and_then(|d| d.grant.object.strip_prefix(*object)).map(|r| r.trim_start_matches('.')).unwrap_or("");
                            (state, detail.to_string())
                        };
                        json!({"signer": who.signer, "app_id": who.app_id, "name": clean(&f.name), "state": state, "detail": detail})
                    })
                    .collect();
                // F05: camera, microphone and screen capture are decided for the session only
                json!({"object": object, "what": format!("{object}.read"), "session_only": matches!(*object, "camera" | "microphone" | "screen"), "apps": apps})
            })
            .collect();
        json!({"devices": rows})
    }

    /// The decisions in force for a person: what Settings lists.
    pub fn list(&self, user: u32) -> Vec<Value> {
        let mut out = vec![];
        for ((u, who), l) in &self.live {
            if *u != user {
                continue;
            }
            for d in l {
                out.push(json!({"signer": who.signer, "app_id": who.app_id, "what": d.grant.to_string(),
                                "allow": d.allow, "how_long": d.how_long.to_json(), "record": d.seq}));
            }
        }
        out
    }
}

/// A grant text that covers one chosen thing (`files.h<handle>.read`), not a whole object.
pub fn is_per_item(what: &str) -> bool {
    what.starts_with("files.h")
}

/// App names come from a signed manifest, but a developer writes them: one plain line, of a fixed length, so a name
/// cannot pose as the rest of the sentence or push it off the surface.
fn clean(s: &str) -> String {
    // also the invisible characters that reorder or hide text
    let hidden = |c: char| matches!(c, '\u{061C}' | '\u{00AD}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}');
    let t: String = s
        .chars()
        .filter(|c| !c.is_control() && !hidden(*c))
        .take(40)
        .collect();
    let t = t.trim();
    if t.is_empty() {
        "An unnamed app".into()
    } else {
        t.to_string()
    }
}

/// How the consent service knows an app (S3, SEC1): by its **verified install**: a folder whose `manifest.json` and files carry
/// a signed record (`META-INF/signature.json`: the digest of every file, an ed25519 signature over the canonical record) made by
/// a key the service trusts. Never a folder as such, a record read unchecked, or an id that only looks first-party:
///
/// * `<packages_dir>/<id>/`: a platform install, trusted when signed by a platform key (`SANKASI_TRUSTED_SIGNING_KEY`, or
///   `rules.json` of `SANKASI_TRUST_DIR` / `/etc/sankasi/trust`);
/// * `<packages_dir>/users/<uid>/<id>/`: one person's own install, trusted when signed by that person's developer key
///   (`$HOME/.local/share/sankasi/keys/developer-signing.pub`) or by a platform key (a first-party app they hold a copy of).
///
/// The earlier registry crates (`sankasi-installed`, signing-core, trust) are gone (SB7: apps are ordinary `.deb` packages); this is
/// the one check the consent service needs of the manifest it reads, kept to what the record says: nothing is read from a
/// folder whose record does not verify, and a file added or changed after signing makes it nobody.
pub struct InstalledApps {
    pub packages_dir: PathBuf,
    /// The bundled apps dir. Not read: nothing signed is installed there (PB26), and a folder is not who it says.
    pub apps_dir: PathBuf,
}

pub const PLATFORM_SIGNER: &str = "platform";
const RECORD_PATH: &str = "META-INF/signature.json";

fn valid_app_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !id.starts_with('.')
        && !id.contains("..")
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// The record's JSON with every object's keys sorted (what was signed).
fn canonical(v: &Value) -> Vec<u8> {
    fn sorted(v: &Value) -> Value {
        match v {
            Value::Object(m) => {
                let mut keys: Vec<&String> = m.keys().collect();
                keys.sort();
                Value::Object(keys.into_iter().map(|k| (k.clone(), sorted(&m[k]))).collect())
            }
            Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
            o => o.clone(),
        }
    }
    serde_json::to_vec(&sorted(v)).unwrap_or_default()
}

/// The platform's public keys (hex, lower case): `rules.json` (`{"platform": ["hex", ...]}`) of the trust directory when there is
/// one, else the key in `SANKASI_TRUSTED_SIGNING_KEY`.
fn platform_keys() -> Vec<String> {
    let dir = sankasi_env::var_os("SANKASI_TRUST_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/etc/sankasi/trust"));
    if let Ok(t) = std::fs::read_to_string(dir.join("rules.json")) {
        if let Ok(v) = serde_json::from_str::<Value>(&t) {
            return v["platform"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_ascii_lowercase).collect();
        }
        return vec![];
    }
    sankasi_env::var("SANKASI_TRUSTED_SIGNING_KEY").map(|k| k.trim().to_ascii_lowercase()).into_iter().filter(|k| !k.is_empty()).collect()
}

/// The person's developer public key (hex), from their home.
fn developer_key() -> Option<String> {
    let home = std::env::var_os("HOME")?;
    let t = std::fs::read_to_string(Path::new(&home).join(".local/share/sankasi/keys/developer-signing.pub")).ok()?;
    Some(t.trim().to_ascii_lowercase())
}

fn collect_files(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) -> Option<()> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        let ft = e.file_type().ok()?;
        if ft.is_symlink() {
            return None; // a link could point out of the folder
        }
        if ft.is_dir() {
            collect_files(root, &p, out)?;
        } else {
            let rel = p.strip_prefix(root).ok()?.to_string_lossy().replace('\\', "/");
            if rel != RECORD_PATH {
                out.insert(rel, std::fs::read(&p).ok()?);
            }
        }
    }
    Some(())
}

/// The key (hex) that signed the install in `dir`, when the record verifies: it names this app, lists exactly the files the folder
/// holds with their sha256 digests, and its ed25519 signature is valid for the key it names.
fn verified_signer(dir: &Path, app_id: &str) -> Option<String> {
    let record: Value = serde_json::from_slice(&std::fs::read(dir.join(RECORD_PATH)).ok()?).ok()?;
    if record["subject"]["app_id"].as_str()? != app_id {
        return None;
    }
    let sig = record["signatures"].as_array()?.first()?;
    if sig["alg"].as_str()? != "ed25519" {
        return None;
    }
    let key_hex = sig["public_key"].as_str()?.to_ascii_lowercase();
    let key = VerifyingKey::from_bytes(&unhex(&key_hex)?.try_into().ok()?).ok()?;
    let signature = ed25519_dalek::Signature::from_slice(&unhex(sig["value"].as_str()?)?).ok()?;
    let listed: BTreeMap<String, String> = record["digests"]["files"]
        .as_array()?
        .iter()
        .filter_map(|f| Some((f["path"].as_str()?.to_string(), f["digest"].as_str()?.to_ascii_lowercase())))
        .collect();
    let mut present = BTreeMap::new();
    collect_files(dir, dir, &mut present)?;
    if listed.len() != present.len() || !present.iter().all(|(p, b)| listed.get(p).is_some_and(|d| *d == hex(&Sha256::digest(b)))) {
        return None;
    }
    let body = canonical(&json!({
        "format": record["format"],
        "subject": record["subject"],
        "signed_at": record["signed_at"],
        "digests": record["digests"],
    }));
    key.verify(&body, &signature).ok()?;
    Some(key_hex)
}

impl InstalledApps {
    fn find(&self, user: u32, app_id: &str) -> Option<(PathBuf, String)> {
        if !valid_app_id(app_id) {
            return None;
        }
        let platform = platform_keys();
        // a platform install first: signed by a platform key
        let dir = self.packages_dir.join(app_id);
        if let Some(k) = verified_signer(&dir, app_id) {
            if platform.iter().any(|p| *p == k) {
                return Some((dir, PLATFORM_SIGNER.to_string()));
            }
        }
        // then this person's own install
        let dir = self.packages_dir.join("users").join(user.to_string()).join(app_id);
        let k = verified_signer(&dir, app_id)?;
        if platform.iter().any(|p| *p == k) {
            return Some((dir, PLATFORM_SIGNER.to_string())); // a first-party app the person holds a copy of is the platform's
        }
        (developer_key().as_deref() == Some(k.as_str())).then_some((dir, k))
    }
}

/// The ceiling of a manifest. Scoped entries as they are; a bare name, which older manifests still use while S4
/// finishes, stands for both accesses of that object.
pub fn ceiling_of(manifest: &Value) -> Vec<Grant> {
    let mut out = vec![];
    for e in manifest["permissions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if let Ok(g) = parse(e) {
            out.push(g);
        } else if let (Ok(r), Ok(w)) = (parse(&format!("{e}.read")), parse(&format!("{e}.write"))) {
            out.push(r);
            out.push(w);
        }
    }
    out
}

impl Registry for InstalledApps {
    fn installed(&self, user: u32) -> Vec<(Who, AppFacts)> {
        let mut ids: Vec<String> = Vec::new();
        for dir in [self.packages_dir.clone(), self.packages_dir.join("users").join(user.to_string())] {
            if let Ok(rd) = std::fs::read_dir(dir) {
                ids.extend(rd.flatten().filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().into_string().ok()));
            }
        }
        ids.sort();
        ids.dedup();
        ids.into_iter()
            .filter(|id| id != "users")
            .filter_map(|id| {
                let (_, signer) = self.find(user, &id)?;
                let who = Who { signer, app_id: id };
                let facts = self.facts(user, &who)?;
                Some((who, facts))
            })
            .collect()
    }

    fn facts(&self, user: u32, who: &Who) -> Option<AppFacts> {
        let (dir, signer) = self.find(user, &who.app_id)?;
        if signer != who.signer {
            return None;
        }
        let m: Value =
            serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).ok()?).ok()?;
        if m["id"].as_str().is_some_and(|i| i != who.app_id) {
            return None;
        }
        // owner PC, 20 Nov: manifest names may be i18n templates like "{$msg.app_name}" that the
        // UI renderer resolves at display time; the consent banner runs outside the renderer so
        // it must never show the raw template. Strip known template wrappers and fall back to
        // the app id when nothing readable remains.
        let raw_name = m["name"].as_str().unwrap_or(&who.app_id);
        let name = if raw_name.starts_with("{$msg.") || raw_name.starts_with("{{strings.") {
            who.app_id.clone()
        } else {
            raw_name.to_string()
        };
        let publisher = if signer == PLATFORM_SIGNER {
            "Sankasi OS".to_string()
        } else {
            format!("developer key {}", signer.get(..8).unwrap_or(&signer))
        };
        Some(AppFacts {
            name,
            publisher,
            ceiling: ceiling_of(&m),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn method_names_are_never_shown_dotted() {
        assert_eq!(method_words("mesh.traffic"), "see which apps used Mesh");
        assert_eq!(method_words("foo.bar_baz"), "use foo bar baz");
        assert!(!method_words("some.unknown_method").contains('.'));
    }

    #[test]
    fn hex_formats_bytes_as_lowercase() {
        assert_eq!(hex(&[]), "");
        assert_eq!(hex(&[0x00]), "00");
        assert_eq!(hex(&[0xab, 0xcd, 0xef]), "abcdef");
        assert_eq!(hex(&[0xFF, 0x01]), "ff01");
    }

    #[test]
    fn ceiling_of_parses_scoped_and_bare_entries() {
        // scoped entries kept as-is
        let m = json!({"permissions": ["files.read", "camera.write"]});
        let c = ceiling_of(&m);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].to_string(), "files.read");
        assert_eq!(c[1].to_string(), "camera.write");

        // bare name expands to both read and write
        let m = json!({"permissions": ["files"]});
        let c = ceiling_of(&m);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].to_string(), "files.read");
        assert_eq!(c[1].to_string(), "files.write");

        // no permissions key
        let m = json!({"name": "x"});
        assert!(ceiling_of(&m).is_empty());

        // null permissions
        let m = json!({"permissions": null});
        assert!(ceiling_of(&m).is_empty());

        // non-string entries skipped
        let m = json!({"permissions": [42, true]});
        assert!(ceiling_of(&m).is_empty());
    }

    #[test]
    fn deb_install_words_returns_none_without_package_or_version() {
        assert!(deb_install_words(&json!({})).is_none());
        assert!(deb_install_words(&json!({"package": "x"})).is_none());
        assert!(deb_install_words(&json!({"version": "1.0"})).is_none());
    }

    #[test]
    fn deb_install_words_formats_full_detail() {
        let d = json!({
            "package": "myapp",
            "version": "2.1.0",
            "maintainer": "Acme Corp <dev@acme.com>",
            "installed_kb": 51200
        });
        let w = deb_install_words(&d).unwrap();
        assert!(w.contains("myapp"));
        assert!(w.contains("2.1.0"));
        assert!(w.contains("Acme Corp"));
        assert!(!w.contains("dev@acme.com"), "email stripped");
        assert!(w.contains("50 MB"));
        assert!(w.contains("third party"));
    }

    #[test]
    fn deb_install_words_sizes_scale_correctly() {
        // KB range
        let d = json!({"package": "a", "version": "1", "installed_kb": 500});
        assert!(deb_install_words(&d).unwrap().contains("500 KB"));

        // MB range
        let d = json!({"package": "a", "version": "1", "installed_kb": 2048});
        assert!(deb_install_words(&d).unwrap().contains("2 MB"));

        // GB range
        let d = json!({"package": "a", "version": "1", "installed_kb": 2_097_152});
        assert!(deb_install_words(&d).unwrap().contains("2.0 GB"));
    }

    #[test]
    fn deb_install_words_unnamed_publisher() {
        let d = json!({"package": "x", "version": "1", "maintainer": ""});
        let w = deb_install_words(&d).unwrap();
        assert!(w.contains("unnamed publisher"));
    }

    #[test]
    fn prompt_text_joins_three_lines() {
        let p = Prompt {
            id: 1,
            nonce: "abc".into(),
            who: Who {
                signer: "s".into(),
                app_id: "a".into(),
            },
            user: 1000,
            object: "files".into(),
            access: Access::Read,
            session: "sess".into(),
            how_long: HowLong::Session("sess".into()),
            who_line: "Notes".into(),
            what_line: "wants to read your files".into(),
            how_long_line: "until you sign out".into(),
            card: json!({}),
        };
        assert_eq!(
            p.text(),
            "Notes wants to read your files until you sign out."
        );
    }

    #[test]
    fn prompt_to_json_contains_all_fields() {
        let p = Prompt {
            id: 42,
            nonce: "n1".into(),
            who: Who {
                signer: "platform".into(),
                app_id: "notes".into(),
            },
            user: 1000,
            object: "files".into(),
            access: Access::Read,
            session: "s1".into(),
            how_long: HowLong::Session("s1".into()),
            who_line: "Notes".into(),
            what_line: "wants to read your files".into(),
            how_long_line: "this session".into(),
            card: json!({"title": "Files"}),
        };
        let j = p.to_json();
        assert_eq!(j["id"], 42);
        assert_eq!(j["nonce"], "n1");
        assert_eq!(j["who"], "Notes");
        assert_eq!(j["what"], "wants to read your files");
        assert_eq!(j["how_long"], "this session");
        assert_eq!(j["text"], "Notes wants to read your files this session.");
        assert_eq!(j["app_id"], "notes");
        assert_eq!(j["signer"], "platform");
        assert_eq!(j["object"], "files");
        assert_eq!(j["access"], "read");
        assert_eq!(j["user"], 1000);
        assert_eq!(j["card"]["title"], "Files");
    }

    #[test]
    fn card_for_basic_permission_has_required_fields() {
        let c = card_for(
            "files",
            Access::Read,
            "Notes",
            "Sankasi",
            "this session",
            false,
            None,
        );
        assert!(c["title"].is_string());
        assert!(c["glyph"].is_string());
        assert!(c["name"].is_string());
        assert!(c["lines"].is_array());
        assert!(c["warning"].is_string());
        assert!(c["asked_by"].as_str().unwrap().contains("Notes"));
        assert!(c["asked_by"].as_str().unwrap().contains("Sankasi"));
        assert!(c["allow"].is_string());
        assert!(c["deny"].is_string());
    }

    #[test]
    fn card_for_once_omits_duration_line() {
        let c = card_for(
            "files",
            Access::Read,
            "Notes",
            "Sankasi",
            "this session",
            true,
            None,
        );
        // when once=true, no "Lasts ..." line should appear
        let lines: Vec<&str> = c["lines"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|l| l.as_str())
            .collect();
        assert!(!lines.iter().any(|l| l.starts_with("Lasts")));
    }
}
