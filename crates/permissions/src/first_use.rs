//! BL2840-BL2844: the first-use flow for app permission prompts (camera, microphone, location, files, screen capture), without
//! the drawing. It sits on the consent book (`consent.rs`): the store, the signed records, the manifest ceiling, "any no wins" and
//! revocation are the book's; this module says what each prompt asks, what the person's answer grants, and what Settings revokes.
//!
//! - **One flow for every kind:** [`first_use`] answers allowed, denied or "ask" (a [`PromptModel`] for the trusted surface to
//!   draw: title, body, choices, the Remember box and its default). [`complete`] turns the person's [`Decision`] into book records.
//! - **Narrowing only:** the person can grant less than the app asked (approximate for precise, read-only for read-write, one
//!   window for the whole screen), never more.
//! - **Scopes are objects under the capability:** `location.precise` and `location.approximate`, `files.documents`,
//!   `files.pictures` and `files.all`, `screen.entire` and `screen.window`. A manifest that lists `location.read` or `files.read`
//!   covers them all, and revoking `location.read` removes every one of them (the book's "this object and what is under it").
//! - **Remember (F05):** live devices (camera, microphone, screen capture) are never granted past the session, whatever is asked:
//!   for camera and microphone "Remember for this session" lasts the session and an unchecked box is this one use; screen capture
//!   has no box and lasts the session. Location and files may be remembered until revoked in Settings; unchecked they last the
//!   session (files) or this one use (location "Only this time"). A denial is cached until revoked (coordinator ruling, BL2840),
//!   except a location "Only this time".
//! - **The book's limits apply:** a prompt is registered as a pending question in the book (`ask`), so one app cannot bury the
//!   person in questions (the per-app cap answers `Flow::Denied`); `complete` and `dismiss` clear it.
//! - **The surface is trusted:** [`complete`] records through the book's gesture and deny doors, which only the host that drew the
//!   dialog may call; an app's own socket never reaches this module.
use crate::consent::{Book, HowLong, Query, State, Who, NOT_IN_MANIFEST};
use crate::{Access, Grant};

/// The five kinds of prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Camera,
    Microphone,
    Location,
    Files,
    ScreenCapture,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Camera, Kind::Microphone, Kind::Location, Kind::Files, Kind::ScreenCapture];

    /// The capability object the kind lives under; the manifest lists `<object>.read` (and `files.write`).
    pub fn object(self) -> &'static str {
        match self {
            Kind::Camera => "camera",
            Kind::Microphone => "microphone",
            Kind::Location => "location",
            Kind::Files => "files",
            Kind::ScreenCapture => "screen",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Granularity {
    /// GPS and Wi-Fi: within 10 metres.
    Precise,
    /// City level: within 5 kilometres.
    Approximate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileScope {
    Documents,
    Pictures,
    All,
}

impl FileScope {
    fn object(self) -> &'static str {
        match self {
            FileScope::Documents => "files.documents",
            FileScope::Pictures => "files.pictures",
            FileScope::All => "files.all",
        }
    }
    fn words(self) -> &'static str {
        match self {
            FileScope::Documents => "your Documents folder",
            FileScope::Pictures => "your Pictures folder",
            FileScope::All => "all files",
        }
    }
    fn path(self) -> &'static str {
        match self {
            FileScope::Documents => "~/Documents",
            FileScope::Pictures => "~/Pictures",
            FileScope::All => "/",
        }
    }
    /// BL2843: Remember starts checked for a grant of one folder and unchecked for all files.
    pub fn remember_default(self) -> bool {
        self != FileScope::All
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileMode {
    ReadOnly,
    ReadWrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureTarget {
    EntireScreen,
    SingleWindow,
}

impl CaptureTarget {
    fn object(self) -> &'static str {
        match self {
            CaptureTarget::EntireScreen => "screen.entire",
            CaptureTarget::SingleWindow => "screen.window",
        }
    }
}

/// What the app is asking for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Camera,
    Microphone,
    Location(Granularity),
    Files { scope: FileScope, mode: FileMode },
    Screen(CaptureTarget),
}

impl Ask {
    pub fn kind(&self) -> Kind {
        match self {
            Ask::Camera => Kind::Camera,
            Ask::Microphone => Kind::Microphone,
            Ask::Location(_) => Kind::Location,
            Ask::Files { .. } => Kind::Files,
            Ask::Screen(_) => Kind::ScreenCapture,
        }
    }

    /// Every grant the request needs; all of them must be allowed.
    fn needs(&self) -> Vec<Grant> {
        let g = |object: &str, access| Grant { object: object.into(), access };
        match self {
            Ask::Camera => vec![g("camera", Access::Read)],
            Ask::Microphone => vec![g("microphone", Access::Read)],
            Ask::Location(Granularity::Precise) => vec![g("location.precise", Access::Read)],
            Ask::Location(Granularity::Approximate) => vec![g("location.approximate", Access::Read)],
            Ask::Files { scope, mode: FileMode::ReadOnly } => vec![g(scope.object(), Access::Read)],
            Ask::Files { scope, mode: FileMode::ReadWrite } => {
                vec![g(scope.object(), Access::Read), g(scope.object(), Access::Write)]
            }
            Ask::Screen(t) => vec![g(t.object(), Access::Read)],
        }
    }
}

/// One use of a permission: who asks, for what.
#[derive(Debug, Clone)]
pub struct Request {
    pub user: u32,
    pub who: Who,
    pub session: String,
    pub ask: Ask,
    /// The app's own words for why (its signed manifest's purpose field); cleaned before it reaches a prompt.
    pub purpose: Option<String>,
}

impl Request {
    fn query(&self, g: &Grant) -> Query {
        Query { user: self.user, who: self.who.clone(), object: g.object.clone(), access: g.access, session: self.session.clone() }
    }
}

/// What the app got.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Granted {
    Plain,
    Location(Granularity),
    Files(FileMode),
    Screen(CaptureTarget),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Flow {
    Allowed(Granted),
    /// The person said no earlier (cached until revoked), or the app's signed manifest does not list it. No prompt.
    Denied(String),
    /// Nothing decided yet: the trusted surface draws this.
    Ask(Box<PromptModel>),
}

