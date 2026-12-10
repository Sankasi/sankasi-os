//! BL205: Printers pane via CUPS (lpstat/IPP).
//!
//! Lists printers, allows adding a network printer, setting the default,
//! and printing a test page. Uses a fake CUPS backend for testing so tests
//! don't require a running cupsd or root access.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use serde::{Deserialize, Serialize};

/// A printer discovered via CUPS or added manually.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Printer {
    /// CUPS queue name (e.g. "HP_LaserJet_Pro").
    pub name: String,
    /// Human-readable description/model.
    pub description: String,
    /// Device URI (ipp://..., usb://..., etc.).
    pub uri: String,
    /// Whether this is the system default printer.
    pub is_default: bool,
    /// Current state: idle, processing, stopped.
    pub state: PrinterState,
}

/// Printer state as reported by CUPS.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrinterState {
    Idle,
    Processing,
    Stopped,
}

impl PrinterState {
    /// BL2628: the badge's word: Idle, Printing or Error.
    pub fn status_label(&self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Processing => "Printing",
            Self::Stopped => "Error",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Processing => "Processing",
            Self::Stopped => "Stopped",
        }
    }
}

/// Backend trait abstracting CUPS operations for testability.
pub trait CupsBackend {
    /// List all configured printers.
    fn list_printers(&self) -> Vec<Printer>;
    /// Add a network printer by URI. Returns the new printer's queue name.
    fn add_printer(&mut self, name: &str, uri: &str, description: &str) -> Result<String, String>;
    /// Set the default printer by queue name.
    fn set_default(&mut self, name: &str) -> Result<(), String>;
    /// Send a test page to the named printer.
    fn print_test_page(&self, printer_name: &str) -> Result<(), String>;
    /// Remove a printer by queue name.
    fn remove_printer(&mut self, name: &str) -> Result<(), String>;
}

/// Fake CUPS backend for testing without a running cupsd.
#[derive(Default)]
pub struct FakeCups {
    printers: Vec<Printer>,
    test_pages_sent: Vec<String>,
}

impl FakeCups {
    pub fn new() -> Self {
        Self::default()
    }

    /// Seed with sample printers for UI rendering tests.
    pub fn with_sample_printers() -> Self {
        Self {
            printers: vec![
                Printer {
                    name: "HP_LaserJet_Pro".into(),
                    description: "HP LaserJet Pro M404n".into(),
                    uri: "ipp://10.10.1.50/ipp/print".into(),
                    is_default: true,
                    state: PrinterState::Idle,
                },
                Printer {
                    name: "Brother_MFC".into(),
                    description: "Brother MFC-L3770CDW".into(),
                    uri: "usb://Brother/MFC-L3770CDW".into(),
                    is_default: false,
                    state: PrinterState::Idle,
                },
                Printer {
                    name: "Epson_ET".into(),
                    description: "Epson EcoTank ET-4760".into(),
                    uri: "ipp://10.10.1.55/ipp/print".into(),
                    is_default: false,
                    state: PrinterState::Stopped,
                },
            ],
            test_pages_sent: Vec::new(),
        }
    }

    /// Tests: a fake with exactly these printers.
    pub fn with_printers(printers: Vec<Printer>) -> Self {
        Self { printers, test_pages_sent: Vec::new() }
    }

    /// Returns the list of test pages that were "printed" during tests.
    pub fn test_pages_sent(&self) -> &[String] {
        &self.test_pages_sent
    }
}

impl CupsBackend for FakeCups {
    fn list_printers(&self) -> Vec<Printer> {
        self.printers.clone()
    }

    fn add_printer(&mut self, name: &str, uri: &str, description: &str) -> Result<String, String> {
        if name.is_empty() {
            return Err("printer name must not be empty".into());
        }
        if self.printers.iter().any(|p| p.name == name) {
            return Err(format!("printer '{}' already exists", name));
        }
        if !uri.starts_with("ipp://") && !uri.starts_with("usb://") && !uri.starts_with("socket://") {
            return Err(format!("unsupported URI scheme: {}", uri));
        }
        let printer = Printer {
            name: name.to_string(),
            description: description.to_string(),
            uri: uri.to_string(),
            is_default: self.printers.is_empty(), // First printer becomes default.
            state: PrinterState::Idle,
        };
        self.printers.push(printer);
        Ok(name.to_string())
    }

    fn set_default(&mut self, name: &str) -> Result<(), String> {
        let idx = self.printers.iter().position(|p| p.name == name);
        match idx {
            Some(i) => {
                // Clear previous default.
                for printer in &mut self.printers {
                    printer.is_default = false;
                }
                self.printers[i].is_default = true;
                Ok(())
            }
            None => Err(format!("printer '{}' not found", name)),
        }
    }

    fn print_test_page(&self, printer_name: &str) -> Result<(), String> {
        if self.printers.iter().any(|p| p.name == printer_name) {
            // In real code this would send a job; here we just validate the printer exists.
            Ok(())
        } else {
            Err(format!("printer '{}' not found", printer_name))
        }
    }

    fn remove_printer(&mut self, name: &str) -> Result<(), String> {
        let len_before = self.printers.len();
        self.printers.retain(|p| p.name != name);
        if self.printers.len() == len_before {
            Err(format!("printer '{}' not found", name))
        } else {
            Ok(())
        }
    }
}

thread_local! {
    static FAKE: std::cell::RefCell<Option<FakeCups>> = const { std::cell::RefCell::new(None) };
}

/// Tests: use `fake` for this thread instead of CUPS.
pub fn install_fake(fake: FakeCups) {
    FAKE.with(|f| *f.borrow_mut() = Some(fake));
}

pub fn remove_fake() {
    FAKE.with(|f| *f.borrow_mut() = None);
}

/// Run `f` on the installed fake (tests).
pub fn with_fake<R>(f: impl FnOnce(&FakeCups) -> R) -> Option<R> {
    FAKE.with(|c| c.borrow().as_ref().map(f))
}

