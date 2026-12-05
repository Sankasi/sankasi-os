//! A fake CUPS for tests of anything that talks to `sankasi-print` (the build hosts have no cupsd): an IPP/1.1 server on a loopback port that
//! keeps printers in memory and answers CUPS-Get-Printers and Get-Printer-Attributes the way cupsd does.
use crate::ipp::{self, Endpoint, Group, Message, Value};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct FakePrinter {
    pub name: String,
    pub location: String,
    /// IPP printer-state: 3 idle, 4 processing, 5 stopped
    pub state: i32,
    /// PWG media name, e.g. na_letter_8.5x11in
    pub media: String,
    pub orientation: i32,
    /// PWG names the printer lists in media-supported; empty = it lists none
    pub media_supported: Vec<String>,
}

impl FakePrinter {
    pub fn with_media_supported(mut self, names: &[&str]) -> FakePrinter {
        self.media_supported = names.iter().map(|n| n.to_string()).collect();
        self
    }
}

/// A job the fake received (Print-Job): what it was called, who sent it, the document bytes and the job attributes.
#[derive(Clone, Debug)]
pub struct FakeJob {
    pub id: i32,
    pub printer: String,
    pub name: String,
    pub user: String,
    pub format: String,
    pub data: Vec<u8>,
    pub copies: Option<i32>,
    pub media: Option<String>,
    pub orientation: Option<i32>,
    /// (lower, upper) of each page-ranges value
    pub page_ranges: Vec<(i32, i32)>,
}

#[derive(Default)]
pub struct FakeCups {
    pub printers: Vec<FakePrinter>,
    pub jobs: Vec<FakeJob>,
    /// how long to hold every answer
    pub delay: Duration,
}

pub type Shared = Arc<Mutex<FakeCups>>;

pub fn printer(name: &str, location: &str, state: i32, media: &str, orientation: i32) -> FakePrinter {
    FakePrinter { name: name.into(), location: location.into(), state, media: media.into(), orientation, media_supported: vec![] }
}

fn answer(req: &Message, cups: &Shared) -> Message {
    let mut c = cups.lock().unwrap();
    let mut resp = Message::request(0, req.request_id).with_operation(vec![("status-message", Value::Text("successful-ok".into()))]);
    let uri = req.groups_of(ipp::TAG_OPERATION).next().and_then(|g| g.text("printer-uri")).unwrap_or_default();
    match req.code {
        ipp::OP_CUPS_GET_PRINTERS => {
            for p in &c.printers {
                resp.groups.push(
                    Group::new(ipp::TAG_PRINTER)
                        .with("printer-name", vec![Value::Text(p.name.clone())])
                        .with("printer-location", vec![Value::Text(p.location.clone())])
                        .with("printer-state", vec![Value::Enum(p.state)]),
                );
            }
        }
        ipp::OP_GET_PRINTER_ATTRIBUTES => match c.printers.iter().find(|p| uri.ends_with(&format!("/{}", p.name))) {
            Some(p) => resp.groups.push(
                Group::new(ipp::TAG_PRINTER)
                    .with("media-default", vec![Value::Text(p.media.clone())])
                    .with("orientation-requested-default", vec![Value::Enum(p.orientation)])
                    .with("copies-default", vec![Value::Integer(1)])
                    .with("media-supported", p.media_supported.iter().map(|m| Value::Text(m.clone())).collect())
                    .with("printer-state", vec![Value::Enum(p.state)]),
            ),
            None => resp.code = 0x0406,
        },
        ipp::OP_PRINT_JOB => {
            let op = |name: &str| req.groups_of(ipp::TAG_OPERATION).next().and_then(|g| g.text(name)).unwrap_or_default();
            let job_g = req.groups_of(ipp::TAG_JOB).next();
            let id = c.jobs.len() as i32 + 1;
            let job = FakeJob {
                id,
                printer: uri.rsplit('/').next().unwrap_or("").to_string(),
                name: op("job-name"),
                user: op("requesting-user-name"),
                format: op("document-format"),
                data: req.data.clone(),
                copies: job_g.and_then(|g| g.int("copies")),
                media: job_g.and_then(|g| g.text("media")),
                orientation: job_g.and_then(|g| g.int("orientation-requested")),
                page_ranges: job_g
                    .and_then(|g| g.get("page-ranges"))
                    .map(|a| {
                        a.values
                            .iter()
                            .filter_map(|v| match v {
                                Value::Raw(0x33, b) if b.len() == 8 => Some((i32::from_be_bytes(b[0..4].try_into().unwrap()), i32::from_be_bytes(b[4..8].try_into().unwrap()))),
                                _ => None,
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            };
            c.jobs.push(job);
            resp.groups.push(Group::new(ipp::TAG_JOB).with("job-id", vec![Value::Integer(id)]).with("job-state", vec![Value::Enum(3)]));
        }
        _ => resp.code = 0x0501,
    }
    resp
}

/// Serve `cups` on a loopback port; the endpoint to reach it.
pub fn serve(cups: Shared) -> Endpoint {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let cups = cups.clone();
            std::thread::spawn(move || {
                let mut buf = vec![];
                let mut tmp = [0u8; 8192];
                let end = loop {
                    let n = s.read(&mut tmp).unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break p;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..end]).to_string();
                let len: usize = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0))).unwrap_or(0);
                let mut body = buf[end + 4..].to_vec();
                while body.len() < len {
                    let n = s.read(&mut tmp).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    body.extend_from_slice(&tmp[..n]);
                }
                let delay = cups.lock().unwrap().delay;
                std::thread::sleep(delay);
                let Ok(req) = Message::decode(&body) else { return };
                let out = answer(&req, &cups).encode();
                let mut r = format!("HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", out.len()).into_bytes();
                r.extend_from_slice(&out);
                let _ = s.write_all(&r);
            });
        }
    });
    Endpoint::Tcp(addr)
}
