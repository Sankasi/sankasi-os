//! A local WebDAV server for tests: PROPFIND (with listing etags and 304), GET with Range, PUT with If-Match, MKCOL, MOVE,
//! DELETE, Basic auth, the quota properties, a slow mode and a one-shot connection drop. Everything is in memory.

use crate::util::*;
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct StoredFile {
    pub data: Vec<u8>,
    pub etag: String,
    pub mtime: u64,
}

#[derive(Clone, Debug)]
pub struct RequestRecord {
    pub method: String,
    pub path: String,
    pub headers: HashMap<String, String>,
}

#[derive(Default)]
struct State {
    files: BTreeMap<String, StoredFile>,
    dirs: Vec<String>,
    log: Vec<RequestRecord>,
    quota: Option<(u64, u64)>,
    /// (bytes per chunk, delay in ms between chunks) for GET bodies.
    slow: Option<(usize, u64)>,
    /// Close the next GET connection after this many body bytes.
    drop_after: Option<u64>,
    /// Milliseconds every PROPFIND waits before it answers.
    propfind_delay: u64,
    counter: u64,
    base: String,
}

pub struct Fixture {
    state: Arc<Mutex<State>>,
    pub url: String,
    pub user: String,
    pub password: String,
}

impl Fixture {
    /// Start on a free local port; the account's WebDAV root is `<url>`.
    pub fn start() -> Fixture {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let base = "/remote.php/dav/files/ana".to_string();
        let state = Arc::new(Mutex::new(State { base: base.clone(), ..Default::default() }));
        let (user, password) = ("ana".to_string(), "app-password-1".to_string());
        let st = state.clone();
        let (u, p) = (user.clone(), password.clone());
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                let (st, u, p) = (st.clone(), u.clone(), p.clone());
                std::thread::spawn(move || { let _ = handle(conn, st, &u, &p); });
            }
        });
        Fixture { state, url: format!("http://127.0.0.1:{port}{base}"), user, password }
    }

    fn norm(p: &str) -> String { p.trim_matches('/').to_string() }

    pub fn put_file(&self, rel: &str, data: &[u8], mtime: u64) {
        let mut s = self.state.lock().unwrap();
        s.counter += 1;
        let etag = format!("e{}", s.counter);
        let rel = Self::norm(rel);
        let mut dir = String::new();
        for seg in rel.rsplit_once('/').map(|x| x.0).unwrap_or("").split('/').filter(|x| !x.is_empty()) {
            dir = if dir.is_empty() { seg.to_string() } else { format!("{dir}/{seg}") };
            if !s.dirs.contains(&dir) { s.dirs.push(dir.clone()); }
        }
        s.files.insert(rel, StoredFile { data: data.to_vec(), etag, mtime });
    }

    pub fn file(&self, rel: &str) -> Option<StoredFile> { self.state.lock().unwrap().files.get(&Self::norm(rel)).cloned() }
    pub fn has(&self, rel: &str) -> bool { self.file(rel).is_some() }
    pub fn names(&self, dir: &str) -> Vec<String> {
        let d = Self::norm(dir);
        let s = self.state.lock().unwrap();
        let mut v: Vec<String> = s.files.keys().filter(|k| parent_of(k) == d).map(|k| k.rsplit('/').next().unwrap().to_string()).collect();
        v.sort();
        v
    }
    pub fn requests(&self) -> Vec<RequestRecord> { self.state.lock().unwrap().log.clone() }
    pub fn clear_requests(&self) { self.state.lock().unwrap().log.clear(); }
    pub fn set_quota(&self, used: u64, available: u64) { self.state.lock().unwrap().quota = Some((used, available)); }
    pub fn set_slow(&self, chunk: usize, delay_ms: u64) { self.state.lock().unwrap().slow = Some((chunk, delay_ms)); }
    pub fn clear_slow(&self) { self.state.lock().unwrap().slow = None; }
    pub fn set_propfind_delay(&self, ms: u64) { self.state.lock().unwrap().propfind_delay = ms; }
    pub fn drop_next_get_after(&self, bytes: u64) { self.state.lock().unwrap().drop_after = Some(bytes); }
}

fn parent_of(k: &str) -> String { k.rsplit_once('/').map(|x| x.0).unwrap_or("").to_string() }

