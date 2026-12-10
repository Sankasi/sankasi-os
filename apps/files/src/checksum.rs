//! BL1607: checksums of the selection. SHA-256 and BLAKE2b-512 (`b2sum`) are computed on a worker thread with
//! progress, can be cancelled within a chunk, and are compared against a digest the person pasted.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};

const CHUNK: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algo {
    Sha256,
    /// What `b2sum` prints by default.
    Blake2b512,
}

impl Algo {
    pub fn label(self) -> &'static str {
        match self {
            Algo::Sha256 => "SHA-256",
            Algo::Blake2b512 => "BLAKE2b",
        }
    }
    pub fn hex_len(self) -> usize {
        match self {
            Algo::Sha256 => 64,
            Algo::Blake2b512 => 128,
        }
    }
}

enum Hasher {
    Sha(Sha256),
    B2(Blake2b),
}

impl Hasher {
    fn new(a: Algo) -> Self {
        match a {
            Algo::Sha256 => Hasher::Sha(Sha256::new()),
            Algo::Blake2b512 => Hasher::B2(Blake2b::new()),
        }
    }
    fn update(&mut self, d: &[u8]) {
        match self {
            Hasher::Sha(h) => h.update(d),
            Hasher::B2(h) => h.update(d),
        }
    }
    fn finish(self) -> String {
        match self {
            Hasher::Sha(h) => hex(&h.finalize()),
            Hasher::B2(h) => hex(&h.finalize()),
        }
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Hash `path`. `progress` receives the bytes read so far. Returns Ok(None) when `cancel` was raised.
pub fn hash_file(path: &Path, algo: Algo, cancel: &AtomicBool, progress: &AtomicU64) -> std::io::Result<Option<String>> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Hasher::new(algo);
    let mut buf = vec![0u8; CHUNK];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok(Some(h.finish()));
        }
        h.update(&buf[..n]);
        progress.fetch_add(n as u64, Ordering::Relaxed);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobResult {
    Done(Vec<(PathBuf, String)>),
    Cancelled,
    Failed(String),
}

/// A background hash of one or more files. The UI polls `progress()` and `try_result()` each frame.
pub struct ChecksumJob {
    pub algo: Algo,
    pub total: u64,
    done: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<JobResult>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ChecksumJob {
    pub fn spawn(files: Vec<PathBuf>, algo: Algo) -> Self {
        let total: u64 = files.iter().filter_map(|f| std::fs::metadata(f).ok()).map(|m| m.len()).sum();
        let (done, cancel) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicBool::new(false)));
        let (tx, rx) = mpsc::channel();
        let (d2, c2) = (done.clone(), cancel.clone());
        let thread = std::thread::Builder::new()
            .name("files-checksum".into())
            .spawn(move || {
                let mut out = Vec::new();
                for f in files {
                    match hash_file(&f, algo, &c2, &d2) {
                        Ok(Some(h)) => out.push((f, h)),
                        Ok(None) => return drop(tx.send(JobResult::Cancelled)),
                        Err(e) => return drop(tx.send(JobResult::Failed(crate::ops::OpError::from_io(&e, &f).message()))),
                    }
                }
                let _ = tx.send(JobResult::Done(out));
            })
            .expect("thread spawn");
        Self { algo, total, done, cancel, rx, thread: Some(thread) }
    }
    /// 0.0 to 1.0.
    pub fn progress(&self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        (self.done.load(Ordering::Relaxed) as f32 / self.total as f32).min(1.0)
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub fn try_result(&mut self) -> Option<JobResult> {
        let r = self.rx.try_recv().ok();
        if r.is_some() {
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
        r
    }
    /// Wait for the result (tests, scripts).
    pub fn wait(mut self) -> JobResult {
        let r = self.rx.recv().unwrap_or(JobResult::Cancelled);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        r
    }
}

impl Drop for ChecksumJob {
    fn drop(&mut self) {
        self.cancel();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Match,
    Mismatch { expected: String, actual: String },
    /// The pasted text is not a digest of this algorithm's length.
    NotADigest,
}

/// Compare a computed digest with pasted text. Accepts upper case, spaces, and `sha256sum` style "digest  filename".
pub fn compare(actual: &str, pasted: &str, algo: Algo) -> Verdict {
    let first = pasted.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
    if first.len() != algo.hex_len() || !first.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Verdict::NotADigest;
    }
    if first == actual.to_ascii_lowercase() {
        Verdict::Match
    } else {
        Verdict::Mismatch { expected: first, actual: actual.to_ascii_lowercase() }
    }
}

/// What the inspector and the selection summary say about a file's checksum.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChecksumState {
    NotComputed,
    Computing(u8),
    Computed(String),
    Verified(String),
    Mismatch,
}

impl ChecksumState {
    /// The line for the inspector; None while there is nothing to say.
    pub fn inspector_line(&self, algo: Algo) -> Option<String> {
        match self {
            ChecksumState::NotComputed => Some(format!("{} available", algo.label())),
            ChecksumState::Computing(p) => Some(format!("Calculating {}: {p}%", algo.label())),
            ChecksumState::Computed(h) => Some(format!("{}: {h}", algo.label())),
            ChecksumState::Verified(_) => Some("Verified hash available".to_string()),
            ChecksumState::Mismatch => Some(format!("{} does not match the pasted digest", algo.label())),
        }
    }
    /// The short note in the selection summary.
    pub fn summary_note(&self, algo: Algo) -> Option<String> {
        match self {
            ChecksumState::NotComputed => Some(format!("{} available", algo.label())),
            ChecksumState::Verified(_) => Some("Verified hash available".to_string()),
            _ => None,
        }
    }
    pub fn after_compare(hash: &str, v: &Verdict) -> ChecksumState {
        match v {
            Verdict::Match => ChecksumState::Verified(hash.to_string()),
            Verdict::Mismatch { .. } => ChecksumState::Mismatch,
            Verdict::NotADigest => ChecksumState::Computed(hash.to_string()),
        }
    }
}

// ---------------------------------------------------------------------------
// BLAKE2b-512 (RFC 7693), unkeyed.
// ---------------------------------------------------------------------------

const IV: [u64; 8] = [
    0x6a09e667f3bcc908,
    0xbb67ae8584caa73b,
    0x3c6ef372fe94f82b,
    0xa54ff53a5f1d36f1,
    0x510e527fade682d1,
    0x9b05688c2b3e6c1f,
    0x1f83d9abfb41bd6b,
    0x5be0cd19137e2179,
];

const SIGMA: [[usize; 16]; 10] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
];

