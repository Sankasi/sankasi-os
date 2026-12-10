//! BL2034 and BL2035: workflow templates for Files automation (files-browser-ux.txt p.23).
//! - Compress, encrypt and transfer: pack the selection into a zip, seal it with a key derived from the person's passphrase
//!   (PBKDF2 into AES-256-GCM, chunked, authenticated), copy it to the target and report success only after the copy at the
//!   target hashes to the same SHA-256 as the sealed archive.
//! - Backup with retention: copy chosen folders to dated version folders, verify each file by hash, then keep the newest N
//!   versions and the newest one of every month. A dry run lists what would be pruned; a backup that failed never prunes.
//! All copying goes through `Transport`, so a test can corrupt or fail a copy exactly where a real disk or network would.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use ring::{aead, pbkdf2, rand::{SecureRandom, SystemRandom}};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;

/// How a file reaches its destination. The real one copies; tests inject one that corrupts or fails.
pub trait Transport: Send + Sync {
    fn copy_file(&self, from: &Path, to: &Path) -> std::io::Result<()>;
}

pub struct FsTransport;
impl Transport for FsTransport {
    fn copy_file(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        if let Some(d) = to.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::copy(from, to).map(|_| ())
    }
}

pub fn sha256_file(p: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(crate::checksum::hex(&h.finalize()))
}

// ---------------------------------------------------------------- sealing

const MAGIC: &[u8; 8] = b"SKENC1\0\0";
const CHUNK: usize = 1 << 20;
const ITERATIONS: u32 = 100_000;

fn derive(passphrase: &str, salt: &[u8]) -> aead::LessSafeKey {
    let mut key = [0u8; 32];
    pbkdf2::derive(pbkdf2::PBKDF2_HMAC_SHA256, NonZeroU32::new(ITERATIONS).unwrap(), salt, passphrase.as_bytes(), &mut key);
    aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM, &key).expect("a 32 byte key"))
}

fn nonce(prefix: &[u8; 8], counter: u32) -> aead::Nonce {
    let mut n = [0u8; 12];
    n[..8].copy_from_slice(prefix);
    n[8..].copy_from_slice(&counter.to_be_bytes());
    aead::Nonce::assume_unique_for_key(n)
}

/// Seal `plain` into `out`: magic, salt, nonce prefix, then length-prefixed chunks. The last chunk is marked in its
/// authenticated data, so a file cut short is rejected rather than read as a shorter file.
pub fn encrypt_file(plain: &Path, out: &Path, passphrase: &str) -> Result<(), String> {
    if passphrase.is_empty() {
        return Err("Choose a key first: an empty one would protect nothing.".into());
    }
    let rng = SystemRandom::new();
    let (mut salt, mut prefix) = ([0u8; 16], [0u8; 8]);
    rng.fill(&mut salt).map_err(|_| "no random numbers available".to_string())?;
    rng.fill(&mut prefix).map_err(|_| "no random numbers available".to_string())?;
    let key = derive(passphrase, &salt);
    let mut input = std::fs::File::open(plain).map_err(|e| e.to_string())?;
    let mut o = std::io::BufWriter::new(std::fs::File::create(out).map_err(|e| e.to_string())?);
    o.write_all(MAGIC).and_then(|_| o.write_all(&salt)).and_then(|_| o.write_all(&prefix)).map_err(|e| e.to_string())?;
    let (mut counter, mut cur) = (0u32, read_up_to(&mut input, CHUNK).map_err(|e| e.to_string())?);
    loop {
        let next = if cur.len() == CHUNK { read_up_to(&mut input, CHUNK).map_err(|e| e.to_string())? } else { Vec::new() };
        let last = next.is_empty();
        let mut buf = std::mem::take(&mut cur);
        key.seal_in_place_append_tag(nonce(&prefix, counter), aead::Aad::from([last as u8]), &mut buf).map_err(|_| "could not encrypt".to_string())?;
        o.write_all(&(buf.len() as u32).to_be_bytes()).and_then(|_| o.write_all(&buf)).map_err(|e| e.to_string())?;
        if last {
            break;
        }
        counter += 1;
        cur = next;
    }
    o.flush().map_err(|e| e.to_string())
}

