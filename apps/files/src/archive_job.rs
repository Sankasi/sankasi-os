//! BL2634 / BL2635: compressing and extracting as background jobs with progress: zip, tar.gz, tar.xz and 7z to write; those and rar (read only)
//! to read. A job runs on its own thread and publishes its progress (file, percent, elapsed) at most every 100 ms or 1 % change, whichever is
//! sooner; cancelling stops the tool and removes everything the job wrote, so no partial archive or half-extracted folder is left. Extraction
//! goes into a staging folder next to the destination and is merged into it with the person's answer for names that already exist (skip,
//! replace, rename), so a cancelled or failed run changes nothing. The window shows the progress in its status bar; this module is the engine.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The archive formats a folder or file can be compressed to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Zip,
    TarGz,
    TarXz,
    SevenZ,
    /// BL2634: tar with zstd (the system `tar --zstd`).
    TarZst,
}

impl Format {
    pub const ALL: [Format; 5] = [Format::Zip, Format::TarGz, Format::TarXz, Format::SevenZ, Format::TarZst];

    pub fn ext(self) -> &'static str {
        match self {
            Format::Zip => "zip",
            Format::TarGz => "tar.gz",
            Format::TarXz => "tar.xz",
            Format::SevenZ => "7z",
            Format::TarZst => "tar.zst",
        }
    }

    /// The label of the context menu's format selector.
    pub fn label(self) -> &'static str {
        match self {
            Format::Zip => "Zip",
            Format::TarGz => "Tar (gzip)",
            Format::TarXz => "Tar (xz)",
            Format::SevenZ => "7-Zip",
            Format::TarZst => "Tar (zstd)",
        }
    }

    pub fn from_ext(e: &str) -> Option<Format> {
        Format::ALL.into_iter().find(|f| f.ext() == e)
    }
}

/// How often progress is published: every 100 ms, or at once when the percentage has moved by 1 point, whichever comes first.
pub const PUBLISH_EVERY: Duration = Duration::from_millis(100);

/// The publishing rule: `should_publish(now, percent)` is true when 100 ms have passed since the last publication or the percentage differs
/// from the published one by at least 1 point.
#[derive(Debug)]
pub struct Throttle {
    last: Option<(Instant, u8)>,
}

impl Throttle {
    pub fn new() -> Self {
        Throttle { last: None }
    }

    pub fn should_publish(&mut self, now: Instant, percent: u8) -> bool {
        let publish = match self.last {
            None => true,
            Some((t, p)) => now.saturating_duration_since(t) >= PUBLISH_EVERY || percent.abs_diff(p) >= 1,
        };
        if publish {
            self.last = Some((now, percent));
        }
        publish
    }
}

impl Default for Throttle {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Running,
    /// finished: the archive (compress) or the folder (extract)
    Done(PathBuf),
    Failed(String),
    Cancelled,
    /// extraction: the archive is encrypted and no (or a wrong) password was given
    NeedsPassword,
}

/// What the status bar shows of a job.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    /// the file being written or read
    pub file: String,
    pub percent: u8,
    pub elapsed: Duration,
    /// how many times progress was published (for tests and for redraw decisions)
    pub updates: u32,
    pub state: State,
}

impl Progress {
    fn new() -> Self {
        Progress { file: String::new(), percent: 0, elapsed: Duration::ZERO, updates: 0, state: State::Running }
    }
}

struct Shared {
    progress: Mutex<Progress>,
    cancel: AtomicBool,
    child: Mutex<Option<u32>>,
}

/// A running compression or extraction.
pub struct Job {
    shared: Arc<Shared>,
    started: Instant,
    thread: Option<std::thread::JoinHandle<()>>,
    /// what the job writes (the archive, the destination folder)
    pub output: PathBuf,
}

impl Job {
    /// A job that is not running anything and reports `progress` (tests of the status bar).
    #[cfg(test)]
    pub(crate) fn fixture(progress: Progress) -> Job {
        let shared = Arc::new(Shared { progress: Mutex::new(progress), cancel: AtomicBool::new(false), child: Mutex::new(None) });
        Job { shared, started: Instant::now(), thread: None, output: PathBuf::new() }
    }

    fn spawn(output: PathBuf, f: impl FnOnce(&Arc<Shared>, Instant) + Send + 'static) -> Job {
        let shared = Arc::new(Shared { progress: Mutex::new(Progress::new()), cancel: AtomicBool::new(false), child: Mutex::new(None) });
        let started = Instant::now();
        let s2 = shared.clone();
        let thread = std::thread::spawn(move || f(&s2, started));
        Job { shared, started, thread: Some(thread), output }
    }

