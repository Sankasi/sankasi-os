//! BL3251: the login keyring. At login `pam_gnome_keyring` (in the greetd stack, image/guest/sankasi-login) unlocks it with the password that
//! was just typed, so nothing is asked when that password is the keyring's. Only when that fails (the login password changed outside the
//! keyring, a corrupted or reset keyring) does the session show the "Unlock Keyring" prompt of docs/design/camera-settings-polkit-keyring.md
//! Part 3: enter the old password, or create a new keyring (the old one is kept aside as `login.keyring.old-<time>`, never deleted).
//!
//! The keyring is behind [`Keyring`] so the dialog and the decision are tested with a fake; [`SecretServiceKeyring`] is the real one
//! (the Secret Service on the session bus, and `gnome-keyring-daemon --unlock` / `--login`).

use std::time::Instant;

/// Why an unlock attempt did not work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnlockError {
    /// the password is not the keyring's
    WrongPassword,
    /// the keyring's data cannot be read
    Corrupted,
    Other(String),
}

impl UnlockError {
    /// The line under the field (spec 3.3.4).
    pub fn message(&self) -> String {
        match self {
            UnlockError::WrongPassword => "Password does not match keyring".to_string(),
            UnlockError::Corrupted => "Keyring data corrupted \u{2014} create a new keyring".to_string(),
            UnlockError::Other(m) => m.clone(),
        }
    }
}

pub trait Keyring {
    /// Whether the default keyring exists and is locked (Ok(false): unlocked, or there is none to unlock).
    fn is_locked(&self) -> Result<bool, String>;
    /// Unlock it with `password`.
    fn unlock(&self, password: &str) -> Result<(), UnlockError>;
    /// Replace it with a new, empty keyring protected by `password`; the old one is kept aside.
    fn create_new(&self, password: &str) -> Result<(), String>;
    /// BL3523: re-key the already-unlocked keyring to `new_password` so the next
    /// login's pam_gnome_keyring auto-unlock works. The old password was already
    /// verified by a prior `unlock()` call; this changes the keyring's encryption
    /// key without losing stored secrets.
    fn change_password(&self, new_password: &str) -> Result<(), String>;
}

/// The prompt is for an automatic unlock that failed: the keyring is there and still locked. An unlocked keyring (the normal case: the login
/// password matched), no keyring, or a session without the Secret Service: no prompt.
pub fn should_prompt(k: &dyn Keyring) -> bool {
    matches!(k.is_locked(), Ok(true))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// enter the old password
    Update,
    /// the second step of Create New Keyring: choose the new keyring's password
    Create,
    /// BL3523: after unlocking with the old password, enter the new login password
    /// so the keyring is re-keyed and the next login auto-unlocks.
    SyncPassword,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Unlocked,
    Created,
    /// Cancel or Escape: the keyring stays locked and apps that need secrets fail gracefully
    Dismissed,
}

/// Keyboard order (3.4): the field, Create New Keyring, Unlock, Cancel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Field,
    Create,
    Unlock,
    Cancel,
}

pub struct KeyringDialog {
    pub mode: Mode,
    password: String,
    pub error: Option<String>,
    pub error_at: Option<Instant>,
    pub busy: bool,
    outcome: Option<Outcome>,
    pub focus_index: usize,
    pub opened: Instant,
}

pub const TITLE: &str = "Unlock Keyring";
pub const BODY: &str = "Your login password no longer unlocks the keyring. Enter your old password to update it, or create a new keyring.";
pub const CREATE_TITLE: &str = "Create New Keyring";
pub const CREATE_BODY: &str = "Creating a new keyring deletes the passwords saved in the old one. This cannot be undone.";

impl KeyringDialog {
    pub fn new() -> Self {
        Self { mode: Mode::Update, password: String::new(), error: None, error_at: None, busy: false, outcome: None, focus_index: 0, opened: Instant::now() }
    }
}

impl Default for KeyringDialog {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyringDialog {
    pub fn title(&self) -> &'static str {
        match self.mode {
            Mode::Update => TITLE,
            Mode::Create => CREATE_TITLE,
            Mode::SyncPassword => "Sync Keyring Password",
        }
    }

