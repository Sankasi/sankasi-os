//! Production apt/PackageKit command paths and real Updates buffers, isolated per subprocess.
use crate::state::{ClickAction, Notes, StoreState, Tab, TxOp, UpdateHit, WorkerEvent};
use sankasi_toolkit::{
    render::{rgb_to_u32, Renderer},
    text::FontCache,
};
use sankasi_ui::theme::Theme;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

fn isolated(case: &str, test: &str, body: impl FnOnce(&Path)) {
    if let Ok(directory) = std::env::var("SANKASI_BL445_FIXTURE") {
        body(Path::new(&directory));
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    fs::create_dir(root.join("data")).unwrap();
    let scripts = [
        ("apt", r#"#!/bin/sh
[ "$SANKASI_BL445_CASE" != fallback ] || exit 1
version=1:0.2.0+g445
[ ! -f "$SANKASI_BL445_FIXTURE/next" ] || version=1:0.3.0+g446
printf 'sankasi-desktop/unstable %s amd64 [upgradable from: 1:0.1.0+g444]\n' "$version"
echo 'firefox-esr/trixie-security 128.5 amd64 [upgradable from: 128.4]'
"#),
        ("dpkg-query", "#!/bin/sh\nprintf 'sankasi-desktop\\t1:0.1.0+g444\\nfirefox-esr\\t128.4\\n'\n"),
        ("apt-cache", "#!/bin/sh\nprintf 'Package: sankasi-desktop\\nSize: 2400000\\nInstalled-Size: 5000\\n\\nPackage: firefox-esr\\nSize: 9000000\\nInstalled-Size: 18000\\n'\n"),
        ("apt-get", r#"#!/bin/sh
printf 'apt-get %s\n' "$*" >> "$SANKASI_BL445_FIXTURE/commands"
[ "$SANKASI_BL445_CASE" != offline ] || exit 100
case "$*" in *g446)
cat <<'NEXT'
sankasi-desktop (1:0.3.0+g446) unstable; urgency=medium

  * New candidate fixes session restore.

 -- Builder <test@example.invalid>  Fri, 27 Nov 2026 11:00:00 +0000

NEXT
;; esac
cat <<'LOG'
sankasi-desktop (1:0.2.0+g445) unstable; urgency=medium

  * Fix update progress and crash recovery.
  * Improve keyboard navigation.

 -- Builder <test@example.invalid>  Fri, 27 Nov 2026 10:00:00 +0000

sankasi-desktop (1:0.1.0+g444) unstable; urgency=medium

  * Old changes must not be included.

 -- Builder <test@example.invalid>  Thu, 26 Nov 2026 10:00:00 +0000
LOG
"#),
        ("pkcon", r#"#!/bin/sh
printf 'pkcon %s\n' "$*" >> "$SANKASI_BL445_FIXTURE/commands"
if [ "$1" = --version ]; then echo '1.2.8'; exit 0; fi
if [ "$1" = get-updates ]; then
    printf 'Normal\tsankasi-desktop;1:0.2.0+g445;amd64;sankasi\tDesktop\nSecurity\tfirefox-esr;128.5;amd64;debian\tBrowser\n'
    exit 0
fi
case "$*" in '--plain update -y'|'update -y') ;; *) exit 91;; esac
printf 'Percentage:\t12\nStatus:\tDownloading\nPercentage:\t42\nStatus:\tInstalling\n'
n=0
while [ ! -f "$SANKASI_BL445_FIXTURE/release" ]; do
    n=$((n+1)); [ "$n" -lt 1000 ] || exit 92
    sleep 0.01
done
if [ "$SANKASI_BL445_CASE" = failure ]; then
    echo 'not authorized: authentication was cancelled' >&2
    # A backend may produce more diagnostics than the pipe buffer holds.
    dd if=/dev/zero bs=131072 count=1 2>/dev/null | tr '\000' x >&2
    exit 7
fi
printf 'Percentage:\t100\nStatus:\tFinished\n'
"#),
    ];
    for (name, text) in scripts {
        let path = bin.join(name);
        fs::write(&path, text).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let result = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            &format!("bl445_updates_tests::{test}"),
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SANKASI_BL445_FIXTURE", root)
        .env("SANKASI_BL445_CASE", case)
        .env("HOME", root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_STATE_HOME", root.join("state"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_DATA_DIRS", root.join("data"))
        .env(
            "PATH",
            format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()),
        )
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "isolated production path failed:\n{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}

fn frame(state: &StoreState, theme: &Theme) -> Renderer {
    let mut frame = Renderer::new(1200, 800);
    frame.clear(theme.bg);
    crate::ui_updates::draw(
        &mut frame,
        theme,
        &mut FontCache::new(13.0),
        0,
        0,
        1200,
        772,
        state,
    );
    frame
}

#[test]
fn bl445_long_repo_versions_keep_both_release_identifiers_visible() {
    let mut font = FontCache::new(13.0);
    for width in [260, 380] {
        let delta = crate::ui_updates::version_delta(
            &mut font,
            "1:0.1.0+202611271500.gaaaaaaaaa",
            "1:0.1.0+202611271600.gbbbbbbbbb",
            width,
        );
        assert!(
            delta.contains("gaaaaaaaaa"),
            "installed release identity was lost: {delta}"
        );
        assert!(
            delta.contains("gbbbbbbbbb"),
            "available release identity was lost: {delta}"
        );
        assert!(delta.contains(" → "));
        assert!(
            font.measure(&delta) <= width as f32,
            "versions overlap the next column"
        );
    }
    assert_eq!(
        crate::ui_updates::version_delta(&mut font, "1.0", "1.1", 260),
        "1.0 → 1.1"
    );
    assert_eq!(
        crate::ui_updates::version_delta(&mut font, "", "1.1", 260),
        "Unknown → 1.1"
    );
    let mut state = StoreState::new_for_test();
    state.active_tab = Tab::Updates;
    state.updates.push(crate::state::UpdateEntry {
        name: "Sankasi Desktop".into(),
        package_name: "sankasi-desktop".into(),
        current_version: "1:0.1.0+202611271500.gaaaaaaaaa".into(),
        new_version: "1:0.1.0+202611271600.gbbbbbbbbb".into(),
        group: crate::updates::UpdateGroup::SankasiOs,
        changelog_summary: "Fix update progress and crash recovery.".into(),
        ..Default::default()
    });
    review(&frame(&state, &Theme::dark()), "long-version-pair.png");
}

fn review(frame: &Renderer, name: &str) {
    if let Ok(directory) = std::env::var("SANKASI_BL445_REVIEW_DIR") {
        fs::create_dir_all(&directory).unwrap();
        let (w, h) = frame.size_px();
        let mut encoder = png::Encoder::new(
            fs::File::create(Path::new(&directory).join(name)).unwrap(),
            w,
            h,
        );
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let rgb: Vec<u8> = frame
            .pixels()
            .iter()
            .flat_map(|&p| sankasi_toolkit::render::u32_to_rgb(p))
            .collect();
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&rgb)
            .unwrap();
    }
}

#[test]
fn bl445_repo_versions_and_candidate_changelog_reach_collapsed_rows() {
    isolated(
        "notes",
        "bl445_repo_versions_and_candidate_changelog_reach_collapsed_rows",
        |root| {
            let mut state = StoreState::new_for_test();
            state.fetch_notes = true;
            state.active_tab = Tab::Updates;
            state.check_updates_now();
            let entry = &state.updates[0];
            assert_eq!(entry.package_name, "sankasi-desktop");
            assert_eq!(entry.current_version, "1:0.1.0+g444");
            assert_eq!(entry.new_version, "1:0.2.0+g445");
            assert_eq!(entry.group, crate::updates::UpdateGroup::SankasiOs);
            let deadline = Instant::now() + Duration::from_secs(5);
            let bullets = loop {
                if let Some(Notes::Ready(lines)) = state.notes_for("sankasi-desktop") {
                    break lines;
                }
                assert!(
                    Instant::now() < deadline,
                    "candidate changelog must load without opening the row"
                );
                std::thread::sleep(Duration::from_millis(10));
            };
            assert_eq!(
                bullets,
                [
                    "Fix update progress and crash recovery.",
                    "Improve keyboard navigation."
                ]
            );
            assert!(state.expanded_update.is_none());
            let commands = fs::read_to_string(root.join("commands")).unwrap();
            assert!(
                commands.contains("sankasi-desktop=1:0.2.0+g445"),
                "fetch the listed candidate, not an unrelated release"
            );
            for mut theme in [Theme::dark(), Theme::light()] {
                theme.reduce_motion = true;
                let with_notes = frame(&state, &theme);
                review(
                    &with_notes,
                    if theme.dark {
                        "updates-dark.png"
                    } else {
                        "updates-light.png"
                    },
                );
                let row = state
                    .update_hits
                    .borrow()
                    .iter()
                    .find_map(|(r, h)| {
                        (*h == UpdateHit::Row("sankasi-desktop".into())).then_some(*r)
                    })
                    .unwrap();
                let cached = state
                    .update_notes
                    .lock()
                    .unwrap()
                    .remove("sankasi-desktop")
                    .unwrap();
                let without_notes = frame(&state, &theme);
                state
                    .update_notes
                    .lock()
                    .unwrap()
                    .insert("sankasi-desktop".into(), cached);
                let (x, y, w, _) = row;
                let changed = (y + 10..y + 28)
                    .flat_map(|y| (x + w / 2..x + w - 180).map(move |x| (x, y)))
                    .filter(|&(x, y)| {
                        with_notes.pixels()[(y * 1200 + x) as usize]
                            != without_notes.pixels()[(y * 1200 + x) as usize]
                    })
                    .count();
                assert!(
                    changed > 10,
                    "collapsed row must actually draw the changelog snippet"
                );
            }
        },
    );
}

fn ready(state: &StoreState) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(Notes::Ready(lines)) = state.notes_for("sankasi-desktop") {
            return lines;
        }
        assert!(
            Instant::now() < deadline,
            "candidate notes did not finish loading"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn bl445_check_now_replaces_notes_when_the_candidate_changes() {
    isolated(
        "refresh",
        "bl445_check_now_replaces_notes_when_the_candidate_changes",
        |root| {
            let mut state = StoreState::new_for_test();
            state.fetch_notes = true;
            state.check_updates_now();
            assert_eq!(ready(&state)[0], "Fix update progress and crash recovery.");
            fs::write(root.join("next"), "new candidate").unwrap();
            state.check_updates_now();
            assert_eq!(state.updates[0].new_version, "1:0.3.0+g446");
            assert_eq!(ready(&state)[0], "New candidate fixes session restore.");
            assert_eq!(
                state.update_snippet(&state.updates[0]),
                "New candidate fixes session restore."
            );
        },
    );
}

#[test]
fn bl445_unavailable_changelog_keeps_versions_and_finishes_loading() {
    isolated(
        "offline",
        "bl445_unavailable_changelog_keeps_versions_and_finishes_loading",
        |_root| {
            let mut state = StoreState::new_for_test();
            state.fetch_notes = true;
            state.check_updates_now();
            let deadline = Instant::now() + Duration::from_secs(5);
            while state.notes_for("sankasi-desktop") != Some(Notes::Unavailable) {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(state.update_notes_status(), (1, 0));
            assert_eq!(state.updates[0].current_version, "1:0.1.0+g444");
            assert_eq!(state.updates[0].new_version, "1:0.2.0+g445");
            assert_eq!(
                state.update_snippet(&state.updates[0]),
                "No changelog available."
            );
        },
    );
}

fn transaction(root: &Path, fails: bool) {
    let mut state = StoreState::new_for_test();
    state.updates = StoreState::read_updates(&state.catalog);
    state.active_tab = Tab::Updates;
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let _ = frame(&state, &theme);
    let (x, y, _, _) = state
        .update_hits
        .borrow()
        .iter()
        .find_map(|(r, h)| (*h == UpdateHit::UpdateAll).then_some(*r))
        .unwrap();
    assert_eq!(
        state.handle_click(x + 5, y + 5, 1200),
        ClickAction::UpdateAll
    );
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let result = crate::run_tx(TxOp::UpdateAll, "", |percent, status| {
            tx.send(WorkerEvent::Progress {
                op: TxOp::UpdateAll,
                pkg: String::new(),
                percent: percent.unwrap_or(0),
                status,
            })
            .unwrap();
        });
        tx.send(WorkerEvent::Done {
            op: TxOp::UpdateAll,
            pkg: String::new(),
            result,
        })
        .unwrap();
    });
    let mut saw_midpoint = false;
    loop {
        let event = rx.recv_timeout(Duration::from_secs(5));
        if event.is_err() {
            fs::write(root.join("release"), "go").unwrap();
        }
        let event = event.expect("PackageKit must stream progress before its command exits");
        let done = matches!(&event, WorkerEvent::Done { .. });
        let midpoint = matches!(&event, WorkerEvent::Progress { percent: 42, .. });
        state.apply_worker_event(event);
        if midpoint {
            saw_midpoint = true;
            fs::write(root.join("release"), "go").unwrap();
            assert_eq!(
                state.transaction_percent(),
                Some(42),
                "Updates must feed the actual progress animation"
            );
            state.tick_progress(Instant::now(), true);
            let picture = frame(&state, &theme);
            review(
                &picture,
                if fails {
                    "progress-before-error.png"
                } else {
                    "progress-success.png"
                },
            );
            let accent = rgb_to_u32([255, 255, 255]); // BL5516: the fill is the white slider
            let fill = (x - 10..x + 110)
                .filter(|&px| picture.pixels()[((y + 16) * 1200 + px) as usize] == accent)
                .count();
            assert!(
                (45..=54).contains(&fill),
                "42% of the actual 120px Update All bar must be filled, got {fill}px"
            );
            assert_eq!(
                state.updates.len(),
                2,
                "do not clear rows before PackageKit succeeds"
            );
        }
        if done {
            break;
        }
    }
    worker.join().unwrap();
    assert!(saw_midpoint);
    assert!(state.update_all_progress.is_none());
    if fails {
        assert_eq!(state.updates.len(), 2);
        assert_eq!(
            state.update_all_error.as_deref(),
            Some(
                crate::store_core::packagekit::PkError::AuthCancelled
                    .user_message()
                    .as_str()
            )
        );
        let picture = frame(&state, &theme);
        review(&picture, "update-error.png");
        assert!(
            state
                .update_hits
                .borrow()
                .iter()
                .any(|(_, h)| *h == UpdateHit::UpdateAll),
            "failure must allow retry"
        );
    } else {
        assert!(state.updates.is_empty());
        assert!(state.update_all_error.is_none());
    }
    assert!(fs::read_to_string(root.join("commands"))
        .unwrap()
        .contains("pkcon --plain update -y"));
}

#[test]
fn bl445_packagekit_fallback_preserves_installed_versions_and_sankasi_group() {
    isolated(
        "fallback",
        "bl445_packagekit_fallback_preserves_installed_versions_and_sankasi_group",
        |root| {
            let state = StoreState::new_for_test();
            let updates = StoreState::read_updates(&state.catalog);
            assert_eq!(updates.len(), 2);
            let ours = updates
                .iter()
                .find(|u| u.package_name == "sankasi-desktop")
                .unwrap();
            assert_eq!(ours.current_version, "1:0.1.0+g444");
            assert_eq!(ours.new_version, "1:0.2.0+g445");
            assert_eq!(ours.group, crate::updates::UpdateGroup::SankasiOs);
            assert_eq!(ours.download_bytes, 2_400_000);
            assert!(fs::read_to_string(root.join("commands"))
                .unwrap()
                .contains("pkcon get-updates"));
        },
    );
}

#[test]
fn bl445_update_all_streams_and_draws_real_packagekit_percentages() {
    isolated(
        "success",
        "bl445_update_all_streams_and_draws_real_packagekit_percentages",
        |root| transaction(root, false),
    );
}

#[test]
fn bl445_update_all_failure_retains_rows_and_the_retry_action() {
    isolated(
        "failure",
        "bl445_update_all_failure_retains_rows_and_the_retry_action",
        |root| transaction(root, true),
    );
}
