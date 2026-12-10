//! BL313: interactive transfers run off the event thread. A pollable wake socket
//! carries progress; pause, conflict and cancel wait on a condition variable.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::dialogs::{ConflictAction, ConflictDialog, CopyProgress};
use crate::model::Entry;
use crate::ops::Report;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime};

pub enum Update {
    Progress(CopyProgress),
    Conflict(ConflictDialog),
    Finished {
        report: Report,
        moved: Vec<(PathBuf, PathBuf)>,
        cancelled: bool,
    },
}

#[derive(Default)]
struct Control {
    started: bool,
    paused: bool,
    cancelled: bool,
    decision: Option<(ConflictAction, bool)>,
    /// BL3449: the name the person gave the incoming file with Rename
    rename_to: Option<String>,
}

pub struct Transfer {
    control: Arc<(Mutex<Control>, Condvar)>,
    receiver: mpsc::Receiver<Update>,
    wake: UnixStream,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Transfer {
    pub fn spawn(sources: Vec<PathBuf>, destination: PathBuf, moving: bool) -> io::Result<Self> {
        Self::spawn_limited(sources, destination, moving, None)
    }
    /// Like `spawn`, with an optional speed cap in bytes per second (BL1611).
    pub fn spawn_limited(sources: Vec<PathBuf>, destination: PathBuf, moving: bool, limit_bps: Option<u64>) -> io::Result<Self> {
        Self::spawn_opts(sources, destination, moving, limit_bps, false, false)
    }
    /// With `verify`, every staged copy is read back and compared with its source before it becomes visible (BL1612).
    /// `via_copy` (BL1764): a move to a place without an atomic move is copy, verify, then delete the original.
    pub fn spawn_opts(sources: Vec<PathBuf>, destination: PathBuf, moving: bool, limit_bps: Option<u64>, verify: bool, via_copy: bool) -> io::Result<Self> {
        let (wake, notify) = UnixStream::pair()?;
        wake.set_nonblocking(true)?;
        notify.set_nonblocking(true)?;
        let (sender, receiver) = mpsc::channel();
        let control = Arc::new((Mutex::new(Control::default()), Condvar::new()));
        let shared = control.clone();
        let thread = std::thread::Builder::new()
            .name("files-transfer".into())
            .spawn(move || {
                let mut worker = Worker {
                    control: shared,
                    sender,
                    notify,
                    progress: CopyProgress::new(sources.len(), 0),
                    last_update: Instant::now(),
                    eta_last_update: Instant::now(),
                    report: Report::new(if moving { "Moved" } else { "Copied" }),
                    moved: Vec::new(),
                    limit_bps,
                    verify: verify || via_copy,
                    via_copy,
                };
                worker.run(sources, destination, moving);
            })?;
        Ok(Self {
            control,
            receiver,
            wake,
            thread: Some(thread),
        })
    }
    pub fn fd(&self) -> RawFd {
        self.wake.as_raw_fd()
    }
    pub fn start(&self) {
        let mut control = self.control.0.lock().unwrap();
        if !control.started {
            control.started = true;
            self.control.1.notify_all();
        }
    }
    pub fn pause(&self, paused: bool) {
        self.control.0.lock().unwrap().paused = paused;
        self.control.1.notify_all();
    }
    pub fn cancel(&self) {
        self.control.0.lock().unwrap().cancelled = true;
        self.control.1.notify_all();
    }
    pub fn cancelled(&self) -> bool {
        self.control.0.lock().unwrap().cancelled
    }
    /// BL3449: Rename, to this name.
    pub fn resolve_rename(&self, name: String) {
        {
            let mut c = self.control.0.lock().unwrap();
            c.rename_to = Some(name);
            c.decision = Some((ConflictAction::Rename, false));
        }
        self.control.1.notify_all();
    }
    pub fn resolve(&self, action: ConflictAction, all: bool) {
        self.control.0.lock().unwrap().decision = Some((action, all));
        self.control.1.notify_all();
    }
    pub fn updates(&mut self) -> Vec<Update> {
        let mut bytes = [0; 256];
        while self.wake.read(&mut bytes).is_ok_and(|n| n > 0) {}
        self.receiver.try_iter().collect()
    }
}
impl Drop for Transfer {
    fn drop(&mut self) {
        self.cancel();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Worker {
    control: Arc<(Mutex<Control>, Condvar)>,
    sender: mpsc::Sender<Update>,
    notify: UnixStream,
    progress: CopyProgress,
    last_update: Instant,
    /// BL3445: ETA and speed are recalculated at most every 500 ms so the display
    /// does not jitter on every 33 ms progress tick.
    eta_last_update: Instant,
    report: Report,
    moved: Vec<(PathBuf, PathBuf)>,
    limit_bps: Option<u64>,
    verify: bool,
    via_copy: bool,
}
impl Worker {
    fn send(&mut self, update: Update) {
        if self.sender.send(update).is_err() {
            self.control.0.lock().unwrap().cancelled = true;
        }
        let _ = self.notify.write(&[1]); // A full socket already wakes the UI.
    }
    fn progress(&mut self, force: bool) {
        if force || self.last_update.elapsed() >= Duration::from_millis(33) {
            self.send(Update::Progress(self.progress.clone()));
            self.last_update = Instant::now();
        }
    }
    fn checkpoint(&mut self) -> io::Result<()> {
        let shared = self.control.clone();
        let mut control = shared.0.lock().unwrap();
        let mut announced = false;
        while (!control.started || control.paused) && !control.cancelled {
            if control.started && control.paused && !announced {
                self.progress.paused = true;
                // Do not hold the control mutex while publishing an update.
                drop(control);
                self.progress(true);
                control = shared.0.lock().unwrap();
                announced = true;
                continue;
            }
            control = shared.1.wait(control).unwrap();
        }
        self.progress.paused = false;
        if control.cancelled {
            Err(io::Error::from(io::ErrorKind::Interrupted))
        } else {
            Ok(())
        }
    }
    fn cancelled(&self) -> bool {
        self.control.0.lock().unwrap().cancelled
    }
    fn scan(&mut self, path: &Path) -> io::Result<(usize, u64)> {
        self.checkpoint()?;
        let metadata = std::fs::symlink_metadata(path)?;
        if !metadata.is_dir() {
            return Ok((
                1,
                if metadata.is_file() {
                    metadata.len()
                } else {
                    0
                },
            ));
        }
        let (mut items, mut bytes) = (1, 0);
        for entry in std::fs::read_dir(path)? {
            let (i, b) = self.scan(&entry?.path())?;
            items += i;
            bytes += b;
        }
        Ok((items, bytes))
    }
    /// BL1763: the copy is anchored on the two folders it runs between and then goes one name at a time, never by a path
    /// that could be re-pointed: a folder swapped for a link mid-copy fails with ELOOP and the copy stops.
    fn copy(&mut self, source: &Path, target: &Path) -> io::Result<()> {
        let ((sp, sn), (dp, dn)) = (crate::safefs::Dir::parent_of(source)?, crate::safefs::Dir::parent_of(target)?);
        self.copy_node(&sp, &sn, &dp, &dn)
    }
    fn copy_node(&mut self, sp: &crate::safefs::Dir, sn: &std::ffi::OsStr, dp: &crate::safefs::Dir, dn: &std::ffi::OsStr) -> io::Result<()> {
        use crate::safefs as sf;
        self.checkpoint()?;
        self.progress.current_file = sn.to_string_lossy().into();
        let st = sp.stat(sn)?;
        let mode = st.st_mode & 0o7777;
        if sf::is_dir(&st) {
            dp.mkdir(dn, 0o700)?;
            let (sd, dd) = (sp.open_dir(sn)?, dp.open_dir(dn)?);
            for name in sd.names()? {
                self.copy_node(&sd, &name, &dd, &name)?;
            }
            dd.fchmod(mode)?;
        } else if sf::is_symlink(&st) {
            dp.symlink(&sp.read_link(sn)?, dn)?;
        } else if st.st_mode & libc::S_IFMT == libc::S_IFREG {
            let mut input = sp.open_read(sn)?;
            let mut output = dp.create_file(dn, 0o600)?;
            let mut buffer = vec![0; self.limit_bps.map_or(256 * 1024, |l| (l / 20).clamp(512, 256 * 1024) as usize)];
            loop {
                self.checkpoint()?;
                let n = input.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                output.write_all(&buffer[..n])?;
                if let Some(limit) = self.limit_bps {
                    std::thread::sleep(Duration::from_secs_f64(n as f64 / limit.max(1) as f64));
                }
                self.progress.bytes_done += n as u64;
                self.progress(false);
            }
            output.flush()?;
            if unsafe { libc::fchmod(output.as_raw_fd(), mode as libc::mode_t) } != 0 {
                return Err(io::Error::last_os_error());
            }
        } else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Only regular files, folders and symbolic links can be copied",
            ));
        }
        self.progress.items_done += 1;
        self.progress(false);
        Ok(())
    }
    fn conflict(
        &mut self,
        source: &Path,
        target: &Path,
        remaining: usize,
    ) -> io::Result<(ConflictAction, bool)> {
        let existing = std::fs::symlink_metadata(target)?;
        let incoming = std::fs::symlink_metadata(source)?;
        let entry = Entry {
            name: target
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            path: target.into(),
            is_dir: existing.is_dir(),
            size: existing.len(),
            modified: existing.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            mime: String::new(),
        };
        self.send(Update::Conflict(ConflictDialog::new(
            &entry,
            source,
            incoming.len(),
            incoming.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            &source.parent().unwrap_or(source).to_string_lossy(),
            remaining,
        )));
        let shared = self.control.clone();
        let mut control = shared.0.lock().unwrap();
        loop {
            if control.cancelled {
                return Err(io::Error::from(io::ErrorKind::Interrupted));
            }
            if let Some(answer) = control.decision.take() {
                return Ok(answer);
            }
            control = shared.1.wait(control).unwrap();
        }
    }
    fn transfer(
        &mut self,
        source: &Path,
        target: &Path,
        moving: bool,
        replace: bool,
        counts: (usize, u64),
    ) -> io::Result<()> {
        self.checkpoint()?;
        if moving && !replace && !self.via_copy {
            match rename_new(source, target) {
                Ok(()) => {
                    self.progress.items_done += counts.0;
                    self.progress.bytes_done += counts.1;
                    self.moved.push((source.into(), target.into()));
                    return Ok(());
                }
                Err(error) if error.raw_os_error() == Some(libc::EXDEV) => {}
                Err(error) => return Err(error),
            }
        }
        // The destination becomes visible only after its complete staged copy.
        // Cancel/error drops the staging directory and preserves both originals.
        let staging = tempfile::Builder::new()
            .prefix(".sankasi-transfer-")
            .tempdir_in(target.parent().unwrap())?;
        let copied = staging.path().join("incoming");
        self.copy(source, &copied)?;
        self.checkpoint()?;
        if self.verify && !crate::ops::same_content(source, &copied)? {
            return Err(io::Error::other("the copy does not match the original"));
        }
        let backup = staging.path().join("previous");
        let backed_up = replace && occupied(target);
        if backed_up {
            rename_new(target, &backup)?;
        }
        if let Err(error) = rename_new(&copied, target) {
            if backed_up && rename_new(&backup, target).is_err() {
                let saved = staging.keep();
                return Err(io::Error::other(format!(
                    "{error}; original destination preserved in {}",
                    saved.join("previous").display()
                )));
            }
            return Err(error);
        }
        if moving {
            crate::safefs::remove_path(source)?;
            self.moved.push((source.into(), target.into()));
        }
        Ok(())
    }
    fn run(&mut self, sources: Vec<PathBuf>, destination: PathBuf, moving: bool) {
        let result = self.run_inner(&sources, &destination, moving);
        if let Err(error) = result {
            if !self.cancelled() {
                self.report
                    .failed
                    .push(crate::ops::OpError::from_io(&error, &destination));
            }
        }
        let moved = std::mem::take(&mut self.moved);
        self.send(Update::Finished {
            report: self.report.clone(),
            moved,
            cancelled: self.cancelled(),
        });
    }
    fn run_inner(
        &mut self,
        sources: &[PathBuf],
        destination: &Path,
        moving: bool,
    ) -> io::Result<()> {
        let destination_real = destination.canonicalize()?;
        let (mut total_items, mut total_bytes) = (0, 0);
        let mut sizes = Vec::new();
        for source in sources {
            let (items, bytes) = self.scan(source)?;
            sizes.push((items, bytes));
            total_items += items;
            total_bytes += bytes;
            if std::fs::symlink_metadata(source)?.is_dir()
                && destination_real.starts_with(source.canonicalize()?)
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "A folder cannot be transferred into itself",
                ));
            }
        }
        self.progress.items_total = total_items;
        self.progress.bytes_total = total_bytes;
        self.progress.dest_path = destination.to_string_lossy().into();
        if let Err(error) = crate::ops::validate(sources, destination, total_bytes, !moving) {
            self.report.failed.push(error);
            return Ok(());
        }
        self.progress(true);
        let started = Instant::now();
        let mut apply_all = None;
        for (index, source) in sources.iter().enumerate() {
            self.checkpoint()?;
            let mut target = destination.join(
                source
                    .file_name()
                    .ok_or_else(|| io::Error::other("Source has no filename"))?,
            );
            let same_directory = source.parent().and_then(|p| p.canonicalize().ok()).as_ref()
                == Some(&destination_real);
            if moving && same_directory {
                self.report.skipped += 1;
                self.progress.items_total -= sizes[index].0;
                self.progress.bytes_total -= sizes[index].1;
                continue;
            }
            let mut replace = false;
            if !moving && same_directory {
                target = unique(&target);
            } else if occupied(&target) {
                let action = if let Some(action) = apply_all {
                    action
                } else {
                    let (action, all) =
                        self.conflict(source, &target, sources.len() - index - 1)?;
                    if all {
                        apply_all = Some(action);
                    }
                    action
                };
                match action {
                    ConflictAction::Skip => {
                        self.report.skipped += 1;
                        self.progress.items_total -= sizes[index].0;
                        self.progress.bytes_total -= sizes[index].1;
                        continue;
                    }
                    // BL576: Rename behaves like KeepBoth — auto-generate a non-colliding name.
                    ConflictAction::KeepBoth => target = unique(&target),
                    ConflictAction::Rename => {
                        // BL3449: the person's own name when they gave one that is free, else the next free name
                        let chosen = self.control.0.lock().unwrap().rename_to.take();
                        target = match chosen {
                            Some(n) if !n.contains('/') && !target.with_file_name(&n).exists() => target.with_file_name(n),
                            _ => unique(&target),
                        };
                    }
                    ConflictAction::Replace => replace = true,
                }
            }
            let before = self.progress.bytes_done;
            match self.transfer(source, &target, moving, replace, sizes[index]) {
                Ok(()) => {
                    self.report.done += 1;
                    self.report.bytes += self.progress.bytes_done - before;
                }
                Err(error) => {
                    if self.cancelled() {
                        return Err(error);
                    }
                    self.report
                        .failed
                        .push(crate::ops::OpError::from_io(&error, source));
                }
            }
            // BL3445: recalculate speed (and thus ETA) at most every 500 ms so the
            // progress dialog does not jitter on every 33 ms tick.
            if self.eta_last_update.elapsed() >= Duration::from_millis(500) {
                self.progress.speed_bps =
                    self.progress.bytes_done as f64 / started.elapsed().as_secs_f64().max(0.001);
                self.eta_last_update = Instant::now();
            }
            self.progress(false);
        }
        Ok(())
    }
}