    pub fn body(&self) -> &'static str {
        match self.mode {
            Mode::Update => BODY,
            Mode::Create => CREATE_BODY,
            Mode::SyncPassword => "Enter your current login password so the keyring stays in sync. Your saved passwords are kept.",
        }
    }

    /// The caption above the field and its placeholder (3.3.2).
    pub fn label(&self) -> &'static str {
        match self.mode {
            Mode::Update => "Old password",
            Mode::Create => "New keyring password",
            Mode::SyncPassword => "Login password",
        }
    }

    pub fn placeholder(&self) -> &'static str {
        match self.mode {
            Mode::Update => "Old password",
            Mode::Create => "New password",
            Mode::SyncPassword => "Login password",
        }
    }

    /// The right-hand button: Unlock, or Create once the new keyring was asked for.
    pub fn primary_label(&self) -> &'static str {
        match self.mode {
            Mode::Update => "Unlock",
            Mode::Create => "Create",
            Mode::SyncPassword => "Sync",
        }
    }

    /// The buttons in tab order after the field: Create New Keyring (only in the first step), the primary, Cancel.
    pub fn focus_order(&self) -> Vec<Focus> {
        match self.mode {
            Mode::Update => vec![Focus::Field, Focus::Create, Focus::Unlock, Focus::Cancel],
            Mode::Create => vec![Focus::Field, Focus::Unlock, Focus::Cancel],
            Mode::SyncPassword => vec![Focus::Field, Focus::Unlock, Focus::Cancel],
        }
    }

    pub fn focus(&self) -> Focus {
        let o = self.focus_order();
        o[self.focus_index.min(o.len() - 1)]
    }

    pub fn tab_forward(&mut self) {
        if self.outcome.is_none() {
            self.focus_index = (self.focus_index + 1) % self.focus_order().len();
        }
    }

    pub fn tab_backward(&mut self) {
        if self.outcome.is_none() {
            let n = self.focus_order().len();
            self.focus_index = if self.focus_index == 0 { n - 1 } else { self.focus_index - 1 };
        }
    }

    pub fn typed_len(&self) -> usize {
        self.password.chars().count()
    }

    /// Typed text (the error stays until the next submission, as in the polkit dialog).
    pub fn type_text(&mut self, text: &str) {
        if self.busy || self.outcome.is_some() {
            return;
        }
        self.password.extend(text.chars().filter(|c| !c.is_control()));
    }

    pub fn backspace(&mut self) {
        if !self.busy && self.outcome.is_none() && self.focus() == Focus::Field {
            self.password.pop();
        }
    }

    /// Create New Keyring: the second step, with its warning, a new field and a Create button. Nothing is deleted yet.
    pub fn start_create(&mut self) {
        if self.busy || self.outcome.is_some() {
            return;
        }
        self.mode = Mode::Create;
        self.password.clear();
        self.error = None;
        self.error_at = None;
        self.focus_index = 0;
    }

    /// Unlock (or Create in the second step): the password to hand the keyring, or None when there is nothing to submit.
    pub fn submit(&mut self) -> Option<(Mode, String)> {
        if self.busy || self.outcome.is_some() || self.password.is_empty() {
            return None;
        }
        self.busy = true;
        self.error = None;
        self.error_at = None;
        Some((self.mode, self.password.clone()))
    }

    /// The keyring answered the submission.
    pub fn finish(&mut self, mode: Mode, result: Result<(), UnlockError>) {
        self.busy = false;
        self.password.clear();
        match result {
            Ok(()) => {
                // BL3523: after unlocking with the old password, transition to
                // SyncPassword mode so the user can enter their current login
                // password and re-key the keyring for next-login auto-unlock.
                if mode == Mode::Update {
                    self.mode = Mode::SyncPassword;
                    self.password.clear();
                    self.error = None;
                    self.error_at = None;
                    self.focus_index = 0;
                } else if mode == Mode::SyncPassword {
                    self.outcome = Some(Outcome::Unlocked);
                } else {
                    self.outcome = Some(Outcome::Created);
                }
            }
            Err(e) => {
                self.error = Some(e.message());
                self.error_at = Some(Instant::now());
            }
        }
    }

    /// Cancel or Escape: the keyring stays locked.
    pub fn dismiss(&mut self) {
        self.password.clear();
        self.outcome = Some(Outcome::Dismissed);
    }

    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    /// 0 to 1 over fast (140 ms): the error fades in, no shake.
    pub fn error_alpha(&self, now: Instant, reduce_motion: bool) -> f32 {
        match (&self.error, self.error_at) {
            (None, _) => 0.0,
            (Some(_), Some(at)) if !reduce_motion => (now.saturating_duration_since(at).as_millis() as f32 / 140.0).clamp(0.0, 1.0),
            _ => 1.0,
        }
    }
}

/// Run one submission against the keyring and report it to the dialog.
pub fn run_submission(k: &dyn Keyring, mode: Mode, password: &str) -> Result<(), UnlockError> {
    match mode {
        Mode::Update => k.unlock(password),
        Mode::Create => k.create_new(password).map_err(UnlockError::Other),
        // BL3523: re-key the already-unlocked keyring to the new login password.
        Mode::SyncPassword => k.change_password(password).map_err(UnlockError::Other),
    }
}

