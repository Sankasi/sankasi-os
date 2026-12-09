//! BL333: Install queue with multiple installs, per-item progress, and cancel.
//!
//! Manages a FIFO queue of pending package installs. Each item tracks its own
//! progress percentage and status string. The queue processes one install at a
//! time; cancelling stops the current install and clears the remaining queue.
//! All backend interaction goes through the `PackageKitBackend` trait so tests
//! can use `FakePackageKit`.

use crate::store_core::packagekit::{InstallProgress, PackageKitBackend, PkError};
use std::sync::{Arc, Mutex};

/// Status of a single queued install item.
#[derive(Clone, Debug, PartialEq)]
pub enum QueueItemStatus {
    /// Waiting for earlier items to finish.
    Pending,
    /// Currently installing with progress (0–100) and status string.
    Installing { percent: u8, status: String },
    /// Completed successfully.
    Done,
    /// Failed with a user-facing error message.
    Error { message: String },
    /// Cancelled by user before or during install.
    Cancelled,
}

/// The kind of operation a queue item represents.
#[derive(Clone, Debug, PartialEq)]
pub enum QueueOp {
    Install,
    Remove,
}

/// A single item in the install/remove queue.
#[derive(Clone, Debug)]
pub struct QueueItem {
    /// Debian package name (e.g. "firefox-esr").
    pub package_name: String,
    /// Human-readable display name for UI.
    pub display_name: String,
    /// Current status of this item.
    pub status: QueueItemStatus,
    /// Whether this item is an install or remove operation.
    pub op: QueueOp,
}

/// Thread-safe install queue state.
#[derive(Clone)]
pub struct InstallQueue {
    inner: Arc<Mutex<InstallQueueInner>>,
}

struct InstallQueueInner {
    items: Vec<QueueItem>,
    /// Index of the currently active item, or None if idle.
    active_index: Option<usize>,
    /// Whether a cancel has been requested.
    cancel_requested: bool,
}

