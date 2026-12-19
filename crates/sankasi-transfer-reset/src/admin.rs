//! BL10074: the guards every destructive choice carries — an administrator, their password, and the typed word when the
//! plan asks for it — plus the stage machine the sheet walks.
//!
//! The password is never checked here against anything: a helper that can verify one (polkit, `pam` through a setuid
//! wrapper) is asked through a [`PasswordVerifier`]. When no helper is installed the check refuses rather than pass, so
//! a missing helper can never turn into an unguarded erase.

use std::io::Write;
use std::process::Command;

/// Verifies an administrator's password.
pub trait PasswordVerifier {
    /// `Ok(true)` when the password belongs to the administrator who is using Settings.
    fn verify(&self, password: &str) -> Result<bool, String>;
}

/// The real verifier: a helper program (by default `/usr/libexec/sankasi-verify-admin`, overridable with
/// `SANKASI_VERIFY_ADMIN`) that reads the password on its standard input and exits 0 when it matches. Without the
/// helper the check refuses.
#[derive(Clone, Copy, Debug, Default)]
pub struct HelperVerifier;

impl PasswordVerifier for HelperVerifier {
    fn verify(&self, password: &str) -> Result<bool, String> {
        let helper = std::env::var("SANKASI_VERIFY_ADMIN").unwrap_or_else(|_| "/usr/libexec/sankasi-verify-admin".to_string());
        let mut child = Command::new(&helper)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("the administrator password helper ({helper}) could not be started: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(password.as_bytes());
        }
        let status = child.wait().map_err(|e| format!("the administrator password helper failed: {e}"))?;
        Ok(status.success())
    }
}

/// A verifier that always refuses: what a test uses when it wants the refusal path.
#[derive(Clone, Copy, Debug)]
pub struct RefuseVerifier(pub &'static str);

impl PasswordVerifier for RefuseVerifier {
    fn verify(&self, _password: &str) -> Result<bool, String> {
        Err(self.0.to_string())
    }
}

/// Where the sheet of one destructive choice is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Closed: nothing is open.
    Closed,
    /// The dry-run summary, with Cancel and Continue.
    Summary,
    /// The administrator password, with Cancel and Continue.
    Password,
    /// The typed confirmation word, with Cancel and Continue.
    TypedWord,
    /// The final red confirmation.
    RedConfirm,
    /// The choice is armed for the next boot (erase and removal) or being applied (reset).
    Arming,
}

/// The guards of one choice, as the pane holds them.
#[derive(Clone, Debug)]
pub struct Guard {
    pub choice: crate::Choice,
    /// Whether the account using Settings is an administrator.
    pub administrator: bool,
    /// Whether the plan asks for [`crate::remove::CONFIRMATION_WORD`] to be typed (a Sankasi-only removal does).
    pub needs_word: bool,
    pub stage: Stage,
    password_ok: bool,
    typed_ok: bool,
    /// Why the last step was refused, for the sheet's red line.
    pub refusal: Option<String>,
}

impl Guard {
    pub fn new(choice: crate::Choice, administrator: bool) -> Self {
        Self { choice, administrator, needs_word: false, stage: Stage::Closed, password_ok: false, typed_ok: false, refusal: None }
    }

    /// Open the summary of `choice`. `needs_word` is whether the plan requires [`crate::remove::CONFIRMATION_WORD`].
    pub fn open(&mut self, choice: crate::Choice, administrator: bool, needs_word: bool) {
        self.choice = choice;
        self.administrator = administrator;
        self.needs_word = needs_word;
        self.stage = Stage::Summary;
        self.password_ok = false;
        self.typed_ok = false;
        self.refusal = None;
    }

    /// Close the sheet, forgetting every guard.
    pub fn cancel(&mut self) {
        self.stage = Stage::Closed;
        self.password_ok = false;
        self.typed_ok = false;
        self.refusal = None;
    }

    /// Whether the account may perform a destructive choice at all.
    pub fn requires_administrator(&self) -> bool {
        self.choice.destructive()
    }