fn occupied(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}
fn unique(target: &Path) -> PathBuf {
    let mut number = 1;
    loop {
        let mut name = target.file_stem().unwrap_or_default().to_os_string();
        name.push(format!(" ({number})"));
        if let Some(extension) = target.extension() {
            name.push(".");
            name.push(extension);
        }
        let candidate = target.with_file_name(name);
        if !occupied(&candidate) {
            return candidate;
        }
        number += 1;
    }
}
/// Linux atomic no-replace rename prevents a late name collision from overwriting data.
fn rename_new(source: &Path, destination: &Path) -> io::Result<()> {
    crate::safefs::rename_noreplace_path(source, destination)
}

// ---------------------------------------------------------------------------
// BL1611: transfer queue (ordered, interruptible, per-file status, rate-limited progress)
// ---------------------------------------------------------------------------

pub type JobId = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobState {
    Queued,
    Running,
    /// Waiting for the person to answer a conflict.
    NeedsDecision,
    Paused,
    Done,
    Failed,
    Cancelled,
}

impl JobState {
    pub fn is_terminal(self) -> bool {
        matches!(self, JobState::Done | JobState::Failed | JobState::Cancelled)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileState {
    Pending,
    Active,
    Done,
    Failed(String),
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct FileStatus {
    pub source: PathBuf,
    pub state: FileState,
}

#[derive(Clone, Debug)]
pub struct Job {
    pub id: JobId,
    pub sources: Vec<PathBuf>,
    pub destination: PathBuf,
    pub moving: bool,
    pub state: JobState,
    pub progress: Option<CopyProgress>,
    pub files: Vec<FileStatus>,
    pub report: Option<Report>,
    pub attempts: u32,
}

#[derive(Clone, Debug)]
pub enum QueueEvent {
    /// A job changed state; the queue panel row repaints.
    State(JobId, JobState),
    /// Throttled to a few per second; repaints only the progress bar of that row.
    Progress(JobId, CopyProgress),
    Conflict(JobId, ConflictDialog),
    /// A job ended and its destination folder changed: the one event that asks the file list to re-lay out.
    Finished(JobId),
}

/// Lets a progress update through at most about 9 times a second, so the panel does not repaint for every chunk.
pub struct ProgressGate {
    min_interval: Duration,
    last: Option<Instant>,
}

impl ProgressGate {
    pub const DEFAULT_INTERVAL: Duration = Duration::from_millis(110);
    pub fn new(min_interval: Duration) -> Self {
        Self { min_interval, last: None }
    }
    pub fn admit(&mut self, now: Instant) -> bool {
        match self.last {
            Some(t) if now.duration_since(t) < self.min_interval => false,
            _ => {
                self.last = Some(now);
                true
            }
        }
    }
    pub fn reset(&mut self) {
        self.last = None;
    }
}

pub struct TransferQueue {
    jobs: Vec<Job>,
    active: Option<(JobId, Transfer)>,
    next_id: JobId,
    limit_bps: Option<u64>,
    gate: ProgressGate,
    layout_invalidations: usize,
}

impl Default for TransferQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl TransferQueue {
    pub fn new() -> Self {
        Self { jobs: Vec::new(), active: None, next_id: 1, limit_bps: None, gate: ProgressGate::new(ProgressGate::DEFAULT_INTERVAL), layout_invalidations: 0 }
    }
    /// Cap the copy speed (bytes per second); used to keep very fast local copies observable and to be kind to slow drives.
    pub fn with_speed_limit(mut self, bytes_per_sec: u64) -> Self {
        self.limit_bps = Some(bytes_per_sec);
        self
    }
    pub fn jobs(&self) -> &[Job] {
        &self.jobs
    }
    pub fn job(&self, id: JobId) -> Option<&Job> {
        self.jobs.iter().find(|j| j.id == id)
    }
    /// How many times the file list was asked to re-lay out (only when a job ended).
    pub fn layout_invalidations(&self) -> usize {
        self.layout_invalidations
    }
    pub fn is_idle(&self) -> bool {
        self.active.is_none() && self.jobs.iter().all(|j| j.state.is_terminal())
    }
    pub fn fds(&self) -> Option<RawFd> {
        self.active.as_ref().map(|(_, t)| t.fd())
    }

    fn make_job(id: JobId, sources: Vec<PathBuf>, destination: PathBuf, moving: bool, attempts: u32) -> Job {
        let files = sources.iter().map(|s| FileStatus { source: s.clone(), state: FileState::Pending }).collect();
        Job { id, sources, destination, moving, state: JobState::Queued, progress: None, files, report: None, attempts }
    }

    /// Add a job at the back. Jobs run strictly in the order they were added.
    pub fn enqueue(&mut self, sources: Vec<PathBuf>, destination: PathBuf, moving: bool) -> JobId {
        let id = self.next_id;
        self.next_id += 1;
        self.jobs.push(Self::make_job(id, sources, destination, moving, 1));
        id
    }

    fn job_mut(&mut self, id: JobId) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|j| j.id == id)
    }

    /// Pause a running job (its worker stops between chunks) or hold a queued one; the queue does not skip past it.
    pub fn pause(&mut self, id: JobId) -> bool {
        let running = matches!(&self.active, Some((a, _)) if *a == id);
        if running {
            if let Some((_, t)) = &self.active {
                t.pause(true);
            }
        }
        match self.job_mut(id) {
            Some(j) if matches!(j.state, JobState::Running | JobState::Queued) => {
                j.state = JobState::Paused;
                if let Some(p) = &mut j.progress {
                    p.paused = true;
                }
                true
            }
            _ => false,
        }
    }

    pub fn resume(&mut self, id: JobId) -> bool {
        let running = matches!(&self.active, Some((a, _)) if *a == id);
        if running {
            if let Some((_, t)) = &self.active {
                t.pause(false);
            }
        }
        match self.job_mut(id) {
            Some(j) if j.state == JobState::Paused => {
                j.state = if running { JobState::Running } else { JobState::Queued };
                if let Some(p) = &mut j.progress {
                    p.paused = false;
                }
                true
            }
            _ => false,
        }
    }

    /// Cancel a queued or running job. A running copy removes its partial destination; originals are never touched.
    pub fn cancel(&mut self, id: JobId) -> bool {
        if matches!(&self.active, Some((a, _)) if *a == id) {
            if let Some((_, t)) = &self.active {
                t.cancel(); // the worker ends with Finished { cancelled: true } and drops its staging folder
            }
            return true;
        }
        match self.job_mut(id) {
            Some(j) if !j.state.is_terminal() => {
                j.state = JobState::Cancelled;
                for f in &mut j.files {
                    f.state = FileState::Cancelled;
                }
                true
            }
            _ => false,
        }
    }

    /// Retry a failed or cancelled job. State is reconciled first: sources already finished are not repeated, and a
    /// source that vanished is dropped, so only steps that are still needed (and safe to repeat) run again.
    pub fn retry(&mut self, id: JobId) -> Option<JobId> {
        let job = self.job(id)?;
        if !matches!(job.state, JobState::Failed | JobState::Cancelled) {
            return None;
        }
        let remaining: Vec<PathBuf> = job
            .files
            .iter()
            .filter(|f| f.state != FileState::Done)
            .filter(|f| std::fs::symlink_metadata(&f.source).is_ok())
            .filter(|f| {
                // a copy whose destination already exists was finished by the earlier attempt (it is published atomically)
                let name = f.source.file_name().unwrap_or_default();
                job.moving || !job.destination.join(name).exists()
            })
            .map(|f| f.source.clone())
            .collect();
        if remaining.is_empty() {
            return None;
        }
        let (dest, moving, attempts) = (job.destination.clone(), job.moving, job.attempts + 1);
        let new_id = self.next_id;
        self.next_id += 1;
        self.jobs.push(Self::make_job(new_id, remaining, dest, moving, attempts));
        Some(new_id)
    }

    pub fn resolve_conflict(&mut self, id: JobId, action: ConflictAction, all: bool) {
        if let Some((a, t)) = &self.active {
            if *a == id {
                t.resolve(action, all);
            }
        }
        if let Some(j) = self.job_mut(id) {
            if j.state == JobState::NeedsDecision {
                j.state = JobState::Running;
            }
        }
    }

    /// Start the next job when none is running, then collect worker updates. Call whenever the wake fd is readable or
    /// on a timer; progress events are limited to a few per second.
    pub fn poll(&mut self, now: Instant) -> Vec<QueueEvent> {
        let mut events = Vec::new();
        if self.active.is_none() {
            // strictly in order: the first job that is not finished decides; a held (paused) job blocks the ones behind it
            if let Some(j) = self.jobs.iter_mut().find(|j| !j.state.is_terminal()) {
                if j.state == JobState::Queued {
                    match Transfer::spawn_limited(j.sources.clone(), j.destination.clone(), j.moving, self.limit_bps) {
                        Ok(t) => {
                            t.start();
                            j.state = JobState::Running;
                            events.push(QueueEvent::State(j.id, JobState::Running));
                            self.active = Some((j.id, t));
                            self.gate.reset();
                        }
                        Err(_) => {
                            j.state = JobState::Failed;
                            events.push(QueueEvent::State(j.id, JobState::Failed));
                        }
                    }
                }
            }
        }
        let Some((id, transfer)) = &mut self.active else { return events };
        let id = *id;
        let updates = transfer.updates();
        let mut finished = false;
        for u in updates {
            match u {
                Update::Progress(p) => {
                    if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
                        // per-file status: the source whose name is being copied is active, earlier ones are done
                        if let Some(pos) = j.files.iter().position(|f| f.source.file_name().map(|n| n.to_string_lossy() == p.current_file.as_str()).unwrap_or(false)) {
                            for (k, f) in j.files.iter_mut().enumerate() {
                                if k < pos && matches!(f.state, FileState::Pending | FileState::Active) {
                                    f.state = FileState::Done;
                                } else if k == pos && f.state == FileState::Pending {
                                    f.state = FileState::Active;
                                }
                            }
                        }
                        j.progress = Some(p.clone());
                    }
                    if self.gate.admit(now) {
                        events.push(QueueEvent::Progress(id, p));
                    }
                }
                Update::Conflict(c) => {
                    if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
                        j.state = JobState::NeedsDecision;
                    }
                    events.push(QueueEvent::State(id, JobState::NeedsDecision));
                    events.push(QueueEvent::Conflict(id, c));
                }
                Update::Finished { report, cancelled, .. } => {
                    if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
                        for f in &mut j.files {
                            if let Some(e) = report.failed.iter().find(|e| e.path == f.source) {
                                f.state = FileState::Failed(e.message());
                            } else if cancelled {
                                if f.state != FileState::Done {
                                    f.state = FileState::Cancelled;
                                }
                            } else if let Some(e) = report.failed.iter().find(|e| e.path == j.destination) {
                                // the whole run failed (validation, space): nothing was transferred
                                f.state = FileState::Failed(e.message());
                            } else {
                                f.state = FileState::Done;
                            }
                        }
                        j.state = if cancelled {
                            JobState::Cancelled
                        } else if !report.failed.is_empty() {
                            JobState::Failed
                        } else {
                            JobState::Done
                        };
                        j.report = Some(report);
                        events.push(QueueEvent::State(id, j.state));
                    }
                    finished = true;
                    // the destination folder's contents changed: the file list re-lays out once, not per tick
                    self.layout_invalidations += 1;
                    events.push(QueueEvent::Finished(id));
                }
            }
        }
        if finished {
            self.active = None; // joins the worker; its staging folder is already gone
        }
        events
    }
}