    /// The progress as last published (elapsed is live).
    pub fn progress(&self) -> Progress {
        let mut p = self.shared.progress.lock().unwrap().clone();
        if p.state == State::Running {
            p.elapsed = self.started.elapsed();
        }
        p
    }

    /// Stop the job: the tool is killed and everything written is removed.
    pub fn cancel(&self) {
        self.shared.cancel.store(true, Ordering::SeqCst);
        if let Some(pid) = *self.shared.child.lock().unwrap() {
            // SAFETY: signalling the tool this job started
            unsafe { libc::kill(pid as i32, libc::SIGKILL) };
        }
    }

    /// Wait for the job to end (at most `limit`); its final progress.
    pub fn wait(&mut self, limit: Duration) -> Progress {
        let end = Instant::now() + limit;
        while self.progress().state == State::Running && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        if self.progress().state != State::Running {
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
        self.progress()
    }
}

fn publish(sh: &Shared, th: &mut Throttle, started: Instant, file: &str, percent: u8, force: bool) {
    if force || th.should_publish(Instant::now(), percent) {
        let mut p = sh.progress.lock().unwrap();
        p.file = file.to_string();
        p.percent = percent.min(100);
        p.elapsed = started.elapsed();
        p.updates += 1;
    }
}

fn finish(sh: &Shared, started: Instant, state: State) {
    let mut p = sh.progress.lock().unwrap();
    if matches!(state, State::Done(_)) {
        p.percent = 100;
    }
    p.elapsed = started.elapsed();
    p.updates += 1;
    p.state = state;
}

/// Total bytes of everything under `path` (a file: its size).
pub fn tree_bytes(path: &Path) -> u64 {
    walkdir::WalkDir::new(path).into_iter().filter_map(|e| e.ok()).filter(|e| e.file_type().is_file()).filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()
}

/// BL2512: estimated compressed size for the compress dialog's size preview.
/// Returns raw content size plus per-format container overhead (headers, directory
/// records). For incompressible data the archive is at least as large as the input;
/// compressible content will be smaller than this estimate. The UI updates the
/// displayed size asynchronously as the job progresses.
pub fn estimate_compress_size(source: &Path, format: Format) -> u64 {
    let raw = tree_bytes(source);
    let file_count = walkdir::WalkDir::new(source)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .count() as u64;
    let overhead = match format {
        // tar: 512-byte header per entry + end-of-archive markers + xz stream headers and block padding
        Format::TarXz => file_count * 512 + 65536,
        Format::TarGz | Format::TarZst => file_count * 512 + 1024,
        // zip: ~30 bytes local header + ~46 bytes central directory per entry + end record
        Format::Zip => file_count * 76 + 64,
        // 7z: solid archive header + minimal per-file overhead
        Format::SevenZ => file_count * 20 + 128,
    };
    raw + overhead
}

/// The archive's name for `source` in `format`, in `dir`, not colliding with a file that is there: "name.zip", then "name (2).zip".
pub fn archive_path(dir: &Path, source: &Path, format: Format) -> PathBuf {
    let name = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "archive".into());
    let first = dir.join(format!("{name}.{}", format.ext()));
    if !first.exists() {
        return first;
    }
    (2..).map(|i| dir.join(format!("{name} ({i}).{}", format.ext()))).find(|p| !p.exists()).unwrap()
}

/// Compress `source` (a file or a folder) into `dir` as `format`. The archive appears under its own name only when it is complete: it is
/// written as a hidden partial file and renamed, so cancelling leaves nothing behind.
pub fn compress(source: &Path, dir: &Path, format: Format) -> Result<Job, String> {
    if !source.exists() {
        return Err(format!("{} does not exist", source.display()));
    }
    let archive = archive_path(dir, source, format);
    let partial = dir.join(format!(".{}.partial", archive.file_name().unwrap().to_string_lossy()));
    let source = source.to_path_buf();
    let dir = dir.to_path_buf();
    let out = archive.clone();
    Ok(Job::spawn(archive, move |sh, started| run_compress(sh, started, &source, &dir, format, &partial, &out)))
}