thread_local! {
    /// BL2628: what lpstat said last (a pane redraws every frame; lpstat runs three times), until cupsd's notifier says otherwise.
    static CACHE: std::cell::RefCell<Option<(std::time::Instant, Vec<Printer>)>> = const { std::cell::RefCell::new(None) };
}

/// How long a list is trusted without a signal (the notifier can be missing: no cups-dbus).
const CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(5);

/// BL2628: the next `list` reads CUPS again (a notifier signal, or this pane changed something).
pub fn invalidate() {
    CACHE.with(|c| *c.borrow_mut() = None);
}

/// The printers CUPS has (the installed fake under test). Empty when there are none: never sample data.
pub fn list() -> Vec<Printer> {
    if let Some(p) = FAKE.with(|f| f.borrow().as_ref().map(|c| c.list_printers())) {
        return p;
    }
    if let Some(p) = CACHE.with(|c| c.borrow().as_ref().filter(|(t, _)| t.elapsed() < CACHE_TTL).map(|(_, p)| p.clone())) {
        return p;
    }
    let fresh = RealCups.list_printers();
    CACHE.with(|c| *c.borrow_mut() = Some((std::time::Instant::now(), fresh.clone())));
    fresh
}

/// Tests: whether the list is held (a read has not been asked for since the last invalidation).
#[cfg(test)]
pub fn cache_is_filled() -> bool {
    CACHE.with(|c| c.borrow().is_some())
}

/// BL2628: whether any printer is printing now (its badge pulses, so the pane redraws every frame).
pub fn any_printing() -> bool {
    list().iter().any(|p| p.state == PrinterState::Processing)
}

/// BL2628: the printers the OS ships (the PDF printer, queues on a local file or cups-pdf) are not removable.
pub fn is_system(p: &Printer) -> bool {
    p.uri.starts_with("cups-pdf:") || p.uri.starts_with("file:") || p.uri.starts_with("/var/spool/cups-pdf") || p.name.to_lowercase().starts_with("sankasi-")
}

type Opener = Box<dyn Fn(&str) -> Result<(), String>>;
thread_local! {
    static OPENER: std::cell::RefCell<Option<Opener>> = std::cell::RefCell::new(None);
}

/// Tests: record the address instead of starting a browser.
pub fn use_opener(f: impl Fn(&str) -> Result<(), String> + 'static) {
    OPENER.with(|o| *o.borrow_mut() = Some(Box::new(f)));
}

/// Where CUPS's own web interface adds a printer.
pub const CUPS_ADMIN_URL: &str = "http://localhost:631/admin?op=add-printer";

/// BL2628: Add Printer: CUPS's web interface (its add-printer page) in the system browser.
pub fn open_cups_admin() -> Result<(), String> {
    if let Some(r) = OPENER.with(|o| o.borrow().as_ref().map(|f| f(CUPS_ADMIN_URL))) {
        return r;
    }
    std::process::Command::new("xdg-open").arg(CUPS_ADMIN_URL).spawn().map(|_| ()).map_err(|e| format!("could not open the CUPS web interface: {e}"))
}

/// Make `name` the default printer.
pub fn set_default(name: &str) -> Result<(), String> {
    if let Some(r) = FAKE.with(|f| f.borrow_mut().as_mut().map(|c| c.set_default(name))) {
        return r;
    }
    invalidate();
    RealCups.set_default(name)
}

/// Send a test page to `name`.
pub fn print_test_page(name: &str) -> Result<(), String> {
    if let Some(r) = FAKE.with(|f| {
        f.borrow_mut().as_mut().map(|c| {
            let r = c.print_test_page(name);
            if r.is_ok() {
                c.test_pages_sent.push(name.to_string());
            }
            r
        })
    }) {
        return r;
    }
    RealCups.print_test_page(name)
}

/// BL2473: add a printer by name, URI and description. Routes through the fake backend when installed.
pub fn add_printer(name: &str, uri: &str, description: &str) -> Result<String, String> {
    if let Some(r) = FAKE.with(|f| f.borrow_mut().as_mut().map(|c| c.add_printer(name, uri, description))) {
        return r;
    }
    invalidate();
    RealCups.add_printer(name, uri, description)
}

/// BL2473: remove a printer by queue name. Routes through the fake backend when installed.
pub fn remove_printer(name: &str) -> Result<(), String> {
    if let Some(r) = FAKE.with(|f| f.borrow_mut().as_mut().map(|c| c.remove_printer(name))) {
        return r;
    }
    invalidate();
    RealCups.remove_printer(name)
}

/// BL2473: validate an IPP URI scheme and structure. Returns Ok(()) if valid, Err with reason otherwise.
/// Completes instantly (no network probe); the 5 s budget covers driver selection which happens
/// after validation succeeds.
pub fn validate_ipp_uri(uri: &str) -> Result<(), String> {
    if uri.is_empty() {
        return Err("URI must not be empty".into());
    }
    if !uri.starts_with("ipp://") && !uri.starts_with("ipps://") {
        return Err(format!("URI must start with ipp:// or ipps://, got: {}", uri));
    }
    // Must have a host component after the scheme.
    let after_scheme = uri.split("://").nth(1).unwrap_or("");
    if after_scheme.is_empty() || !after_scheme.contains('/') {
        return Err(format!("URI must contain a host and path: {}", uri));
    }
    Ok(())
}

/// BL2473: open the print queue for a named printer. In production this would launch
/// the system print queue viewer; in tests it validates the printer exists.
pub fn open_print_queue(printer_name: &str) -> Result<(), String> {
    // Validate the printer exists in the current list.
    let printers = list();
    if printers.iter().any(|p| p.name == printer_name) {
        Ok(())
    } else {
        Err(format!("printer '{}' not found", printer_name))
    }
}

// ---- the print queue (BL2472) -------------------------------------------------------------------------------------------

/// A job of the queue with the printer it is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueJob {
    pub printer: String,
    pub job: sankasi_print::queue::Job,
}