#[cfg(test)]
mod bl313_transfer_tests {
    use super::*;
    use std::collections::VecDeque;

    /// BL3449: a background transfer whose conflict is resolved with Rename and a name the person gave saves under that name.
    #[test]
    fn bl3449_rename_to_a_chosen_name_saves_under_it() {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        std::fs::write(source.path().join("report.pdf"), b"incoming").unwrap();
        std::fs::write(destination.path().join("report.pdf"), b"mine").unwrap();
        let mut driver = Driver::new(vec![source.path().join("report.pdf")], destination.path(), false);
        driver.job.start();
        let update = driver.until(|u| matches!(u, Update::Conflict(_)));
        match update {
            Update::Conflict(cd) => assert_eq!(cd.rename_text, "report (copy).pdf", "the suggestion that came with the conflict"),
            _ => unreachable!(),
        }
        driver.job.resolve_rename("report-final.pdf".into());
        let (report, _, cancelled) = driver.finished();
        assert!(!cancelled && report.is_clean(), "{}", report.summary());
        assert_eq!(std::fs::read(destination.path().join("report-final.pdf")).unwrap(), b"incoming");
        assert_eq!(std::fs::read(destination.path().join("report.pdf")).unwrap(), b"mine");
    }

    struct Driver {
        job: Transfer,
        pending: VecDeque<Update>,
    }
    impl Driver {
        fn new(sources: Vec<PathBuf>, destination: &Path, moving: bool) -> Self {
            Self {
                job: Transfer::spawn(sources, destination.into(), moving).unwrap(),
                pending: VecDeque::new(),
            }
        }
        fn until(&mut self, want: impl Fn(&Update) -> bool) -> Update {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                while let Some(update) = self.pending.pop_front() {
                    if want(&update) {
                        return update;
                    }
                    if let Update::Finished { report, .. } = update {
                        panic!("transfer ended before expected event: {}", report.summary());
                    }
                }
                assert!(
                    Instant::now() < deadline,
                    "worker did not wake the event loop"
                );
                let mut fd = libc::pollfd {
                    fd: self.job.fd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                assert!(unsafe { libc::poll(&mut fd, 1, 200) } >= 0);
                self.pending.extend(self.job.updates());
            }
        }
        fn finished(&mut self) -> (Report, Vec<(PathBuf, PathBuf)>, bool) {
            match self.until(|u| matches!(u, Update::Finished { .. })) {
                Update::Finished {
                    report,
                    moved,
                    cancelled,
                } => (report, moved, cancelled),
                _ => unreachable!(),
            }
        }
    }