// ---- the real keyring ----------------------------------------------------------------------------------------------------------------

const SERVICE: &str = "org.freedesktop.secrets";
const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const SERVICE_IF: &str = "org.freedesktop.Secret.Service";
/// gnome-keyring's own interface on the service: unlock, re-key and create a collection from a password (no prompt window).
const INTERNAL_IF: &str = "org.gnome.keyring.InternalUnsupportedGuiltRiddenInterface";

/// The login keyring of this session.
pub struct SecretServiceKeyring {
    /// `$XDG_DATA_HOME/keyrings`
    pub dir: std::path::PathBuf,
    /// BL3523: the password the keyring was just unlocked with, held in memory until it is replaced (or the prompt ends): the daemon's
    /// `ChangeWithMasterPassword` needs the old password as well as the new one.
    old: std::sync::Mutex<Option<String>>,
}

impl Default for SecretServiceKeyring {
    fn default() -> Self {
        let base = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/root".into())).join(".local/share")
        });
        SecretServiceKeyring { dir: base.join("keyrings"), old: std::sync::Mutex::new(None) }
    }
}

fn block_on<F: std::future::Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime").block_on(f)
}

impl SecretServiceKeyring {
    /// Locked state of the default collection through the Secret Service.
    async fn locked_async() -> Result<bool, String> {
        let conn = zbus::Connection::session().await.map_err(|e| e.to_string())?;
        let alias: zbus::zvariant::OwnedObjectPath = conn
            .call_method(Some("org.freedesktop.secrets"), "/org/freedesktop/secrets", Some("org.freedesktop.Secret.Service"), "ReadAlias", &("default",))
            .await
            .map_err(|e| e.to_string())?
            .body()
            .deserialize()
            .map_err(|e| e.to_string())?;
        if alias.as_str() == "/" {
            return Ok(false);
        }
        let locked: zbus::zvariant::OwnedValue = conn
            .call_method(Some("org.freedesktop.secrets"), alias.as_str(), Some("org.freedesktop.DBus.Properties"), "Get", &("org.freedesktop.Secret.Collection", "Locked"))
            .await
            .map_err(|e| e.to_string())?
            .body()
            .deserialize()
            .map_err(|e| e.to_string())?;
        bool::try_from(locked).map_err(|e| e.to_string())
    }

    /// A plain Secret Service session: the secrets of the calls below travel in the clear on the session bus (the bus is private to the user).
    async fn session(conn: &zbus::Connection) -> Result<zbus::zvariant::OwnedObjectPath, String> {
        let m = conn
            .call_method(Some(SERVICE), SERVICE_PATH, Some(SERVICE_IF), "OpenSession", &("plain", zbus::zvariant::Value::from("")))
            .await
            .map_err(|e| e.to_string())?;
        let (_out, path): (zbus::zvariant::OwnedValue, zbus::zvariant::OwnedObjectPath) = m.body().deserialize().map_err(|e| e.to_string())?;
        Ok(path)
    }

    /// A Secret (session, parameters, value, content type) holding `password`.
    fn secret(session: &zbus::zvariant::OwnedObjectPath, password: &str) -> (zbus::zvariant::OwnedObjectPath, Vec<u8>, Vec<u8>, String) {
        (session.clone(), Vec::new(), password.as_bytes().to_vec(), "text/plain".to_string())
    }

    /// The default collection's path; None when there is none.
    async fn default_collection(conn: &zbus::Connection) -> Result<Option<zbus::zvariant::OwnedObjectPath>, String> {
        let alias: zbus::zvariant::OwnedObjectPath = conn
            .call_method(Some(SERVICE), SERVICE_PATH, Some(SERVICE_IF), "ReadAlias", &("default",))
            .await
            .map_err(|e| e.to_string())?
            .body()
            .deserialize()
            .map_err(|e| e.to_string())?;
        Ok((alias.as_str() != "/").then_some(alias))
    }

    /// gnome-keyring says a password is wrong with `org.gnome.keyring.Error.Denied`.
    fn denied(e: &str) -> bool {
        e.contains("Error.Denied") || e.contains("password was invalid")
    }

    async fn unlock_async(password: &str) -> Result<(), UnlockError> {
        let conn = zbus::Connection::session().await.map_err(|e| UnlockError::Other(e.to_string()))?;
        let Some(coll) = Self::default_collection(&conn).await.map_err(UnlockError::Other)? else {
            return Err(UnlockError::Other("There is no keyring to unlock".into()));
        };
        let session = Self::session(&conn).await.map_err(UnlockError::Other)?;
        match conn.call_method(Some(SERVICE), SERVICE_PATH, Some(INTERNAL_IF), "UnlockWithMasterPassword", &(&coll, Self::secret(&session, password))).await {
            Ok(_) => Ok(()),
            Err(e) if Self::denied(&e.to_string()) => Err(UnlockError::WrongPassword),
            Err(e) => Err(UnlockError::Other(e.to_string())),
        }
    }