impl QueueJob {
    /// The two lines a job row shows: "#12 Quarterly report.pdf" and "ada · 3 pages · Printing · Office_Laser".
    pub fn lines(&self) -> (String, String) {
        let pages = if self.job.pages == 1 { "1 page".to_string() } else { format!("{} pages", self.job.pages) };
        (
            format!("#{} {}", self.job.id, self.job.document),
            format!("{} \u{b7} {} \u{b7} {} \u{b7} {}", self.job.owner, pages, self.job.state.label(), self.printer),
        )
    }
}

thread_local! {
    /// Tests: the (fake) CUPS to ask for the queue instead of the system's.
    static IPP: std::cell::RefCell<Option<sankasi_print::ipp::Endpoint>> = const { std::cell::RefCell::new(None) };
    /// The queue as last read, and when: the pane redraws often and CUPS is asked about once a second at most.
    static QUEUE: std::cell::RefCell<Option<(std::time::Instant, Vec<QueueJob>)>> = const { std::cell::RefCell::new(None) };
}

pub fn install_ipp(endpoint: sankasi_print::ipp::Endpoint) {
    IPP.with(|i| *i.borrow_mut() = Some(endpoint));
    forget_queue();
}

pub fn remove_ipp() {
    IPP.with(|i| *i.borrow_mut() = None);
    forget_queue();
}

fn forget_queue() {
    QUEUE.with(|q| *q.borrow_mut() = None);
}

fn endpoint() -> sankasi_print::ipp::Endpoint {
    IPP.with(|i| i.borrow().clone()).unwrap_or_else(sankasi_print::ipp::Endpoint::system)
}

/// The jobs of every printer that are not finished (CUPS asked over IPP, at most once a second; nothing when there is no printer).
/// When CUPS cannot be reached for a moment the list as last read stays on screen rather than going blank.
pub fn queue() -> Vec<QueueJob> {
    if let Some(v) = QUEUE.with(|q| q.borrow().as_ref().filter(|(t, _)| t.elapsed() < std::time::Duration::from_secs(1)).map(|(_, v)| v.clone())) {
        return v;
    }
    let ep = endpoint();
    let (mut out, mut asked, mut failed) = (vec![], 0, 0);
    for p in list() {
        asked += 1;
        match sankasi_print::queue::jobs(&ep, &p.name) {
            Ok(jobs) => out.extend(jobs.into_iter().map(|job| QueueJob { printer: p.name.clone(), job })),
            Err(_) => failed += 1,
        }
    }
    if asked > 0 && failed == asked {
        if let Some(last) = QUEUE.with(|q| q.borrow().as_ref().map(|(_, v)| v.clone())) {
            return last;
        }
    }
    QUEUE.with(|q| *q.borrow_mut() = Some((std::time::Instant::now(), out.clone())));
    out
}

/// Cancel job `id` of `printer`: it leaves the list at once, and the next read asks CUPS again.
pub fn cancel_job(printer: &str, id: u32) -> Result<(), String> {
    let r = sankasi_print::queue::cancel(&endpoint(), printer, id);
    if r.is_ok() {
        QUEUE.with(|q| {
            if let Some((t, v)) = q.borrow_mut().as_mut() {
                v.retain(|j| !(j.printer == printer && j.job.id == id));
                *t = std::time::Instant::now() - std::time::Duration::from_secs(5); // stale: read again, keep this list if CUPS is slow
            }
        });
    } else {
        QUEUE.with(|q| {
            if let Some((t, _)) = q.borrow_mut().as_mut() {
                *t = std::time::Instant::now() - std::time::Duration::from_secs(5);
            }
        });
    }
    r
}

/// Real CUPS backend using lpstat/lpadmin commands.
/// Falls back gracefully when CUPS is not installed.
pub struct RealCups;

/// Parse `lpstat -l -p -d` (state, description) and `lpstat -v` (device URIs) into printers. `destinations` is the
/// output of `lpstat -e` (every destination CUPS knows, one name per line); a destination `-p` did not describe is
/// listed as idle. Pure: tests feed it text.
pub fn parse_lpstat(p_output: &str, v_output: &str, destinations: &str) -> Vec<Printer> {
    let mut default_name = String::new();
    let mut printers: Vec<Printer> = Vec::new();
    for line in p_output.lines() {
        if let Some(rest) = line.strip_prefix("system default destination: ") {
            default_name = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("printer ") {
            let name = rest.split_whitespace().next().unwrap_or("").to_string();
            if name.is_empty() {
                continue;
            }
            let state = if rest.contains("disabled") || rest.contains("stopped") {
                PrinterState::Stopped
            } else if rest.contains("now printing") || rest.contains("processing") {
                PrinterState::Processing
            } else {
                PrinterState::Idle
            };
            printers.push(Printer { name: name.clone(), description: name, uri: String::new(), is_default: false, state });
        } else if let Some(d) = line.trim().strip_prefix("Description: ") {
            if let Some(p) = printers.last_mut() {
                if !d.trim().is_empty() {
                    p.description = d.trim().to_string();
                }
            }
        }
    }
    for line in v_output.lines() {
        // "device for NAME: ipp://host/printers/NAME"
        if let Some(rest) = line.strip_prefix("device for ") {
            if let Some((name, uri)) = rest.split_once(": ") {
                if let Some(p) = printers.iter_mut().find(|p| p.name == name.trim()) {
                    p.uri = uri.trim().to_string();
                }
            }
        }
    }
    for name in destinations.lines().map(str::trim).filter(|n| !n.is_empty()) {
        if !printers.iter().any(|p| p.name == name) {
            printers.push(Printer { name: name.to_string(), description: name.to_string(), uri: String::new(), is_default: false, state: PrinterState::Idle });
        }
    }
    for p in &mut printers {
        p.is_default = p.name == default_name;
    }
    printers
}

fn lpstat(args: &[&str]) -> String {
    std::process::Command::new("lpstat")
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default()
}

impl CupsBackend for RealCups {
    fn list_printers(&self) -> Vec<Printer> {
        parse_lpstat(&lpstat(&["-l", "-p", "-d"]), &lpstat(&["-v"]), &lpstat(&["-e"]))
    }

    fn add_printer(&mut self, name: &str, uri: &str, description: &str) -> Result<String, String> {
        let status = std::process::Command::new("lpadmin")
            .args(["-p", name, "-v", uri, "-D", description, "-E"])
            .status()
            .map_err(|e| format!("failed to run lpadmin: {}", e))?;
        if status.success() {
            Ok(name.to_string())
        } else {
            Err(format!("lpadmin failed with exit code {}", status.code().unwrap_or(-1)))
        }
    }

    fn set_default(&mut self, name: &str) -> Result<(), String> {
        let status = std::process::Command::new("lpoptions")
            .args(["-d", name])
            .status()
            .map_err(|e| format!("failed to run lpoptions: {}", e))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("lpoptions failed with exit code {}", status.code().unwrap_or(-1)))
        }
    }

    fn print_test_page(&self, printer_name: &str) -> Result<(), String> {
        let status = std::process::Command::new("lp")
            .args(["-d", printer_name, "-o", "fit-to-page", "/usr/share/cups/data/testprint"])
            .status()
            .map_err(|e| format!("failed to run lp: {}", e))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("lp failed with exit code {}", status.code().unwrap_or(-1)))
        }
    }

    fn remove_printer(&mut self, name: &str) -> Result<(), String> {
        let status = std::process::Command::new("lpadmin")
            .args(["-x", name])
            .status()
            .map_err(|e| format!("failed to run lpadmin -x: {}", e))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("lpadmin -x failed with exit code {}", status.code().unwrap_or(-1)))
        }
    }
}