fn run_compress(sh: &Arc<Shared>, started: Instant, source: &Path, dir: &Path, format: Format, partial: &Path, out: &Path) {
    let total = tree_bytes(source).max(1);
    let name = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut th = Throttle::new();
    let mut cmd = match format {
        Format::Zip => {
            let mut c = Command::new("zip");
            c.args(["-r", "-v"]).arg("-").arg(&name);
            c
        }
        Format::TarGz | Format::TarXz | Format::TarZst => {
            let mut c = Command::new("tar");
            c.arg(match format { Format::TarGz => "-czvf", Format::TarXz => "-cJvf", _ => "--zstd" });
            if format == Format::TarZst {
                c.arg("-cvf");
            }
            c.arg("-").arg(&name);
            c
        }
        Format::SevenZ => {
            let mut c = Command::new("7z");
            c.args(["a", "-bsp1", "-bso0", "-y", "-t7z"]).arg(partial).arg(&name);
            c
        }
    };
    cmd.current_dir(dir_of(source, dir)).stdin(Stdio::null()).stderr(Stdio::null());
    // zip and tar write the archive to stdout (a file we hold open), their listing of names goes to stderr/stdout accordingly:
    // zip -v writes "adding:" lines to stderr, tar -v writes names to stderr when the archive is stdout
    let out_file = if format == Format::SevenZ { None } else { std::fs::File::create(partial).ok() };
    match (&out_file, format) {
        (Some(f), Format::Zip) | (Some(f), Format::TarGz) | (Some(f), Format::TarXz) | (Some(f), Format::TarZst) => {
            cmd.stdout(f.try_clone().map(Stdio::from).unwrap_or(Stdio::null()));
            cmd.stderr(Stdio::piped());
        }
        _ => {
            cmd.stdout(Stdio::piped());
        }
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(partial);
            return finish(sh, started, State::Failed(format!("could not start {}: {e}", if format == Format::SevenZ { "7z" } else if format == Format::Zip { "zip" } else { "tar" })));
        }
    };
    *sh.child.lock().unwrap() = Some(child.id());
    let base = dir_of(source, dir);
    let mut done: u64 = 0;
    let reader: Box<dyn Read + Send> = match format {
        Format::SevenZ => Box::new(child.stdout.take().unwrap()),
        _ => Box::new(child.stderr.take().unwrap()),
    };
    // 7z writes "  42%" with carriage returns; zip and tar write one name per line
    let mut buf = Vec::new();
    let mut r = BufReader::new(reader);
    #[allow(unused_assignments)] // BL4845 warnings sweep
    let mut last_file = String::new();
    loop {
        buf.clear();
        let n = r.read_until(if format == Format::SevenZ { b'\r' } else { b'\n' }, &mut buf).unwrap_or(0);
        if n == 0 {
            break;
        }
        let text = String::from_utf8_lossy(&buf);
        let text = text.trim();
        if format == Format::SevenZ {
            if let Some(p) = text.split('%').next().and_then(|s| s.trim().parse::<u8>().ok()).filter(|_| text.contains('%')) {
                publish(sh, &mut th, started, &name, p.min(99), false);
            }
        } else {
            let file = text.strip_prefix("adding: ").map(|r| r.rsplit_once(" (").map_or(r, |(a, _)| a)).unwrap_or(text).trim().to_string();
            if file.is_empty() {
                continue;
            }
            done += std::fs::symlink_metadata(base.join(&file)).ok().filter(|m| m.is_file()).map_or(0, |m| m.len());
            last_file = file;
            publish(sh, &mut th, started, &last_file, ((done * 100 / total) as u8).min(99), false);
        }
        if sh.cancel.load(Ordering::SeqCst) {
            break;
        }
    }
    if sh.cancel.load(Ordering::SeqCst) {
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_file(partial);
        return finish(sh, started, State::Cancelled);
    }
    let status = child.wait();
    *sh.child.lock().unwrap() = None;
    match status {
        Ok(s) if s.success() && sh.cancel.load(Ordering::SeqCst) == false => match std::fs::rename(partial, out) {
            Ok(()) => finish(sh, started, State::Done(out.to_path_buf())),
            Err(e) => {
                let _ = std::fs::remove_file(partial);
                finish(sh, started, State::Failed(e.to_string()))
            }
        },
        Ok(_) if sh.cancel.load(Ordering::SeqCst) => {
            let _ = std::fs::remove_file(partial);
            finish(sh, started, State::Cancelled)
        }
        Ok(s) => {
            let _ = std::fs::remove_file(partial);
            finish(sh, started, State::Failed(format!("compression failed with exit code {:?}", s.code())))
        }
        Err(e) => {
            let _ = std::fs::remove_file(partial);
            finish(sh, started, State::Failed(e.to_string()))
        }
    }
}