/// One answer the person can pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub id: &'static str,
    pub label: String,
    pub detail: String,
}

/// The mic prompt's level meter: a 6 px track filled in `accent`, refreshed while the dialog is visible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeterSpec {
    pub height: u32,
    pub interval_ms: u64,
}

/// Everything a prompt says, with no drawing. Words come from here; the app supplies only its cleaned name and purpose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptModel {
    pub kind: Kind,
    pub app: String,
    pub title: String,
    pub body: String,
    pub choices: Vec<Choice>,
    /// The "Remember this choice" box: `Some(default)`, or `None` when the prompt has none.
    pub remember: Option<bool>,
    /// Location: the "Only this time" / "Always" pair under the radios.
    pub duration_choice: bool,
    pub meter: Option<MeterSpec>,
    /// Microphone: a "Test microphone" link into Sound Settings.
    pub test_link: bool,
    pub warning: Option<String>,
    /// Files: the folder shown under the title.
    pub path_preview: Option<String>,
    /// Screen: the top-bar dot while capture runs.
    pub indicator: bool,
    /// The book's pending question this prompt stands for (cleared by `complete` or `dismiss`).
    pub pending: u64,
    /// What the Remember box says: "Remember for this session" for the live devices (F05), else "Remember this choice".
    pub remember_words: &'static str,
}

impl Kind {
    /// The name on the wire.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Camera => "camera",
            Kind::Microphone => "microphone",
            Kind::Location => "location",
            Kind::Files => "files",
            Kind::ScreenCapture => "screen",
        }
    }
}

impl PromptModel {
    /// For the trusted surface (the compositor draws it: docs/design/permission-prompts.md).
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "kind": self.kind.name(), "app": self.app, "title": self.title, "body": self.body,
            "choices": self.choices.iter().map(|c| serde_json::json!({"id": c.id, "label": c.label, "detail": c.detail})).collect::<Vec<_>>(),
            "remember": self.remember, "remember_words": self.remember_words, "duration_choice": self.duration_choice,
            "meter": self.meter.as_ref().map(|m| serde_json::json!({"height": m.height, "interval_ms": m.interval_ms})),
            "test_link": self.test_link, "warning": self.warning, "path_preview": self.path_preview,
            "indicator": self.indicator, "pending": self.pending,
        })
    }
}

impl Request {
    /// From a host-door request: `{kind, signer, app_id, session, purpose?, granularity?, scope?, mode?, target?}`.
    pub fn from_json(user: u32, who: Who, v: &serde_json::Value) -> Result<Request, String> {
        let session = v["session"].as_str().unwrap_or("").to_string();
        if session.is_empty() {
            return Err("a request names its session".into());
        }
        let ask = match v["kind"].as_str() {
            Some("camera") => Ask::Camera,
            Some("microphone") => Ask::Microphone,
            Some("location") => Ask::Location(match v["granularity"].as_str() {
                Some("approximate") => Granularity::Approximate,
                _ => Granularity::Precise,
            }),
            Some("files") => Ask::Files {
                scope: match v["scope"].as_str() {
                    Some("documents") => FileScope::Documents,
                    Some("pictures") => FileScope::Pictures,
                    Some("all") => FileScope::All,
                    _ => return Err("scope is documents, pictures or all".into()),
                },
                mode: match v["mode"].as_str() {
                    Some("read_write") => FileMode::ReadWrite,
                    _ => FileMode::ReadOnly,
                },
            },
            Some("screen") => Ask::Screen(match v["target"].as_str() {
                Some("window") => CaptureTarget::SingleWindow,
                _ => CaptureTarget::EntireScreen,
            }),
            _ => return Err("kind is camera, microphone, location, files or screen".into()),
        };
        Ok(Request { user, who, session, ask, purpose: v["purpose"].as_str().map(String::from) })
    }
}

impl Decision {
    /// From the surface's answer: `{allow, choice, remember, always}`; the choice is the option the person picked.
    pub fn from_surface(req: &Request, v: &serde_json::Value) -> Result<Decision, String> {
        let remember = v["remember"].as_bool().unwrap_or(false);
        if v["allow"].as_bool() != Some(true) {
            return Ok(Decision { outcome: Outcome::Deny, remember: if req.ask.kind() == Kind::Location { v["always"].as_bool().unwrap_or(false) } else { remember } });
        }
        let choice = v["choice"].as_str();
        let sel = match (&req.ask, choice) {
            (Ask::Camera | Ask::Microphone, _) => Selection::Plain,
            (Ask::Location(_), Some("precise")) => Selection::Location(Granularity::Precise),
            (Ask::Location(_), Some("approximate")) => Selection::Location(Granularity::Approximate),
            (Ask::Files { .. }, Some("read_only")) => Selection::Files(FileMode::ReadOnly),
            (Ask::Files { .. }, Some("read_write")) => Selection::Files(FileMode::ReadWrite),
            (Ask::Screen(_), Some("entire")) => Selection::Screen(CaptureTarget::EntireScreen),
            (Ask::Screen(_), Some("window")) => Selection::Screen(CaptureTarget::SingleWindow),
            _ => return Err("the answer does not name an option of this prompt".into()),
        };
        let remember = if req.ask.kind() == Kind::Location { v["always"].as_bool().unwrap_or(false) } else { remember };
        Ok(Decision { outcome: Outcome::Allow(sel), remember })
    }
}

/// BL2841: how often the meter refreshes (the level shows within 100 ms of sound) and how tall its track is.
pub const METER_INTERVAL_MS: u64 = 50;
pub const METER_H: u32 = 6;
/// BL2844: how often live captures are checked against the book; a revoked grant ends its stream within this plus a frame.
pub const REAP_INTERVAL_MS: u64 = 100;

fn clean_purpose(s: &str) -> Option<String> {
    let t: String = s
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | ',' | '.' | '-' | '\'' | '/' | '&'))
        .take(80)
        .collect();
    let t = t.trim().trim_end_matches('.').trim().to_string();
    if t.is_empty() {
        None
    } else {
        Some(t)
    }
}

