//! BL1915: copyable diagnostics without secrets (files-browser-ux.txt p.16, p.22): an error dialog's Copy diagnostics gives
//! the operation id, the path, the Linux error and the provider name, with passwords, tokens and query-string credentials
//! removed.
use crate::batch2_harness::*;
use crate::controls::Act;
use crate::dialogs::ActiveDialog;
use crate::ops::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

const URL: &str = "sftp://alice:hunter2@files.example.org/home/alice/a.txt?access_token=TOK123XYZ&sig=SIG999&page=2";

fn url_error() -> OpError {
    let mut e = OpError::new(Kind::NotResponding, Path::new(URL), format!("connect to {URL} failed (password=hunter2)"));
    e.errno = Some(libc::ECONNREFUSED);
    e
}

#[test]
fn diagnostics_for_a_url_with_user_pass_and_a_token_keep_host_errno_and_operation_id_but_no_secrets() {
    let e = url_error();
    let d = e.diagnostics_with(4242);
    assert!(d.contains("files.example.org"), "{d}");
    assert!(d.contains("ECONNREFUSED"), "{d}");
    assert!(d.contains("operation id: op-4242"), "{d}");
    assert!(d.contains("provider: SFTP"), "{d}");
    assert!(d.contains("alice@files.example.org"), "the user name stays: {d}");
    for secret in ["hunter2", "TOK123XYZ", "SIG999"] {
        assert!(!d.contains(secret), "{secret} leaked: {d}");
    }
    assert!(d.contains("page=2"), "harmless query values stay: {d}");
}

#[test]
fn provider_names_are_stable_words() {
    use crate::capabilities::provider_name;
    assert_eq!(provider_name(Path::new("smb://nas/share/a")), "SMB");
    assert_eq!(provider_name(Path::new("/run/user/1000/gvfs/sftp:host=h/a")), "SFTP");
    assert_eq!(provider_name(Path::new("https://dav.example.org/x")), "WebDAV");
    assert_eq!(provider_name(Path::new("/tmp/x")), "Local");
}

#[test]
fn a_failed_copy_opens_an_error_dialog_whose_copy_diagnostics_button_fills_the_clipboard() {
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&dst).unwrap();
    fs::write(src.join("locked.txt"), "x").unwrap();
    fs::set_permissions(src.join("locked.txt"), fs::Permissions::from_mode(0o000)).unwrap();
    let mut w = Win::new(&src);
    w.model.enable_background_transfers();
    w.select("locked.txt");
    w.key(46, false, true, false); // Ctrl+C
    w.model.navigate_to(dst.to_str().unwrap());
    w.key(47, false, true, false); // Ctrl+V
    let deadline = Instant::now() + Duration::from_secs(8);
    while !matches!(w.model.active_dialog, Some(ActiveDialog::Error(_))) && Instant::now() < deadline {
        w.model.poll_transfer();
        std::thread::sleep(Duration::from_millis(10));
    }
    fs::set_permissions(src.join("locked.txt"), fs::Permissions::from_mode(0o644)).unwrap();
    let Some(ActiveDialog::Error(d)) = &w.model.active_dialog else { panic!("an error dialog was expected: {:?}", w.model.error_message) };
    assert!(d.message.contains("locked.txt") && d.message.contains("permission"), "{}", d.message);
    w.draw();
    assert!(w.registered(&Act::CopyDiagnostics), "the dialog has its Copy diagnostics button");
    assert!(w.click(&Act::CopyDiagnostics));
    let text = w.model.pending_clipboard_text.clone().expect("the diagnostics went to the clipboard");
    assert!(text.contains("operation id: op-") && text.contains("provider: Local") && text.contains("system error: EACCES") && text.contains("locked.txt"), "{text}");
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::Error(_))), "the dialog stays open after copying");
    assert!(w.model.op_notice.as_deref().unwrap_or("").contains("copied"));
}

#[test]
fn a_dialog_without_diagnostics_offers_no_copy_button() {
    let mut w = Win::new(Path::new("/tmp"));
    w.model.active_dialog = Some(ActiveDialog::Error(crate::dialogs::ErrorDialog::plain("Compression failed", "nope")));
    w.draw();
    assert!(!w.registered(&Act::CopyDiagnostics));
}

#[test]
fn the_report_diagnostics_list_each_failure_with_the_same_operation_id() {
    let mut r = Report::new("Copied");
    r.failed.push(url_error());
    r.failed.push(OpError::from_io(&std::io::Error::from_raw_os_error(libc::EACCES), Path::new("/data/b.txt")));
    let d = r.diagnostics();
    let ids: Vec<&str> = d.lines().filter(|l| l.starts_with("operation id:")).collect();
    assert_eq!(ids.len(), 2);
    assert_eq!(ids[0], ids[1]);
    assert!(ids[0].contains(&format!("op-{}", r.op_id)));
    assert!(!d.contains("hunter2") && !d.contains("TOK123XYZ"));
}