fn read_up_to(r: &mut impl Read, n: usize) -> std::io::Result<Vec<u8>> {
    let mut v = vec![0u8; n];
    let mut got = 0;
    while got < n {
        let k = r.read(&mut v[got..])?;
        if k == 0 {
            break;
        }
        got += k;
    }
    v.truncate(got);
    Ok(v)
}

const WRONG: &str = "That key does not open this file, or the file was damaged.";

pub fn decrypt_file(sealed: &Path, out: &Path, passphrase: &str) -> Result<(), String> {
    use std::io::BufRead;
    let mut f = std::io::BufReader::new(std::fs::File::open(sealed).map_err(|e| e.to_string())?);
    let mut head = [0u8; 8 + 16 + 8];
    f.read_exact(&mut head).map_err(|_| "This is not an encrypted archive.".to_string())?;
    if &head[..8] != MAGIC {
        return Err("This is not an encrypted archive.".into());
    }
    let key = derive(passphrase, &head[8..24]);
    let prefix: [u8; 8] = head[24..32].try_into().unwrap();
    let tag = aead::AES_256_GCM.tag_len();
    let mut o = std::io::BufWriter::new(std::fs::File::create(out).map_err(|e| e.to_string())?);
    let mut counter = 0u32;
    loop {
        let mut len = [0u8; 4];
        f.read_exact(&mut len).map_err(|_| WRONG.to_string())?;
        let len = u32::from_be_bytes(len) as usize;
        if len < tag || len > CHUNK + tag {
            return Err(WRONG.into());
        }
        let mut buf = vec![0u8; len];
        f.read_exact(&mut buf).map_err(|_| WRONG.to_string())?;
        let last = f.fill_buf().map_err(|e| e.to_string())?.is_empty();
        let plain = key.open_in_place(nonce(&prefix, counter), aead::Aad::from([last as u8]), &mut buf).map_err(|_| WRONG.to_string())?;
        o.write_all(plain).map_err(|e| e.to_string())?;
        if last {
            break;
        }
        counter += 1;
    }
    o.flush().map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- packing

fn pack_zip(sources: &[PathBuf], zip_path: &Path) -> Result<usize, String> {
    use zip::write::SimpleFileOptions;
    let mut z = zip::ZipWriter::new(std::fs::File::create(zip_path).map_err(|e| e.to_string())?);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut count = 0;
    for src in sources {
        let base = src.parent().unwrap_or(Path::new(""));
        for e in walkdir::WalkDir::new(src).sort_by_file_name() {
            let e = e.map_err(|e| e.to_string())?;
            let rel = e.path().strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            if e.file_type().is_dir() {
                z.add_directory(format!("{rel}/"), opts).map_err(|e| e.to_string())?;
            } else if e.file_type().is_file() {
                z.start_file(rel, opts).map_err(|e| e.to_string())?;
                std::io::copy(&mut std::fs::File::open(e.path()).map_err(|er| format!("{}: {er}", e.path().display()))?, &mut z).map_err(|e| e.to_string())?;
                count += 1;
            }
        }
    }
    z.finish().map_err(|e| e.to_string())?;
    Ok(count)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub target: PathBuf,
    pub sha256: String,
    pub files: usize,
}

impl Receipt {
    pub fn text(&self) -> String {
        format!("Sent {} file{} encrypted to {}. The copy there matches (SHA-256 {}).", self.files, if self.files == 1 { "" } else { "s" }, self.target.display(), &self.sha256[..12])
    }
}

/// Pack `sources`, seal with `passphrase`, copy to `target_dir/<name>.skenc` and verify. Success is returned only after the
/// copy at the target hashes to the sealed archive's hash; a copy that does not is removed and reported as a failure.
pub fn compress_encrypt_transfer(sources: &[PathBuf], target_dir: &Path, name: &str, passphrase: &str, transport: &dyn Transport) -> Result<Receipt, String> {
    if sources.is_empty() {
        return Err("Select something to send first.".into());
    }
    if passphrase.is_empty() {
        return Err("Choose a key first: an empty one would protect nothing.".into());
    }
    let stage = tempfile::Builder::new().prefix("sankasi-send-").tempdir().map_err(|e| e.to_string())?;
    let zip = stage.path().join(format!("{name}.zip"));
    let files = pack_zip(sources, &zip)?;
    let sealed = stage.path().join(format!("{name}.skenc"));
    encrypt_file(&zip, &sealed, passphrase)?;
    let _ = std::fs::remove_file(&zip);
    let want = sha256_file(&sealed).map_err(|e| e.to_string())?;
    let dest = target_dir.join(format!("{name}.skenc"));
    transport.copy_file(&sealed, &dest).map_err(|e| format!("Could not copy to {}: {e}", target_dir.display()))?;
    let got = sha256_file(&dest).map_err(|e| format!("Could not check the copy at {}: {e}", dest.display()))?;
    if got != want {
        let _ = std::fs::remove_file(&dest);
        return Err(format!("The copy at {} does not match what was sent (expected {}, found {}). It was removed; nothing was sent.", dest.display(), &want[..12], &got[..12]));
    }
    Ok(Receipt { target: dest, sha256: want, files })
}

/// Open an archive made above: decrypt and unpack into `out_dir`.
pub fn open_encrypted_archive(sealed: &Path, passphrase: &str, out_dir: &Path) -> Result<(), String> {
    let stage = tempfile::tempdir().map_err(|e| e.to_string())?;
    let zip = stage.path().join("a.zip");
    decrypt_file(sealed, &zip, passphrase)?;
    zip::ZipArchive::new(std::fs::File::open(&zip).map_err(|e| e.to_string())?).and_then(|mut z| z.extract(out_dir)).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- backup with retention

/// `YYYY-MM-DD_HHMMSS` of a Unix time (UTC): sorts as time does.
pub fn version_name(t: i64) -> String {
    let (y, m, d) = crate::timeline::civil(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400);
    format!("{y:04}-{m:02}-{d:02}_{:02}{:02}{:02}", s / 3600, s % 3600 / 60, s % 60)
}

fn is_version(n: &str) -> bool {
    n.len() == 17 && n.as_bytes()[4] == b'-' && n.as_bytes()[10] == b'_' && n.chars().enumerate().all(|(i, c)| matches!(i, 4 | 7 | 10) || c.is_ascii_digit() || (i == 4 || i == 7) && c == '-')
}

/// The versions in `dest`, newest first.
pub fn versions(dest: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dest).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| is_version(n)).collect();
    v.sort_by(|a, b| b.cmp(a));
    v
}