    /// Continue from the summary. A destructive choice that is not an administrator's stops here.
    pub fn cont(&mut self) -> Result<Stage, String> {
        self.refusal = None;
        match self.stage {
            Stage::Summary => {
                if self.requires_administrator() && !self.administrator {
                    self.refusal = Some("Only an administrator can erase or remove Sankasi.".to_string());
                    return Err(self.refusal.clone().unwrap_or_default());
                }
                self.stage = if self.requires_administrator() { Stage::Password } else { self.final_stage() };
            }
            Stage::Password => self.stage = self.final_stage(),
            Stage::TypedWord => self.stage = Stage::RedConfirm,
            Stage::RedConfirm => self.stage = Stage::Arming,
            Stage::Closed | Stage::Arming => return Err("nothing is open".into()),
        }
        Ok(self.stage)
    }

    /// The stage after the password: the typed word when the plan asks for it, otherwise the red confirmation.
    fn final_stage(&self) -> Stage {
        if self.needs_word { Stage::TypedWord } else { Stage::RedConfirm }
    }

    /// Answer the password step. `Ok(true)` moves the sheet on.
    pub fn submit_password(&mut self, verifier: &dyn PasswordVerifier, password: &str) -> Result<bool, String> {
        self.refusal = None;
        if !matches!(self.stage, Stage::Password) {
            return Err("the password is not asked for".into());
        }
        if password.is_empty() {
            self.refusal = Some("Enter the password of an administrator.".to_string());
            return Ok(false);
        }
        match verifier.verify(password) {
            Ok(true) => {
                self.password_ok = true;
                self.stage = self.final_stage();
                Ok(true)
            }
            Ok(false) => {
                self.password_ok = false;
                self.refusal = Some("That password is not an administrator's.".to_string());
                Ok(false)
            }
            Err(e) => {
                self.password_ok = false;
                self.refusal = Some(e);
                Ok(false)
            }
        }
    }

    /// Answer the typed-word step. The word must match exactly.
    pub fn submit_word(&mut self, typed: &str) -> Result<bool, String> {
        self.refusal = None;
        if !matches!(self.stage, Stage::TypedWord) {
            return Err("no word is asked for".into());
        }
        if crate::remove::confirmation_ok(typed) {
            self.typed_ok = true;
            self.stage = Stage::RedConfirm;
            Ok(true)
        } else {
            self.refusal = Some(format!("Type {word} to continue.", word = crate::remove::CONFIRMATION_WORD));
            Ok(false)
        }
    }

    /// The final confirmation. Every guard the choice needs must be satisfied, or nothing is armed.
    pub fn confirm(&mut self) -> Result<Stage, String> {
        self.refusal = None;
        if !matches!(self.stage, Stage::RedConfirm) {
            return Err("the final confirmation is not open".into());
        }
        if self.requires_administrator() && !self.administrator {
            self.refusal = Some("Only an administrator can do this.".to_string());
            return Err(self.refusal.clone().unwrap_or_default());
        }
        if self.requires_administrator() && !self.password_ok {
            self.refusal = Some("An administrator password is required.".to_string());
            return Err(self.refusal.clone().unwrap_or_default());
        }
        if self.needs_word && !self.typed_ok {
            self.refusal = Some(format!("Type {} to continue.", crate::remove::CONFIRMATION_WORD));
            return Err(self.refusal.clone().unwrap_or_default());
        }
        self.stage = Stage::Arming;
        Ok(self.stage)
    }

    /// Whether the sheet's Continue button is enabled at its current stage.
    pub fn cont_enabled(&self) -> bool {
        match self.stage {
            Stage::Summary => !self.requires_administrator() || self.administrator,
            Stage::Password => !self.password_ok,
            Stage::TypedWord => !self.typed_ok,
            Stage::RedConfirm => !self.needs_word || self.typed_ok,
            Stage::Closed | Stage::Arming => false,
        }
    }
}