fn choice(id: &'static str, label: &str, detail: &str) -> Choice {
    Choice { id, label: label.into(), detail: detail.into() }
}

fn model_for(req: &Request, app: &str, pending: u64) -> PromptModel {
    let purpose = req.purpose.as_deref().and_then(clean_purpose);
    let mut m = PromptModel {
        kind: req.ask.kind(),
        app: app.into(),
        title: String::new(),
        body: String::new(),
        choices: vec![],
        remember: None,
        duration_choice: false,
        meter: None,
        test_link: false,
        warning: None,
        path_preview: None,
        indicator: false,
        pending,
        remember_words: match &req.ask {
            Ask::Camera | Ask::Microphone => "Remember for this session",
            _ => "Remember this choice",
        },
    };
    let needs = |noun: &str| match &purpose {
        Some(p) => format!("This app needs {noun} access to {p}."),
        None => format!("This app needs {noun} access."),
    };
    match &req.ask {
        Ask::Camera => {
            m.title = format!("{app} wants to use your camera");
            m.body = needs("camera");
            m.choices = vec![choice("deny", "Deny", ""), choice("allow", "Allow", "")];
            m.remember = Some(false);
        }
        Ask::Microphone => {
            m.title = format!("{app} wants to use your microphone");
            m.body = needs("microphone");
            m.choices = vec![choice("deny", "Deny", ""), choice("allow", "Allow", "")];
            m.remember = Some(false);
            m.meter = Some(MeterSpec { height: METER_H, interval_ms: METER_INTERVAL_MS });
            m.test_link = true;
        }
        Ask::Location(_) => {
            m.title = format!("{app} wants to use your location");
            m.body = needs("location");
            m.choices = vec![
                choice("precise", "Precise location", "Within 10 metres"),
                choice("approximate", "Approximate location", "Within 5 kilometres"),
                choice("deny", "Deny", ""),
            ];
            m.duration_choice = true;
        }
        Ask::Files { scope, .. } => {
            m.title = format!("{app} wants to access {}", scope.words());
            m.body = needs("file");
            m.choices = vec![
                choice("read_only", "Read only", ""),
                choice("read_write", "Read and write", ""),
                choice("deny", "Deny", ""),
            ];
            m.remember = Some(scope.remember_default());
            m.path_preview = Some(scope.path().into());
        }
        Ask::Screen(_) => {
            m.title = format!("{app} wants to record your screen");
            m.body = "This app will be able to see everything on your display, including passwords and private messages.".into();
            m.choices = vec![
                choice("entire", "Entire screen", ""),
                choice("window", "Single window", ""),
                choice("deny", "Deny", ""),
            ];
            m.warning = Some("Anything on the display can be recorded.".into());
            m.indicator = true;
        }
    }
    m
}

/// Put the prompt in the book's pending list, which holds the per-app limits; the pending id, or the refusal as a flow.
fn register(book: &mut Book, req: &Request, what: &Grant, now: u64) -> Result<u64, Flow> {
    match book.ask(&req.query(what), HowLong::Session(req.session.clone()), now) {
        Ok(p) => Ok(p.id),
        Err(a) => Err(Flow::Denied(a.reason)),
    }
}

/// The first use of a permission: allowed, denied, or the prompt to draw. A once grant is used up by the allowed answer.
pub fn first_use(book: &mut Book, req: &Request, now: u64) -> Flow {
    let Some(app) = book.app_name(req.user, &req.who) else {
        return Flow::Denied(crate::consent::NOT_INSTALLED.into());
    };
    // location: a precise grant also serves an approximate ask (as approximate); an approximate grant never serves a precise one
    if let Ask::Location(want) = &req.ask {
        let g = |o: &str| Grant { object: o.into(), access: Access::Read };
        let precise = book.take(&req.query(&g("location.precise")), now);
        let approx = book.take(&req.query(&g("location.approximate")), now);
        let deliver = match want {
            Granularity::Precise if precise.state == State::Allowed => Some(Granularity::Precise),
            Granularity::Precise if approx.state == State::Allowed => Some(Granularity::Approximate),
            Granularity::Approximate if approx.state == State::Allowed || precise.state == State::Allowed => {
                Some(Granularity::Approximate)
            }
            _ => None,
        };
        if let Some(d) = deliver {
            return Flow::Allowed(Granted::Location(d));
        }
        let said_no = [&precise, &approx].into_iter().find(|a| a.state == State::Denied && a.reason != NOT_IN_MANIFEST);
        if let Some(a) = said_no {
            return Flow::Denied(a.reason.clone());
        }
        if precise.state == State::Unset || approx.state == State::Unset {
            // the question that is still open: the precise or the approximate one
            let asked_unset = match want {
                Granularity::Precise => precise.state == State::Unset,
                Granularity::Approximate => approx.state == State::Unset,
            };
            let open = match (want, asked_unset) {
                (Granularity::Precise, true) | (Granularity::Approximate, false) => "location.precise",
                _ => "location.approximate",
            };
            return match register(book, req, &Grant { object: open.into(), access: Access::Read }, now) {
                Ok(id) => Flow::Ask(Box::new(model_for(req, &app, id))),
                Err(f) => f,
            };
        }
        return Flow::Denied(precise.reason);
    }
    let needs = req.ask.needs();
    let answers: Vec<_> = needs.iter().map(|g| book.take(&req.query(g), now)).collect();
    if let Some(a) = answers.iter().find(|a| a.state == State::Denied) {
        return Flow::Denied(a.reason.clone());
    }
    if answers.iter().all(|a| a.state == State::Allowed) {
        return Flow::Allowed(match &req.ask {
            Ask::Files { mode, .. } => Granted::Files(*mode),
            Ask::Screen(t) => Granted::Screen(*t),
            _ => Granted::Plain,
        });
    }
    // the first of the needs still open (a read that is allowed does not stop the write from being asked)
    let open = needs.iter().zip(&answers).find(|(_, a)| a.state == State::Unset).map(|(g, _)| g.clone()).unwrap_or_else(|| needs[0].clone());
    match register(book, req, &open, now) {
        Ok(id) => Flow::Ask(Box::new(model_for(req, &app, id))),
        Err(f) => f,
    }
}