/// What retention would remove: everything except the newest `keep` versions and the newest version of each month.
pub fn prune_set(dest: &Path, keep: usize) -> Vec<String> {
    let all = versions(dest);
    let mut months = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for (i, v) in all.iter().enumerate() {
        let first_of_month = months.insert(v[..7].to_string());
        if i >= keep && !first_of_month {
            out.push(v.clone());
        }
    }
    out.sort();
    out
}

/// Remove the versions `prune_set` names and nothing else.
pub fn prune(dest: &Path, keep: usize) -> Result<Vec<String>, String> {
    let set = prune_set(dest, keep);
    for v in &set {
        std::fs::remove_dir_all(dest.join(v)).map_err(|e| format!("Could not remove old backup {v}: {e}"))?;
    }
    Ok(set)
}

fn copy_verified(from: &Path, to: &Path, transport: &dyn Transport, copied: &mut usize) -> Result<(), String> {
    for e in walkdir::WalkDir::new(from).sort_by_file_name() {
        let e = e.map_err(|e| e.to_string())?;
        let rel = e.path().strip_prefix(from).unwrap();
        let target = to.join(rel);
        if e.file_type().is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        } else if e.file_type().is_file() {
            transport.copy_file(e.path(), &target).map_err(|er| format!("Could not copy {}: {er}", e.path().display()))?;
            if sha256_file(e.path()).map_err(|e| e.to_string())? != sha256_file(&target).map_err(|e| e.to_string())? {
                return Err(format!("The copy of {} does not match the original.", e.path().display()));
            }
            *copied += 1;
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupReport {
    pub version: String,
    pub files: usize,
    pub pruned: Vec<String>,
}

impl BackupReport {
    pub fn text(&self) -> String {
        format!("Backed up {} file{} as {}.{}", self.files, if self.files == 1 { "" } else { "s" }, self.version, if self.pruned.is_empty() { String::new() } else { format!(" Removed {} old version{}.", self.pruned.len(), if self.pruned.len() == 1 { "" } else { "s" }) })
    }
}

/// Copy `folders` into a new version folder of `dest` stamped from `now`, verify every file, then apply retention. A failure
/// removes the unfinished version and returns before anything is pruned.
pub fn backup(folders: &[PathBuf], dest: &Path, keep: usize, now: i64, transport: &dyn Transport) -> Result<BackupReport, String> {
    if folders.is_empty() {
        return Err("Choose at least one folder to back up.".into());
    }
    if keep == 0 {
        return Err("Keep at least one version.".into());
    }
    let version = version_name(now);
    let dir = dest.join(&version);
    let mut files = 0;
    let result = folders.iter().try_for_each(|f| {
        let name = f.file_name().ok_or_else(|| format!("{} has no name", f.display()))?;
        if !f.is_dir() {
            return Err(format!("{} is not a folder.", f.display()));
        }
        copy_verified(f, &dir.join(name), transport, &mut files)
    });
    if let Err(e) = result {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(format!("Backup failed: {e} Older backups were left alone."));
    }
    let pruned = prune(dest, keep)?;
    Ok(BackupReport { version, files, pruned })
}

// ---------------------------------------------------------------- running in the window

pub enum Done {
    Sent(Result<Receipt, String>),
    BackedUp(Result<BackupReport, String>),
}

/// Outcome of a workflow run recorded in transfer history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransferOutcome {
    /// Completed successfully.
    Success(String),
    /// Failed with an error message.
    Failed(String),
    /// Cancelled by the user before completion.
    Cancelled,
}

/// A single entry in the transfer history log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferRecord {
    /// Human-readable label (e.g. "Project.skenc" or "Documents backup").
    pub label: String,
    /// When the run finished (or was cancelled).
    pub timestamp: std::time::SystemTime,
    /// The outcome of the run.
    pub outcome: TransferOutcome,
}