/// The folder the tools run in: the source's parent (so entries are named relative to it).
fn dir_of(source: &Path, fallback: &Path) -> PathBuf {
    source.parent().filter(|p| !p.as_os_str().is_empty()).map(|p| p.to_path_buf()).unwrap_or_else(|| fallback.to_path_buf())
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Extraction
// ---------------------------------------------------------------------------------------------------------------------------------

/// What to do with a name that already exists in the destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    Skip,
    Replace,
    Rename,
}

impl Resolution {
    pub const ALL: [Resolution; 3] = [Resolution::Skip, Resolution::Replace, Resolution::Rename];

    pub fn label(self) -> &'static str {
        match self {
            Resolution::Skip => "Skip",
            Resolution::Replace => "Replace",
            Resolution::Rename => "Keep both (rename)",
        }
    }
}

/// An entry of an archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
}

/// What listing an archive found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    pub entries: Vec<Entry>,
    /// file contents (or names) are encrypted
    pub encrypted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListError {
    /// encrypted and no password was given, or the one given is wrong
    Password,
    Other(String),
}

/// The archive's stem: its name without the archive extension ("report.tar.xz" is "report").
pub fn archive_stem(name: &str) -> String {
    let lower = name.to_lowercase();
    for ext in [".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst", ".tgz", ".txz", ".tbz2", ".tzst", ".zip", ".7z", ".rar", ".tar", ".gz", ".xz", ".bz2"] {
        if lower.ends_with(ext) {
            return name[..name.len() - ext.len()].to_string();
        }
    }
    name.to_string()
}

/// Where an extraction goes: a folder named after the archive beside it by default ("Extract"), or the archive's own folder ("Extract Here").
pub fn destination(archive: &Path, here: bool) -> PathBuf {
    let parent = archive.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    if here {
        parent
    } else {
        parent.join(archive_stem(&archive.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()))
    }
}

/// Whether the system tool can read this archive type (rar is read-only; it needs the 7z rar codec).
pub fn can_read(archive: &Path) -> bool {
    let n = archive.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    [".zip", ".7z", ".rar", ".tar", ".tar.gz", ".tgz", ".tar.xz", ".txz", ".tar.bz2", ".tbz2", ".tar.zst", ".tzst"].iter().any(|e| n.ends_with(e))
}

/// Whether `archive` is read by this process (zip and the tar family) rather than by the system 7z.
fn in_process(archive: &Path) -> bool {
    let n = archive.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    n.ends_with(".zip") || [".tar", ".tar.gz", ".tgz", ".tar.xz", ".txz", ".tar.bz2", ".tbz2", ".tar.zst", ".tzst"].iter().any(|e| n.ends_with(e))
}

fn list_zip(archive: &Path) -> Result<Listing, ListError> {
    let f = std::fs::File::open(archive).map_err(|e| ListError::Other(e.to_string()))?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| ListError::Other(e.to_string()))?;
    let mut entries = Vec::new();
    let mut encrypted = false;
    for i in 0..z.len() {
        let e = z.by_index_raw(i).map_err(|e| ListError::Other(e.to_string()))?;
        encrypted |= e.encrypted();
        entries.push(Entry { name: e.name().trim_end_matches('/').to_string(), size: e.size(), is_dir: e.is_dir() });
    }
    Ok(Listing { entries, encrypted })
}

/// `tar -tvf`: "-rw-r--r-- owner/group     1234 2024-05-01 10:00 path/name".
fn list_tar(archive: &Path) -> Result<Listing, ListError> {
    let out = Command::new("tar").arg("-tvf").arg(archive).stdin(Stdio::null()).output().map_err(|e| ListError::Other(format!("could not start tar: {e}")))?;
    if !out.status.success() {
        return Err(ListError::Other(String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("could not read the archive").to_string()));
    }
    let mut entries = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let mut rest = line;
        let mut toks: Vec<&str> = Vec::new();
        for _ in 0..5 {
            rest = rest.trim_start();
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            toks.push(&rest[..end]);
            rest = &rest[end..];
        }
        let name = rest.trim_start();
        let name = name.split(" -> ").next().unwrap_or(name);
        if toks.len() == 5 && !name.is_empty() {
            entries.push(Entry { name: name.trim_end_matches('/').to_string(), size: toks[2].parse().unwrap_or(0), is_dir: toks[0].starts_with('d') });
        }
    }
    Ok(Listing { entries, encrypted: false })
}

