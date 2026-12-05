//! BL1765: a fake provider emits each event kind into the live model.
use crate::batch2_harness::*;
use crate::controls::Act;
use crate::network::Mount;
use crate::provider_events::ProviderEvent as E;
use std::fs;
use std::time::{Duration, Instant};

fn names(w: &Win) -> Vec<String> {
    w.model.entries().iter().map(|e| e.name.clone()).collect()
}

#[test]
fn create_modify_delete_and_move_events_refresh_the_listing_that_shows_them() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("a.txt"), "a").unwrap();
    fs::create_dir(d.path().join("elsewhere")).unwrap();
    let mut w = Win::new(d.path());
    let sink = w.model.provider_sink();
    let mut sb = crate::sidebar::Sidebar::new();
    // the provider changed things behind Files back: nothing is seen until it says so
    fs::write(d.path().join("new.txt"), "n").unwrap();
    assert!(!names(&w).contains(&"new.txt".to_string()), "no event yet: the listing is as it was");
    sink.emit(E::Create(d.path().join("new.txt")));
    assert!(w.model.pump_provider_events(&mut sb));
    assert!(names(&w).contains(&"new.txt".to_string()));
    fs::remove_file(d.path().join("a.txt")).unwrap();
    sink.emit(E::Delete(d.path().join("a.txt")));
    assert!(w.model.pump_provider_events(&mut sb));
    assert!(!names(&w).contains(&"a.txt".to_string()));
    fs::rename(d.path().join("new.txt"), d.path().join("moved.txt")).unwrap();
    sink.emit(E::Move { from: d.path().join("new.txt"), to: d.path().join("moved.txt") });
    assert!(w.model.pump_provider_events(&mut sb));
    assert!(names(&w).contains(&"moved.txt".to_string()) && !names(&w).contains(&"new.txt".to_string()));
    fs::write(d.path().join("moved.txt"), "bigger now").unwrap();
    sink.emit(E::Modify(d.path().join("moved.txt")));
    w.model.pump_provider_events(&mut sb);
    assert_eq!(w.model.entries().iter().find(|e| e.name == "moved.txt").unwrap().size, 10);
    // an event about some other folder changes nothing on screen
    sink.emit(E::Create(d.path().join("elsewhere/deep.txt")));
    assert!(!w.model.pump_provider_events(&mut sb));
}

#[test]
fn auth_expired_shows_an_inline_sign_in_again_banner_without_losing_the_view_and_clears_after_re_auth() {
    let d = tempfile::tempdir().unwrap();
    let share = d.path().join("share");
    fs::create_dir_all(share.join("docs")).unwrap();
    fs::write(share.join("docs/report.txt"), "r").unwrap();
    let mut w = Win::new(&share.join("docs"));
    select_first(&mut w);
    let mut sb = crate::sidebar::Sidebar::new();
    assert!(w.model.auth_banner().is_none());
    assert!(!w.registered(&Act::SignInAgain));
    w.model.provider_sink().emit(E::AuthExpired(share.clone()));
    assert!(w.model.pump_provider_events(&mut sb));
    let msg = w.model.auth_banner().expect("the banner is up");
    assert!(msg.contains("share") && msg.contains("sign-in") && msg.contains("expired"), "{msg}");
    assert!(w.registered(&Act::SignInAgain), "the banner has its button");
    // the view is kept: same folder, same files, selection intact
    assert_eq!(w.model.current_path_str(), share.join("docs").to_str().unwrap());
    assert_eq!(names(&w), ["report.txt"]);
    assert!(w.model.selected_entry().is_some());
    // a place elsewhere shows no banner
    w.model.navigate_to(d.path().to_str().unwrap());
    assert!(w.model.auth_banner().is_none() && !w.registered(&Act::SignInAgain));
    w.model.navigate_to(share.join("docs").to_str().unwrap());
    assert!(w.model.auth_banner().is_some());
    // signing in fails: the banner stays and says why
    w.model.reauth_hook = Some(Box::new(|_| Err("wrong password".to_string())));
    assert!(w.click(&Act::SignInAgain));
    assert!(w.model.auth_banner().is_some());
    assert!(w.model.error_message.as_deref().unwrap().contains("wrong password"));
    // signing in works: the banner clears
    w.model.reauth_hook = Some(Box::new(|_| Ok(())));
    assert!(w.click(&Act::SignInAgain));
    assert!(w.model.auth_banner().is_none());
    assert!(!w.registered(&Act::SignInAgain));
    assert_eq!(names(&w), ["report.txt"]);
}