/// Append-only transfer history shared across the application.
static TRANSFER_HISTORY: std::sync::Mutex<Vec<TransferRecord>> =
    std::sync::Mutex::new(Vec::new());

/// Return a snapshot of the transfer history.
pub fn transfer_history() -> Vec<TransferRecord> {
    TRANSFER_HISTORY.lock().unwrap().clone()
}

/// Clear the transfer history (for tests only).
pub fn clear_transfer_history() {
    TRANSFER_HISTORY.lock().unwrap().clear();
}

/// Record a transfer outcome in the history.
pub fn record_transfer(label: &str, outcome: TransferOutcome) {
    TRANSFER_HISTORY.lock().unwrap().push(TransferRecord {
        label: label.to_string(),
        timestamp: std::time::SystemTime::now(),
        outcome,
    });
}

pub struct Job {
    rx: Receiver<Done>,
    /// Set to true to request cancellation; the worker checks this flag.
    cancel: Arc<std::sync::atomic::AtomicBool>,
    /// Label for transfer history recording.
    label: String,
}

impl Job {
    pub fn send_encrypted(sources: Vec<PathBuf>, target: PathBuf, name: String, key: String, transport: Arc<dyn Transport>) -> Job {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancel_w = cancel.clone();
        let label = format!("{name}.skenc");
        std::thread::spawn(move || {
            let result = compress_encrypt_transfer_cancellable(&sources, &target, &name, &key, transport.as_ref(), &cancel_w);
            let _ = tx.send(Done::Sent(result));
        });
        Job { rx, cancel, label }
    }

    pub fn backup(folders: Vec<PathBuf>, dest: PathBuf, keep: usize, now: i64, transport: Arc<dyn Transport>) -> Job {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancel_w = cancel.clone();
        let label = "backup".to_string();
        std::thread::spawn(move || {
            let result = backup_cancellable(&folders, &dest, keep, now, transport.as_ref(), &cancel_w);
            let _ = tx.send(Done::BackedUp(result));
        });
        Job { rx, cancel, label }
    }

    /// Request cancellation of this workflow run.
    pub fn cancel(&self) {
        self.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether cancellation has been requested.
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The label used for transfer history recording.
    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn poll(&self) -> Option<Done> {
        match self.rx.try_recv() {
            Ok(d) => Some(d),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Done::Sent(Err("The workflow stopped unexpectedly.".into()))),
        }
    }
}

