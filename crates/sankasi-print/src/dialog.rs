//! The print dialog's model (BL2471, BL2474): which printers CUPS has (found within a budget of 2 s), what each shows (name, location,
//! status), the paper size and orientation the selected one defaults to, and whether Print is allowed. It draws nothing.
use crate::ipp::{self, Endpoint, Message, Value};
use crate::ppd;
use std::time::{Duration, Instant};

/// The dialog's own budget for finding the printers.
pub const DISCOVERY_BUDGET: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrinterStatus {
    Idle,
    Processing,
    Stopped,
}

impl PrinterStatus {
    fn from_ipp(state: i32) -> PrinterStatus {
        match state {
            4 => PrinterStatus::Processing,
            5 => PrinterStatus::Stopped,
            _ => PrinterStatus::Idle,
        }
    }
    /// The name of the status icon the row shows (an icon-theme name; the theme draws it).
    pub fn icon(self) -> &'static str {
        match self {
            PrinterStatus::Idle => "printer-ok",
            PrinterStatus::Processing => "printer-busy",
            PrinterStatus::Stopped => "printer-error",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            PrinterStatus::Idle => "Ready",
            PrinterStatus::Processing => "Printing",
            PrinterStatus::Stopped => "Stopped",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrinterEntry {
    /// The CUPS queue name.
    pub name: String,
    pub location: String,
    pub status: PrinterStatus,
    pub is_default: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobSettings {
    /// The paper size as read ("Letter", "A4").
    pub media: String,
    /// IPP `orientation-requested`: 3 portrait, 4 landscape.
    pub orientation_requested: u32,
    pub copies: u32,
    /// The paper sizes the printer lists in IPP `media-supported` (labels as media_label gives them); empty when it did not say.
    pub media_supported: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Discovery {
    Ready,
    /// CUPS has no printer.
    Empty,
    /// CUPS did not answer in time, or at all.
    Unavailable(String),
}

/// What the dialog shows when there is no printer: an icon, a heading and the one primary action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmptyState {
    pub icon: &'static str,
    pub heading: &'static str,
    pub primary: &'static str,
}

pub struct PrintDialog {
    endpoint: Endpoint,
    pub printers: Vec<PrinterEntry>,
    pub selected: Option<usize>,
    pub settings: Option<JobSettings>,
    pub discovery: Discovery,
    /// How long opening took.
    pub opened_in: Duration,
}

fn printer_uri(name: &str) -> Value {
    Value::Text(format!("ipp://localhost/printers/{name}"))
}

fn fetch_printers(endpoint: &Endpoint, budget: Duration) -> Result<Vec<PrinterEntry>, String> {
    let req = Message::request(ipp::OP_CUPS_GET_PRINTERS, 1).with_operation(vec![
        ("requested-attributes", Value::Text("printer-name".into())),
        ("requested-attributes", Value::Text("printer-location".into())),
        ("requested-attributes", Value::Text("printer-state".into())),
        ("requested-attributes", Value::Text("printer-is-shared".into())),
        ("requested-attributes", Value::Text("printer-type".into())),
    ]);
    let resp = ipp::send(endpoint, "/", &req, budget)?;
    if resp.code >= 0x0400 {
        return Err(format!("CUPS refused the printer list (status {:#06x})", resp.code));
    }
    let mut out: Vec<PrinterEntry> = resp
        .groups_of(ipp::TAG_PRINTER)
        .filter_map(|g| {
            Some(PrinterEntry {
                name: g.text("printer-name")?,
                location: g.text("printer-location").unwrap_or_default(),
                status: PrinterStatus::from_ipp(g.int("printer-state").unwrap_or(3)),
                is_default: false,
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

impl PrintDialog {
    /// Open the dialog: find the printers (within [`DISCOVERY_BUDGET`]) and select the first one that is ready.
    pub fn open(endpoint: Endpoint) -> PrintDialog {
        Self::open_within(endpoint, DISCOVERY_BUDGET)
    }

    pub fn open_within(endpoint: Endpoint, budget: Duration) -> PrintDialog {
        let started = Instant::now();
        let mut d = PrintDialog { endpoint, printers: vec![], selected: None, settings: None, discovery: Discovery::Ready, opened_in: Duration::ZERO };
        match fetch_printers(&d.endpoint, budget) {
            Ok(list) if list.is_empty() => d.discovery = Discovery::Empty,
            Ok(list) => {
                d.printers = list;
                let first = d.printers.iter().position(|p| p.status != PrinterStatus::Stopped).unwrap_or(0);
                let left = budget.saturating_sub(started.elapsed()).max(Duration::from_millis(200));
                d.select_within(first, left);
            }
            Err(e) => d.discovery = Discovery::Unavailable(e),
        }
        d.opened_in = started.elapsed();
        d
    }

    /// Select printer `i`: paper size and orientation become what that printer defaults to.
    pub fn select(&mut self, i: usize) {
        self.select_within(i, Duration::from_secs(2));
    }

    fn select_within(&mut self, i: usize, budget: Duration) {
        let Some(p) = self.printers.get(i) else { return };
        self.selected = Some(i);
        let req = Message::request(ipp::OP_GET_PRINTER_ATTRIBUTES, 2).with_operation(vec![
            ("printer-uri", printer_uri(&p.name)),
            ("requested-attributes", Value::Text("media-default".into())),
            ("requested-attributes", Value::Text("media-supported".into())),
            ("requested-attributes", Value::Text("orientation-requested-default".into())),
            ("requested-attributes", Value::Text("copies-default".into())),
            ("requested-attributes", Value::Text("printer-state".into())),
        ]);
        let path = format!("/printers/{}", p.name);
        let attrs = ipp::send(&self.endpoint, &path, &req, budget).ok().and_then(|m| m.groups_of(ipp::TAG_PRINTER).next().cloned());
        let media = attrs.as_ref().and_then(|g| g.text("media-default")).map(|m| ppd::media_label(&m)).unwrap_or_else(|| "Letter".into());
        let orientation = attrs.as_ref().and_then(|g| g.int("orientation-requested-default")).map(|n| n as u32).unwrap_or(ppd::PORTRAIT);
        let copies = attrs.as_ref().and_then(|g| g.int("copies-default")).map(|n| n.max(1) as u32).unwrap_or(1);
        // a size list of the printer's own, without the custom ranges and without repeats
        let mut media_supported: Vec<String> = vec![];
        for v in attrs.as_ref().and_then(|g| g.get("media-supported")).map(|a| a.values.as_slice()).unwrap_or(&[]) {
            if let Some(name) = v.as_str().filter(|n| !n.starts_with("custom_") && !n.is_empty()) {
                let label = ppd::media_label(name);
                if !media_supported.contains(&label) {
                    media_supported.push(label);
                }
            }
        }
        self.settings = Some(JobSettings { media, orientation_requested: orientation, copies, media_supported });
    }

    /// The CUPS this dialog talks to.
    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// Ask CUPS again (Retry, or the list after a printer was added): a fresh dialog on the same CUPS within a fresh budget.
    pub fn reopen(&self) -> PrintDialog {
        PrintDialog::open(self.endpoint.clone())
    }

    /// The empty state to show instead of the list: when CUPS answered and has no printer.
    pub fn empty_state(&self) -> Option<EmptyState> {
        matches!(self.discovery, Discovery::Empty).then_some(EmptyState { icon: "printer", heading: "No printers added", primary: "Add Printer" })
    }

    /// Whether Print can be pressed: a printer is chosen and it is not stopped.
    pub fn print_enabled(&self) -> bool {
        self.selected.and_then(|i| self.printers.get(i)).is_some_and(|p| p.status != PrinterStatus::Stopped)
    }

    /// BL2999: construct a PrintDialog for headless tests without a real CUPS endpoint.
    pub fn for_test(discovery: Discovery, printers: Vec<PrinterEntry>, selected: Option<usize>) -> Self {
        Self {
            endpoint: Endpoint::Unix("/dev/null".into()),
            printers,
            selected,
            settings: None,
            discovery,
            opened_in: Duration::ZERO,
        }
    }
}
