//! BL1924, BL1925, BL1926, BL1930, BL1931, BL1932 (Files side): the Ask Sankasi command and its path to the approval sheet.
//!
//! The command opens a small prompt (visuals design-pending: no panel, composer or chat surface) that shows exactly which
//! files and how many bytes would leave the app, takes the request, and calls the `org.sankasi.Assistant1` service off the UI
//! thread with the request, the selection and the location. The plan that comes back goes to the approval sheet and
//! nowhere else: the only way an agent plan runs is `submit_agent_plan`, which wants the token the sheet's Confirm minted,
//! bound to that exact plan, spent once, and checks the files did not change in between. A missing, slow or crashing
//! service is a named failure with Retry; browsing and transfers carry on meanwhile.
use crate::ask::{self, GuardError, Op, Origin, Overwrite, Proposal, Sheet, Token};
use crate::dialogs::{ActiveDialog, AskFailure, AskPrompt};
use crate::model::FileModel;
use sankasi_assistant::{Client, ClientError, Context, Disclosure, Kind, OperationPlan, Snippet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long the service gets to answer.
pub const SERVICE_TIMEOUT: Duration = Duration::from_secs(10);
const SNIPPET_FILES: usize = 4;
const SNIPPET_BYTES: usize = 4096;

/// A call to the service in flight.
pub struct AskCall {
    rx: Receiver<Result<OperationPlan, ClientError>>,
    started: Instant,
    cancel: Arc<AtomicBool>,
    request: String,
    address: Option<String>,
}

#[cfg(test)]
thread_local! {
    /// Tests: a private bus address, and whether Ask Sankasi counts as enabled in Settings.
    pub(crate) static TEST_BUS: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    pub(crate) static TEST_ENABLED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

fn bus_address() -> Option<String> {
    #[cfg(test)]
    return TEST_BUS.with(|b| b.borrow().clone());
    #[cfg(not(test))]
    None
}

fn ask_enabled() -> bool {
    #[cfg(test)]
    if let Some(v) = TEST_ENABLED.with(|e| e.get()) {
        return v;
    }
    sankasi_assistant::enabled()
}

fn proposal_of(plan: &OperationPlan) -> Proposal {
    let target = plan.target.clone().unwrap_or_default();
    let ops = plan
        .sources
        .iter()
        .filter_map(|s| match plan.kind {
            Kind::Move => Some(Op::Move { from: s.clone(), to_dir: target.clone() }),
            Kind::Copy => Some(Op::Copy { from: s.clone(), to_dir: target.clone() }),
            Kind::Delete => Some(Op::Delete { path: s.clone() }),
            // a search and a grouping preview are shown by `show_plan`, not as one sheet
            Kind::Find | Kind::Group => None,
        })
        .collect();
    let overwrite = match plan.overwrite {
        sankasi_assistant::Overwrite::Replace => Overwrite::Replace,
        sankasi_assistant::Overwrite::KeepBoth => Overwrite::KeepBoth,
        sankasi_assistant::Overwrite::Skip => Overwrite::Skip,
    };
    Proposal { summary: plan.explanation.clone(), ops, overwrite }
}

fn failure_of(e: &ClientError) -> (String, String) {
    match e {
        ClientError::Unavailable => ("Ask Sankasi is not available".into(), "The Ask Sankasi service (sankasi-assistant) is not running. Files is not affected; try again in a moment.".into()),
        ClientError::Transport(_) => ("Ask Sankasi stopped".into(), "The Ask Sankasi service stopped while working on your request. Files is not affected.".into()),
        ClientError::Service { name, message } => match name.as_str() {
            "Disabled" => ("Ask Sankasi is off".into(), "Ask Sankasi is turned off. Turn it on in Settings to use it.".into()),
            "ProtectedPath" | "OutsideScope" | "PathNotAbsolute" | "NotPermitted" => ("Ask Sankasi's plan was refused".into(), format!("The plan named something Ask Sankasi may not touch, so it was not shown to you: {}.", crate::ops::redact(message))),
            "InvalidPlan" => ("Ask Sankasi sent a plan Files could not read".into(), "The plan was not complete, so nothing is proposed.".into()),
            "TooMuchData" => ("Too much text to send".into(), "The selected files hold more text than one request may carry.".into()),
            _ => ("Ask Sankasi could not help".into(), crate::ops::redact(message)),
        },
    }
}

impl FileModel {
    /// What the request would carry: the location, the selection, and the approved snippets (the first text of up to four
    /// selected text files).
    pub fn ask_context(&self) -> Context {
        let selected = self.selected_entries();
        let mut snippets = Vec::new();
        for e in selected.iter().filter(|e| !e.is_dir).take(SNIPPET_FILES) {
            if !(e.mime.starts_with("text/") || e.mime == "application/json") {
                continue;
            }
            let Ok(mut f) = std::fs::File::open(&e.path) else { continue };
            let mut buf = vec![0u8; SNIPPET_BYTES];
            use std::io::Read;
            let n = f.read(&mut buf).unwrap_or(0);
            buf.truncate(n);
            // cut at a character boundary
            let text = match String::from_utf8(buf) {
                Ok(t) => t,
                Err(err) => {
                    let valid = err.utf8_error().valid_up_to();
                    String::from_utf8_lossy(&err.as_bytes()[..valid]).into_owned()
                }
            };
            if !text.is_empty() {
                snippets.push(Snippet { path: e.path.clone(), text });
            }
        }
        Context { location: PathBuf::from(self.current_path_str()), selection: selected.iter().map(|e| e.path.clone()).collect(), snippets }
    }

    /// The Ask Sankasi command: a prompt that says what would be sent. Off in Settings, it only says so.
    pub fn open_ask_prompt(&mut self) {
        if !ask_enabled() {
            self.error_message = Some("Ask Sankasi is turned off. Turn it on in Settings to use it.".into());
            return;
        }
        self.error_message = None;
        let disclosure = Disclosure::of(&self.ask_context().snippets).text();
        self.active_dialog = Some(ActiveDialog::AskPrompt(AskPrompt { text: String::new(), disclosure, pending: false }));
    }

    pub fn ask_type(&mut self, text: &str) {
        if let Some(ActiveDialog::AskPrompt(p)) = self.active_dialog.as_mut() {
            if !p.pending {
                p.text.extend(text.chars().filter(|c| !c.is_control()).take(1000usize.saturating_sub(p.text.chars().count())));
            }
        }
    }

    pub fn ask_backspace(&mut self) {
        if let Some(ActiveDialog::AskPrompt(p)) = self.active_dialog.as_mut() {
            if !p.pending {
                p.text.pop();
            }
        }
    }

    /// Enter in the prompt: send the request (this is the first send, after the disclosure was on screen).
    pub fn ask_send(&mut self, now: Instant) {
        let Some(ActiveDialog::AskPrompt(p)) = self.active_dialog.as_mut() else { return };
        if p.pending || p.text.trim().is_empty() {
            return;
        }
        p.pending = true;
        let request = p.text.trim().to_string();
        self.ask_start(request, now);
    }

    fn ask_start(&mut self, request: String, now: Instant) {
        let ctx = self.ask_context();
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (c2, req2) = (cancel.clone(), request.clone());
        let address = bus_address();
        let addr2 = address.clone();
        std::thread::spawn(move || {
            let result = Client::connect(addr2.as_deref()).and_then(|c| c.propose(&req2, &ctx).inspect(|plan| {
                // answered after the person gave up: tell the service to drop it
                if c2.load(Ordering::SeqCst) {
                    let _ = c.cancel(&plan.id);
                }
            }));
            let _ = tx.send(result);
        });
        self.ask_call = Some(AskCall { rx, started: now, cancel, request, address });
    }

    /// Collect the answer, or give up after ten seconds (the clock is passed in).
    pub fn poll_ask(&mut self, now: Instant) -> bool {
        let Some(call) = self.ask_call.as_ref() else { return false };
        let outcome = match call.rx.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Disconnected) => Some(Err(ClientError::Transport("the call ended".into()))),
            Err(TryRecvError::Empty) if now.saturating_duration_since(call.started) >= SERVICE_TIMEOUT => {
                call.cancel.store(true, Ordering::SeqCst);
                let request = call.request.clone();
                self.ask_call = None;
                self.active_dialog = Some(ActiveDialog::AskFailed(AskFailure { title: "Ask Sankasi did not answer".into(), message: "The Ask Sankasi service did not answer within 10 seconds. Files is not affected.".into(), request }));
                return true;
            }
            Err(TryRecvError::Empty) => None,
        };
        let Some(result) = outcome else { return false };
        let call = self.ask_call.take().unwrap();
        match result {
            Ok(plan) => {
                self.ask_bus = call.address;
                let origin = Origin { plan_id: Some(plan.id.clone()), request_hash: ask::hash_text(&call.request) };
                self.show_plan(&plan, origin);
            }
            Err(e) => {
                let (title, message) = failure_of(&e);
                self.active_dialog = Some(ActiveDialog::AskFailed(AskFailure { title, message, request: call.request }));
            }
        }
        true
    }

    /// What a plan from the service becomes on screen: a search shows its filters as chips and runs; a grouping previews its
    /// folders and collisions (BL1980); a move, copy or delete goes to the approval sheet. Nothing here changes a file.
    pub fn show_plan(&mut self, plan: &OperationPlan, origin: Origin) {
        match plan.kind {
            Kind::Find => {
                let q = plan.query.clone().unwrap_or_default();
                let mut parts = Vec::new();
                if !q.keyword.is_empty() { parts.push(q.keyword.clone()); }
                if let Some(t) = &q.type_label { parts.push(format!("type:{}", t.to_lowercase())); }
                if let Some(d) = q.modified_days { parts.push(format!("modified:{d}d")); }
                if let Some(n) = q.min_size { parts.push(format!("size:>{n}")); }
                if let Some(n) = q.max_size { parts.push(format!("size:<{n}")); }
                self.search_live(&parts.join(" "));
            }
            Kind::Group => {
                let groups = plan.groups.iter().map(|g| (g.target.clone(), g.sources.clone())).collect();
                self.organize_preview(crate::intents::OrganizePlan::build(groups));
            }
            _ => self.ask_propose_origin(proposal_of(plan), origin),
        }
    }

    pub fn ask_pending(&self) -> bool {
        self.ask_call.is_some()
    }

    /// Retry in the failure dialog: the same request, again.
    pub fn ask_retry(&mut self, now: Instant) {
        let Some(ActiveDialog::AskFailed(f)) = self.active_dialog.clone() else { return };
        self.active_dialog = Some(ActiveDialog::AskPrompt(AskPrompt { text: f.request.clone(), disclosure: Disclosure::of(&self.ask_context().snippets).text(), pending: true }));
        self.ask_start(f.request, now);
    }

    /// Cancel a pending call (Escape in the prompt): the answer, if it still comes, is dropped.
    pub(crate) fn ask_cancel_call(&mut self) {
        if let Some(call) = self.ask_call.take() {
            call.cancel.store(true, Ordering::SeqCst);
        }
    }

    /// The sheet for a proposal (BL1906), remembering where it came from.
    pub fn ask_propose_origin(&mut self, proposal: Proposal, origin: Origin) {
        let mut sheet = Sheet::build(proposal);
        sheet.origin = origin;
        self.active_dialog = Some(ActiveDialog::Ask(Box::new(sheet)));
    }

    /// Cancel on the sheet: nothing changes; the decision is audited and the service is told to drop the plan.
    pub(crate) fn ask_denied(&mut self, sheet: &Sheet) {
        ask::audit(&sheet.origin, &sheet.proposal.hash(), "denied", sheet.audit_id, "the person cancelled the approval sheet");
        if let Some(id) = sheet.origin.plan_id.clone() {
            let address = self.ask_bus.clone();
            std::thread::spawn(move || {
                if let Ok(c) = Client::connect(address.as_deref()) {
                    let _ = c.cancel(&id);
                }
            });
        }
    }

    /// Confirm on the sheet: mints the approval for exactly this plan.
    pub fn ask_approve(&mut self) -> Option<Token> {
        let ActiveDialog::Ask(sheet) = self.active_dialog.as_ref()? else { return None };
        if !sheet.can_confirm() {
            return None;
        }
        let sheet = sheet.clone();
        Some(self.ask_guard.mint(&sheet))
    }

    /// The only way an agent's operation runs: with the token its approval sheet minted for this exact plan.
    pub fn submit_agent_plan(&mut self, proposal: &Proposal, token: Option<&Token>) -> Result<String, GuardError> {
        match self.ask_guard.redeem(token, proposal) {
            Ok(rel) => match ask::run_proposal_tracked(proposal, rel.audit_id) {
                Ok((text, ids, undo)) => {
                    // an approved plan can be taken back with Ctrl+Z, one step per file placed (the last first)
                    for u in undo {
                        self.push_undo(u);
                    }
                    ask::audit(&rel.origin, &rel.plan_hash, "approved", rel.audit_id, &format!("executed: {text}"));
                    self.agent_ops_run.extend(ids);
                    Ok(text)
                }
                Err(why) => {
                    ask::audit(&rel.origin, &rel.plan_hash, "approved", rel.audit_id, &format!("failed: {why}"));
                    self.error_message = Some(why.clone());
                    Err(GuardError::Drift(why))
                }
            },
            Err((e, rel)) => {
                let (origin, hash, id) = rel.map(|r| (r.origin, r.plan_hash, r.audit_id)).unwrap_or_else(|| (Origin::default(), proposal.hash(), 0));
                let decision = match e {
                    GuardError::Drift(_) => "cancelled_drift",
                    _ => "refused",
                };
                ask::audit(&origin, &hash, decision, id, &e.text());
                Err(e)
            }
        }
    }

    /// Enter on the sheet.
    pub fn ask_confirm(&mut self) {
        let Some(token) = self.ask_approve() else { return };
        let Some(ActiveDialog::Ask(sheet)) = self.active_dialog.take() else { return };
        match self.submit_agent_plan(&sheet.proposal, Some(&token)) {
            Ok(done) => self.op_notice = Some(done),
            Err(e) => self.error_message = Some(e.text()),
        }
        self.refresh();
    }
}

/// Keys of the prompt and the failure dialog; false when the dialog is neither.
pub fn key(model: &mut FileModel, key: u32) -> bool {
    match model.active_dialog.as_ref() {
        Some(ActiveDialog::AskPrompt(_)) => {
            match key {
                1 => model.close_dialog(),
                28 => model.ask_send(Instant::now()),
                14 => model.ask_backspace(),
                _ => {}
            }
            true
        }
        Some(ActiveDialog::AskFailed(_)) => {
            match key {
                1 => model.close_dialog(),
                28 => model.ask_retry(Instant::now()),
                _ => {}
            }
            true
        }
        _ => false,
    }
}

/// Typed text goes to the prompt.
pub fn text(model: &mut FileModel, text: &str) -> bool {
    if matches!(model.active_dialog, Some(ActiveDialog::AskPrompt(_))) {
        model.ask_type(text);
        return true;
    }
    false
}

#[allow(dead_code)]
fn _unused(_: PathBuf) {}
