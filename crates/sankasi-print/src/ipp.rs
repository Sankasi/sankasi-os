//! A small IPP/1.1 (RFC 8010) encoder and decoder, and the HTTP/1.1 POST that carries it to CUPS (a Unix socket such as
//! /run/cups/cups.sock, or TCP such as localhost:631).
use std::io::{Read, Write};
use std::net::ToSocketAddrs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const OP_PRINT_JOB: u16 = 0x0002;
pub const OP_CANCEL_JOB: u16 = 0x0008;
pub const OP_GET_JOBS: u16 = 0x000A;
pub const OP_GET_PRINTER_ATTRIBUTES: u16 = 0x000B;
pub const OP_CUPS_GET_PRINTERS: u16 = 0x4002;

pub const TAG_OPERATION: u8 = 0x01;
pub const TAG_JOB: u8 = 0x02;
pub const TAG_END: u8 = 0x03;
pub const TAG_PRINTER: u8 = 0x04;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Integer(i32),
    Enum(i32),
    Boolean(bool),
    /// text, name, keyword, uri, charset, language, mime type
    Text(String),
    Raw(u8, Vec<u8>),
}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Text(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_int(&self) -> Option<i32> {
        match self {
            Value::Integer(i) | Value::Enum(i) => Some(*i),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribute {
    pub name: String,
    pub values: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub tag: u8,
    pub attrs: Vec<Attribute>,
}

impl Group {
    pub fn new(tag: u8) -> Group {
        Group { tag, attrs: vec![] }
    }
    pub fn with(mut self, name: &str, values: Vec<Value>) -> Group {
        self.attrs.push(Attribute { name: name.into(), values });
        self
    }
    pub fn get(&self, name: &str) -> Option<&Attribute> {
        self.attrs.iter().find(|a| a.name == name)
    }
    pub fn text(&self, name: &str) -> Option<String> {
        self.get(name)?.values.first()?.as_str().map(String::from)
    }
    pub fn int(&self, name: &str) -> Option<i32> {
        self.get(name)?.values.first()?.as_int()
    }
}

/// A request or a response: `code` is the operation id of a request and the status code of a response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub version: (u8, u8),
    pub code: u16,
    pub request_id: u32,
    pub groups: Vec<Group>,
    /// Document data that follows a Print-Job request.
    pub data: Vec<u8>,
}

fn value_tag(v: &Value) -> u8 {
    match v {
        Value::Integer(_) => 0x21,
        Value::Boolean(_) => 0x22,
        Value::Enum(_) => 0x23,
        Value::Text(_) => 0x44,
        Value::Raw(t, _) => *t,
    }
}

/// The value tag a text attribute is sent with: names, URIs, charsets and so on each have their own.
fn text_tag(name: &str) -> u8 {
    match name {
        "printer-uri" | "job-uri" => 0x45,
        "attributes-charset" => 0x47,
        "attributes-natural-language" => 0x48,
        "document-format" => 0x49,
        "requesting-user-name" | "job-name" | "document-name" | "printer-name" => 0x42,
        "printer-info" | "printer-location" | "printer-make-and-model" | "printer-state-message" => 0x41,
        _ => 0x44,
    }
}

impl Message {
    pub fn request(op: u16, request_id: u32) -> Message {
        Message { version: (1, 1), code: op, request_id, groups: vec![], data: vec![] }
    }

    /// The operation attributes every request starts with, then more.
    pub fn with_operation(mut self, extra: Vec<(&str, Value)>) -> Message {
        let mut g = Group::new(TAG_OPERATION)
            .with("attributes-charset", vec![Value::Text("utf-8".into())])
            .with("attributes-natural-language", vec![Value::Text("en".into())]);
        for (n, v) in extra {
            match g.attrs.iter_mut().find(|a| a.name == n) {
                Some(a) => a.values.push(v),
                None => g.attrs.push(Attribute { name: n.into(), values: vec![v] }),
            }
        }
        self.groups.push(g);
        self
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![self.version.0, self.version.1];
        out.extend_from_slice(&self.code.to_be_bytes());
        out.extend_from_slice(&self.request_id.to_be_bytes());
        for g in &self.groups {
            out.push(g.tag);
            for a in &g.attrs {
                for (i, v) in a.values.iter().enumerate() {
                    let tag = match v {
                        Value::Text(_) => text_tag(&a.name),
                        other => value_tag(other),
                    };
                    out.push(tag);
                    let name: &[u8] = if i == 0 { a.name.as_bytes() } else { b"" };
                    out.extend_from_slice(&(name.len() as u16).to_be_bytes());
                    out.extend_from_slice(name);
                    let bytes: Vec<u8> = match v {
                        Value::Integer(n) | Value::Enum(n) => n.to_be_bytes().to_vec(),
                        Value::Boolean(b) => vec![*b as u8],
                        Value::Text(s) => s.as_bytes().to_vec(),
                        Value::Raw(_, b) => b.clone(),
                    };
                    out.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
                    out.extend_from_slice(&bytes);
                }
            }
        }
        out.push(TAG_END);
        out.extend_from_slice(&self.data);
        out
    }

    pub fn decode(b: &[u8]) -> Result<Message, String> {
        if b.len() < 9 {
            return Err("an IPP message is at least 9 bytes".into());
        }
        let mut m = Message { version: (b[0], b[1]), code: u16::from_be_bytes([b[2], b[3]]), request_id: u32::from_be_bytes([b[4], b[5], b[6], b[7]]), groups: vec![], data: vec![] };
        let mut i = 8;
        let take = |i: &mut usize, n: usize| -> Result<&[u8], String> {
            let s = b.get(*i..*i + n).ok_or("the message ends inside an attribute")?;
            *i += n;
            Ok(s)
        };
        loop {
            let tag = *b.get(i).ok_or("the message has no end-of-attributes tag")?;
            i += 1;
            if tag == TAG_END {
                m.data = b[i..].to_vec();
                return Ok(m);
            }
            if tag <= 0x05 {
                m.groups.push(Group::new(tag));
                continue;
            }
            let nl = u16::from_be_bytes(take(&mut i, 2)?.try_into().unwrap()) as usize;
            let name = String::from_utf8_lossy(take(&mut i, nl)?).to_string();
            let vl = u16::from_be_bytes(take(&mut i, 2)?.try_into().unwrap()) as usize;
            let raw = take(&mut i, vl)?;
            let value = match tag {
                0x21 | 0x23 if raw.len() == 4 => {
                    let n = i32::from_be_bytes(raw.try_into().unwrap());
                    if tag == 0x21 { Value::Integer(n) } else { Value::Enum(n) }
                }
                0x22 if raw.len() == 1 => Value::Boolean(raw[0] != 0),
                0x41 | 0x42 | 0x44 | 0x45 | 0x47 | 0x48 | 0x49 => Value::Text(String::from_utf8_lossy(raw).to_string()),
                t => Value::Raw(t, raw.to_vec()),
            };
            let g = m.groups.last_mut().ok_or("an attribute before any group")?;
            if nl == 0 {
                g.attrs.last_mut().ok_or("an additional value with no attribute")?.values.push(value);
            } else {
                g.attrs.push(Attribute { name, values: vec![value] });
            }
        }
    }

    pub fn groups_of(&self, tag: u8) -> impl Iterator<Item = &Group> {
        self.groups.iter().filter(move |g| g.tag == tag)
    }
}

/// Where CUPS is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Endpoint {
    Unix(PathBuf),
    Tcp(String),
}

impl Endpoint {
    /// "unix:/run/cups/cups.sock" or "tcp:localhost:631" (what a process is told on its command line).
    pub fn parse(s: &str) -> Option<Endpoint> {
        if let Some(p) = s.strip_prefix("unix:") {
            Some(Endpoint::Unix(PathBuf::from(p)))
        } else {
            s.strip_prefix("tcp:").map(|a| Endpoint::Tcp(a.to_string()))
        }
    }

    pub fn to_arg(&self) -> String {
        match self {
            Endpoint::Unix(p) => format!("unix:{}", p.display()),
            Endpoint::Tcp(a) => format!("tcp:{a}"),
        }
    }

    /// The system's cupsd: its socket, else localhost:631.
    pub fn system() -> Endpoint {
        let s = PathBuf::from("/run/cups/cups.sock");
        if s.exists() { Endpoint::Unix(s) } else { Endpoint::Tcp("localhost:631".into()) }
    }
}

fn dechunk(mut b: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    while let Some(nl) = b.windows(2).position(|w| w == b"\r\n") {
        let len = usize::from_str_radix(String::from_utf8_lossy(&b[..nl]).split(';').next().unwrap_or("").trim(), 16).unwrap_or(0);
        b = &b[nl + 2..];
        if len == 0 || b.len() < len {
            break;
        }
        out.extend_from_slice(&b[..len]);
        b = b.get(len + 2..).unwrap_or(&[]);
    }
    out
}

trait Stream: Read + Write {}
impl<T: Read + Write> Stream for T {}

/// POST `req` to `path` on `endpoint` and decode the answer, all within `budget`.
pub fn send(endpoint: &Endpoint, path: &str, req: &Message, budget: Duration) -> Result<Message, String> {
    let deadline = Instant::now() + budget;
    let left = || deadline.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
    let mut stream: Box<dyn Stream> = match endpoint {
        Endpoint::Unix(p) => {
            let s = std::os::unix::net::UnixStream::connect(p).map_err(|e| format!("cannot reach CUPS at {}: {e}", p.display()))?;
            let _ = s.set_read_timeout(Some(left()));
            let _ = s.set_write_timeout(Some(left()));
            Box::new(s)
        }
        Endpoint::Tcp(addr) => {
            let a = addr.to_socket_addrs().map_err(|e| format!("cannot resolve {addr}: {e}"))?.next().ok_or_else(|| format!("no address for {addr}"))?;
            let s = std::net::TcpStream::connect_timeout(&a, left()).map_err(|e| format!("cannot reach CUPS at {addr}: {e}"))?;
            let _ = s.set_read_timeout(Some(left()));
            let _ = s.set_write_timeout(Some(left()));
            Box::new(s)
        }
    };
    let body = req.encode();
    let head = format!("POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(&body)).map_err(|e| format!("could not send to CUPS: {e}"))?;
    let mut resp = vec![];
    let mut buf = [0u8; 16384];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => resp.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => return Err("CUPS did not answer in time".into()),
            Err(e) => return Err(format!("could not read from CUPS: {e}")),
        }
        if Instant::now() > deadline {
            return Err("CUPS did not answer in time".into());
        }
    }
    let split = resp.windows(4).position(|w| w == b"\r\n\r\n").ok_or("CUPS sent no HTTP header")?;
    let head = String::from_utf8_lossy(&resp[..split]).to_string();
    let status_line = head.lines().next().unwrap_or("");
    if !status_line.contains(" 200") {
        return Err(format!("CUPS said: {status_line}"));
    }
    let body = &resp[split + 4..];
    let body = if head.to_ascii_lowercase().contains("transfer-encoding: chunked") { dechunk(body) } else { body.to_vec() };
    Message::decode(&body)
}