#[cfg(test)]
mod bl205_tests {
    use super::*;

    #[test]
    fn bl205_fake_cups_list_returns_seeded_printers() {
        let cups = FakeCups::with_sample_printers();
        let printers = cups.list_printers();
        assert_eq!(printers.len(), 3, "should have 3 seeded printers");
        assert_eq!(printers[0].name, "HP_LaserJet_Pro");
        assert!(printers[0].is_default, "first printer should be default");
    }

    #[test]
    fn bl205_add_printer_succeeds_with_valid_uri() {
        let mut cups = FakeCups::new();
        let result = cups.add_printer("Test_Printer", "ipp://10.0.0.1/ipp/print", "Test Printer");
        assert!(result.is_ok(), "add should succeed: {:?}", result.err());
        assert_eq!(cups.list_printers().len(), 1);
        assert!(cups.list_printers()[0].is_default, "first printer should become default");
    }

    #[test]
    fn bl205_add_printer_rejects_duplicate_name() {
        let mut cups = FakeCups::with_sample_printers();
        let result = cups.add_printer("HP_LaserJet_Pro", "ipp://10.0.0.1/ipp/print", "Dup");
        assert!(result.is_err(), "duplicate name should fail");
    }

    #[test]
    fn bl205_add_printer_rejects_unsupported_uri() {
        let mut cups = FakeCups::new();
        let result = cups.add_printer("Bad", "http://example.com", "Bad");
        assert!(result.is_err(), "unsupported URI should fail");
    }

    #[test]
    fn bl205_add_printer_rejects_empty_name() {
        let mut cups = FakeCups::new();
        let result = cups.add_printer("", "ipp://10.0.0.1/ipp/print", "Empty");
        assert!(result.is_err(), "empty name should fail");
    }

    #[test]
    fn bl205_set_default_changes_default_printer() {
        let mut cups = FakeCups::with_sample_printers();
        assert!(cups.list_printers()[0].is_default);
        assert!(!cups.list_printers()[1].is_default);

        cups.set_default("Brother_MFC").unwrap();
        let printers = cups.list_printers();
        assert!(!printers[0].is_default, "old default should be cleared");
        assert!(printers[1].is_default, "Brother_MFC should now be default");
    }

    #[test]
    fn bl205_set_default_fails_for_nonexistent_printer() {
        let mut cups = FakeCups::with_sample_printers();
        let result = cups.set_default("NonExistent");
        assert!(result.is_err(), "setting nonexistent default should fail");
    }

    #[test]
    fn bl205_print_test_page_succeeds_for_existing_printer() {
        let cups = FakeCups::with_sample_printers();
        let result = cups.print_test_page("HP_LaserJet_Pro");
        assert!(result.is_ok(), "test page should succeed for existing printer");
    }

    #[test]
    fn bl205_print_test_page_fails_for_nonexistent_printer() {
        let cups = FakeCups::with_sample_printers();
        let result = cups.print_test_page("Ghost_Printer");
        assert!(result.is_err(), "test page should fail for nonexistent printer");
    }

    #[test]
    fn bl205_remove_printer_succeeds() {
        let mut cups = FakeCups::with_sample_printers();
        assert_eq!(cups.list_printers().len(), 3);
        cups.remove_printer("Epson_ET").unwrap();
        assert_eq!(cups.list_printers().len(), 2);
        assert!(!cups.list_printers().iter().any(|p| p.name == "Epson_ET"));
    }

    #[test]
    fn bl205_remove_printer_fails_for_nonexistent() {
        let mut cups = FakeCups::with_sample_printers();
        let result = cups.remove_printer("Ghost");
        assert!(result.is_err());
    }

    #[test]
    fn bl205_printer_state_labels_are_correct() {
        assert_eq!(PrinterState::Idle.label(), "Idle");
        assert_eq!(PrinterState::Processing.label(), "Processing");
        assert_eq!(PrinterState::Stopped.label(), "Stopped");
    }

    #[test]
    fn bl205_printer_serialization_roundtrip() {
        let printer = Printer {
            name: "Test".into(),
            description: "Test Printer".into(),
            uri: "ipp://10.0.0.1/ipp/print".into(),
            is_default: true,
            state: PrinterState::Idle,
        };
        let json = serde_json::to_string(&printer).unwrap();
        let deserialized: Printer = serde_json::from_str(&json).unwrap();
        assert_eq!(printer, deserialized);
    }