pub struct Blake2b {
    h: [u64; 8],
    buf: [u8; 128],
    buflen: usize,
    t: u128,
}

impl Default for Blake2b {
    fn default() -> Self {
        Self::new()
    }
}

impl Blake2b {
    pub fn new() -> Self {
        let mut h = IV;
        h[0] ^= 0x0101_0000 ^ 64; // no key, 64-byte digest
        Self { h, buf: [0; 128], buflen: 0, t: 0 }
    }

    fn compress(&mut self, block: &[u8; 128], last: bool) {
        let mut m = [0u64; 16];
        for (i, w) in m.iter_mut().enumerate() {
            *w = u64::from_le_bytes(block[i * 8..i * 8 + 8].try_into().unwrap());
        }
        let mut v = [0u64; 16];
        v[..8].copy_from_slice(&self.h);
        v[8..].copy_from_slice(&IV);
        v[12] ^= self.t as u64;
        v[13] ^= (self.t >> 64) as u64;
        if last {
            v[14] = !v[14];
        }
        fn g(v: &mut [u64; 16], a: usize, b: usize, c: usize, d: usize, x: u64, y: u64) {
            v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
            v[d] = (v[d] ^ v[a]).rotate_right(32);
            v[c] = v[c].wrapping_add(v[d]);
            v[b] = (v[b] ^ v[c]).rotate_right(24);
            v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
            v[d] = (v[d] ^ v[a]).rotate_right(16);
            v[c] = v[c].wrapping_add(v[d]);
            v[b] = (v[b] ^ v[c]).rotate_right(63);
        }
        for r in 0..12 {
            let s = &SIGMA[r % 10];
            g(&mut v, 0, 4, 8, 12, m[s[0]], m[s[1]]);
            g(&mut v, 1, 5, 9, 13, m[s[2]], m[s[3]]);
            g(&mut v, 2, 6, 10, 14, m[s[4]], m[s[5]]);
            g(&mut v, 3, 7, 11, 15, m[s[6]], m[s[7]]);
            g(&mut v, 0, 5, 10, 15, m[s[8]], m[s[9]]);
            g(&mut v, 1, 6, 11, 12, m[s[10]], m[s[11]]);
            g(&mut v, 2, 7, 8, 13, m[s[12]], m[s[13]]);
            g(&mut v, 3, 4, 9, 14, m[s[14]], m[s[15]]);
        }
        for i in 0..8 {
            self.h[i] ^= v[i] ^ v[i + 8];
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            // a full buffer is only compressed once more data follows, so the last block can be flagged
            if self.buflen == 128 {
                self.t += 128;
                let b = self.buf;
                self.compress(&b, false);
                self.buflen = 0;
            }
            let take = (128 - self.buflen).min(data.len());
            self.buf[self.buflen..self.buflen + take].copy_from_slice(&data[..take]);
            self.buflen += take;
            data = &data[take..];
        }
    }

    pub fn finalize(mut self) -> [u8; 64] {
        self.t += self.buflen as u128;
        for b in self.buf[self.buflen..].iter_mut() {
            *b = 0;
        }
        let b = self.buf;
        self.compress(&b, true);
        let mut out = [0u8; 64];
        for (i, w) in self.h.iter().enumerate() {
            out[i * 8..i * 8 + 8].copy_from_slice(&w.to_le_bytes());
        }
        out
    }
}