/// The person closed the prompt without answering: the pending question goes, nothing is recorded.
pub fn dismiss(book: &mut Book, req: &Request) {
    clear_pending(book, req);
}

fn clear_pending(book: &mut Book, req: &Request) {
    let object = req.ask.kind().object();
    for access in [Access::Read, Access::Write] {
        book.clear_pending(req.user, &req.who, &Grant { object: object.into(), access });
    }
}

/// What the person picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Deny,
    Allow(Selection),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    /// Camera and microphone: just yes.
    Plain,
    Location(Granularity),
    Files(FileMode),
    Screen(CaptureTarget),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub outcome: Outcome,
    /// The Remember box. For location, `true` is "Always" and `false` is "Only this time". Screen capture ignores it.
    pub remember: bool,
}

/// The person's answer to a prompt, recorded in the book (the pending question goes). Returns the number of records written. A choice wider than what the
/// app asked is refused: the person narrows, never widens.
pub fn complete(book: &mut Book, req: &Request, decision: &Decision, now: u64) -> Result<usize, String> {
    let by = "first-use-dialog";
    let session = HowLong::Session(req.session.clone());
    if req.session.is_empty() {
        return Err("a decision needs to name the session".into());
    }
    let g = |o: &str, a| Grant { object: o.into(), access: a };
    match &decision.outcome {
        Outcome::Deny => {
            // a denial is cached until revoked; a location "Only this time" no is the one exception
            let how = if req.ask.kind() == Kind::Location && !decision.remember { session } else { HowLong::UntilRevoked };
            let targets: Vec<Grant> = match &req.ask {
                Ask::Location(_) => vec![g("location", Access::Read)],
                Ask::Files { scope, .. } => vec![g(scope.object(), Access::Read), g(scope.object(), Access::Write)],
                other => other.needs(),
            };
            for t in &targets {
                book.deny(req.user, &req.who, t, how.clone(), by, now)?;
            }
            clear_pending(book, req);
            Ok(targets.len())
        }
        Outcome::Allow(sel) => {
            let (grants, how): (Vec<Grant>, HowLong) = match (&req.ask, sel) {
                // F05: a live device never outlasts the session: "Remember for this session", else this one use
                (Ask::Camera, Selection::Plain) | (Ask::Microphone, Selection::Plain) => {
                    (req.ask.needs(), if decision.remember { session } else { HowLong::Once })
                }
                (Ask::Location(asked), Selection::Location(chosen)) => {
                    if *asked == Granularity::Approximate && *chosen == Granularity::Precise {
                        return Err("the app asked for approximate location: precise is wider".into());
                    }
                    let o = match chosen {
                        Granularity::Precise => "location.precise",
                        Granularity::Approximate => "location.approximate",
                    };
                    (vec![g(o, Access::Read)], if decision.remember { HowLong::UntilRevoked } else { HowLong::Once })
                }
                (Ask::Files { scope, mode: asked }, Selection::Files(chosen)) => {
                    if *asked == FileMode::ReadOnly && *chosen == FileMode::ReadWrite {
                        return Err("the app asked to read: read and write is wider".into());
                    }
                    let mut v = vec![g(scope.object(), Access::Read)];
                    if *chosen == FileMode::ReadWrite {
                        v.push(g(scope.object(), Access::Write));
                    }
                    (v, if decision.remember { HowLong::UntilRevoked } else { session })
                }
                (Ask::Screen(asked), Selection::Screen(chosen)) => {
                    if *asked == CaptureTarget::SingleWindow && *chosen == CaptureTarget::EntireScreen {
                        return Err("the app asked for one window: the entire screen is wider".into());
                    }
                    (vec![g(chosen.object(), Access::Read)], session)
                }
                _ => return Err("that choice does not belong to this prompt".into()),
            };
            for gr in &grants {
                book.allow_gesture(req.user, &req.who, gr, how.clone(), by, now)?;
            }
            clear_pending(book, req);
            Ok(grants.len())
        }
    }
}

/// Settings > Privacy: take back everything decided for one kind, so the next use asks again. Returns the records written.
pub fn revoke(book: &mut Book, user: u32, who: &Who, kind: Kind, now: u64) -> Result<usize, String> {
    let accesses: &[Access] = if kind == Kind::Files { &[Access::Read, Access::Write] } else { &[Access::Read] };
    for a in accesses {
        book.revoke(user, who, Some(&Grant { object: kind.object().into(), access: *a }), "settings", now)?;
    }
    Ok(accesses.len())
}

pub use crate::mic_input::{meter_fill_px, meter_level, MicMeter};

// --- live screen captures (BL2844) --------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Stream {
    id: u64,
    user: u32,
    who: Who,
    session: String,
    target: CaptureTarget,
}

/// The captures running now. The top bar shows its dot while any is; a revoked or expired grant ends its stream on the next
/// `reap` (every [`REAP_INTERVAL_MS`]).
#[derive(Debug, Default)]
pub struct CaptureRegistry {
    streams: Vec<Stream>,
    next: u64,
}

impl CaptureRegistry {
    /// Start a capture if the book allows it; the stream id the portal keeps.
    pub fn start(&mut self, book: &mut Book, req: &Request, now: u64) -> Result<u64, String> {
        let Ask::Screen(target) = &req.ask else {
            return Err("not a screen capture request".into());
        };
        match first_use(book, req, now) {
            Flow::Allowed(Granted::Screen(_)) => {}
            Flow::Allowed(_) => return Err("not a screen capture grant".into()),
            Flow::Denied(why) => return Err(why),
            Flow::Ask(_) => return Err("screen capture is not decided yet".into()),
        }
        self.next += 1;
        self.streams.push(Stream { id: self.next, user: req.user, who: req.who.clone(), session: req.session.clone(), target: *target });
        Ok(self.next)
    }

    /// The 8 px `warning` dot in the top bar.
    pub fn indicator_active(&self) -> bool {
        !self.streams.is_empty()
    }

    pub fn active(&self) -> usize {
        self.streams.len()
    }

