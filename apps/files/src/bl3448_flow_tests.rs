//! BL3448: the eject of a mounted drive runs on its own thread, so the sidebar spinner really turns while the unmount runs; a copy of ours that
//! touches the volume blocks the eject and is named in the busy dialog; failure shows the error mark and Retry; success takes the drive off the
//! list at once. The eject itself is given by the test (a real unmount needs a real device).
use crate::dialogs::ActiveDialog;
use crate::drives::{Drive, EjectOutcome, Holder};
use crate::model::FileModel;
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn usb() -> Drive {
    Drive {
        device_path: "/dev/sdb1".into(),
        label: "USB Drive".into(),
        mount_point: std::path::PathBuf::from("/media/usb"),
        is_mounted: true,
        is_removable: true,
        total_bytes: 0,
        free_bytes: 0,
        object_path: String::new(),
    }
}

fn wait_for(model: &mut FileModel) {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        if model.poll_eject() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the eject never finished");
}

#[test]
fn the_spinner_turns_while_the_unmount_runs_and_the_window_is_not_held() {
    let mut model = FileModel::new();
    let (go, wait) = mpsc::channel::<()>();
    model.begin_eject_with(&usb(), move |_| {
        let _ = wait.recv_timeout(Duration::from_secs(5));
        EjectOutcome::Done
    });
    // begin returned at once: the eject is running, the spinner has a drive and a start, nothing else changed
    assert!(model.eject_pending());
    let (d, since) = model.eject_progress().expect("a spinner to draw");
    assert_eq!(d.device_path, "/dev/sdb1");
    assert!(since.elapsed() < Duration::from_secs(1));
    assert!(!model.poll_eject(), "still unmounting: no outcome yet");
    let mut sidebar = crate::sidebar::Sidebar::new();
    sidebar.sync_eject(&model);
    assert_eq!(sidebar.eject_spinner_drive.as_deref(), Some("/dev/sdb1"));
    assert!(sidebar.eject_spinner_start.is_some());
    // it comes in over the fast token, 140 ms
    assert_eq!(crate::sidebar::Sidebar::eject_spinner_alpha(0), 0.0);
    assert!(crate::sidebar::Sidebar::eject_spinner_alpha(70) > 0.4 && crate::sidebar::Sidebar::eject_spinner_alpha(70) < 0.6);
    assert_eq!(crate::sidebar::Sidebar::eject_spinner_alpha(140), 1.0);
    // a second click while it runs does nothing
    model.begin_eject_with(&usb(), |_| EjectOutcome::Failed("should not run".into()));
    // the unmount finishes: success says so, the spinner goes
    go.send(()).unwrap();
    wait_for(&mut model);
    assert!(!model.eject_pending());
    assert_eq!(model.op_notice.as_deref(), Some("\u{201c}USB Drive\u{201d} is safe to remove."));
    sidebar.sync_eject(&model);
    assert!(sidebar.eject_spinner_start.is_none() && sidebar.eject_error_drive.is_none());
}

#[test]
fn a_failed_eject_leaves_the_error_mark_and_the_message_and_retry_runs_it_again() {
    let mut model = FileModel::new();
    model.begin_eject_with(&usb(), |_| EjectOutcome::Failed("target is busy somewhere".into()));
    wait_for(&mut model);
    assert_eq!(model.eject_error_drive.as_deref(), Some("/dev/sdb1"));
    assert!(model.error_message.as_deref().is_some_and(|m| m.contains("Could not eject USB Drive")));
    let mut sidebar = crate::sidebar::Sidebar::new();
    sidebar.sync_eject(&model);
    assert_eq!(sidebar.eject_error_drive.as_deref(), Some("/dev/sdb1"), "the error mark is on the eject button, which is also the retry");
    // retry: the error clears when it runs again
    model.begin_eject_with(&usb(), |_| EjectOutcome::Done);
    assert!(model.eject_error_drive.is_none());
    wait_for(&mut model);
    assert!(model.op_notice.is_some());
}

#[test]
fn a_busy_volume_opens_the_dialog_with_the_applications_and_retry_looks_again() {
    let mut model = FileModel::new();
    let holders = vec![Holder { pid: 4242, name: "vlc".into() }];
    let h2 = holders.clone();
    model.begin_eject_with(&usb(), move |_| EjectOutcome::Busy(h2));
    wait_for(&mut model);
    match &model.active_dialog {
        Some(ActiveDialog::DriveBusy { holders: got, .. }) => assert_eq!(got, &holders),
        other => panic!("the busy dialog: {other:?}"),
    }
    let lines = crate::eject::busy_lines("USB Drive", &holders);
    assert!(lines.iter().any(|l| l.contains("vlc")));
    model.cancel_eject();
    assert!(model.active_dialog.is_none());
}

#[test]
fn a_copy_of_ours_to_or_from_the_volume_blocks_the_eject_at_once_and_is_named() {
    let mut model = FileModel::new();
    // nothing running: no holder
    assert!(model.transfer_holder(std::path::Path::new("/media/usb")).is_none());
    // a copy onto the drive (Files runs it on a thread of its own: the process scan skips Files itself, so it has to say so)
    model.clipboard = vec![std::path::PathBuf::from("/home/me/big.iso")];
    model.simulate_transfer_for_test("/media/usb/Backups");
    let h = model.transfer_holder(std::path::Path::new("/media/usb")).expect("the copy holds the volume");
    assert_eq!(h.name, "Files \u{2014} copying files");
    assert!(model.transfer_holder(std::path::Path::new("/media/other")).is_none(), "another volume is free");
    // eject: refused before any unmount, with the copy first in the list, and the eject never started
    model.begin_eject_with(&usb(), |_| panic!("the unmount must not run under a copy"));
    assert!(!model.eject_pending());
    match &model.active_dialog {
        Some(ActiveDialog::DriveBusy { holders, .. }) => assert_eq!(holders[0].name, "Files \u{2014} copying files"),
        other => panic!("the busy dialog: {other:?}"),
    }
    assert!(model.eject_error_drive.is_some());
}