fn xml_escape(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;") }

fn handle(mut conn: TcpStream, st: Arc<Mutex<State>>, user: &str, password: &str) -> std::io::Result<()> {
    let mut reader = BufReader::new(conn.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("").to_string());
    let mut headers = HashMap::new();
    loop {
        let mut h = String::new();
        reader.read_line(&mut h)?;
        let h = h.trim_end();
        if h.is_empty() { break; }
        if let Some((k, v)) = h.split_once(':') { headers.insert(k.trim().to_lowercase(), v.trim().to_string()); }
    }
    let len: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    let base = st.lock().unwrap().base.clone();
    let path = pct_decode(target.split('?').next().unwrap_or(""));
    let rel = path.strip_prefix(&base).unwrap_or(&path).trim_matches('/').to_string();
    st.lock().unwrap().log.push(RequestRecord { method: method.clone(), path: rel.clone(), headers: headers.clone() });
    let respond = |conn: &mut TcpStream, status: &str, extra: &[(&str, String)], body: &[u8]| -> std::io::Result<()> {
        let mut head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
        for (k, v) in extra { head.push_str(&format!("{k}: {v}\r\n")); }
        head.push_str("\r\n");
        conn.write_all(head.as_bytes())?;
        conn.write_all(body)
    };
    if headers.get("authorization").map(String::as_str) != Some(&basic_auth(user, password)) {
        return respond(&mut conn, "401 Unauthorized", &[("WWW-Authenticate", "Basic realm=\"cloud\"".into())], b"");
    }
    match method.as_str() {
        "PROPFIND" => {
            let delay = st.lock().unwrap().propfind_delay;
            if delay > 0 { std::thread::sleep(std::time::Duration::from_millis(delay)); }
            let depth = headers.get("depth").map(String::as_str).unwrap_or("1");
            let (xml, etag) = {
                let s = st.lock().unwrap();
                let mut dset: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
                for k in s.dirs.iter().chain(s.files.keys()) {
                    let mut cur = parent_of(k);
                    if s.dirs.contains(k) { cur = k.clone(); }
                    while !cur.is_empty() { dset.insert(cur.clone()); cur = parent_of(&cur); }
                }
                let is_dir = rel.is_empty() || dset.contains(&rel);
                let is_file = s.files.contains_key(&rel);
                if !is_dir && !is_file {
                    drop(s);
                    return respond(&mut conn, "404 Not Found", &[], b"");
                }
                let mut xml = String::from("<?xml version=\"1.0\"?><d:multistatus xmlns:d=\"DAV:\">");
                let mut entry = |href_rel: &str, dir: bool, f: Option<&StoredFile>, quota: bool| {
                    xml.push_str(&format!("<d:response><d:href>{}</d:href><d:propstat><d:prop>", xml_escape(&(format!("{}/{}", s.base, crate::util::pct_encode_path(href_rel)).trim_end_matches('/').to_string() + if dir { "/" } else { "" }))));
                    if dir { xml.push_str("<d:resourcetype><d:collection/></d:resourcetype>"); } else { xml.push_str("<d:resourcetype/>"); }
                    if let Some(f) = f {
                        xml.push_str(&format!("<d:getcontentlength>{}</d:getcontentlength><d:getlastmodified>{}</d:getlastmodified><d:getetag>\"{}\"</d:getetag>", f.data.len(), http_date(f.mtime), f.etag));
                    }
                    if quota {
                        if let Some((u, a)) = s.quota {
                            xml.push_str(&format!("<d:quota-used-bytes>{u}</d:quota-used-bytes><d:quota-available-bytes>{a}</d:quota-available-bytes>"));
                        }
                    }
                    xml.push_str("</d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>");
                };
                if is_file {
                    entry(&rel, false, s.files.get(&rel), false);
                } else {
                    entry(&rel, true, None, rel.is_empty());
                    if depth != "0" {
                        for (k, f) in &s.files {
                            if parent_of(k) == rel { entry(k, false, Some(f), false); }
                        }
                        for d in dset.iter().filter(|d| parent_of(d) == rel) { entry(d, true, None, false); }
                    }
                }
                xml.push_str("</d:multistatus>");
                // the listing's entity tag: the same listing, the same tag
                let mut h: u64 = 1469598103934665603;
                for b in xml.bytes() { h = (h ^ b as u64).wrapping_mul(1099511628211); }
                (xml, format!("\"l{h:x}\""))
            };
            if headers.get("if-none-match").map(|v| v.trim() == etag).unwrap_or(false) {
                return respond(&mut conn, "304 Not Modified", &[("ETag", etag)], b"");
            }
            respond(&mut conn, "207 Multi-Status", &[("Content-Type", "application/xml; charset=utf-8".into()), ("ETag", etag)], xml.as_bytes())
        }
        "GET" => {
            let (file, slow, drop_after) = {
                let mut s = st.lock().unwrap();
                let f = s.files.get(&rel).cloned();
                let d = if f.is_some() { s.drop_after.take() } else { None };
                (f, s.slow, d)
            };
            let Some(f) = file else { return respond(&mut conn, "404 Not Found", &[], b"") };
            let (status, start) = match headers.get("range").and_then(|r| r.strip_prefix("bytes=")).and_then(|r| r.trim_end_matches('-').parse::<usize>().ok()) {
                Some(o) if o < f.data.len() => ("206 Partial Content", o),
                _ => ("200 OK", 0),
            };
            let chunk = &f.data[start..];
            let mut head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nETag: \"{}\"\r\nConnection: close\r\n", chunk.len(), f.etag);
            if status.starts_with("206") { head.push_str(&format!("Content-Range: bytes {start}-{}/{}\r\n", f.data.len() - 1, f.data.len())); }
            head.push_str("\r\n");
            conn.write_all(head.as_bytes())?;
            let step = slow.map(|s| s.0).unwrap_or(64 * 1024);
            let mut sent = 0u64;
            for c in chunk.chunks(step) {
                if let Some(limit) = drop_after {
                    if sent >= limit { return Ok(()); }
                }
                conn.write_all(c)?;
                sent += c.len() as u64;
                if let Some((_, ms)) = slow { std::thread::sleep(std::time::Duration::from_millis(ms)); }
            }
            Ok(())
        }
        "PUT" => {
            let mut s = st.lock().unwrap();
            if let Some(m) = headers.get("if-match") {
                if s.files.get(&rel).map(|f| format!("\"{}\"", f.etag)) != Some(m.clone()) {
                    drop(s);
                    return respond(&mut conn, "412 Precondition Failed", &[], b"");
                }
            }
            s.counter += 1;
            let etag = format!("e{}", s.counter);
            let mut dir = String::new();
            for seg in parent_of(&rel).split('/').filter(|x| !x.is_empty()) {
                dir = if dir.is_empty() { seg.to_string() } else { format!("{dir}/{seg}") };
                if !s.dirs.contains(&dir) { s.dirs.push(dir.clone()); }
            }
            s.files.insert(rel, StoredFile { data: body, etag: etag.clone(), mtime: now() });
            drop(s);
            respond(&mut conn, "201 Created", &[("ETag", format!("\"{etag}\""))], b"")
        }
        "DELETE" => {
            let removed = st.lock().unwrap().files.remove(&rel).is_some();
            respond(&mut conn, if removed { "204 No Content" } else { "404 Not Found" }, &[], b"")
        }
        "MKCOL" => {
            let mut s = st.lock().unwrap();
            if !s.dirs.contains(&rel) { s.dirs.push(rel); }
            drop(s);
            respond(&mut conn, "201 Created", &[], b"")
        }
        "MOVE" => {
            let dest = headers.get("destination").map(|d| pct_decode(d)).unwrap_or_default();
            let dest = dest.split_once("://").map(|(_, r)| r.split_once('/').map(|x| x.1).map(|p| format!("/{p}")).unwrap_or_default()).unwrap_or(dest);
            let to = dest.strip_prefix(&base).unwrap_or(&dest).trim_matches('/').to_string();
            let mut s = st.lock().unwrap();
            match s.files.remove(&rel) {
                Some(f) => { s.files.insert(to, f); drop(s); respond(&mut conn, "201 Created", &[], b"") }
                None => { drop(s); respond(&mut conn, "404 Not Found", &[], b"") }
            }
        }
        _ => respond(&mut conn, "405 Method Not Allowed", &[], b""),
    }
}