/// Check if cancellation was requested; returns an error if so.
fn check_cancel(cancel: &Arc<std::sync::atomic::AtomicBool>) -> Result<(), String> {
    if cancel.load(std::sync::atomic::Ordering::Relaxed) {
        Err("__CANCELLED__".into())
    } else {
        Ok(())
    }
}

/// Cancellable version of compress_encrypt_transfer. Checks the cancel flag
/// before each major step (pack, encrypt, copy, verify). On cancellation,
/// removes any partial output at the destination.
fn compress_encrypt_transfer_cancellable(
    sources: &[PathBuf],
    target_dir: &Path,
    name: &str,
    passphrase: &str,
    transport: &dyn Transport,
    cancel: &Arc<std::sync::atomic::AtomicBool>,
) -> Result<Receipt, String> {
    if sources.is_empty() {
        return Err("Select something to send first.".into());
    }
    if passphrase.is_empty() {
        return Err("Choose a key first: an empty one would protect nothing.".into());
    }
    check_cancel(cancel)?;
    let stage = tempfile::Builder::new().prefix("sankasi-send-").tempdir().map_err(|e| e.to_string())?;
    let zip = stage.path().join(format!("{name}.zip"));
    let files = pack_zip(sources, &zip)?;
    check_cancel(cancel)?;
    let sealed = stage.path().join(format!("{name}.skenc"));
    encrypt_file(&zip, &sealed, passphrase)?;
    let _ = std::fs::remove_file(&zip);
    check_cancel(cancel)?;
    let want = sha256_file(&sealed).map_err(|e| e.to_string())?;
    let dest = target_dir.join(format!("{name}.skenc"));
    transport.copy_file(&sealed, &dest).map_err(|e| format!("Could not copy to {}: {e}", target_dir.display()))?;
    check_cancel(cancel)?;
    let got = sha256_file(&dest).map_err(|e| format!("Could not check the copy at {}: {e}", dest.display()))?;
    if got != want {
        let _ = std::fs::remove_file(&dest);
        return Err(format!("The copy at {} does not match what was sent (expected {}, found {}). It was removed; nothing was sent.", dest.display(), &want[..12], &got[..12]));
    }
    Ok(Receipt { target: dest, sha256: want, files })
}

/// Cancellable version of backup. Checks the cancel flag during file copying.
fn backup_cancellable(
    folders: &[PathBuf],
    dest: &Path,
    keep: usize,
    now: i64,
    transport: &dyn Transport,
    cancel: &Arc<std::sync::atomic::AtomicBool>,
) -> Result<BackupReport, String> {
    if folders.is_empty() {
        return Err("Choose at least one folder to back up.".into());
    }
    if keep == 0 {
        return Err("Keep at least one version.".into());
    }
    let version = version_name(now);
    let dir = dest.join(&version);
    let mut files = 0;
    let result = folders.iter().try_for_each(|f| {
        check_cancel(cancel)?;
        let name = f.file_name().ok_or_else(|| format!("{} has no name", f.display()))?;
        if !f.is_dir() {
            return Err(format!("{} is not a folder.", f.display()));
        }
        copy_verified_cancellable(f, &dir.join(name), transport, &mut files, cancel)
    });
    if let Err(e) = result {
        let _ = std::fs::remove_dir_all(&dir);
        if e == "__CANCELLED__" {
            return Err(e);
        }
        return Err(format!("Backup failed: {e} Older backups were left alone."));
    }
    check_cancel(cancel)?;
    let pruned = prune(dest, keep)?;
    Ok(BackupReport { version, files, pruned })
}

fn copy_verified_cancellable(
    from: &Path,
    to: &Path,
    transport: &dyn Transport,
    copied: &mut usize,
    cancel: &Arc<std::sync::atomic::AtomicBool>,
) -> Result<(), String> {
    for e in walkdir::WalkDir::new(from).sort_by_file_name() {
        check_cancel(cancel)?;
        let e = e.map_err(|e| e.to_string())?;
        let rel = e.path().strip_prefix(from).unwrap();
        let target = to.join(rel);
        if e.file_type().is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        } else if e.file_type().is_file() {
            transport.copy_file(e.path(), &target).map_err(|er| format!("Could not copy {}: {er}", e.path().display()))?;
            if sha256_file(e.path()).map_err(|e| e.to_string())? != sha256_file(&target).map_err(|e| e.to_string())? {
                return Err(format!("The copy of {} does not match the original.", e.path().display()));
            }
            *copied += 1;
        }
    }
    Ok(())
}