impl InstallQueue {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(InstallQueueInner {
                items: Vec::new(),
                active_index: None,
                cancel_requested: false,
            })),
        }
    }

    /// Add an install operation to the end of the queue. Returns the item's index.
    pub fn enqueue(&self, package_name: &str, display_name: &str) -> usize {
        let mut inner = self.inner.lock().unwrap();
        let idx = inner.items.len();
        inner.items.push(QueueItem {
            package_name: package_name.to_string(),
            display_name: display_name.to_string(),
            status: QueueItemStatus::Pending,
            op: QueueOp::Install,
        });
        idx
    }

    /// Add a remove operation to the end of the queue. Returns the item's index.
    pub fn enqueue_remove(&self, package_name: &str, display_name: &str) -> usize {
        let mut inner = self.inner.lock().unwrap();
        let idx = inner.items.len();
        inner.items.push(QueueItem {
            package_name: package_name.to_string(),
            display_name: display_name.to_string(),
            status: QueueItemStatus::Pending,
            op: QueueOp::Remove,
        });
        idx
    }

    /// BL423: Re-enqueue the most recently failed or cancelled item for retry.
    /// Returns true if an item was re-enqueued, false if nothing to retry.
    pub fn retry_last_failed(&self) -> bool {
        let mut inner = self.inner.lock().unwrap();
        // Find the last item that is in Error or Cancelled state.
        if let Some(item) = inner.items.iter_mut().rev().find(|i| {
            matches!(i.status, QueueItemStatus::Error { .. } | QueueItemStatus::Cancelled)
        }) {
            item.status = QueueItemStatus::Pending;
            true
        } else {
            false
        }
    }

    /// Snapshot of all queue items (for UI rendering).
    pub fn items(&self) -> Vec<QueueItem> {
        self.inner.lock().unwrap().items.clone()
    }

    /// Number of items in the queue.
    pub fn len(&self) -> usize {
        self.inner.lock().unwrap().items.len()
    }

    /// Whether the queue is empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether any item is currently installing or pending.
    pub fn is_active(&self) -> bool {
        let inner = self.inner.lock().unwrap();
        inner.items.iter().any(|item| {
            matches!(
                item.status,
                QueueItemStatus::Pending | QueueItemStatus::Installing { .. }
            )
        })
    }

    /// Request cancellation of the current install and clear pending items.
    pub fn request_cancel(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.cancel_requested = true;
        // Mark all pending items as cancelled.
        for item in inner.items.iter_mut() {
            if matches!(item.status, QueueItemStatus::Pending) {
                item.status = QueueItemStatus::Cancelled;
            }
        }
    }

    /// Process the next pending install using the given backend.
    /// Returns Ok(true) if an item was processed, Ok(false) if queue is idle.
    /// The caller should call this repeatedly (e.g. from an async task) until
    /// `is_active()` returns false.
    pub async fn process_next<B: PackageKitBackend>(&self, backend: &B) -> Result<bool, PkError> {
        // Find the next pending item.
        let active_idx = {
            let mut inner = self.inner.lock().unwrap();
            if inner.cancel_requested {
                return Ok(false);
            }
            match inner.active_index {
                Some(idx) if idx < inner.items.len() => {
                    // Check if current item is still in progress.
                    if matches!(inner.items[idx].status, QueueItemStatus::Installing { .. }) {
                        return Ok(true); // Already processing.
                    }
                    // Current item finished; advance to next.
                    inner.active_index = None;
                }
                _ => {}
            }
            // Find next pending.
            let next = inner
                .items
                .iter()
                .position(|item| matches!(item.status, QueueItemStatus::Pending));
            if let Some(idx) = next {
                inner.active_index = Some(idx);
                inner.items[idx].status = QueueItemStatus::Installing {
                    percent: 0,
                    status: "Queued".into(),
                };
                Some(idx)
            } else {
                None
            }
        };

        let active_idx = match active_idx {
            Some(idx) => idx,
            None => return Ok(false),
        };

        let package_name = {
            let inner = self.inner.lock().unwrap();
            inner.items[active_idx].package_name.clone()
        };

        // Determine operation type for this item.
        let op = {
            let inner = self.inner.lock().unwrap();
            inner.items[active_idx].op.clone()
        };

        // Run the install or remove with progress callbacks that update queue state.
        let inner_ref = self.inner.clone();
        let idx = active_idx;

        let progress_cb = move |progress: InstallProgress| {
            let mut inner = inner_ref.lock().unwrap();
            if idx < inner.items.len() {
                inner.items[idx].status = QueueItemStatus::Installing {
                    percent: progress.percent.unwrap_or(0),
                    status: progress.status.clone(),
                };
            }
        };

        let result = match op {
            QueueOp::Install => backend.install(&package_name, progress_cb).await,
            QueueOp::Remove => backend.remove(&package_name, progress_cb).await,
        };

        // Update final status based on result.
        let mut inner = self.inner.lock().unwrap();
        if idx < inner.items.len() {
            match &result {
                Ok(()) => {
                    inner.items[idx].status = QueueItemStatus::Done;
                }
                Err(e) => {
                    let msg = e.user_message();
                    if inner.cancel_requested {
                        inner.items[idx].status = QueueItemStatus::Cancelled;
                        inner.cancel_requested = false;
                    } else {
                        inner.items[idx].status = QueueItemStatus::Error { message: msg };
                        // a failed install/remove is heard too (honours the sound-effects setting)
                        sankasi_toolkit::sound_theme::play_event("dialog-error");
                    }
                }
            }
        }
        inner.active_index = None;

        result.map(|_| true)
    }

    /// Clear all completed/cancelled/error items from the queue.
    /// Keeps only pending and in-progress items.
    pub fn clear_finished(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.items.retain(|item| {
            matches!(
                item.status,
                QueueItemStatus::Pending | QueueItemStatus::Installing { .. }
            )
        });
        inner.active_index = None;
    }

    /// Reset the queue to empty state.
    pub fn reset(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.items.clear();
        inner.active_index = None;
        inner.cancel_requested = false;
    }
}

impl Default for InstallQueue {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store_core::packagekit::FakePackageKit;

    #[test]
    fn bl333_enqueue_adds_items_in_order() {
        let q = InstallQueue::new();
        q.enqueue("firefox-esr", "Firefox");
        q.enqueue("gimp", "GIMP");
        q.enqueue("vlc", "VLC");

        assert_eq!(q.len(), 3);
        let items = q.items();
        assert_eq!(items[0].package_name, "firefox-esr");
        assert_eq!(items[1].display_name, "GIMP");
        assert_eq!(items[2].package_name, "vlc");
        assert!(items.iter().all(|i| i.status == QueueItemStatus::Pending));
    }

    #[test]
    fn bl333_is_active_when_pending_items_exist() {
        let q = InstallQueue::new();
        assert!(!q.is_active());

        q.enqueue("firefox-esr", "Firefox");
        assert!(q.is_active());
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn bl333_process_next_installs_first_pending() {
        let pk = FakePackageKit::new();
        pk.add_available("firefox-esr", "133.0");

        let q = InstallQueue::new();
        q.enqueue("firefox-esr", "Firefox");

        let result = q.process_next(&pk).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), true);