    /// BL3523: re-key the default collection from `old` to `new` (gnome-keyring's `ChangeWithMasterPassword`: the stored secrets are kept).
    async fn change_async(old: &str, new: &str) -> Result<(), String> {
        let conn = zbus::Connection::session().await.map_err(|e| e.to_string())?;
        let coll = Self::default_collection(&conn).await?.ok_or_else(|| "There is no keyring to update".to_string())?;
        let session = Self::session(&conn).await?;
        match conn.call_method(Some(SERVICE), SERVICE_PATH, Some(INTERNAL_IF), "ChangeWithMasterPassword", &(&coll, Self::secret(&session, old), Self::secret(&session, new))).await {
            Ok(_) => Ok(()),
            Err(e) if Self::denied(&e.to_string()) => Err("The old keyring password was not accepted".to_string()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// A new, empty collection labelled `login` protected by `password`, made the default.
    async fn create_async(password: &str) -> Result<(), String> {
        let conn = zbus::Connection::session().await.map_err(|e| e.to_string())?;
        let session = Self::session(&conn).await?;
        let mut props: std::collections::HashMap<&str, zbus::zvariant::Value<'_>> = std::collections::HashMap::new();
        props.insert("org.freedesktop.Secret.Collection.Label", zbus::zvariant::Value::from("login"));
        let path: zbus::zvariant::OwnedObjectPath = conn
            .call_method(Some(SERVICE), SERVICE_PATH, Some(INTERNAL_IF), "CreateWithMasterPassword", &(props, Self::secret(&session, password)))
            .await
            .map_err(|e| e.to_string())?
            .body()
            .deserialize()
            .map_err(|e| e.to_string())?;
        conn.call_method(Some(SERVICE), SERVICE_PATH, Some(SERVICE_IF), "SetAlias", &("default", &path)).await.map_err(|e| e.to_string())?;
        Ok(())
    }
}

impl Keyring for SecretServiceKeyring {
    fn is_locked(&self) -> Result<bool, String> {
        block_on(Self::locked_async())
    }

    fn unlock(&self, password: &str) -> Result<(), UnlockError> {
        // gnome-keyring's UnlockWithMasterPassword answers org.gnome.keyring.Error.Denied for a wrong password
        block_on(Self::unlock_async(password))?;
        match self.is_locked() {
            Ok(false) => {
                // BL3523: kept in memory for the re-key that may follow (ChangeWithMasterPassword needs it)
                *self.old.lock().unwrap_or_else(|e| e.into_inner()) = Some(password.to_string());
                Ok(())
            }
            Ok(true) => Err(UnlockError::WrongPassword),
            Err(e) => Err(UnlockError::Other(e)),
        }
    }

    fn create_new(&self, password: &str) -> Result<(), String> {
        // the old keyring is kept aside, not deleted
        let old = self.dir.join("login.keyring");
        if old.exists() {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            std::fs::rename(&old, self.dir.join(format!("login.keyring.old-{t}"))).map_err(|e| format!("Could not set the old keyring aside: {e}"))?;
        }
        // a fresh daemon takes over (it has no login collection now), and the new keyring is made in it and becomes the default
        let _ = std::process::Command::new("gnome-keyring-daemon")
            .args(["--replace", "--daemonize", "--components=secrets"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        *self.old.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let mut last = String::new();
        for _ in 0..30 {
            match block_on(Self::create_async(password)) {
                Ok(()) => {
                    return match self.is_locked() {
                        Ok(false) => Ok(()),
                        Ok(true) => Err("The new keyring could not be unlocked".to_string()),
                        Err(e) => Err(e),
                    };
                }
                // the new daemon is still starting
                Err(e) => last = e,
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        Err(last)
    }

    fn change_password(&self, new_password: &str) -> Result<(), String> {
        // BL3523: re-key the unlocked login keyring to the login password just typed, so the next login's pam_gnome_keyring unlocks it with
        // no prompt: gnome-keyring's ChangeWithMasterPassword(collection, old, new) keeps every stored secret.
        let old = self.old.lock().unwrap_or_else(|e| e.into_inner()).take().ok_or_else(|| "The old password is not known: unlock the keyring first".to_string())?;
        let r = block_on(Self::change_async(&old, new_password));
        if r.is_err() {
            *self.old.lock().unwrap_or_else(|e| e.into_inner()) = Some(old);
        }
        r
    }
}
