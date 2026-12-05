//! Extractor pool (docs/design/files-browser-ux.txt p.17): text and metadata are pulled out of PDF, Office
//! (docx, xlsx, pptx, odt) and JPEG EXIF in sandboxed worker processes (no network, 256 MB, 5 s per file). A
//! crash, a timeout or a malformed file marks that file "not extracted" and never takes the index down.
use crate::sandbox::{run_sandboxed, Failure, Limits};
use crate::store::Store;
use crate::Result;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Extensions the pool handles.
pub const EXTENSIONS: [&str; 11] = ["pdf", "docx", "xlsx", "pptx", "odt", "jpg", "jpeg", "tiff", "png", "bmp", "gif"];

/// Image extensions eligible for OCR (no embedded text layer).
const OCR_IMAGE_EXTENSIONS: [&str; 6] = ["jpg", "jpeg", "tiff", "png", "bmp", "gif"];

/// Maximum input file size for OCR (25 MB per spec).
const OCR_MAX_INPUT_BYTES: u64 = 25 << 20;

pub fn handles(path: &Path) -> bool {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).is_some_and(|e| EXTENSIONS.contains(&e.as_str()))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Extracted {
    pub text: String,
    /// Metadata as (name, value): title, author, camera make and model, date taken ...
    pub meta: Vec<(String, String)>,
}