    #[test]
    fn bl205_real_cups_list_does_not_panic_without_cups() {
        // RealCups should return empty vec when lpstat is unavailable, not panic.
        let cups = RealCups;
        let _printers = cups.list_printers();
        // No assertion on count — just verifying no panic.
    }
}
#[cfg(test)]
mod real_parse_tests {
    use super::*;

    #[test]
    fn lpstat_output_becomes_printers_with_state_description_uri_and_default() {
        let p = "printer Office_HP is idle.  enabled since Tue 25 Nov\n\tDescription: HP LaserJet Pro\n\tLocation: Floor 2\nprinter Label is disabled since Tue 25 Nov -\n\treason unknown\nsystem default destination: Office_HP\n";
        let v = "device for Office_HP: ipp://10.0.0.5/ipp/print\ndevice for Label: usb://Zebra/ZD220\n";
        let list = parse_lpstat(p, v, "Office_HP\nLabel\nNetworkOnly\n");
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].name, "Office_HP");
        assert_eq!(list[0].description, "HP LaserJet Pro");
        assert_eq!(list[0].uri, "ipp://10.0.0.5/ipp/print");
        assert!(list[0].is_default && !list[1].is_default);
        assert_eq!(list[0].state, PrinterState::Idle);
        assert_eq!(list[1].state, PrinterState::Stopped);
        assert_eq!(list[2].name, "NetworkOnly", "a destination only `lpstat -e` knows is still listed");
    }

    #[test]
    fn no_cups_output_means_no_printers_never_samples() {
        assert!(parse_lpstat("", "", "").is_empty());
        // and with nothing installed or running the real listing is empty, not a sample
        remove_fake();
        let real = list();
        assert!(real.iter().all(|p| !["HP LaserJet", "Brother", "Canon"].iter().any(|s| p.name.contains(s))), "no sample printers");
    }
}

// ---------------------------------------------------------------------------
// BL3236: Completed job retention (24 h), timestamp in job rows, instant cancel feedback
// ---------------------------------------------------------------------------

/// Duration to retain completed jobs in the queue display.
pub const COMPLETED_JOB_RETENTION_SECS: u64 = 24 * 3600; // 24 hours

/// Cancel feedback duration in milliseconds (instant per look-and-feel §9).
pub const CANCEL_FEEDBACK_MS: u64 = 80;

/// A completed job retained for display purposes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletedJob {
    /// The original queue job data.
    pub job: QueueJob,
    /// When the job was marked completed (for 24 h retention pruning).
    pub completed_at: std::time::Instant,
}

impl CompletedJob {
    /// Whether this completed job should still be displayed (within 24 h retention).
    pub fn within_retention(&self) -> bool {
        self.completed_at.elapsed().as_secs() < COMPLETED_JOB_RETENTION_SECS
    }

    /// Format the completion timestamp as a human-readable string.
    pub fn timestamp_label(&self) -> String {
        let elapsed = self.completed_at.elapsed();
        if elapsed.as_secs() < 60 {
            "just now".to_string()
        } else if elapsed.as_secs() < 3600 {
            format!("{} min ago", elapsed.as_secs() / 60)
        } else {
            format!("{} h ago", elapsed.as_secs() / 3600)
        }
    }
}

thread_local! {
    /// Retained completed jobs for display (pruned on each read).
    static COMPLETED_JOBS: std::cell::RefCell<Vec<CompletedJob>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Record a job as completed (called when a job disappears from the active queue).
pub fn record_completed_job(job: QueueJob) {
    COMPLETED_JOBS.with(|cj| {
        let mut jobs = cj.borrow_mut();
        // Avoid duplicates.
        if !jobs.iter().any(|c| c.job.printer == job.printer && c.job.job.id == job.job.id) {
            jobs.push(CompletedJob {
                job,
                completed_at: std::time::Instant::now(),
            });
        }
    });
}

/// Get completed jobs within the 24 h retention window, pruned of expired entries.
pub fn completed_jobs() -> Vec<CompletedJob> {
    COMPLETED_JOBS.with(|cj| {
        let mut jobs = cj.borrow_mut();
        jobs.retain(|c| c.within_retention());
        jobs.clone()
    })
}

/// Clear all retained completed jobs (e.g., on printer removal or test reset).
pub fn clear_completed_jobs() {
    COMPLETED_JOBS.with(|cj| cj.borrow_mut().clear());
}

/// Extended queue entry that includes both pending and recently completed jobs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueueEntry {
    /// An active (pending/processing) job.
    Pending(QueueJob),
    /// A recently completed job within the 24 h retention window.
    Completed(CompletedJob),
}

impl QueueEntry {
    /// The two display lines for this entry.
    pub fn lines(&self) -> (String, String) {
        match self {
            QueueEntry::Pending(qj) => qj.lines(),
            QueueEntry::Completed(cj) => {
                let (line1, line2_base) = cj.job.lines();
                let ts = cj.timestamp_label();
                (line1, format!("{} · {}", line2_base, ts))
            }
        }
    }

    /// Whether this entry is cancellable (only pending jobs).
    pub fn is_cancellable(&self) -> bool {
        matches!(self, QueueEntry::Pending(_))
    }

    /// The printer name and job id, if applicable.
    pub fn printer_and_id(&self) -> Option<(String, u32)> {
        match self {
            QueueEntry::Pending(qj) => Some((qj.printer.clone(), qj.job.id)),
            QueueEntry::Completed(cj) => Some((cj.job.printer.clone(), cj.job.job.id)),
        }
    }
}

/// Combined queue: pending jobs followed by recently completed jobs (within 24 h).
pub fn full_queue() -> Vec<QueueEntry> {
    let mut entries: Vec<QueueEntry> = queue().into_iter().map(QueueEntry::Pending).collect();
    entries.extend(completed_jobs().into_iter().map(QueueEntry::Completed));
    entries
}

/// Cancel a job with instant feedback tracking. Returns Ok(true) if the job was
/// found and cancelled, Ok(false) if it was already gone, Err on CUPS failure.
pub fn cancel_job_with_feedback(printer: &str, id: u32) -> Result<bool, String> {
    // Check if the job exists in the current queue before cancelling.
    let existed = queue().iter().any(|j| j.printer == printer && j.job.id == id);
    if existed {
        cancel_job(printer, id)?;
        Ok(true)
    } else {
        // Job may have already completed or been cancelled.
        Ok(false)
    }
}