fn select_first(w: &mut Win) {
    w.model.select_index(0);
}

#[test]
fn mount_and_unmount_events_add_and_remove_the_sidebar_entry() {
    let d = tempfile::tempdir().unwrap();
    let mp = d.path().join("mnt-nas");
    fs::create_dir(&mp).unwrap();
    let mut w = Win::new(d.path());
    let mut sb = crate::sidebar::Sidebar::new();
    sb.refresh_drives();
    let m = Mount { uri: "smb://nas/docs".into(), path: mp.clone(), label: "docs on nas".into() };
    assert!(!sb.network_mount_uris().contains(&m.uri));
    w.model.provider_sink().emit(E::Mount(m.clone()));
    assert!(w.model.pump_provider_events(&mut sb));
    assert!(sb.network_mount_uris().contains(&m.uri), "the entry appeared: {:?}", sb.network_mount_uris());
    // a mount event for a location with an expired sign-in clears its banner
    w.model.auth_expired.push(mp.clone());
    w.model.provider_sink().emit(E::Mount(m.clone()));
    w.model.pump_provider_events(&mut sb);
    assert!(w.model.auth_expired.is_empty());
    // showing the mount when it goes away: the view moves off it
    w.model.navigate_to(mp.to_str().unwrap());
    w.model.provider_sink().emit(E::Unmount(m.clone()));
    assert!(w.model.pump_provider_events(&mut sb));
    assert!(!sb.network_mount_uris().contains(&m.uri), "the entry is gone");
    assert_ne!(w.model.current_path_str(), mp.to_str().unwrap());
    assert!(w.model.op_notice.as_deref().unwrap().contains("was disconnected"));
}

#[test]
fn an_index_rescan_event_reaches_the_index_worker_and_reindexes_just_that_scope() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("root");
    fs::create_dir_all(root.join("scope")).unwrap();
    fs::write(root.join("scope/old.txt"), "old").unwrap();
    let svc = crate::index_service::IndexService::start_with(d.path().join("idx/index.db"), vec![root.clone()], d.path().join("sys"));
    let t0 = Instant::now();
    while !svc.ready() {
        assert!(t0.elapsed() < Duration::from_secs(20), "the index never became ready");
        std::thread::sleep(Duration::from_millis(20));
    }
    let find = |word: &str| svc.search(&sankasi_files_index::query::SearchQuery::new(word)).map(|p| p.total).unwrap_or(0);
    // a provider adds a file the watcher does not see (no notification)
    fs::write(root.join("scope/rescanme.txt"), "fresh").unwrap();
    let mut w = Win::new(&root);
    w.model.index_override = Some(svc.clone());
    let mut sb = crate::sidebar::Sidebar::new();
    let before = svc.rescans_done();
    w.model.provider_sink().emit(E::IndexRescan(root.join("scope")));
    w.model.pump_provider_events(&mut sb);
    let t1 = Instant::now();
    while svc.rescans_done() == before {
        assert!(t1.elapsed() < Duration::from_secs(20), "the rescan request never reached the worker");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(find("rescanme") >= 1, "the new file is in the index after the scoped rescan");
    svc.stop();
}

#[test]
fn events_from_another_thread_wake_the_loop_through_the_provider_fd() {
    let d = tempfile::tempdir().unwrap();
    let mut w = Win::new(d.path());
    let sink = w.model.provider_sink();
    let fd = w.model.provider_fd();
    let p = d.path().to_path_buf();
    let h = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        sink.emit(E::Create(p.join("x")));
    });
    let mut pfd = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
    let n = unsafe { libc::poll(&mut pfd, 1, 5000) };
    h.join().unwrap();
    assert_eq!(n, 1, "the fd became readable when the event was emitted");
    let mut sb = crate::sidebar::Sidebar::new();
    w.model.pump_provider_events(&mut sb);
    let mut pfd = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
    assert_eq!(unsafe { libc::poll(&mut pfd, 1, 0) }, 0, "drained: it stops waking the loop");
}