impl Extracted {
    /// Text plus metadata values, the string that goes into the full-text index.
    pub fn searchable(&self) -> String {
        let mut s = self.text.clone();
        for (k, v) in &self.meta {
            s.push_str(&format!("\n{k}: {v}"));
        }
        s
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtractError {
    Timeout,
    TooLarge,
    Crashed(String),
    Malformed(String),
}

impl ExtractError {
    pub fn reason(&self) -> String {
        match self {
            ExtractError::Timeout => "timed out".into(),
            ExtractError::TooLarge => "too large".into(),
            ExtractError::Crashed(m) => format!("worker failed ({m})"),
            ExtractError::Malformed(m) => format!("malformed ({m})"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct PoolConfig {
    /// Workers running at once.
    pub workers: usize,
    pub timeout_ms: u64,
    pub memory_bytes: u64,
    /// Optional OCR of images through `tesseract`. Off by default.
    pub ocr: bool,
    pub max_text_bytes: usize,
}

impl Default for PoolConfig {
    fn default() -> Self {
        PoolConfig { workers: 2, timeout_ms: 5_000, memory_bytes: 256 << 20, ocr: false, max_text_bytes: 1 << 20 }
    }
}

pub struct ExtractorPool {
    cfg: PoolConfig,
}

impl ExtractorPool {
    pub fn new(cfg: PoolConfig) -> Self {
        ExtractorPool { cfg }
    }

    pub fn config(&self) -> &PoolConfig {
        &self.cfg
    }

    /// Extract one file in a sandboxed worker. When OCR is enabled and the
    /// file is an image, the worker runs with exec permission so tesseract
    /// can be invoked inside the sandbox.
    pub fn extract(&self, path: &Path) -> std::result::Result<Extracted, ExtractError> {
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let needs_ocr = self.cfg.ocr && OCR_IMAGE_EXTENSIONS.contains(&ext.as_str());
        if needs_ocr {
            self.run_with_exec(path, |p| ocr_image(p))
        } else {
            self.run(path, |p| extract_in_worker(p))
        }
    }

    /// Run an arbitrary extraction function in a worker (the real one, or a test's misbehaving one).
    pub fn run(&self, path: &Path, job: impl FnOnce(&Path) -> std::result::Result<Extracted, String>) -> std::result::Result<Extracted, ExtractError> {
        self.run_inner(path, job, false)
    }

    /// Like `run` but allows execve in the sandbox (for OCR via tesseract).
    fn run_with_exec(&self, path: &Path, job: impl FnOnce(&Path) -> std::result::Result<Extracted, String>) -> std::result::Result<Extracted, ExtractError> {
        self.run_inner(path, job, true)
    }

    fn run_inner(&self, path: &Path, job: impl FnOnce(&Path) -> std::result::Result<Extracted, String>, allow_exec: bool) -> std::result::Result<Extracted, ExtractError> {
        let limits = Limits { memory_bytes: self.cfg.memory_bytes, timeout_ms: self.cfg.timeout_ms, max_output: self.cfg.max_text_bytes * 2 + (1 << 16), allow_exec };
        let (p, max) = (path.to_path_buf(), self.cfg.max_text_bytes);
        let bytes = run_sandboxed(&limits, move || encode(job(&p), max)).map_err(|f| match f {
            Failure::Timeout => ExtractError::Timeout,
            Failure::TooLarge => ExtractError::TooLarge,
            Failure::Crashed(m) | Failure::Spawn(m) => ExtractError::Crashed(m),
        })?;
        decode(&bytes)
    }

    /// Extract many files, `workers` at a time. Results come back in input order.
    pub fn extract_batch(&self, paths: &[PathBuf]) -> Vec<(PathBuf, std::result::Result<Extracted, ExtractError>)> {
        let mut out: Vec<Option<std::result::Result<Extracted, ExtractError>>> = vec![None; paths.len()];
        let next = std::sync::atomic::AtomicUsize::new(0);
        let results = std::sync::Mutex::new(&mut out);
        std::thread::scope(|s| {
            for _ in 0..self.cfg.workers.max(1) {
                s.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(p) = paths.get(i) else { break };
                    let r = self.extract(p);
                    if let Ok(mut g) = results.lock() {
                        g[i] = Some(r);
                    }
                });
            }
        });
        paths.iter().cloned().zip(out.into_iter().map(|r| r.unwrap_or(Err(ExtractError::Crashed("not run".into()))))).collect()
    }
}

fn encode(r: std::result::Result<Extracted, String>, max_text: usize) -> Vec<u8> {
    match r {
        Ok(mut e) => {
            if e.text.len() > max_text {
                let mut cut = max_text;
                while !e.text.is_char_boundary(cut) {
                    cut -= 1;
                }
                e.text.truncate(cut);
            }
            let mut s = String::from("OK\n");
            for (k, v) in &e.meta {
                s.push_str(&format!("{}\t{}\n", k.replace(['\t', '\n'], " "), v.replace(['\t', '\n'], " ")));
            }
            s.push_str("\u{1}\n");
            s.push_str(&e.text);
            s.into_bytes()
        }
        Err(m) => format!("ERR\n{m}").into_bytes(),
    }
}

fn decode(b: &[u8]) -> std::result::Result<Extracted, ExtractError> {
    let s = String::from_utf8_lossy(b);
    if let Some(m) = s.strip_prefix("ERR\n") {
        return Err(ExtractError::Malformed(m.to_string()));
    }
    let body = s.strip_prefix("OK\n").ok_or_else(|| ExtractError::Crashed("empty worker result".into()))?;
    let (head, text) = body.split_once("\u{1}\n").unwrap_or((body, ""));
    let meta = head.lines().filter_map(|l| l.split_once('\t')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    Ok(Extracted { text: text.to_string(), meta })
}

// ---- format readers (run inside the worker) -------------------------------------------------------

/// Pick the reader by extension.
pub fn extract_in_worker(path: &Path) -> std::result::Result<Extracted, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "pdf" => extract_pdf(path),
        "docx" | "xlsx" | "pptx" | "odt" => extract_office(path, &ext),
        "jpg" | "jpeg" | "tiff" => extract_exif(path),
        "png" | "bmp" | "gif" => Err("image requires OCR".into()),
        _ => Err("unsupported type".into()),
    }
}

/// Check whether the local tesseract binary is available.
pub fn tesseract_available() -> bool {
    std::process::Command::new("tesseract")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// OCR an image file through the local tesseract binary. Runs inside the
/// sandboxed worker with exec permission. Returns the recognised text
/// tagged with a "recognised text" metadata marker so downstream UI can
/// distinguish OCR output from embedded text.
///
/// Fails with a clear reason when tesseract is missing or the input
/// exceeds the 25 MB cap.
pub fn ocr_image(path: &Path) -> std::result::Result<Extracted, String> {
    // Enforce 25 MB input cap before spawning tesseract.
    let meta = std::fs::metadata(path).map_err(|e| format!("cannot stat image: {e}"))?;
    if meta.len() > OCR_MAX_INPUT_BYTES {
        return Err(format!(
            "image too large for OCR ({} bytes, max {})",
            meta.len(),
            OCR_MAX_INPUT_BYTES
        ));
    }

    // Verify tesseract is reachable inside the sandbox.
    let check = std::process::Command::new("tesseract")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    match check {
        Ok(s) if s.success() => {}
        Ok(_) => return Err("tesseract exited with error".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err("OCR engine not installed: tesseract binary not found".into());
        }
        Err(e) => return Err(format!("cannot run tesseract: {e}")),
    }

    // Run tesseract: output to stdout as plain text (txt format).
    let out = std::process::Command::new("tesseract")
        .arg(path)
        .arg("stdout")
        .arg("-l")
        .arg("eng")
        .arg("--psm")
        .arg("3")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .output()
        .map_err(|e| format!("tesseract failed: {e}"))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("tesseract error: {}", stderr.trim()));
    }

    let text = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");

    if text.is_empty() {
        return Err("OCR produced no text".into());
    }

    Ok(Extracted {
        text,
        meta: vec![("source".to_string(), "recognised text".to_string())],
    })
}

fn read_capped(path: &Path, cap: u64) -> std::result::Result<Vec<u8>, String> {
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut buf = vec![];
    f.take(cap).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    hay.get(from..)?.windows(needle.len()).position(|w| w == needle).map(|i| i + from)
}

/// Literal and hex strings of a content stream's text operators, in order.
fn pdf_text_from_content(c: &[u8], out: &mut String) {
    let mut i = 0;
    let mut pending: Vec<u8> = vec![];
    let flush = |pending: &mut Vec<u8>, out: &mut String| {
        if !pending.is_empty() {
            out.push_str(&String::from_utf8_lossy(pending));
            pending.clear();
        }
    };
    while i < c.len() {
        match c[i] {
            b'(' => {
                let mut depth = 1;
                i += 1;
                while i < c.len() && depth > 0 {
                    match c[i] {
                        b'\\' if i + 1 < c.len() => {
                            i += 1;
                            match c[i] {
                                b'n' => pending.push(b'\n'),
                                b'r' | b't' => pending.push(b' '),
                                b'0'..=b'7' => {
                                    let mut v = 0u32;
                                    let mut n = 0;
                                    while n < 3 && i < c.len() && (b'0'..=b'7').contains(&c[i]) {
                                        v = v * 8 + (c[i] - b'0') as u32;
                                        i += 1;
                                        n += 1;
                                    }
                                    i -= 1;
                                    pending.push(v as u8);
                                }
                                other => pending.push(other),
                            }
                        }
                        b'(' => {
                            depth += 1;
                            pending.push(b'(');
                        }
                        b')' => {
                            depth -= 1;
                            if depth > 0 {
                                pending.push(b')');
                            }
                        }
                        ch => pending.push(ch),
                    }
                    i += 1;
                }
            }
            b'<' if c.get(i + 1) != Some(&b'<') => {
                let end = c[i..].iter().position(|b| *b == b'>').map(|p| p + i).unwrap_or(c.len());
                let hex: Vec<u8> = c[i + 1..end].iter().copied().filter(|b| b.is_ascii_hexdigit()).collect();
                for pair in hex.chunks(2) {
                    let s = std::str::from_utf8(pair).unwrap_or("0");
                    if let Ok(v) = u8::from_str_radix(s, 16) {
                        pending.push(v);
                    }
                }
                i = end + 1;
            }
            b'T' if matches!(c.get(i + 1), Some(b'j') | Some(b'J') | Some(b'*') | Some(b'd') | Some(b'D')) => {
                flush(&mut pending, out);
                if matches!(c.get(i + 1), Some(b'*') | Some(b'd') | Some(b'D')) {
                    out.push(' ');
                }
                i += 2;
            }
            b'E' if c.get(i + 1) == Some(&b'T') => {
                flush(&mut pending, out);
                out.push('\n');
                i += 2;
            }
            _ => i += 1,
        }
    }
    flush(&mut pending, out);
}

fn pdf_info(data: &[u8], key: &[u8]) -> Option<String> {
    let at = find(data, key, 0)?;
    let rest = &data[at + key.len()..];
    let start = rest.iter().position(|b| *b == b'(')?;
    let end = rest[start..].iter().position(|b| *b == b')')?;
    Some(String::from_utf8_lossy(&rest[start + 1..start + end]).trim().to_string()).filter(|s| !s.is_empty())
}

fn extract_pdf(path: &Path) -> std::result::Result<Extracted, String> {
    let data = read_capped(path, 64 << 20)?;
    if !data.starts_with(b"%PDF-") {
        return Err("not a PDF".into());
    }
    let tail = &data[data.len().saturating_sub(2048)..];
    if find(tail, b"%%EOF", 0).is_none() || find(&data, b" obj", 0).is_none() {
        return Err("truncated or damaged PDF".into());
    }
    let mut text = String::new();
    let mut at = 0;
    let mut streams = 0;
    while let Some(s) = find(&data, b"stream", at) {
        if s >= 3 && &data[s - 3..s] == b"end" {
            at = s + 6;
            continue;
        }
        let mut begin = s + 6;
        if data.get(begin) == Some(&b'\r') {
            begin += 1;
        }
        if data.get(begin) == Some(&b'\n') {
            begin += 1;
        }
        let Some(e) = find(&data, b"endstream", begin) else { break };
        let dict_start = data[..s].iter().rposition(|b| *b == b'<').unwrap_or(0).saturating_sub(1);
        let dict = &data[dict_start.min(s)..s];
        let raw = &data[begin..e];
        streams += 1;
        if find(dict, b"/FlateDecode", 0).is_some() {
            let mut inflated = vec![];
            if flate2::read::ZlibDecoder::new(raw).take(16 << 20).read_to_end(&mut inflated).is_err() && inflated.is_empty() {
                return Err("damaged compressed stream".into());
            }
            pdf_text_from_content(&inflated, &mut text);
        } else if find(dict, b"/Image", 0).is_none() {
            pdf_text_from_content(raw, &mut text);
        }
        at = e + 9;
    }
    if streams == 0 {
        return Err("no content streams".into());
    }
    let mut meta = vec![];
    for (name, key) in [("title", &b"/Title"[..]), ("author", b"/Author"), ("subject", b"/Subject")] {
        if let Some(v) = pdf_info(&data, key) {
            meta.push((name.to_string(), v));
        }
    }
    Ok(Extracted { text: text.split_whitespace().collect::<Vec<_>>().join(" "), meta })
}

fn xml_texts(xml: &[u8], tags: &[&str], all_text: bool, out: &mut String) {
    use quick_xml::events::Event;
    let mut r = quick_xml::Reader::from_reader(xml);
    let mut inside = 0usize;
    let mut buf = vec![];
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                if tags.iter().any(|t| e.local_name().as_ref() == t.as_bytes()) {
                    inside += 1;
                }
            }
            Ok(Event::End(e)) => {
                if tags.iter().any(|t| e.local_name().as_ref() == t.as_bytes()) {
                    inside = inside.saturating_sub(1);
                    if !all_text {
                        out.push(' ');
                    }
                }
                if all_text && matches!(e.local_name().as_ref(), b"p" | b"h" | b"line-break") {
                    out.push('\n');
                }
            }
            Ok(Event::Text(t)) if inside > 0 || all_text => {
                if let Ok(s) = t.unescape() {
                    out.push_str(&s);
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
}

fn extract_office(path: &Path, ext: &str) -> std::result::Result<Extracted, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(file).map_err(|e| format!("not a valid {ext} file: {e}"))?;
    let names: Vec<String> = (0..z.len().min(5000)).filter_map(|i| z.by_index_raw(i).ok().map(|f| f.name().to_string())).collect();
    let mut read = |name: &str| -> Option<Vec<u8>> {
        let mut f = z.by_name(name).ok()?;
        let mut b = vec![];
        (&mut f).take(32 << 20).read_to_end(&mut b).ok()?;
        Some(b)
    };
    let mut text = String::new();
    match ext {
        "docx" => {
            let doc = read("word/document.xml").ok_or("missing word/document.xml")?;
            xml_texts(&doc, &["t"], false, &mut text);
        }
        "xlsx" => {
            let sst = read("xl/sharedStrings.xml").ok_or("missing xl/sharedStrings.xml")?;
            xml_texts(&sst, &["t"], false, &mut text);
        }
        "pptx" => {
            let mut slides: Vec<&String> = names.iter().filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml")).collect();
            slides.sort();
            if slides.is_empty() {
                return Err("no slides".into());
            }
            for s in slides {
                if let Some(x) = read(s) {
                    xml_texts(&x, &["t"], false, &mut text);
                }
            }
        }
        "odt" => {
            let c = read("content.xml").ok_or("missing content.xml")?;
            xml_texts(&c, &["p", "h", "span"], true, &mut text);
        }
        _ => return Err("unsupported".into()),
    }
    let mut meta = vec![];
    let core = if ext == "odt" { read("meta.xml") } else { read("docProps/core.xml") };
    if let Some(c) = core {
        for (name, tag) in [("title", "title"), ("author", "creator"), ("author", "initial-creator")] {
            let mut v = String::new();
            xml_texts(&c, &[tag], false, &mut v);
            let v = v.trim().to_string();
            if !v.is_empty() && !meta.iter().any(|(k, _): &(String, String)| k == name) {
                meta.push((name.to_string(), v));
            }
        }
    }
    Ok(Extracted { text: text.split_whitespace().collect::<Vec<_>>().join(" "), meta })
}

fn extract_exif(path: &Path) -> std::result::Result<Extracted, String> {
    let data = read_capped(path, 16 << 20)?;
    let tiff: &[u8] = if data.starts_with(&[0xFF, 0xD8]) {
        let mut i = 2;
        let mut found = None;
        while i + 4 <= data.len() && data[i] == 0xFF {
            let marker = data[i + 1];
            if marker == 0xDA || marker == 0xD9 {
                break;
            }
            let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
            if marker == 0xE1 && data.get(i + 4..i + 10) == Some(b"Exif\0\0") {
                found = data.get(i + 10..i + 2 + len);
                break;
            }
            i += 2 + len;
        }
        found.ok_or("no EXIF data")?
    } else if data.starts_with(b"II*\0") || data.starts_with(b"MM\0*") {
        &data
    } else {
        return Err("not a JPEG or TIFF".into());
    };
    let le = match tiff.get(0..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return Err("bad EXIF byte order".into()),
    };
    let u16at = |o: usize| -> Option<u16> { tiff.get(o..o + 2).map(|b| if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) }) };
    let u32at = |o: usize| -> Option<u32> { tiff.get(o..o + 4).map(|b| if le { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) }) };
    let mut meta: Vec<(String, String)> = vec![];
    let mut exif_ifd = None;
    let mut read_ifd = |off: usize, meta: &mut Vec<(String, String)>, exif_ifd: &mut Option<usize>| -> Option<()> {
        let n = u16at(off)? as usize;
        for k in 0..n.min(256) {
            let e = off + 2 + k * 12;
            let (tag, typ, count) = (u16at(e)?, u16at(e + 2)?, u32at(e + 4)? as usize);
            if tag == 0x8769 {
                *exif_ifd = Some(u32at(e + 8)? as usize);
                continue;
            }
            let name = match tag {
                0x010E => "description",
                0x010F => "camera make",
                0x0110 => "camera model",
                0x0131 => "software",
                0x013B => "photographer",
                0x8298 => "copyright",
                0x9003 => "date taken",
                0xA434 => "lens",
                _ => continue,
            };
            if typ != 2 || count == 0 || count > 4096 {
                continue;
            }
            let start = if count <= 4 { e + 8 } else { u32at(e + 8)? as usize };
            let raw = tiff.get(start..start + count)?;
            let v = String::from_utf8_lossy(raw).trim_end_matches('\0').trim().to_string();
            if !v.is_empty() {
                meta.push((name.to_string(), v));
            }
        }
        Some(())
    };
    let ifd0 = u32at(4).ok_or("truncated EXIF")? as usize;
    read_ifd(ifd0, &mut meta, &mut exif_ifd).ok_or("truncated EXIF")?;
    if let Some(o) = exif_ifd {
        let mut dummy = None;
        let _ = read_ifd(o, &mut meta, &mut dummy);
    }
    if meta.is_empty() {
        return Err("no readable EXIF fields".into());
    }
    let text = meta.iter().map(|(_, v)| v.as_str()).collect::<Vec<_>>().join(" ");
    Ok(Extracted { text, meta })
}

// ---- index integration ----------------------------------------------------------------------------

#[derive(Debug, Default, PartialEq, Eq)]
pub struct PendingReport {
    pub extracted: usize,
    pub failed: usize,
}

/// Extract up to `limit` files the store has not extracted yet and write the results back. A failure marks
/// the file "not extracted" (with the reason) and the rest carry on.
pub fn run_pending(store: &Store, pool: &ExtractorPool, limit: usize) -> Result<PendingReport> {
    let paths = store.extraction_candidates(limit)?;
    let mut rep = PendingReport::default();
    for (path, result) in pool.extract_batch(&paths) {
        match result {
            Ok(e) => {
                store.set_extraction(&path, "ok", &e.searchable())?;
                rep.extracted += 1;
            }
            Err(err) => {
                store.set_extraction(&path, &format!("not extracted: {}", err.reason()), "")?;
                rep.failed += 1;
            }
        }
    }
    Ok(rep)
}