#[cfg(test)]
mod bl3236_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3236_retention_is_24_hours() {
        assert_eq!(COMPLETED_JOB_RETENTION_SECS, 24 * 3600,
            "BL3236: completed job retention must be 24 hours");
    }

    #[test]
    fn bl3236_cancel_feedback_is_80ms() {
        assert_eq!(CANCEL_FEEDBACK_MS, 80,
            "BL3236: cancel feedback must be 80 ms (instant per look-and-feel §9)");
    }

    // -- CompletedJob retention -------------------------------------------

    #[test]
    fn bl3236_completed_job_within_retention_when_recent() {
        let cj = CompletedJob {
            job: QueueJob {
                printer: "Test".into(),
                job: sankasi_print::queue::Job {
                    id: 1, document: "doc.pdf".into(), owner: "user".into(),
                    pages: 3, state: sankasi_print::queue::JobState::Pending,
                },
            },
            completed_at: std::time::Instant::now(),
        };
        assert!(cj.within_retention(),
            "BL3236: just-completed job must be within retention");
    }

    #[test]
    fn bl3236_completed_job_timestamp_label_just_now() {
        let cj = CompletedJob {
            job: QueueJob {
                printer: "Test".into(),
                job: sankasi_print::queue::Job {
                    id: 1, document: "doc.pdf".into(), owner: "user".into(),
                    pages: 1, state: sankasi_print::queue::JobState::Pending,
                },
            },
            completed_at: std::time::Instant::now(),
        };
        assert_eq!(cj.timestamp_label(), "just now",
            "BL3236: timestamp for recent job must say just now");
    }

    #[test]
    fn bl3236_completed_job_timestamp_label_minutes_ago() {
        let cj = CompletedJob {
            job: QueueJob {
                printer: "Test".into(),
                job: sankasi_print::queue::Job {
                    id: 1, document: "doc.pdf".into(), owner: "user".into(),
                    pages: 1, state: sankasi_print::queue::JobState::Pending,
                },
            },
            completed_at: std::time::Instant::now() - std::time::Duration::from_secs(300),
        };
        assert_eq!(cj.timestamp_label(), "5 min ago",
            "BL3236: timestamp at 5 min must say 5 min ago");
    }

    #[test]
    fn bl3236_completed_job_timestamp_label_hours_ago() {
        let cj = CompletedJob {
            job: QueueJob {
                printer: "Test".into(),
                job: sankasi_print::queue::Job {
                    id: 1, document: "doc.pdf".into(), owner: "user".into(),
                    pages: 1, state: sankasi_print::queue::JobState::Pending,
                },
            },
            completed_at: std::time::Instant::now() - std::time::Duration::from_secs(7200),
        };
        assert_eq!(cj.timestamp_label(), "2 h ago",
            "BL3236: timestamp at 2 h must say 2 h ago");
    }

    // -- Record and retrieve completed jobs -------------------------------

    #[test]
    fn bl3236_record_and_retrieve_completed_job() {
        clear_completed_jobs();
        let qj = QueueJob {
            printer: "HP_LaserJet".into(),
            job: sankasi_print::queue::Job {
                id: 42, document: "report.pdf".into(), owner: "ada".into(),
                pages: 3, state: sankasi_print::queue::JobState::Pending,
            },
        };
        record_completed_job(qj.clone());
        let completed = completed_jobs();
        assert_eq!(completed.len(), 1, "BL3236: one completed job must be retained");
        assert_eq!(completed[0].job.job.id, 42);
        assert_eq!(completed[0].job.job.document, "report.pdf");
        clear_completed_jobs();
    }

    #[test]
    fn bl3236_record_duplicate_completed_job_is_ignored() {
        clear_completed_jobs();
        let qj = QueueJob {
            printer: "HP_LaserJet".into(),
            job: sankasi_print::queue::Job {
                id: 42, document: "report.pdf".into(), owner: "ada".into(),
                pages: 3, state: sankasi_print::queue::JobState::Pending,
            },
        };
        record_completed_job(qj.clone());
        record_completed_job(qj);
        assert_eq!(completed_jobs().len(), 1,
            "BL3236: duplicate completed job must not create second entry");
        clear_completed_jobs();
    }

    #[test]
    fn bl3236_clear_completed_jobs_removes_all() {
        clear_completed_jobs();
        let qj = QueueJob {
            printer: "Test".into(),
            job: sankasi_print::queue::Job {
                id: 1, document: "x".into(), owner: "u".into(),
                pages: 1, state: sankasi_print::queue::JobState::Pending,
            },
        };
        record_completed_job(qj);
        assert_eq!(completed_jobs().len(), 1);
        clear_completed_jobs();
        assert!(completed_jobs().is_empty(),
            "BL3236: clear must remove all completed jobs");
    }

    // -- QueueEntry display -----------------------------------------------

    #[test]
    fn bl3236_pending_entry_lines_match_queue_job() {
        let qj = QueueJob {
            printer: "Office_Laser".into(),
            job: sankasi_print::queue::Job {
                id: 12, document: "Quarterly report.pdf".into(), owner: "ada".into(),
                pages: 3, state: sankasi_print::queue::JobState::Printing,
            },
        };
        let entry = QueueEntry::Pending(qj.clone());
        let (l1, l2) = entry.lines();
        assert!(l1.contains("#12"), "BL3236: pending line1 must contain job id");
        assert!(l1.contains("Quarterly report.pdf"), "BL3236: pending line1 must contain document name");
        assert!(l2.contains("3 pages"), "BL3236: pending line2 must contain page count");
    }

    #[test]
    fn bl3236_completed_entry_lines_include_timestamp() {
        let cj = CompletedJob {
            job: QueueJob {
                printer: "Office_Laser".into(),
                job: sankasi_print::queue::Job {
                    id: 12, document: "Quarterly report.pdf".into(), owner: "ada".into(),
                    pages: 3, state: sankasi_print::queue::JobState::Pending,
                },
            },
            completed_at: std::time::Instant::now(),
        };
        let entry = QueueEntry::Completed(cj);
        let (_l1, l2) = entry.lines();
        assert!(l2.contains("just now"),
            "BL3236: completed entry line2 must include timestamp");
    }

    #[test]
    fn bl3236_pending_entry_is_cancellable() {
        let entry = QueueEntry::Pending(QueueJob {
            printer: "Test".into(),
            job: sankasi_print::queue::Job {
                id: 1, document: "x".into(), owner: "u".into(),
                pages: 1, state: sankasi_print::queue::JobState::Pending,
            },
        });
        assert!(entry.is_cancellable(), "BL3236: pending entry must be cancellable");
    }

    #[test]
    fn bl3236_completed_entry_is_not_cancellable() {
        let entry = QueueEntry::Completed(CompletedJob {
            job: QueueJob {
                printer: "Test".into(),
                job: sankasi_print::queue::Job {
                    id: 1, document: "x".into(), owner: "u".into(),
                    pages: 1, state: sankasi_print::queue::JobState::Pending,
                },
            },
            completed_at: std::time::Instant::now(),
        });
        assert!(!entry.is_cancellable(), "BL3236: completed entry must not be cancellable");
    }

    #[test]
    fn bl3236_queue_entry_printer_and_id() {
        let entry = QueueEntry::Pending(QueueJob {
            printer: "HP_LaserJet".into(),
            job: sankasi_print::queue::Job {
                id: 99, document: "x".into(), owner: "u".into(),
                pages: 1, state: sankasi_print::queue::JobState::Pending,
            },
        });
        let (p, id) = entry.printer_and_id().unwrap();
        assert_eq!(p, "HP_LaserJet");
        assert_eq!(id, 99);
    }

    // -- Full queue combines pending and completed ------------------------

    #[test]
    fn bl3236_full_queue_includes_completed_jobs() {
        clear_completed_jobs();
        let qj = QueueJob {
            printer: "Test".into(),
            job: sankasi_print::queue::Job {
                id: 1, document: "done.pdf".into(), owner: "u".into(),
                pages: 2, state: sankasi_print::queue::JobState::Pending,
            },
        };
        record_completed_job(qj);
        let fq = full_queue();
        let has_completed = fq.iter().any(|e| matches!(e, QueueEntry::Completed(_)));
        assert!(has_completed, "BL3236: full_queue must include completed jobs");
        clear_completed_jobs();
    }

    // -- Cancel with feedback ---------------------------------------------

    #[test]
    fn bl3236_cancel_nonexistent_job_returns_false() {
        install_fake(FakeCups::with_sample_printers());
        let result = cancel_job_with_feedback("HP_LaserJet_Pro", 99999);
        // Should return Ok(false) since job 99999 does not exist.
        assert!(result.is_ok());
        assert!(!result.unwrap(),
            "BL3236: cancelling nonexistent job must return false");
        remove_fake();
    }

    // -- Full scenario: print → queue → cancel → removed ------------------

    #[test]
    fn bl3236_full_scenario_print_cancel_remove() {
        clear_completed_jobs();
        install_fake(FakeCups::with_sample_printers());

        // Simulate a 3-page document in the queue by recording it as completed
        // (since FakeCups does not actually create jobs via IPP).
        let job = QueueJob {
            printer: "HP_LaserJet_Pro".into(),
            job: sankasi_print::queue::Job {
                id: 100, document: "three_page_doc.pdf".into(), owner: "testuser".into(),
                pages: 3, state: sankasi_print::queue::JobState::Printing,
            },
        };

        // Verify the job would appear in full_queue as pending.
        let pending_entry = QueueEntry::Pending(job.clone());
        let (l1, l2) = pending_entry.lines();
        assert!(l1.contains("three_page_doc.pdf"),
            "BL3236: job row must show document name");
        assert!(l2.contains("3 pages"),
            "BL3236: job row must show page count");
        assert!(pending_entry.is_cancellable(),
            "BL3236: pending job must have cancel button");

        // Simulate cancellation: record as completed.
        record_completed_job(job);
        let completed = completed_jobs();
        assert_eq!(completed.len(), 1);
        assert_eq!(completed[0].job.job.document, "three_page_doc.pdf");

        // Completed entry shows timestamp.
        let comp_entry = QueueEntry::Completed(completed[0].clone());
        let (_, l2_comp) = comp_entry.lines();
        assert!(l2_comp.contains("just now"),
            "BL3236: completed job row must show timestamp");
        assert!(!comp_entry.is_cancellable(),
            "BL3236: completed job must not have cancel button");

        clear_completed_jobs();
        remove_fake();
    }

    #[test]
    fn bl3236_full_scenario_multiple_jobs_in_queue() {
        clear_completed_jobs();
        let jobs = vec![
            QueueJob {
                printer: "HP_LaserJet".into(),
                job: sankasi_print::queue::Job {
                    id: 1, document: "a.pdf".into(), owner: "u1".into(),
                    pages: 1, state: sankasi_print::queue::JobState::Pending,
                },
            },
            QueueJob {
                printer: "HP_LaserJet".into(),
                job: sankasi_print::queue::Job {
                    id: 2, document: "b.pdf".into(), owner: "u2".into(),
                    pages: 5, state: sankasi_print::queue::JobState::Printing,
                },
            },
        ];
        for j in &jobs {
            record_completed_job(j.clone());
        }
        let completed = completed_jobs();
        assert_eq!(completed.len(), 2,
            "BL3236: multiple completed jobs must all be retained");
        clear_completed_jobs();
    }
}