/// List `archive` (`password` for an encrypted one).
pub fn list(archive: &Path, password: Option<&str>) -> Result<Listing, ListError> {
    if in_process(archive) {
        let n = archive.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let l = if n.ends_with(".zip") { list_zip(archive)? } else { list_tar(archive)? };
        // an encrypted zip is opened by the system 7z (the in-process reader has no password support)
        if l.encrypted {
            return if password.is_none_or(|p| p.is_empty()) { Err(ListError::Password) } else { list_7z(archive, password) };
        }
        return Ok(l);
    }
    list_7z(archive, password)
}

fn list_7z(archive: &Path, password: Option<&str>) -> Result<Listing, ListError> {
    let mut cmd = Command::new("7z");
    cmd.args(["l", "-slt", "-y"]).arg(format!("-p{}", password.unwrap_or(""))).arg(archive).stdin(Stdio::null());
    let out = cmd.output().map_err(|e| ListError::Other(format!("could not start 7z: {e}")))?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    let lower = text.to_lowercase();
    if lower.contains("wrong password") || lower.contains("enter password") || (lower.contains("cannot open encrypted archive")) {
        return Err(ListError::Password);
    }
    if !out.status.success() && !text.contains("----------") {
        return Err(ListError::Other(text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("could not read the archive").to_string()));
    }
    let mut entries = Vec::new();
    let mut encrypted = false;
    let mut in_entries = false;
    let (mut name, mut size, mut dir, mut enc) = (String::new(), 0u64, false, false);
    let flush = |name: &mut String, size: &mut u64, dir: &mut bool, enc: &mut bool, entries: &mut Vec<Entry>, encrypted: &mut bool| {
        if !name.is_empty() {
            entries.push(Entry { name: std::mem::take(name), size: *size, is_dir: *dir });
            *encrypted |= *enc;
        }
        *size = 0;
        *dir = false;
        *enc = false;
    };
    for line in text.lines() {
        if line.starts_with("----------") {
            in_entries = true;
            continue;
        }
        if !in_entries {
            continue;
        }
        if line.trim().is_empty() {
            flush(&mut name, &mut size, &mut dir, &mut enc, &mut entries, &mut encrypted);
        } else if let Some(v) = line.strip_prefix("Path = ") {
            flush(&mut name, &mut size, &mut dir, &mut enc, &mut entries, &mut encrypted);
            name = v.to_string();
        } else if let Some(v) = line.strip_prefix("Size = ") {
            size = v.trim().parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("Folder = ") {
            dir = v.trim() == "+";
        } else if let Some(v) = line.strip_prefix("Encrypted = ") {
            enc = v.trim() == "+";
        } else if let Some(v) = line.strip_prefix("Attributes = ") {
            // BL3809: 7z -slt lists directories with "Attributes = D ..." but not always "Folder = +".
            // Detect directory from the first character of the Attributes value.
            if v.trim().starts_with('D') {
                dir = true;
            }
        }
    }
    flush(&mut name, &mut size, &mut dir, &mut enc, &mut entries, &mut encrypted);
    if encrypted && password.is_none_or(|p| p.is_empty()) {
        return Err(ListError::Password);
    }
    Ok(Listing { entries, encrypted })
}

/// The names of `listing` that already exist under `dest` (top-level paths, as the conflict dialog lists them).
pub fn conflicts(listing: &Listing, dest: &Path) -> Vec<String> {
    listing.entries.iter().filter(|e| !e.is_dir).map(|e| e.name.clone()).filter(|n| dest.join(n).exists()).collect()
}

/// How an extraction treats what is in the archive and what is already in the destination (BL2635).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// what to do with a name that exists and has no answer of its own
    pub resolution: Resolution,
    /// answers for single names ("a/b.txt": the path as the archive lists it)
    pub per_file: std::collections::HashMap<String, Resolution>,
    /// only these files (as the archive lists them) are kept; None = everything
    pub only: Option<std::collections::HashSet<String>>,
}

impl Plan {
    pub fn all(resolution: Resolution) -> Plan {
        Plan { resolution, per_file: Default::default(), only: None }
    }

