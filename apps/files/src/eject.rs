//! BL1848: the external drive eject flow. The sidebar's eject button unmounts the volume and then powers the device off; a
//! volume that is in use shows which applications hold it, with Retry; success posts "Safe to remove" naming the volume.
use crate::dialogs::ActiveDialog;
use crate::drives::{Drive, EjectOutcome, Holder};
use crate::model::FileModel;

/// BL2574: what the eject says on the drive's card as it goes (the card can be one already on screen, or a new one).
pub trait Cards {
    /// Eject is waiting on writes: "Writing\u{2026} do not remove". Returns the card's id.
    fn writing(&mut self, id: Option<u32>) -> Option<u32>;
    /// Unmounted and flushed: "Safe to Remove", for 3 seconds.
    fn safe(&mut self, id: Option<u32>);
}

struct RealCards;
impl Cards for RealCards {
    fn writing(&mut self, id: Option<u32>) -> Option<u32> {
        crate::notify::writing(id, None).ok().or(id)
    }
    fn safe(&mut self, id: Option<u32>) {
        if let Err(e) = crate::notify::safe_card(id) {
            crate::debug::log(format!("safe-to-remove notification not delivered: {e}"));
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Tests say whether there are writes pending; the host's own page cache is not something a test can rely on.
    pub(crate) static PENDING_WRITES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the system has data waiting to be written (`Dirty` and `Writeback` in /proc/meminfo).
pub fn pending_writes(_mount: &std::path::Path) -> bool {
    #[cfg(test)]
    {
        return PENDING_WRITES.with(|p| p.get());
    }
    #[cfg(not(test))]
    {
        let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        text.lines().filter(|l| l.starts_with("Dirty:") || l.starts_with("Writeback:")).any(|l| l.split_whitespace().nth(1).and_then(|n| n.parse::<u64>().ok()).unwrap_or(0) > 0)
    }
}

/// Write everything the filesystem at `mount` holds back to the device and wait for it (`syncfs`).
pub fn flush_mount(mount: &std::path::Path) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    let dir = std::fs::File::open(mount)?;
    if unsafe { libc::syncfs(dir.as_raw_fd()) } == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// BL2574: the eject in order: when writes are pending the card says "Writing\u{2026} do not remove"; the volume is flushed synchronously;
/// it is unmounted; and only then does the card say "Safe to Remove".
pub fn eject_sequence(
    drive: &Drive,
    card: Option<u32>,
    cards: &mut dyn Cards,
    dirty: &dyn Fn(&std::path::Path) -> bool,
    flush: &mut dyn FnMut(&std::path::Path) -> std::io::Result<()>,
    unmount: &mut dyn FnMut(&Drive) -> EjectOutcome,
) -> EjectOutcome {
    let mut card = card;
    if drive.is_mounted {
        if dirty(&drive.mount_point) {
            card = cards.writing(card).or(card);
        }
        if let Err(e) = flush(&drive.mount_point) {
            return EjectOutcome::Failed(format!("could not write the pending data: {e}"));
        }
    }
    let outcome = unmount(drive);
    if matches!(outcome, EjectOutcome::Done) {
        cards.safe(card);
    }
    outcome
}

impl FileModel {
    /// Start ejecting `drive` and say what happened.
    pub fn eject_drive_flow(&mut self, drive: &Drive) {
        self.eject_drive_flow_card(drive, None)
    }

    /// `eject_drive_flow` with the drive's card (the notification Eject was pressed on) as the one that changes.
    pub fn eject_drive_flow_card(&mut self, drive: &Drive, card: Option<u32>) {
        // BL3448: start spinner overlay (fast token 140 ms).
        self.eject_spinner_start = Some(std::time::Instant::now());
        self.eject_error_drive = None;
        self.eject_error_holders.clear();

        match eject_sequence(drive, card, &mut RealCards, &pending_writes, &mut flush_mount, &mut |d| crate::drives::eject_checked(d)) {
            EjectOutcome::Done => {
                self.active_dialog = None;
                self.error_message = None;
                self.eject_spinner_start = None; // BL3448: clear spinner on success
                self.op_notice = Some(format!("\u{201c}{}\u{201d} is safe to remove.", drive.label));
            }
            EjectOutcome::Busy(holders) => {
                self.error_message = None;
                self.eject_spinner_start = None; // BL3448: clear spinner, show inline error
                self.eject_error_drive = Some(drive.device_path.clone());
                self.eject_error_holders = holders.clone();
                self.active_dialog = Some(ActiveDialog::DriveBusy { drive: drive.clone(), holders });
            }
            EjectOutcome::Failed(e) => {
                self.eject_spinner_start = None; // BL3448: clear spinner, show inline error
                self.eject_error_drive = Some(drive.device_path.clone());
                self.eject_error_holders.clear();
                self.error_message = Some(format!("Could not eject {}: {e}", drive.label));
            }
        }
    }

    /// BL3448: eject `drive` without holding the window: a copy of ours that touches the volume blocks it at once (and is named), anything
    /// else is unmounted on a thread, with the sidebar's spinner turning until the outcome comes (`poll_eject`).
    pub fn begin_eject(&mut self, drive: &Drive) {
        self.begin_eject_with(drive, |d| eject_sequence(d, None, &mut RealCards, &pending_writes, &mut flush_mount, &mut |x| crate::drives::eject_checked(x)));
    }

    /// `begin_eject` with the eject itself given (tests give one that waits, fails or says busy).
    pub fn begin_eject_with<F>(&mut self, drive: &Drive, run: F)
    where
        F: FnOnce(&Drive) -> EjectOutcome + Send + 'static,
    {
        if self.eject_pending.is_some() {
            return;
        }
        self.eject_error_drive = None;
        self.eject_error_holders.clear();
        // our own copy or move to or from the volume: the unmount would fail under it, so say so now
        if let Some(h) = self.transfer_holder(&drive.mount_point) {
            let mut holders = vec![h];
            holders.extend(crate::drives::open_holders(&drive.mount_point));
            self.apply_eject_outcome(drive, EjectOutcome::Busy(holders));
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let d = drive.clone();
        std::thread::spawn(move || {
            let _ = tx.send(run(&d));
        });
        self.eject_pending = Some((drive.clone(), std::time::Instant::now(), rx));
    }

    /// Whether an eject is running (the loop wakes every frame while one is).
    pub fn eject_pending(&self) -> bool {
        self.eject_pending.is_some()
    }

    /// The drive being ejected and when it began: what the sidebar's spinner shows.
    pub fn eject_progress(&self) -> Option<(&Drive, std::time::Instant)> {
        self.eject_pending.as_ref().map(|(d, t, _)| (d, *t))
    }

    /// Take the outcome of the running eject if it has come. Returns whether it finished (the drive list should be read again).
    pub fn poll_eject(&mut self) -> bool {
        let Some((drive, _, rx)) = self.eject_pending.as_ref() else { return false };
        let outcome = match rx.try_recv() {
            Ok(o) => o,
            Err(std::sync::mpsc::TryRecvError::Empty) => return false,
            Err(_) => EjectOutcome::Failed("the eject stopped".into()),
        };
        let drive = drive.clone();
        self.eject_pending = None;
        self.apply_eject_outcome(&drive, outcome);
        true
    }

    /// What an eject's outcome does to the window: the notice, the busy dialog with the applications holding the volume, or the error.
    fn apply_eject_outcome(&mut self, drive: &Drive, outcome: EjectOutcome) {
        match outcome {
            EjectOutcome::Done => {
                self.active_dialog = None;
                self.error_message = None;
                self.op_notice = Some(format!("\u{201c}{}\u{201d} is safe to remove.", drive.label));
            }
            EjectOutcome::Busy(holders) => {
                self.error_message = None;
                self.eject_error_drive = Some(drive.device_path.clone());
                self.eject_error_holders = holders.clone();
                self.active_dialog = Some(ActiveDialog::DriveBusy { drive: drive.clone(), holders });
            }
            EjectOutcome::Failed(e) => {
                self.eject_error_drive = Some(drive.device_path.clone());
                self.eject_error_holders.clear();
                self.error_message = Some(format!("Could not eject {}: {e}", drive.label));
            }
        }
    }

    /// The copy or move of ours that has `mount` as its destination or among its sources, named as the busy dialog lists it.
    pub fn transfer_holder(&self, mount: &std::path::Path) -> Option<Holder> {
        if mount.as_os_str().is_empty() || self.transfer.is_none() {
            return None;
        }
        let dest = self.transfer_progress.as_ref().is_some_and(|p| std::path::Path::new(&p.dest_path).starts_with(mount));
        let source = self.clipboard.iter().any(|p| p.starts_with(mount));
        (dest || source).then(|| Holder { pid: std::process::id(), name: "Files \u{2014} copying files".into() })
    }

    /// Retry in the busy dialog: the holders are looked at again, so an app that was closed drops off the list.
    pub fn retry_eject(&mut self) {
        let Some(ActiveDialog::DriveBusy { drive, .. }) = self.active_dialog.clone() else { return };
        self.active_dialog = None;
        // (in the modal busy dialog: run in place, as it always did)
        self.eject_drive_flow(&drive);
    }

    pub fn cancel_eject(&mut self) {
        if matches!(self.active_dialog, Some(ActiveDialog::DriveBusy { .. })) {
            self.active_dialog = None;
        }
    }
}

/// "Close these applications, then try again."
pub fn busy_lines(label: &str, holders: &[Holder]) -> Vec<String> {
    let mut v = vec![format!("\u{201c}{label}\u{201d} is in use and cannot be removed yet.")];
    if holders.is_empty() {
        v.push("Something is still using it. Close any windows that show its files, then retry.".to_string());
    } else {
        v.push("These applications are using it:".to_string());
        for h in holders {
            v.push(format!("\u{2022} {}", h.name));
        }
        v.push("Close them, then retry.".to_string());
    }
    v
}