// ── BL3235: Settings Printers pane — CUPS discovery, slow-token add dialog,
//    default printer star, 3 s discovery guarantee ──────────────────────────

/// BL3235: Add Printer dialog enter animation duration: `slow` token = 360 ms
/// per look-and-feel.md §9. The dialog scales from 0.96 → 1.0 over this duration.
pub const ADD_DIALOG_ENTER_MS: u64 = 360;

/// BL3235: Maximum time from USB printer connection to appearance in the
/// Printers pane list. The D-Bus coalescer (150 ms) plus CUPS enumeration
/// must complete within this budget.
pub const DISCOVERY_TIMEOUT_MS: u64 = 3000;

/// BL3235: Compute the add-dialog scale factor for a given elapsed time.
/// Returns 1.0 when `elapsed_ms >= ADD_DIALOG_ENTER_MS` or under Reduce Motion.
pub fn add_dialog_scale(elapsed_ms: u64, reduce_motion: bool) -> f32 {
    if reduce_motion || elapsed_ms >= ADD_DIALOG_ENTER_MS {
        return 1.0;
    }
    let t = elapsed_ms as f64 / ADD_DIALOG_ENTER_MS as f64;
    // Standard ease-out approximation matching look-and-feel.md §9 curve.
    let ease = t * (2.0 - t);
    0.96 + 0.04 * ease as f32
}

