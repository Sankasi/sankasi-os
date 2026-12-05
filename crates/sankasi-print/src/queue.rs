//! The print queue's model (BL2472): the jobs CUPS has not finished, each with id, document name, owner, pages and a state; and
//! cancelling one.
use crate::ipp::{self, Endpoint, Message, Value};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobState {
    Pending,
    Printing,
    Held,
    Error,
}

impl JobState {
    pub fn label(self) -> &'static str {
        match self {
            JobState::Pending => "Pending",
            JobState::Printing => "Printing",
            JobState::Held => "Held",
            JobState::Error => "Error",
        }
    }
    /// IPP job-state: 3 pending, 4 pending-held, 5 processing, 6 processing-stopped, 7 canceled, 8 aborted, 9 completed.
    fn from_ipp(n: i32) -> Option<JobState> {
        match n {
            3 => Some(JobState::Pending),
            4 => Some(JobState::Held),
            5 => Some(JobState::Printing),
            6 | 8 => Some(JobState::Error),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub id: u32,
    pub document: String,
    pub owner: String,
    pub pages: u32,
    pub state: JobState,
}

const BUDGET: Duration = Duration::from_secs(1);

fn printer_uri(printer: &str) -> Value {
    Value::Text(format!("ipp://localhost/printers/{printer}"))
}

/// The jobs of `printer` that are not finished, oldest first.
pub fn jobs(endpoint: &Endpoint, printer: &str) -> Result<Vec<Job>, String> {
    let req = Message::request(ipp::OP_GET_JOBS, 3).with_operation(vec![
        ("printer-uri", printer_uri(printer)),
        ("which-jobs", Value::Text("not-completed".into())),
        ("requested-attributes", Value::Text("job-id".into())),
        ("requested-attributes", Value::Text("job-name".into())),
        ("requested-attributes", Value::Text("job-originating-user-name".into())),
        ("requested-attributes", Value::Text("job-state".into())),
        ("requested-attributes", Value::Text("job-impressions".into())),
        ("requested-attributes", Value::Text("job-media-sheets".into())),
    ]);
    let resp = ipp::send(endpoint, &format!("/printers/{printer}"), &req, BUDGET)?;
    if resp.code >= 0x0400 {
        return Err(format!("CUPS refused the job list (status {:#06x})", resp.code));
    }
    let mut out: Vec<Job> = resp
        .groups_of(ipp::TAG_JOB)
        .filter_map(|g| {
            Some(Job {
                id: g.int("job-id")? as u32,
                document: g.text("job-name").unwrap_or_default(),
                owner: g.text("job-originating-user-name").unwrap_or_default(),
                pages: g.int("job-impressions").or_else(|| g.int("job-media-sheets")).unwrap_or(0).max(0) as u32,
                state: JobState::from_ipp(g.int("job-state")?)?,
            })
        })
        .collect();
    out.sort_by_key(|j| j.id);
    Ok(out)
}

/// Cancel a job.
pub fn cancel(endpoint: &Endpoint, printer: &str, id: u32) -> Result<(), String> {
    let req = Message::request(ipp::OP_CANCEL_JOB, 4).with_operation(vec![("printer-uri", printer_uri(printer)), ("job-id", Value::Integer(id as i32))]);
    let resp = ipp::send(endpoint, &format!("/printers/{printer}"), &req, BUDGET)?;
    if resp.code >= 0x0400 {
        return Err(format!("CUPS would not cancel job {id} (status {:#06x})", resp.code));
    }
    Ok(())
}

/// What a job is printed with: the choices of the print dialog, as IPP job attributes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobOptions {
    pub copies: Option<u32>,
    /// the paper size as the person reads it ("A4", "Letter"): sent as the PWG media name
    pub media: Option<String>,
    /// IPP orientation-requested: 3 portrait, 4 landscape
    pub orientation_requested: Option<u32>,
    /// "1-3, 7"
    pub page_ranges: Option<String>,
}