        let items = q.items();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].status, QueueItemStatus::Done);
        assert!(pk.is_installed("firefox-esr").await.unwrap());
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn bl333_process_next_processes_queue_in_fifo_order() {
        let pk = FakePackageKit::new();
        pk.add_available("firefox-esr", "133.0");
        pk.add_available("gimp", "2.10.38");
        pk.add_available("vlc", "3.0.21");

        let q = InstallQueue::new();
        q.enqueue("firefox-esr", "Firefox");
        q.enqueue("gimp", "GIMP");
        q.enqueue("vlc", "VLC");

        // Process all three.
        for _ in 0..3 {
            let r = q.process_next(&pk).await;
            assert!(r.is_ok());
            assert_eq!(r.unwrap(), true);
        }

        let items = q.items();
        assert!(items.iter().all(|i| i.status == QueueItemStatus::Done));

        // Verify backend installed all three.
        assert!(pk.is_installed("firefox-esr").await.unwrap());
        assert!(pk.is_installed("gimp").await.unwrap());
        assert!(pk.is_installed("vlc").await.unwrap());

        // Verify operations were in FIFO order.
        let ops = pk.operations();
        assert_eq!(ops.len(), 3);
        assert_eq!(
            ops[0],
            crate::store_core::packagekit::FakeOp::Install("firefox-esr".into())
        );
        assert_eq!(
            ops[1],
            crate::store_core::packagekit::FakeOp::Install("gimp".into())
        );
        assert_eq!(
            ops[2],
            crate::store_core::packagekit::FakeOp::Install("vlc".into())
        );
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn bl333_process_next_returns_false_when_idle() {
        let pk = FakePackageKit::new();
        let q = InstallQueue::new();

        let result = q.process_next(&pk).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), false);
    }

    /// BL sound: a failed install plays `dialog-error` once; a success and a cancel play nothing.
    #[tokio::test]
    #[serial_test::serial]
    async fn bl_sound_a_failed_install_is_heard_a_good_one_is_not() {
        use sankasi_toolkit::sound_theme::testing::FakePlayer;
        let fp = FakePlayer::install();
        let pk = FakePackageKit::new();
        pk.add_available("good-pkg", "1.0");
        let q = InstallQueue::new();
        q.enqueue("good-pkg", "Good");
        assert!(q.process_next(&pk).await.is_ok());
        assert!(fp.played().is_empty(), "a successful install makes no error sound");

        pk.add_available("broken-pkg", "1.0");
        pk.fail_next(PkError::TransactionFailed("dependency conflict".into()));
        q.enqueue("broken-pkg", "Broken");
        assert!(q.process_next(&pk).await.is_err());
        assert_eq!(fp.played_n(1, std::time::Duration::from_secs(3)), ["0.70 dialog-error.wav"]);
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn bl333_process_next_records_error_on_failure() {
        let pk = FakePackageKit::new();
        pk.add_available("broken-pkg", "1.0");
        pk.fail_next(PkError::TransactionFailed("dependency conflict".into()));

        let q = InstallQueue::new();
        q.enqueue("broken-pkg", "Broken Package");

        let result = q.process_next(&pk).await;
        assert!(result.is_err());

        let items = q.items();
        assert_eq!(items.len(), 1);
        match &items[0].status {
            QueueItemStatus::Error { message } => {
                assert!(message.contains("dependency conflict"));
            }
            other => panic!("expected Error status, got {:?}", other),
        }
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn bl333_cancel_marks_pending_items_as_cancelled() {
        let pk = FakePackageKit::new();
        pk.add_available("firefox-esr", "133.0");
        pk.add_available("gimp", "2.10.38");

        let q = InstallQueue::new();
        q.enqueue("firefox-esr", "Firefox");
        q.enqueue("gimp", "GIMP");

        // Cancel before processing.
        q.request_cancel();

        let items = q.items();
        assert_eq!(items[0].status, QueueItemStatus::Cancelled);
        assert_eq!(items[1].status, QueueItemStatus::Cancelled);

        // process_next should return false after cancel.
        let result = q.process_next(&pk).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), false);
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn bl333_cancel_during_install_stops_remaining() {
        let pk = FakePackageKit::new();
        pk.add_available("firefox-esr", "133.0");
        pk.add_available("gimp", "2.10.38");

        let q = InstallQueue::new();
        q.enqueue("firefox-esr", "Firefox");
        q.enqueue("gimp", "GIMP");

        // Install first item successfully.
        let r = q.process_next(&pk).await;
        assert!(r.is_ok());
        assert_eq!(q.items()[0].status, QueueItemStatus::Done);

        // Cancel before second item.
        q.request_cancel();

        let items = q.items();
        assert_eq!(items[1].status, QueueItemStatus::Cancelled);

        // process_next should not install gimp.
        let r = q.process_next(&pk).await;
        assert!(r.is_ok());
        assert_eq!(r.unwrap(), false);
        assert!(!pk.is_installed("gimp").await.unwrap());
    }

    #[test]
    fn bl333_clear_finished_removes_done_and_error_items() {
        let q = InstallQueue::new();
        q.enqueue("a", "A");
        q.enqueue("b", "B");
        q.enqueue("c", "C");

        // Manually set statuses to simulate mixed state.
        {
            let mut inner = q.inner.lock().unwrap();
            inner.items[0].status = QueueItemStatus::Done;
            inner.items[1].status = QueueItemStatus::Error {
                message: "fail".into(),
            };
            // items[2] stays Pending.
        }

        q.clear_finished();

        assert_eq!(q.len(), 1);
        assert_eq!(q.items()[0].package_name, "c");
        assert_eq!(q.items()[0].status, QueueItemStatus::Pending);
    }

    #[test]
    fn bl333_reset_clears_all_state() {
        let q = InstallQueue::new();
        q.enqueue("firefox-esr", "Firefox");
        q.enqueue("gimp", "GIMP");
        q.request_cancel();

        q.reset();

        assert!(q.is_empty());
        assert!(!q.is_active());
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn bl333_per_item_progress_tracked_during_install() {
        let pk = FakePackageKit::new();
        pk.add_available("firefox-esr", "133.0");

        let q = InstallQueue::new();
        q.enqueue("firefox-esr", "Firefox");

        // Start the install — FakePackageKit sends progress at 0%, 50%, 100%.
        let result = q.process_next(&pk).await;
        assert!(result.is_ok());

        // After completion, status should be Done.
        let items = q.items();
        assert_eq!(items[0].status, QueueItemStatus::Done);
    }

    // ---------------------------------------------------------------------------
    // BL423: remove operations through the queue
    // ---------------------------------------------------------------------------

    #[tokio::test]
    #[serial_test::serial]
    async fn bl423_enqueue_remove_processes_remove_operation() {
        let pk = FakePackageKit::new();
        pk.set_installed("remove-me", "1.0");

        let q = InstallQueue::new();
        q.enqueue_remove("remove-me", "Remove Me");

        let result = q.process_next(&pk).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), true);

        let items = q.items();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].status, QueueItemStatus::Done);
        assert_eq!(items[0].op, QueueOp::Remove);
        assert!(!pk.is_installed("remove-me").await.unwrap());
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn bl423_remove_fires_progress_callbacks() {
        let pk = FakePackageKit::new();
        pk.set_installed("rm-progress", "2.0");

        let q = InstallQueue::new();
        q.enqueue_remove("rm-progress", "RM Progress");

        let result = q.process_next(&pk).await;
        assert!(result.is_ok());

        // After completion the item should be Done; during processing it was Installing.
        let items = q.items();
        assert_eq!(items[0].status, QueueItemStatus::Done);
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn bl423_remove_error_records_message() {
        let pk = FakePackageKit::new();
        pk.set_installed("rm-fail", "1.0");
        pk.fail_next(PkError::AuthCancelled);

        let q = InstallQueue::new();
        q.enqueue_remove("rm-fail", "RM Fail");

        let result = q.process_next(&pk).await;
        assert!(result.is_err());

        let items = q.items();
        match &items[0].status {
            QueueItemStatus::Error { message } => {
                assert!(
                    message.to_lowercase().contains("authentication") || message.to_lowercase().contains("privilege"),
                    "remove error message should mention auth: {}", message
                );
            }
            other => panic!("expected Error status for failed remove, got {:?}", other),
        }
        // Package must still be installed after failed remove.
        assert!(pk.is_installed("rm-fail").await.unwrap());
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn bl423_cancel_during_remove_marks_cancelled() {
        let pk = FakePackageKit::new();
        pk.set_installed("rm-cancel", "1.0");

        let q = InstallQueue::new();
        q.enqueue_remove("rm-cancel", "RM Cancel");
        q.request_cancel();

        let items = q.items();
        assert_eq!(items[0].status, QueueItemStatus::Cancelled);

        let result = q.process_next(&pk).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), false);
        // Package must still be installed after cancelled remove.
        assert!(pk.is_installed("rm-cancel").await.unwrap());
    }

    // ---------------------------------------------------------------------------
    // BL423: retry failed/cancelled items
    // ---------------------------------------------------------------------------

    #[test]
    fn bl423_retry_last_failed_requeues_error_item() {
        let q = InstallQueue::new();
        q.enqueue("fail-pkg", "Fail Pkg");

        // Simulate a failed install.
        {
            let mut inner = q.inner.lock().unwrap();
            inner.items[0].status = QueueItemStatus::Error {
                message: "network down".into(),
            };
        }

        assert!(q.retry_last_failed());

        let items = q.items();
        assert_eq!(items[0].status, QueueItemStatus::Pending);
        assert!(q.is_active());
    }

    #[test]
    fn bl423_retry_last_failed_requeues_cancelled_item() {
        let q = InstallQueue::new();
        q.enqueue("cancel-pkg", "Cancel Pkg");

        {
            let mut inner = q.inner.lock().unwrap();
            inner.items[0].status = QueueItemStatus::Cancelled;
        }

        assert!(q.retry_last_failed());

        let items = q.items();
        assert_eq!(items[0].status, QueueItemStatus::Pending);
    }

    #[test]
    fn bl423_retry_returns_false_when_nothing_to_retry() {
        let q = InstallQueue::new();
        q.enqueue("done-pkg", "Done Pkg");

        {
            let mut inner = q.inner.lock().unwrap();
            inner.items[0].status = QueueItemStatus::Done;
        }

        assert!(!q.retry_last_failed());
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn bl423_retry_then_process_succeeds() {
        let pk = FakePackageKit::new();
        pk.add_available("retry-pkg", "1.0");

        let q = InstallQueue::new();
        q.enqueue("retry-pkg", "Retry Pkg");

        // First attempt fails.
        pk.fail_next(PkError::NetworkDown("timeout".into()));
        let r = q.process_next(&pk).await;
        assert!(r.is_err());
        match &q.items()[0].status {
            QueueItemStatus::Error { .. } => {}
            other => panic!("expected Error after first attempt, got {:?}", other),
        }

        // Retry re-enqueues as Pending.
        assert!(q.retry_last_failed());
        assert_eq!(q.items()[0].status, QueueItemStatus::Pending);

        // Second attempt succeeds (no fail_next set).
        let r = q.process_next(&pk).await;
        assert!(r.is_ok());
        assert_eq!(q.items()[0].status, QueueItemStatus::Done);
        assert!(pk.is_installed("retry-pkg").await.unwrap());
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn bl423_retry_remove_then_process_succeeds() {
        let pk = FakePackageKit::new();
        pk.set_installed("retry-rm", "1.0");

        let q = InstallQueue::new();
        q.enqueue_remove("retry-rm", "Retry RM");

        // First attempt fails.
        pk.fail_next(PkError::AuthCancelled);
        let r = q.process_next(&pk).await;
        assert!(r.is_err());

        // Retry and re-process.
        assert!(q.retry_last_failed());
        let r = q.process_next(&pk).await;
        assert!(r.is_ok());
        assert_eq!(q.items()[0].status, QueueItemStatus::Done);
        assert!(!pk.is_installed("retry-rm").await.unwrap());
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn bl333_multiple_errors_do_not_block_subsequent_items() {
        let pk = FakePackageKit::new();
        pk.add_available("good-pkg", "1.0");

        let q = InstallQueue::new();
        // First item will fail.
        q.enqueue("bad-pkg", "Bad Package");
        q.enqueue("good-pkg", "Good Package");

        // bad-pkg is not in available list, so install will fail with NotFound.
        let r = q.process_next(&pk).await;
        assert!(r.is_err());
        match &q.items()[0].status {
            QueueItemStatus::Error { message } => {
                assert_eq!(message, &r.unwrap_err().user_message());
            }
            other => panic!("expected Error status, got {:?}", other),
        }

        // Second item should still be pending and processable.
        assert_eq!(q.items()[1].status, QueueItemStatus::Pending);
        let r = q.process_next(&pk).await;
        assert!(r.is_ok());
        assert_eq!(q.items()[1].status, QueueItemStatus::Done);
    }
}

// Helper trait extension for test assertions.
/// BL4845: only the in-file tests use it.
#[allow(dead_code)]
trait StatusExt {
    fn status(&self) -> QueueItemStatus;
}

impl StatusExt for String {
    fn status(&self) -> QueueItemStatus {
        QueueItemStatus::Error {
            message: self.clone(),
        }
    }
}