    #[test]
    fn bl313_worker_pauses_without_wakeups_then_copies_real_tree_and_exact_bytes() {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let data: Vec<u8> = (0..2 * 1024 * 1024).map(|i| (i % 251) as u8).collect();
        std::fs::write(source.path().join("large.bin"), &data).unwrap();
        std::fs::create_dir(source.path().join("folder")).unwrap();
        std::fs::write(source.path().join("folder/note.txt"), b"nested").unwrap();
        std::os::unix::fs::symlink("note.txt", source.path().join("folder/link")).unwrap();
        let mut driver = Driver::new(
            vec![
                source.path().join("large.bin"),
                source.path().join("folder"),
            ],
            destination.path(),
            false,
        );
        driver.job.pause(true);
        driver.job.start();
        driver.until(|u| matches!(u, Update::Progress(p) if p.paused));
        assert_eq!(std::fs::read_dir(destination.path()).unwrap().count(), 0);
        let mut fd = libc::pollfd {
            fd: driver.job.fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        assert_eq!(
            unsafe { libc::poll(&mut fd, 1, 50) },
            0,
            "a paused transfer must not poll/wake the UI"
        );
        driver.job.pause(false);
        let (report, moved, cancelled) = driver.finished();
        assert!(
            !cancelled && moved.is_empty() && report.is_clean(),
            "{}",
            report.summary()
        );
        assert_eq!(report.done, 2);
        assert_eq!(report.bytes, data.len() as u64 + 6);
        assert_eq!(
            std::fs::read(destination.path().join("large.bin")).unwrap(),
            data
        );
        assert_eq!(
            std::fs::read(destination.path().join("folder/note.txt")).unwrap(),
            b"nested"
        );
        assert_eq!(
            std::fs::read_link(destination.path().join("folder/link")).unwrap(),
            Path::new("note.txt")
        );
        assert!(source.path().join("large.bin").is_file());
    }

    #[test]
    fn bl313_worker_conflict_choices_apply_to_all_and_keep_both_never_clobbers() {
        for action in [
            ConflictAction::Replace,
            ConflictAction::Skip,
            ConflictAction::KeepBoth,
        ] {
            let source = tempfile::tempdir().unwrap();
            let destination = tempfile::tempdir().unwrap();
            for name in ["a.txt", "b.txt"] {
                std::fs::write(source.path().join(name), format!("incoming {name}")).unwrap();
                std::fs::write(destination.path().join(name), format!("original {name}")).unwrap();
            }
            std::fs::write(destination.path().join("a (1).txt"), b"numbered original").unwrap();
            let mut driver = Driver::new(
                vec![source.path().join("a.txt"), source.path().join("b.txt")],
                destination.path(),
                false,
            );
            driver.job.start();
            let update = driver.until(|u| matches!(u, Update::Conflict(_)));
            if let Update::Conflict(dialog) = update {
                assert_eq!(dialog.new_name, "a.txt");
                assert_eq!(dialog.remaining_conflicts, 1);
                assert_eq!(dialog.new_size, b"incoming a.txt".len() as u64);
            }
            driver.job.resolve(action, true);
            let (report, _, cancelled) = driver.finished();
            assert!(!cancelled && report.is_clean(), "{}", report.summary());
            for name in ["a.txt", "b.txt"] {
                let expected = if action == ConflictAction::Replace {
                    "incoming"
                } else {
                    "original"
                };
                assert_eq!(
                    std::fs::read_to_string(destination.path().join(name)).unwrap(),
                    format!("{expected} {name}")
                );
            }
            assert_eq!(
                std::fs::read(destination.path().join("a (1).txt")).unwrap(),
                b"numbered original"
            );
            if action == ConflictAction::KeepBoth {
                assert_eq!(
                    std::fs::read(destination.path().join("a (2).txt")).unwrap(),
                    b"incoming a.txt"
                );
                assert_eq!(
                    std::fs::read(destination.path().join("b (1).txt")).unwrap(),
                    b"incoming b.txt"
                );
            }
            assert_eq!(
                report.done,
                if action == ConflictAction::Skip { 0 } else { 2 }
            );
        }
    }

    #[test]
    fn bl313_cancel_wakes_conflict_and_paused_workers_and_preserves_unfinished_files() {
        for pause_at_conflict in [false, true] {
            let source = tempfile::tempdir().unwrap();
            let destination = tempfile::tempdir().unwrap();
            for name in ["first.txt", "clash.txt", "last.txt"] {
                std::fs::write(source.path().join(name), format!("incoming {name}")).unwrap();
            }
            std::fs::write(destination.path().join("clash.txt"), b"original").unwrap();
            let mut driver = Driver::new(
                ["first.txt", "clash.txt", "last.txt"]
                    .map(|n| source.path().join(n))
                    .into(),
                destination.path(),
                false,
            );
            driver.job.start();
            driver.until(|u| matches!(u, Update::Conflict(_)));
            assert_eq!(
                std::fs::read(destination.path().join("first.txt")).unwrap(),
                b"incoming first.txt"
            );
            if pause_at_conflict {
                driver.job.pause(true);
                driver.job.resolve(ConflictAction::Replace, false);
                driver.until(|u| matches!(u, Update::Progress(p) if p.paused));
            }
            driver.job.cancel();
            let (report, _, cancelled) = driver.finished();
            assert!(cancelled && report.is_clean());
            assert_eq!(report.done, 1);
            assert_eq!(
                std::fs::read(destination.path().join("clash.txt")).unwrap(),
                b"original"
            );
            assert!(!destination.path().join("last.txt").exists());
            assert_eq!(
                std::fs::read(source.path().join("clash.txt")).unwrap(),
                b"incoming clash.txt"
            );
            assert!(std::fs::read_dir(destination.path()).unwrap().all(|e| !e
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".sankasi-transfer-")));
        }
    }