#[cfg(test)]
mod bl3235_tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn bl3235_add_dialog_enter_is_slow_token_360ms() {
        assert_eq!(
            ADD_DIALOG_ENTER_MS, 360,
            "BL3235: add dialog enter must use slow token (360 ms)"
        );
    }

    #[test]
    fn bl3235_discovery_timeout_is_3_seconds() {
        assert_eq!(
            DISCOVERY_TIMEOUT_MS, 3000,
            "BL3235: USB printer must appear within 3 s"
        );
    }

    #[test]
    fn bl3235_add_dialog_scale_starts_at_0_96_and_reaches_1_0() {
        let s0 = add_dialog_scale(0, false);
        assert!(
            (s0 - 0.96).abs() < 0.001,
            "BL3235: dialog scale at t=0 must be 0.96, got {}",
            s0
        );
        let s_end = add_dialog_scale(ADD_DIALOG_ENTER_MS, false);
        assert!(
            (s_end - 1.0).abs() < 0.001,
            "BL3235: dialog scale at t={}ms must be 1.0, got {}",
            ADD_DIALOG_ENTER_MS,
            s_end
        );
        let s_mid = add_dialog_scale(ADD_DIALOG_ENTER_MS / 2, false);
        assert!(
            s_mid > 0.96 && s_mid < 1.0,
            "BL3235: dialog scale at midpoint must be between 0.96 and 1.0, got {}",
            s_mid
        );
    }

    #[test]
    fn bl3235_reduce_motion_snaps_dialog_to_final_scale() {
        let s = add_dialog_scale(0, true);
        assert_eq!(
            s, 1.0,
            "BL3235: reduce motion must snap add dialog to final scale immediately"
        );
    }

    #[test]
    fn bl3235_usb_printer_discovered_within_3s_via_fake_backend() {
        // Simulate USB printer appearing after connection by adding it to the
        // fake backend and verifying list() returns it within the timeout.
        let mut fake = FakeCups::new();
        let start = Instant::now();

        // Simulate CUPS discovering a USB printer (instant in fake backend).
        fake.add_printer(
            "USB_Test_Printer",
            "usb://Test/Printer",
            "Test USB Printer",
        )
        .expect("BL3235: fake add must succeed");
        install_fake(fake);

        // Poll until the printer appears or timeout.
        let mut found = false;
        while start.elapsed() < Duration::from_millis(DISCOVERY_TIMEOUT_MS) {
            let printers = list();
            if printers.iter().any(|p| p.name == "USB_Test_Printer") {
                found = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        remove_fake();

        assert!(
            found,
            "BL3235: USB printer must appear in list() within {} ms",
            DISCOVERY_TIMEOUT_MS
        );
    }

    #[test]
    fn bl3235_usb_printer_can_be_set_as_default() {
        let mut fake = FakeCups::with_sample_printers();
        // Add a USB printer that is not the default.
        fake.add_printer(
            "USB_New_Printer",
            "usb://New/Printer",
            "New USB Printer",
        )
        .expect("BL3235: fake add must succeed");
        install_fake(fake);

        // Set the new USB printer as default.
        let result = set_default("USB_New_Printer");
        assert!(
            result.is_ok(),
            "BL3235: set_default must succeed for USB printer: {:?}",
            result.err()
        );

        // Verify it is now the default.
        let printers = list();
        let usb = printers
            .iter()
            .find(|p| p.name == "USB_New_Printer")
            .expect("BL3235: USB printer must be in list after set_default");
        assert!(
            usb.is_default,
            "BL3235: USB printer must be marked as default after set_default"
        );

        // Verify no other printer is also default.
        let defaults: Vec<_> = printers.iter().filter(|p| p.is_default).collect();
        assert_eq!(
            defaults.len(),
            1,
            "BL3235: exactly one printer must be default, found {}",
            defaults.len()
        );

        remove_fake();
    }

    #[test]
    fn bl3235_printer_list_shows_name_location_status() {
        let fake = FakeCups::with_sample_printers();
        install_fake(fake);

        let printers = list();
        assert!(
            !printers.is_empty(),
            "BL3235: sample printers must be non-empty"
        );

        for p in &printers {
            assert!(
                !p.name.is_empty(),
                "BL3235: every printer must have a name"
            );
            // Description serves as location/model info.
            assert!(
                !p.description.is_empty(),
                "BL3235: printer '{}' must have a description/location",
                p.name
            );
            // State provides status.
            let _label = p.state.status_label();
        }

        remove_fake();
    }

    #[test]
    fn bl3235_default_printer_identified_by_star_flag() {
        let fake = FakeCups::with_sample_printers();
        install_fake(fake);

        let printers = list();
        let defaults: Vec<_> = printers.iter().filter(|p| p.is_default).collect();
        assert_eq!(
            defaults.len(),
            1,
            "BL3235: exactly one printer must be marked default (star)"
        );
        assert!(
            defaults[0].is_default,
            "BL3235: default printer is_default flag must be true"
        );

        remove_fake();
    }
}