/// "A4" -> "iso_a4_210x297mm" (names the table does not know are sent as they are).
pub fn media_pwg(label: &str) -> String {
    let known = [
        ("Letter", "na_letter_8.5x11in"),
        ("Legal", "na_legal_8.5x14in"),
        ("Executive", "na_executive_7.25x10.5in"),
        ("Tabloid", "na_ledger_11x17in"),
        ("A3", "iso_a3_297x420mm"),
        ("A4", "iso_a4_210x297mm"),
        ("A5", "iso_a5_148x210mm"),
        ("A6", "iso_a6_105x148mm"),
        ("B5", "iso_b5_176x250mm"),
        ("Envelope DL", "iso_dl_110x220mm"),
    ];
    known.iter().find(|(k, _)| *k == label).map(|(_, v)| v.to_string()).unwrap_or_else(|| label.to_string())
}

/// "1-3, 7" as IPP rangeOfInteger values (lower, upper); None when it is not a list of pages.
pub fn page_ranges(text: &str) -> Option<Vec<(i32, i32)>> {
    let mut out = vec![];
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = match part.split_once(|c| c == '-' || c == '\u{2013}') {
            Some((a, b)) => (a.trim().parse::<i32>().ok()?, b.trim().parse::<i32>().ok()?),
            None => {
                let n = part.parse::<i32>().ok()?;
                (n, n)
            }
        };
        if a < 1 || b < a {
            return None;
        }
        out.push((a, b));
    }
    if out.is_empty() { None } else { Some(out) }
}

/// Submit a document (a job of `pages` impressions is the fake server's business; real CUPS counts them itself).
pub fn submit(endpoint: &Endpoint, printer: &str, user: &str, name: &str, data: Vec<u8>) -> Result<u32, String> {
    submit_with(endpoint, printer, user, name, data, &JobOptions::default())
}

/// [`submit`] with the dialog's choices as job attributes (copies, media, orientation-requested, page-ranges). A document that starts
/// with `%PDF` is sent as application/pdf.
pub fn submit_with(endpoint: &Endpoint, printer: &str, user: &str, name: &str, data: Vec<u8>, o: &JobOptions) -> Result<u32, String> {
    let format = if data.starts_with(b"%PDF") { "application/pdf" } else { "application/octet-stream" };
    let mut req = Message::request(ipp::OP_PRINT_JOB, 5).with_operation(vec![
        ("printer-uri", printer_uri(printer)),
        ("requesting-user-name", Value::Text(user.into())),
        ("job-name", Value::Text(name.into())),
        ("document-format", Value::Text(format.into())),
    ]);
    let mut job = ipp::Group::new(ipp::TAG_JOB);
    if let Some(n) = o.copies {
        job = job.with("copies", vec![Value::Integer(n.max(1) as i32)]);
    }
    if let Some(m) = &o.media {
        job = job.with("media", vec![Value::Text(media_pwg(m))]);
    }
    if let Some(n) = o.orientation_requested {
        job = job.with("orientation-requested", vec![Value::Enum(n as i32)]);
    }
    if let Some(ranges) = o.page_ranges.as_deref().and_then(page_ranges) {
        let vals = ranges.into_iter().map(|(a, b)| Value::Raw(0x33, [a.to_be_bytes(), b.to_be_bytes()].concat())).collect();
        job = job.with("page-ranges", vals);
    }
    if !job.attrs.is_empty() {
        req.groups.push(job);
    }
    req.data = data;
    let resp = ipp::send(endpoint, &format!("/printers/{printer}"), &req, BUDGET)?;
    if resp.code >= 0x0400 {
        return Err(format!("CUPS refused the job (status {:#06x})", resp.code));
    }
    let id = resp.groups_of(ipp::TAG_JOB).next().and_then(|g| g.int("job-id")).map(|n| n as u32);
    id.ok_or_else(|| "CUPS did not say the job's id".to_string())
}