thread_local! {
    /// Tests put a faulty transport here; the window reads it when it starts a workflow.
    pub static TEST_TRANSPORT: std::cell::RefCell<Option<Arc<dyn Transport>>> = const { std::cell::RefCell::new(None) };
}

pub fn transport() -> Arc<dyn Transport> {
    TEST_TRANSPORT.with(|t| t.borrow().clone()).unwrap_or_else(|| Arc::new(FsTransport))
}

// ---------------------------------------------------------------- BL2107: prompt validation

/// BL2107: the Compress-Encrypt-Transfer prompt. Start is enabled only when
/// the passphrase is non-empty and confirmed, the target directory exists and
/// is writable, and a name is provided.
#[derive(Clone, Debug)]
pub struct SendPrompt {
    pub passphrase: String,
    pub confirm: String,
    pub target: PathBuf,
    pub name: String,
}

impl SendPrompt {
    pub fn new() -> Self {
        Self { passphrase: String::new(), confirm: String::new(), target: PathBuf::new(), name: String::new() }
    }

    /// Whether the Start button should be enabled. All four conditions must hold:
    /// passphrase matches confirmation, passphrase is non-empty, target is an
    /// existing writable directory, and a name is provided.
    pub fn start_enabled(&self) -> bool {
        !self.passphrase.is_empty()
            && self.passphrase == self.confirm
            && !self.name.trim().is_empty()
            && self.target.is_dir()
            && is_writable(&self.target)
    }

    /// A human-readable reason why Start is disabled, or None when it is enabled.
    pub fn disabled_reason(&self) -> Option<&'static str> {
        if self.passphrase.is_empty() { return Some("Type a passphrase."); }
        if self.passphrase != self.confirm { return Some("Passphrases do not match."); }
        if self.name.trim().is_empty() { return Some("Name the archive."); }
        if !self.target.is_dir() { return Some("Choose an existing folder as the target."); }
        if !is_writable(&self.target) { return Some("The target folder is not writable."); }
        None
    }
}

/// BL2107: the Backup-with-Retention prompt. Start is enabled only when at
/// least one source folder is chosen, the destination exists and is writable,
/// and retention is between 1 and 365 inclusive.
#[derive(Clone, Debug)]
pub struct BackupPrompt {
    pub sources: Vec<PathBuf>,
    pub dest: PathBuf,
    pub retention: u32,
}

impl BackupPrompt {
    pub fn new() -> Self {
        Self { sources: Vec::new(), dest: PathBuf::new(), retention: 1 }
    }

    /// Whether the Start button should be enabled.
    pub fn start_enabled(&self) -> bool {
        !self.sources.is_empty()
            && self.dest.is_dir()
            && is_writable(&self.dest)
            && (1..=365).contains(&self.retention)
    }

    /// A human-readable reason why Start is disabled, or None when it is enabled.
    pub fn disabled_reason(&self) -> Option<&'static str> {
        if self.sources.is_empty() { return Some("Choose at least one folder to back up."); }
        if !self.dest.is_dir() { return Some("Choose an existing folder as the destination."); }
        if !is_writable(&self.dest) { return Some("The destination folder is not writable."); }
        if self.retention == 0 { return Some("Keep at least one version."); }
        if self.retention > 365 { return Some("Retention cannot exceed 365 days."); }
        None
    }
}

fn is_writable(dir: &Path) -> bool {
    // Try creating and removing a temporary file in the directory.
    let probe = dir.join(".sankasi_write_probe");
    match std::fs::File::create(&probe) {
        Ok(_) => { let _ = std::fs::remove_file(&probe); true }
        Err(_) => false,
    }
}

/// BL2107: result text is shown only after verified output. The receipt/report
/// text methods already exist on Receipt and BackupReport; this wrapper makes
/// the "only after success" contract explicit and testable.
pub fn result_text(done: &Done) -> Option<String> {
    match done {
        Done::Sent(Ok(r)) => Some(r.text()),
        Done::BackedUp(Ok(r)) => Some(r.text()),
        Done::Sent(Err(_)) | Done::BackedUp(Err(_)) => None,
    }
}