    fn resolution_of(&self, rel: &str) -> Resolution {
        self.per_file.get(rel).copied().unwrap_or(self.resolution)
    }
}

/// Extract `archive` into `dest`. With no `password` an encrypted archive ends in `State::NeedsPassword` (ask, then start again with it).
/// Names already in `dest` are handled by `resolution`.
pub fn extract(archive: &Path, dest: &Path, password: Option<String>, resolution: Resolution) -> Result<Job, String> {
    extract_plan(archive, dest, password, Plan::all(resolution))
}

/// `extract` with a plan: selected files only and an answer per name (BL2635).
pub fn extract_plan(archive: &Path, dest: &Path, password: Option<String>, plan: Plan) -> Result<Job, String> {
    if !archive.is_file() {
        return Err(format!("{} is not a file", archive.display()));
    }
    let (archive, dest_p) = (archive.to_path_buf(), dest.to_path_buf());
    Ok(Job::spawn(dest.to_path_buf(), move |sh, started| run_extract(sh, started, &archive, &dest_p, password.as_deref(), &plan)))
}

/// Remove from `staging` every file that is not in `only`, then the folders left empty (a folder the archive lists itself stays only
/// while something below it does).
fn prune_to(staging: &Path, only: &std::collections::HashSet<String>) {
    for e in walkdir::WalkDir::new(staging).contents_first(true).into_iter().filter_map(|e| e.ok()) {
        let rel = e.path().strip_prefix(staging).unwrap_or(e.path()).to_string_lossy().into_owned();
        if rel.is_empty() {
            continue;
        }
        if e.file_type().is_dir() {
            let _ = std::fs::remove_dir(e.path()); // only when empty
        } else if !only.contains(&rel) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn run_extract(sh: &Arc<Shared>, started: Instant, archive: &Path, dest: &Path, password: Option<&str>, plan: &Plan) {
    let _resolution = plan.resolution;
    let listing = match list(archive, password) {
        Ok(l) => l,
        Err(ListError::Password) => return finish(sh, started, State::NeedsPassword),
        Err(ListError::Other(e)) => return finish(sh, started, State::Failed(e)),
    };
    let total: u64 = listing.entries.iter().map(|e| e.size).sum::<u64>().max(1);
    let parent = dest.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    let staging = parent.join(format!(".{}.extracting-{}", dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    if let Err(e) = std::fs::create_dir_all(&staging) {
        return finish(sh, started, State::Failed(e.to_string()));
    }
    let status = if in_process(archive) && !listing.encrypted {
        // zip and tar: written by this process with the sandbox's protections (entries that would leave the folder, links outside it, bombs)
        let mut th = Throttle::new();
        let res = std::thread::scope(|s| {
            let h = s.spawn(|| {
                let n = archive.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                if n.ends_with(".tar.zst") || n.ends_with(".tzst") {
                    // zstd is decompressed to a plain tar first (outside the staging folder), then read by the same sandboxed reader
                    let tmp = staging.with_extension("zst-tar");
                    let st = Command::new("zstd").args(["-d", "-q", "-f", "-o"]).arg(&tmp).arg(archive).status();
                    if !st.is_ok_and(|s| s.success()) {
                        let _ = std::fs::remove_file(&tmp);
                        return Err("zstd could not decompress the archive".to_string());
                    }
                    let tar = tmp.with_file_name(format!("{}.tar", tmp.file_name().unwrap().to_string_lossy()));
                    let _ = std::fs::rename(&tmp, &tar);
                    let r = crate::archive_extract::extract_cancellable(&tar, &staging, false, Some(&sh.cancel));
                    let _ = std::fs::remove_file(&tar);
                    r
                } else {
                    crate::archive_extract::extract_cancellable(archive, &staging, false, Some(&sh.cancel))
                }
            });
            while !h.is_finished() {
                let written = tree_bytes(&staging);
                let latest = newest_file(&staging).unwrap_or_default();
                publish(sh, &mut th, started, &latest, ((written * 100 / total) as u8).min(99), false);
                std::thread::sleep(Duration::from_millis(20));
            }
            h.join().unwrap_or_else(|_| Err("extraction stopped".into()))
        });
        if sh.cancel.load(Ordering::SeqCst) {
            let _ = std::fs::remove_dir_all(&staging);
            return finish(sh, started, State::Cancelled);
        }
        match res {
            Ok(_) => Ok(std::process::ExitStatus::default()),
            Err(e) => {
                let _ = std::fs::remove_dir_all(&staging);
                return finish(sh, started, State::Failed(e));
            }
        }
    } else {
        let mut cmd = Command::new("7z");
        cmd.args(["x", "-y", "-aoa", "-bso0", "-bsp0"]).arg(format!("-p{}", password.unwrap_or(""))).arg(format!("-o{}", staging.display())).arg(archive).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&staging);
                return finish(sh, started, State::Failed(format!("could not start 7z: {e}")));
            }
        };
        *sh.child.lock().unwrap() = Some(child.id());
        let mut th = Throttle::new();
        // progress is what has been written below the staging folder against what the archive says it holds
        let st = loop {
            match child.try_wait() {
                Ok(Some(s)) => break Ok(s),
                Ok(None) => {}
                Err(e) => break Err(e),
            }
            if sh.cancel.load(Ordering::SeqCst) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_dir_all(&staging);
                return finish(sh, started, State::Cancelled);
            }
            let written = tree_bytes(&staging);
            let latest = newest_file(&staging).unwrap_or_default();
            publish(sh, &mut th, started, &latest, ((written * 100 / total) as u8).min(99), false);
            std::thread::sleep(Duration::from_millis(20));
        };
        *sh.child.lock().unwrap() = None;
        if sh.cancel.load(Ordering::SeqCst) {
            let _ = std::fs::remove_dir_all(&staging);
            return finish(sh, started, State::Cancelled);
        }
        st
    };
    match status {
        Ok(s) if s.success() => {}
        Ok(s) => {
            let _ = std::fs::remove_dir_all(&staging);
            return finish(sh, started, if s.code() == Some(2) && listing.encrypted { State::NeedsPassword } else { State::Failed(format!("extraction failed with exit code {:?}", s.code())) });
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            return finish(sh, started, State::Failed(e.to_string()));
        }
    }
    if let Some(only) = &plan.only {
        prune_to(&staging, only);
    }
    // merge into the destination, applying the answer for names that exist
    if let Err(e) = std::fs::create_dir_all(dest).and_then(|_| merge(&staging, &staging, dest, plan)) {
        let _ = std::fs::remove_dir_all(&staging);
        return finish(sh, started, State::Failed(e.to_string()));
    }
    let _ = std::fs::remove_dir_all(&staging);
    finish(sh, started, State::Done(dest.to_path_buf()))
}