    #[test]
    fn bl313_worker_moves_real_tree_and_records_undo_paths() {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let folder = source.path().join("folder");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("data.txt"), b"move me").unwrap();
        let mut driver = Driver::new(vec![folder.clone()], destination.path(), true);
        driver.job.start();
        let (report, moved, cancelled) = driver.finished();
        assert!(!cancelled && report.is_clean(), "{}", report.summary());
        assert_eq!(report.done, 1);
        assert!(!folder.exists());
        assert_eq!(
            std::fs::read(destination.path().join("folder/data.txt")).unwrap(),
            b"move me"
        );
        assert_eq!(moved, vec![(folder, destination.path().join("folder"))]);
    }
}

#[cfg(test)]
mod bl313_transfer_alias_tests {
    use super::*;
    #[test]
    fn bl313_move_through_a_directory_alias_cannot_replace_then_delete_itself() {
        let root = tempfile::tempdir().unwrap();
        let destination = root.path().join("actual");
        let alias = root.path().join("alias");
        std::fs::create_dir(&destination).unwrap();
        std::os::unix::fs::symlink(&destination, &alias).unwrap();
        std::fs::write(destination.join("record.txt"), b"must survive").unwrap();
        let mut job =
            Transfer::spawn(vec![alias.join("record.txt")], destination.clone(), true).unwrap();
        job.start();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            for update in job.updates() {
                match update {
                    Update::Conflict(_) => {
                        panic!("moving to the same directory must not ask to replace itself")
                    }
                    Update::Finished {
                        report, cancelled, ..
                    } => {
                        assert!(!cancelled && report.is_clean());
                        assert_eq!(report.done, 0);
                        assert_eq!(report.skipped, 1);
                        assert_eq!(
                            std::fs::read(destination.join("record.txt")).unwrap(),
                            b"must survive"
                        );
                        return;
                    }
                    _ => {}
                }
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