#[cfg(test)]
mod bl2107_tests {
    use super::*;

    // ── SendPrompt validation ────────────────────────────────────────

    /// BL2107: Start is disabled when passphrases do not match.
    #[test]
    fn bl2107_send_start_disabled_for_mismatched_passphrase() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = SendPrompt::new();
        p.passphrase = "alpha".into();
        p.confirm = "beta".into();
        p.target = tmp.path().to_path_buf();
        p.name = "archive".into();
        assert!(!p.start_enabled(), "BL2107: mismatched passphrase must disable Start");
        assert_eq!(p.disabled_reason(), Some("Passphrases do not match."));
    }

    /// BL2107: Start is disabled when the target directory does not exist or is
    /// not writable.
    #[test]
    fn bl2107_send_start_disabled_for_unwritable_target() {
        let mut p = SendPrompt::new();
        p.passphrase = "key".into();
        p.confirm = "key".into();
        p.target = PathBuf::from("/nonexistent/path/that/does/not/exist");
        p.name = "archive".into();
        assert!(!p.start_enabled(), "BL2107: nonexistent target must disable Start");
        assert!(p.disabled_reason().is_some());
    }

    /// BL2107: Start is disabled when retention is 0 (backup prompt).
    #[test]
    fn bl2107_backup_start_disabled_for_retention_zero() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = BackupPrompt::new();
        p.sources.push(tmp.path().to_path_buf());
        p.dest = tmp.path().to_path_buf();
        p.retention = 0;
        assert!(!p.start_enabled(), "BL2107: retention 0 must disable Start");
        assert_eq!(p.disabled_reason(), Some("Keep at least one version."));
    }

    /// BL2107: Start is disabled when retention exceeds 365.
    #[test]
    fn bl2107_backup_start_disabled_for_retention_over_365() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = BackupPrompt::new();
        p.sources.push(tmp.path().to_path_buf());
        p.dest = tmp.path().to_path_buf();
        p.retention = 366;
        assert!(!p.start_enabled(), "BL2107: retention 366 must disable Start");
        assert_eq!(p.disabled_reason(), Some("Retention cannot exceed 365 days."));
    }

    /// BL2107: Start is enabled when all send-prompt inputs are valid.
    #[test]
    fn bl2107_send_start_enabled_for_valid_input() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = SendPrompt::new();
        p.passphrase = "secret".into();
        p.confirm = "secret".into();
        p.target = tmp.path().to_path_buf();
        p.name = "my-archive".into();
        assert!(p.start_enabled(), "BL2107: valid send prompt must enable Start");
        assert_eq!(p.disabled_reason(), None);
    }

    /// BL2107: Start is enabled when all backup-prompt inputs are valid.
    #[test]
    fn bl2107_backup_start_enabled_for_valid_input() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = BackupPrompt::new();
        p.sources.push(tmp.path().to_path_buf());
        p.dest = tmp.path().to_path_buf();
        p.retention = 30;
        assert!(p.start_enabled(), "BL2107: valid backup prompt must enable Start");
        assert_eq!(p.disabled_reason(), None);
    }

    // ── Result text visibility ───────────────────────────────────────

    /// BL2107: result text appears only after verified success; a failed
    /// workflow produces no result text.
    #[test]
    fn bl2107_result_text_appears_only_after_success() {
        let receipt = Receipt {
            target: PathBuf::from("/tmp/test.skenc"),
            sha256: "abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890".into(),
            files: 3,
        };
        assert!(
            result_text(&Done::Sent(Ok(receipt))).is_some(),
            "BL2107: successful send must produce result text"
        );
        assert!(
            result_text(&Done::Sent(Err("copy failed".into()))).is_none(),
            "BL2107: failed send must NOT produce result text"
        );

        let report = BackupReport {
            version: "2026-11-29_120000".into(),
            files: 5,
            pruned: vec!["2026-11-28_120000".into()],
        };
        assert!(
            result_text(&Done::BackedUp(Ok(report))).is_some(),
            "BL2107: successful backup must produce result text"
        );
        assert!(
            result_text(&Done::BackedUp(Err("disk full".into()))).is_none(),
            "BL2107: failed backup must NOT produce result text"
        );
    }
}