fn newest_file(dir: &Path) -> Option<String> {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .max_by_key(|e| e.metadata().ok().and_then(|m| m.modified().ok()))
        .map(|e| e.path().strip_prefix(dir).unwrap_or(e.path()).to_string_lossy().into_owned())
}

/// A free name beside `path`: "report (2).txt" when "report.txt" is taken, then "report (3).txt".
pub fn renamed(path: &Path) -> PathBuf {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..).map(|i| path.with_file_name(format!("{stem} ({i}){ext}"))).find(|p| !p.exists()).unwrap()
}

fn merge(root: &Path, from: &Path, to: &Path, plan: &Plan) -> std::io::Result<()> {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        let ft = entry.file_type()?;
        if ft.is_dir() && dst.is_dir() {
            merge(root, &src, &dst, plan)?;
        } else if dst.symlink_metadata().is_ok() {
            let rel = src.strip_prefix(root).unwrap_or(&src).to_string_lossy().into_owned();
            match plan.resolution_of(&rel) {
                Resolution::Skip => {}
                Resolution::Replace => {
                    if dst.is_dir() { std::fs::remove_dir_all(&dst)? } else { std::fs::remove_file(&dst)? }
                    move_path(&src, &dst)?;
                }
                Resolution::Rename => move_path(&src, &renamed(&dst))?,
            }
        } else {
            move_path(&src, &dst)?;
        }
    }
    Ok(())
}

fn move_path(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::rename(from, to).or_else(|_| {
        // another filesystem: copy then remove
        if from.is_dir() {
            copy_tree(from, to)?;
            std::fs::remove_dir_all(from)
        } else {
            std::fs::copy(from, to)?;
            std::fs::remove_file(from)
        }
    })
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let t = to.join(e.file_name());
        if e.file_type()?.is_dir() { copy_tree(&e.path(), &t)? } else { std::fs::copy(e.path(), t)?; }
    }
    Ok(())
}

#[cfg(test)]
#[path = "archive_job_tests.rs"]
mod archive_job_tests;