    /// End every stream whose grant is no longer in force; the ids the portal must stop.
    pub fn reap(&mut self, book: &Book, now: u64) -> Vec<u64> {
        let mut ended = vec![];
        self.streams.retain(|s| {
            let q = Query {
                user: s.user,
                who: s.who.clone(),
                object: s.target.object().into(),
                access: Access::Read,
                session: s.session.clone(),
            };
            let keep = book.check(&q, now).state == State::Allowed;
            if !keep {
                ended.push(s.id);
            }
            keep
        });
        ended
    }

    /// Settings (or the indicator's menu) revokes screen capture for an app: the grant goes and its streams end at once.
    pub fn revoke_app(&mut self, book: &mut Book, user: u32, who: &Who, now: u64) -> Result<Vec<u64>, String> {
        revoke(book, user, who, Kind::ScreenCapture, now)?;
        Ok(self.reap(book, now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consent::{AppFacts, Ed25519Key, Registry};
    use crate::parse;

    struct Apps;
    impl Registry for Apps {
        fn facts(&self, _u: u32, who: &Who) -> Option<AppFacts> {
            let list: &[&str] = match who.app_id.as_str() {
                "cam" => &["camera.read", "microphone.read", "location.read", "files.read", "files.write", "screen.read"],
                "reader" => &["files.read", "location.approximate.read"],
                _ => return None,
            };
            Some(AppFacts { name: "Snap\u{202E}Cam".into(), publisher: "Acme".into(), ceiling: list.iter().map(|p| parse(p).unwrap()).collect() })
        }
        fn installed(&self, user: u32) -> Vec<(Who, AppFacts)> {
            let w = Who { signer: "dev".into(), app_id: "cam".into() };
            self.facts(user, &w).map(|f| vec![(w, f)]).unwrap_or_default()
        }
    }

    fn book(d: &std::path::Path) -> Book {
        Book::open(d.join("log"), Box::new(Ed25519Key::load_or_create(&d.join("k")).unwrap()), Box::new(Apps))
    }

    fn req(app: &str, ask: Ask) -> Request {
        Request { user: 1000, who: Who { signer: "dev".into(), app_id: app.into() }, session: "s1".into(), ask, purpose: Some("take your photo.".into()) }
    }

    fn yes(sel: Selection, remember: bool) -> Decision {
        Decision { outcome: Outcome::Allow(sel), remember }
    }

    fn prompt(f: Flow) -> PromptModel {
        match f {
            Flow::Ask(m) => *m,
            other => panic!("expected a prompt, got {other:?}"),
        }
    }

    #[test]
    fn bl2840_camera_prompt_words_purpose_and_f05_session_only_remember() {
        let d = tempfile::tempdir().unwrap();
        let mut b = book(d.path());
        let r = req("cam", Ask::Camera);
        let m = prompt(first_use(&mut b, &r, 10));
        assert_eq!(m.title, "SnapCam wants to use your camera", "the name is cleaned of bidi controls");
        assert_eq!(m.body, "This app needs camera access to take your photo.");
        assert_eq!(m.remember, Some(false), "Remember starts unchecked");
        assert_eq!(m.remember_words, "Remember for this session", "F05: a live device is remembered for the session only");
        let ids: Vec<_> = m.choices.iter().map(|c| c.id).collect();
        assert_eq!(ids, ["deny", "allow"]);
        // Remember unchecked: this one use. Used up by the first check; the next use asks again
        complete(&mut b, &r, &yes(Selection::Plain, false), 11).unwrap();
        assert_eq!(first_use(&mut b, &r, 12), Flow::Allowed(Granted::Plain));
        assert!(matches!(first_use(&mut b, &r, 13), Flow::Ask(_)), "one use");
        // Remember checked: the whole session, no prompt on a relaunch inside it
        complete(&mut b, &r, &yes(Selection::Plain, true), 14).unwrap();
        assert_eq!(first_use(&mut b, &r, 15), Flow::Allowed(Granted::Plain));
        assert_eq!(first_use(&mut b, &r, 16), Flow::Allowed(Granted::Plain), "relaunch in the session: no prompt");
        // never past the session, however it was answered
        let mut next = r.clone();
        next.session = "s2".into();
        assert!(matches!(first_use(&mut b, &next, 17), Flow::Ask(_)), "F05: a new session asks again");
        // Settings revokes inside the session: the prompt returns
        revoke(&mut b, 1000, &r.who, Kind::Camera, 18).unwrap();
        assert!(matches!(first_use(&mut b, &r, 19), Flow::Ask(_)), "revoked: asks again");
    }

    #[test]
    fn bl2840_a_denial_is_cached_until_revoked() {
        let d = tempfile::tempdir().unwrap();
        let mut b = book(d.path());
        let r = req("cam", Ask::Camera);
        complete(&mut b, &r, &Decision { outcome: Outcome::Deny, remember: false }, 10).unwrap();
        let mut later = r.clone();
        later.session = "s9".into();
        assert!(matches!(first_use(&mut b, &later, 11), Flow::Denied(_)), "no prompt after a no, even in a new session");
        revoke(&mut b, 1000, &r.who, Kind::Camera, 12).unwrap();
        assert!(matches!(first_use(&mut b, &later, 13), Flow::Ask(_)));
    }

    #[test]
    fn a_manifest_without_the_capability_is_refused_with_no_prompt_and_an_unknown_app_too() {
        let d = tempfile::tempdir().unwrap();
        let mut b = book(d.path());
        assert!(matches!(first_use(&mut b, &req("reader", Ask::Camera), 1), Flow::Denied(_)));
        assert!(matches!(first_use(&mut b, &req("nobody", Ask::Camera), 1), Flow::Denied(_)));
    }

    #[test]
    fn bl2841_microphone_prompt_has_a_6px_meter_and_a_test_link_and_the_meter_follows_the_level() {
        let d = tempfile::tempdir().unwrap();
        let mut b = book(d.path());
        let m = prompt(first_use(&mut b, &req("cam", Ask::Microphone), 1));
        assert_eq!(m.title, "SnapCam wants to use your microphone");
        assert_eq!(m.meter, Some(MeterSpec { height: 6, interval_ms: METER_INTERVAL_MS }));
        assert!(METER_INTERVAL_MS <= 100, "the meter answers within 100 ms");
        assert!(m.test_link);
        // silence is empty, a loud tone nearly full, a quiet one in between; the fill is proportional on a 200 px track
        let tone = |amp: f64| -> Vec<i16> { (0..480).map(|i| ((i as f64 * 0.3).sin() * amp) as i16).collect() };
        assert_eq!(meter_level(&[0; 480]), 0.0);
        let (quiet, loud) = (meter_level(&tone(300.0)), meter_level(&tone(30000.0)));
        assert!(quiet > 0.2 && quiet < 0.6 && loud > 0.9 && loud <= 1.0, "{quiet} {loud}");
        assert_eq!(meter_fill_px(0.0, 200), 0);
        assert_eq!(meter_fill_px(0.5, 200), 100);
        assert_eq!(meter_fill_px(1.5, 200), 200);
        // active only while the dialog is visible
        let mut meter = MicMeter::default();
        assert!(!meter.listening() && meter.feed(&tone(30000.0)).is_none(), "hidden: no samples taken");
        meter.show();
        assert!(meter.listening() && meter.feed(&tone(30000.0)).unwrap() > 0.9);
        meter.hide();
        assert!(!meter.listening() && meter.feed(&tone(30000.0)).is_none());
        // granting lets the app use it
        let r = req("cam", Ask::Microphone);
        complete(&mut b, &r, &yes(Selection::Plain, true), 2).unwrap();
        assert_eq!(first_use(&mut b, &r, 3), Flow::Allowed(Granted::Plain));
        let mut next = r.clone();
        next.session = "s2".into();
        assert!(matches!(first_use(&mut b, &next, 4), Flow::Ask(_)), "F05: the microphone never outlives the session either");
    }

    #[test]
    fn bl2842_location_choices_granularity_only_this_time_and_narrowing() {
        let d = tempfile::tempdir().unwrap();
        let mut b = book(d.path());
        let r = req("cam", Ask::Location(Granularity::Precise));
        let m = prompt(first_use(&mut b, &r, 1));
        let labels: Vec<_> = m.choices.iter().map(|c| (c.label.as_str(), c.detail.as_str())).collect();
        assert_eq!(labels, [("Precise location", "Within 10 metres"), ("Approximate location", "Within 5 kilometres"), ("Deny", "")]);
        assert!(m.duration_choice && m.remember.is_none());
        // approximate, always: the app that asked for precise gets approximate only
        complete(&mut b, &r, &yes(Selection::Location(Granularity::Approximate), true), 2).unwrap();
        assert_eq!(first_use(&mut b, &r, 3), Flow::Allowed(Granted::Location(Granularity::Approximate)));
        // changing to precise (Settings revokes, the next ask is answered precise): precise now
        revoke(&mut b, 1000, &r.who, Kind::Location, 4).unwrap();
        assert!(matches!(first_use(&mut b, &r, 5), Flow::Ask(_)));
        complete(&mut b, &r, &yes(Selection::Location(Granularity::Precise), true), 6).unwrap();
        assert_eq!(first_use(&mut b, &r, 7), Flow::Allowed(Granted::Location(Granularity::Precise)));
        // an approximate ask is served approximate even when precise is granted
        let low = req("cam", Ask::Location(Granularity::Approximate));
        assert_eq!(first_use(&mut b, &low, 8), Flow::Allowed(Granted::Location(Granularity::Approximate)));
        // widening is refused
        assert!(complete(&mut b, &low, &yes(Selection::Location(Granularity::Precise), true), 9).is_err());
    }

    #[test]
    fn bl2842_only_this_time_is_used_up_and_a_no_for_this_time_holds_for_the_session() {
        let d = tempfile::tempdir().unwrap();
        let mut b = book(d.path());
        let r = req("cam", Ask::Location(Granularity::Precise));
        complete(&mut b, &r, &yes(Selection::Location(Granularity::Precise), false), 1).unwrap();
        assert_eq!(first_use(&mut b, &r, 2), Flow::Allowed(Granted::Location(Granularity::Precise)));
        assert!(matches!(first_use(&mut b, &r, 3), Flow::Ask(_)), "once: the next use asks again");
        complete(&mut b, &r, &Decision { outcome: Outcome::Deny, remember: false }, 4).unwrap();
        assert!(matches!(first_use(&mut b, &r, 5), Flow::Denied(_)), "a no for this time holds in this session");
        let mut next = r.clone();
        next.session = "s2".into();
        assert!(matches!(first_use(&mut b, &next, 6), Flow::Ask(_)), "and is asked again in the next one");
    }

    #[test]
    fn location_in_a_manifest_that_lists_only_approximate_never_offers_precise() {
        let d = tempfile::tempdir().unwrap();
        let mut b = book(d.path());
        let r = req("reader", Ask::Location(Granularity::Precise));
        assert!(matches!(first_use(&mut b, &r, 1), Flow::Ask(_)), "approximate can still be granted");
        assert!(complete(&mut b, &r, &yes(Selection::Location(Granularity::Precise), true), 2).is_err(), "precise is outside the manifest");
        complete(&mut b, &r, &yes(Selection::Location(Granularity::Approximate), true), 3).unwrap();
        assert_eq!(first_use(&mut b, &r, 4), Flow::Allowed(Granted::Location(Granularity::Approximate)));
    }

    #[test]
    fn bl2843_files_scope_words_remember_defaults_and_read_only_cannot_write() {
        let d = tempfile::tempdir().unwrap();
        let mut b = book(d.path());
        let docs = req("cam", Ask::Files { scope: FileScope::Documents, mode: FileMode::ReadWrite });
        let m = prompt(first_use(&mut b, &docs, 1));
        assert_eq!(m.title, "SnapCam wants to access your Documents folder");
        assert_eq!(m.path_preview.as_deref(), Some("~/Documents"));
        assert_eq!(m.remember, Some(true), "a folder: Remember starts checked");
        let all = req("cam", Ask::Files { scope: FileScope::All, mode: FileMode::ReadOnly });
        let m = prompt(first_use(&mut b, &all, 1));
        assert_eq!(m.title, "SnapCam wants to access all files");
        assert_eq!(m.remember, Some(false), "all files: Remember starts unchecked");
        let ids: Vec<_> = m.choices.iter().map(|c| c.id).collect();
        assert_eq!(ids, ["read_only", "read_write", "deny"]);
        // read-only Documents: the read is allowed, the write is not (and the app asking to write is asked again)
        complete(&mut b, &docs, &yes(Selection::Files(FileMode::ReadOnly), true), 2).unwrap();
        let read = req("cam", Ask::Files { scope: FileScope::Documents, mode: FileMode::ReadOnly });
        assert_eq!(first_use(&mut b, &read, 3), Flow::Allowed(Granted::Files(FileMode::ReadOnly)));
        assert!(matches!(first_use(&mut b, &docs, 4), Flow::Ask(_)), "write is not granted");
        // read and write Pictures: both succeed, and Documents' grant does not leak into Pictures
        let pics = req("cam", Ask::Files { scope: FileScope::Pictures, mode: FileMode::ReadWrite });
        assert!(matches!(first_use(&mut b, &pics, 5), Flow::Ask(_)));
        complete(&mut b, &pics, &yes(Selection::Files(FileMode::ReadWrite), true), 6).unwrap();
        assert_eq!(first_use(&mut b, &pics, 7), Flow::Allowed(Granted::Files(FileMode::ReadWrite)));
        // an app that asked only to read cannot be given write
        assert!(complete(&mut b, &read, &yes(Selection::Files(FileMode::ReadWrite), true), 8).is_err());
        // revoking Files in Settings takes both accesses back
        revoke(&mut b, 1000, &docs.who, Kind::Files, 9).unwrap();
        assert!(matches!(first_use(&mut b, &pics, 10), Flow::Ask(_)));
    }

    #[test]
    fn bl2844_screen_prompt_choices_then_capture_indicator_and_revocation_ends_the_stream() {
        let d = tempfile::tempdir().unwrap();
        let mut b = book(d.path());
        let r = req("cam", Ask::Screen(CaptureTarget::EntireScreen));
        let m = prompt(first_use(&mut b, &r, 1));
        assert_eq!(m.title, "SnapCam wants to record your screen");
        assert!(m.body.contains("including passwords and private messages"));
        assert!(m.indicator && m.remember.is_none(), "no Remember box on a screen capture");
        let ids: Vec<_> = m.choices.iter().map(|c| c.id).collect();
        assert_eq!(ids, ["entire", "window", "deny"]);
        let mut reg = CaptureRegistry::default();
        assert!(reg.start(&mut b, &r, 2).is_err(), "not decided: no stream");
        assert!(!reg.indicator_active());
        complete(&mut b, &r, &yes(Selection::Screen(CaptureTarget::EntireScreen), true), 3).unwrap();
        let id = reg.start(&mut b, &r, 4).unwrap();
        assert!(reg.indicator_active(), "the top-bar dot shows while capture runs");
        assert!(reg.reap(&b, 5).is_empty(), "a live grant keeps its stream");
        // revoke mid-capture: the stream ends on the very next reap (interval 100 ms) and the dot goes
        assert!(REAP_INTERVAL_MS <= 100);
        let ended = reg.revoke_app(&mut b, 1000, &r.who, 6).unwrap();
        assert_eq!(ended, vec![id]);
        assert!(!reg.indicator_active());
        assert!(reg.start(&mut b, &r, 7).is_err(), "and the app cannot start again without asking");
    }

    #[test]
    fn bl2844_screen_grants_never_outlive_the_session_even_when_remember_is_set_and_one_window_is_narrower() {
        let d = tempfile::tempdir().unwrap();
        let mut b = book(d.path());
        let r = req("cam", Ask::Screen(CaptureTarget::EntireScreen));
        complete(&mut b, &r, &yes(Selection::Screen(CaptureTarget::SingleWindow), true), 1).unwrap();
        let win = req("cam", Ask::Screen(CaptureTarget::SingleWindow));
        assert_eq!(first_use(&mut b, &win, 2), Flow::Allowed(Granted::Screen(CaptureTarget::SingleWindow)));
        assert!(matches!(first_use(&mut b, &r, 3), Flow::Ask(_)), "one window does not grant the entire screen");
        let mut next = win.clone();
        next.session = "s2".into();
        assert!(matches!(first_use(&mut b, &next, 4), Flow::Ask(_)), "a new session asks again");
        assert!(complete(&mut b, &win, &yes(Selection::Screen(CaptureTarget::EntireScreen), false), 5).is_err(), "never wider than asked");
    }

    #[test]
    fn a_choice_from_another_prompt_and_an_empty_session_are_refused_and_nothing_is_recorded() {
        let d = tempfile::tempdir().unwrap();
        let mut b = book(d.path());
        let r = req("cam", Ask::Camera);
        assert!(complete(&mut b, &r, &yes(Selection::Files(FileMode::ReadOnly), true), 1).is_err());
        let mut none = r.clone();
        none.session.clear();
        assert!(complete(&mut b, &none, &yes(Selection::Plain, true), 2).is_err());
        assert!(matches!(first_use(&mut b, &r, 3), Flow::Ask(_)));
    }

    #[test]
    fn the_books_pending_prompt_limit_applies_to_the_first_use_flow() {
        let d = tempfile::tempdir().unwrap();
        let mut b = book(d.path());
        // eight different questions may wait for one app (the book's cap), each a pending prompt of the book
        let eight = [
            Ask::Camera,
            Ask::Microphone,
            Ask::Location(Granularity::Precise),
            Ask::Location(Granularity::Approximate),
            Ask::Files { scope: FileScope::Documents, mode: FileMode::ReadOnly },
            Ask::Files { scope: FileScope::Pictures, mode: FileMode::ReadOnly },
            Ask::Files { scope: FileScope::All, mode: FileMode::ReadOnly },
            Ask::Screen(CaptureTarget::EntireScreen),
        ];
        for ask in &eight {
            assert!(matches!(first_use(&mut b, &req("cam", ask.clone()), 1), Flow::Ask(_)), "{ask:?}");
        }
        assert_eq!(b.pending().len(), eight.len(), "each prompt is a pending question in the book");
        // the same question again is the same prompt, not another one
        assert!(matches!(first_use(&mut b, &req("cam", Ask::Camera), 2), Flow::Ask(_)));
        assert_eq!(b.pending().len(), eight.len());
        // a ninth different one is refused with no prompt
        match first_use(&mut b, &req("cam", Ask::Screen(CaptureTarget::SingleWindow)), 3) {
            Flow::Denied(why) => assert!(why.contains("too many questions"), "{why}"),
            other => panic!("expected the limit, got {other:?}"),
        }
        // answering or closing one frees its place
        dismiss(&mut b, &req("cam", Ask::Camera));
        assert_eq!(b.pending().len(), eight.len() - 1);
        assert!(matches!(first_use(&mut b, &req("cam", Ask::Screen(CaptureTarget::SingleWindow)), 4), Flow::Ask(_)));
        complete(&mut b, &req("cam", Ask::Microphone), &yes(Selection::Plain, true), 5).unwrap();
        assert_eq!(b.pending().len(), eight.len() - 1, "the answered one left, the single-window one came in");
    }

    #[test]
    fn settings_privacy_lists_show_the_scope_decided_and_revoke_by_kind_puts_it_back_to_unset() {
        let d = tempfile::tempdir().unwrap();
        let mut b = book(d.path());
        let state_of = |b: &Book, device: &str| -> (String, String) {
            let r = b.live_review(1000);
            let dev = r["devices"].as_array().unwrap().iter().find(|x| x["object"] == device).unwrap().clone();
            let app = &dev["apps"][0];
            (app["state"].as_str().unwrap().into(), app["detail"].as_str().unwrap().into())
        };
        assert_eq!(state_of(&b, "location"), ("unset".into(), "".into()));
        let r = req("cam", Ask::Location(Granularity::Precise));
        complete(&mut b, &r, &yes(Selection::Location(Granularity::Approximate), true), 1).unwrap();
        assert_eq!(state_of(&b, "location"), ("allowed".into(), "approximate".into()), "the list shows which precision");
        let s = req("cam", Ask::Screen(CaptureTarget::EntireScreen));
        complete(&mut b, &s, &yes(Selection::Screen(CaptureTarget::SingleWindow), true), 2).unwrap();
        assert_eq!(state_of(&b, "screen"), ("allowed".into(), "window".into()));
        complete(&mut b, &req("cam", Ask::Camera), &Decision { outcome: Outcome::Deny, remember: false }, 3).unwrap();
        assert_eq!(state_of(&b, "camera").0, "denied");
        for kind in [Kind::Location, Kind::ScreenCapture, Kind::Camera] {
            revoke(&mut b, 1000, &r.who, kind, 4).unwrap();
        }
        assert_eq!(state_of(&b, "location").0, "unset");
        assert_eq!(state_of(&b, "screen").0, "unset");
        assert_eq!(state_of(&b, "camera").0, "unset", "a cached denial is taken back too");
    }

    #[test]
    fn settings_privacy_lists_files_with_their_scopes_and_flag_the_session_only_devices() {
        let d = tempfile::tempdir().unwrap();
        let mut b = book(d.path());
        let r = req("cam", Ask::Files { scope: FileScope::Documents, mode: FileMode::ReadWrite });
        complete(&mut b, &r, &yes(Selection::Files(FileMode::ReadWrite), true), 1).unwrap();
        let docs_only = req("cam", Ask::Files { scope: FileScope::Pictures, mode: FileMode::ReadOnly });
        complete(&mut b, &docs_only, &yes(Selection::Files(FileMode::ReadOnly), true), 2).unwrap();
        let review = b.live_review(1000);
        let names: Vec<&str> = review["devices"].as_array().unwrap().iter().map(|d| d["object"].as_str().unwrap()).collect();
        assert_eq!(names, ["camera", "microphone", "location", "files", "screen"], "the spec's order (7.1)");
        let dev = |o: &str| review["devices"].as_array().unwrap().iter().find(|d| d["object"] == o).unwrap().clone();
        assert_eq!(dev("camera")["session_only"], true);
        assert_eq!(dev("screen")["session_only"], true);
        assert_eq!(dev("location")["session_only"], false);
        assert_eq!(dev("files")["session_only"], false);
        let row = &dev("files")["apps"][0];
        assert_eq!(row["state"], "allowed");
        assert_eq!(row["detail"], "Documents \u{2014} Read and write, Pictures \u{2014} Read only");
    }

    #[test]
    fn a_settings_turn_on_of_a_live_device_is_limited_in_time_and_location_scopes_are_allowed() {
        let d = tempfile::tempdir().unwrap();
        let mut b = book(d.path());
        let who = Who { signer: "dev".into(), app_id: "cam".into() };
        let g = |o: &str| Grant { object: o.into(), access: Access::Read };
        b.allow_setting(1000, &who, &g("camera"), HowLong::UntilRevoked, 1000).unwrap();
        let q = |session: &str| Query { user: 1000, who: who.clone(), object: "camera".into(), access: Access::Read, session: session.into() };
        assert_eq!(b.check(&q("s1"), 1001).state, State::Allowed);
        assert_eq!(b.check(&q("s1"), 1000 + 4 * 3600 + 5).state, State::Unset, "F05: a live device does not stay on past a time limit, whatever the toggle says");
        // location may be set to one precision from Settings, and stays
        b.allow_setting(1000, &who, &g("location.approximate"), HowLong::UntilRevoked, 1000).unwrap();
        let lq = Query { user: 1000, who: who.clone(), object: "location.approximate".into(), access: Access::Read, session: "s1".into() };
        assert_eq!(b.check(&lq, 1000 + 40 * 3600).state, State::Allowed, "location persists until revoked");
        assert!(b.allow_setting(1000, &who, &g("files.documents"), HowLong::UntilRevoked, 1).is_err(), "files are not turned on from Settings");
    }
}
