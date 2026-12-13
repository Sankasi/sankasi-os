//! BL3338, BL3339, BL3340: the design team's addendum drawn and driven: the channel radio group and the Leaving-Stable dialog, the Clean Cache
//! button, the category bar, the large-files list and the two storage dialogs, the update badge and the clickable version.
use super::spec3_ui::*;
use super::*;
use crate::storage_scan::{self, Layout, LARGE_MIN};
use crate::update_channel::{self, FixtureSources};
use sankasi_updates::preferences::UpdateChannel;
use std::io::Write;

fn texts() -> Vec<String> {
    TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect())
}
fn fresh() {
    hits::clear();
    TEXT_LOG.with(|l| l.borrow_mut().clear());
}
fn pixel(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = buf.pixels()[(y as u32 * buf.size().0 + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}
fn setup_channel(suite: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", home.path());
    update_channel::install_fixture(Some(FixtureSources::new(suite)));
    crate::system_info::install_fake_updates(crate::system_info::UpdateCheckResult::UpToDate);
    crate::about_updates::reset();
    home
}
fn teardown_channel() {
    update_channel::install_fixture(None);
    crate::system_info::remove_fake_updates();
    crate::about_updates::reset();
}

// ---- BL3340 ---------------------------------------------------------------------------------------------------------------------

#[test]
fn bl3340_the_radio_group_has_three_44_px_rows_with_the_specs_names_descriptions_and_one_current_chip() {
    let _home = setup_channel("stable");
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(760, 400);
    buf.clear(theme.bg);
    fresh();
    let bottom = draw_channel_section(&mut buf, &theme, &mut font, 20, 20, 700);
    let t = texts();
    for want in ["Stable", "Beta", "Dev", "Tested releases. Recommended for most users.", "Pre-release candidates. May contain unresolved issues.", "Nightly builds. For development and testing only."] {
        assert!(t.iter().any(|x| x == want), "the radio group says {want:?}: {t:?}");
    }
    assert_eq!(t.iter().filter(|x| *x == "Current").count(), 1, "one Current chip");
    // three rows, 44 px high, 4 px apart
    let centres: Vec<(i32, i32)> = UpdateChannel::ALL.iter().map(|c| hits::centre_of(&Act::ChannelPick(*c)).unwrap()).collect();
    assert_eq!(centres[1].1 - centres[0].1, 48);
    assert_eq!(centres[2].1 - centres[1].1, 48);
    let rows: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::ChannelPick(_))).collect();
    assert!(rows.iter().all(|h| h.visual().h == 44.0 && h.visual().w == 700.0));
    assert!(bottom >= 20 + 3 * 48);
    // the selected radio's inner dot is the accent, an unselected one is the pane's surface
    let accent = theme.token("accent").unwrap();
    let selected = pixel(&buf, 20 + 12 + 9, rows[0].y + 22);
    assert_eq!(selected, accent, "Stable is selected: the 10 px accent dot");
    let unselected = pixel(&buf, 20 + 12 + 9, rows[1].y + 22);
    assert_ne!(unselected, accent);
    teardown_channel();
}

#[test]
fn bl3340_leaving_stable_asks_first_and_only_then_switches_and_checks_for_updates() {
    let _home = setup_channel("stable");
    assert_eq!(update_channel::current_real(), UpdateChannel::Stable);
    // Stable -> Beta: the dialog, nothing changed yet
    hits::perform(&Act::ChannelPick(UpdateChannel::Testing)).unwrap();
    assert_eq!(update_channel::leaving(), Some(UpdateChannel::Testing));
    assert!(update_channel::fixture_asked().is_empty(), "asking changes nothing");
    let d = current_dialog().unwrap();
    assert_eq!(d.title, "Switch to Beta?");
    assert_eq!(d.body, "You are leaving the Stable channel. Beta builds may be less reliable. You can switch back at any time.");
    assert_eq!((d.cancel.as_str(), d.confirm.as_str(), d.danger), ("Stay on Stable", "Switch to Beta", false));
    // Stay on Stable
    hits::perform(&Act::ChannelCancel).unwrap();
    assert!(current_dialog().is_none());
    assert_eq!(update_channel::current_real(), UpdateChannel::Stable);
    // ask again and confirm: the repository changes and the check starts at once
    hits::perform(&Act::ChannelPick(UpdateChannel::Testing)).unwrap();
    hits::perform(&Act::ChannelConfirm).unwrap();
    assert_eq!(update_channel::fixture_asked(), ["testing"]);
    assert_eq!(update_channel::current_real(), UpdateChannel::Testing);
    crate::about_updates::with(|f| assert!(f.checking() || matches!(f.phase, crate::about_updates::Phase::Result(_)), "the check started"));
    // Beta -> Dev and Beta -> Stable switch at once, with no dialog
    hits::perform(&Act::ChannelPick(UpdateChannel::Development)).unwrap();
    assert!(update_channel::leaving().is_none());
    assert_eq!(update_channel::current_real(), UpdateChannel::Development);
    hits::perform(&Act::ChannelPick(UpdateChannel::Stable)).unwrap();
    assert!(update_channel::leaving().is_none());
    assert_eq!(update_channel::current_real(), UpdateChannel::Stable);
    teardown_channel();
}

#[test]
fn bl3340_the_dialog_is_400_px_with_cancel_first_and_the_keys_are_cancel_by_default() {
    let _home = setup_channel("stable");
    let mut theme = Theme::dark();
    theme.reduce_motion = true; // settled at once: the pixels below are the finished dialog's
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(760, 500);
    buf.clear(theme.bg);
    hits::perform(&Act::ChannelPick(UpdateChannel::Development)).unwrap();
    fresh();
    draw_dialog(&mut buf, &theme, &mut font, 20, 20, 700);
    let t = texts();
    assert!(t.contains(&"Switch to Dev?".to_string()) && t.contains(&"Stay on Stable".to_string()) && t.contains(&"Switch to Dev".to_string()), "{t:?}");
    let cancel = hits::all().into_iter().find(|h| h.act == Act::ChannelCancel).unwrap();
    let confirm = hits::all().into_iter().find(|h| h.act == Act::ChannelConfirm).unwrap();
    assert!(cancel.x < confirm.x, "Cancel leads, the confirm button trails");
    assert_eq!((cancel.visual().h, confirm.visual().h), (32.0, 32.0));
    assert!(cancel.w >= 100 && confirm.w >= 100);
    assert_eq!(confirm.x + confirm.w, 20 + (700 - 400) / 2 + 400 - 20, "right-aligned in the 20 px padding of a 400 px dialog");
    assert!(confirm.x - (cancel.x + cancel.w) == 8, "8 px between the buttons");
    // the accent fill of the confirm button (not danger: a channel switch is reversible)
    let cv = confirm.visual();
    assert_eq!(pixel(&buf, cv.x as i32 + 4, cv.y as i32 + 16), theme.token("accent").unwrap());
    // Esc is Cancel; Enter on the initial focus is Cancel; Tab then Enter confirms
    assert!(dialog_open());
    dialog_key(sankasi_toolkit::focus::KEY_ESC).unwrap().unwrap();
    assert!(!dialog_open() && update_channel::fixture_asked().is_empty());
    hits::perform(&Act::ChannelPick(UpdateChannel::Development)).unwrap();
    dialog_key(sankasi_toolkit::focus::KEY_ENTER).unwrap().unwrap();
    assert!(!dialog_open(), "Enter on Cancel closes it");
    assert!(update_channel::fixture_asked().is_empty());
    hits::perform(&Act::ChannelPick(UpdateChannel::Development)).unwrap();
    dialog_key(sankasi_toolkit::focus::KEY_TAB).unwrap().unwrap();
    dialog_key(sankasi_toolkit::focus::KEY_ENTER).unwrap().unwrap();
    assert_eq!(update_channel::fixture_asked(), ["unstable"], "Tab to the confirm button and Enter switches");
    assert!(dialog_key(sankasi_toolkit::focus::KEY_ENTER).is_none(), "no dialog: the key is not the dialog's");
    teardown_channel();
}

#[test]
fn bl3340_the_updates_pane_draws_the_channel_group_below_the_update_status() {
    let _home = setup_channel("testing");
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 1100);
    buf.clear(theme.bg);
    fresh();
    updates::draw(&mut buf, &theme, &mut font, 20, 20, 700);
    let t = texts();
    let (status, channel) = (t.iter().position(|x| x == "SOFTWARE UPDATE" || x == "Software update"), t.iter().position(|x| x == "Beta"));
    assert!(status.is_some() && channel.is_some() && status < channel, "the channel group follows the update status: {t:?}");
    assert!(hits::centre_of(&Act::ChannelPick(UpdateChannel::Testing)).is_some());
    teardown_channel();
}

// ---- BL3338 ---------------------------------------------------------------------------------------------------------------------

fn file(p: &std::path::Path, bytes: usize) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::File::create(p).unwrap().write_all(&vec![1u8; bytes]).unwrap();
}
fn big(p: &std::path::Path, bytes: u64) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::File::create(p).unwrap().set_len(bytes).unwrap();
}
fn tree() -> (tempfile::TempDir, Layout) {
    let d = tempfile::tempdir().unwrap();
    let h = d.path().join("home/alice");
    file(&h.join("Documents/a.txt"), 1000);
    file(&h.join("Pictures/p.jpg"), 2000);
    file(&h.join(".cache/app/x.bin"), 3000);
    big(&h.join("Videos/film.mkv"), LARGE_MIN + 7);
    big(&h.join("Videos/film2.mkv"), LARGE_MIN + 1);
    let l = Layout::for_home(&h, None);
    (d, l)
}
fn wait_scan() {
    for _ in 0..400 {
        storage_scan::ensure_started();
        if storage_scan::snapshot().is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the scan did not finish");
}

#[test]
fn bl3338_the_storage_pane_shows_clean_cache_the_five_categories_and_the_large_files_list() {
    let (_d, l) = tree();
    storage_scan::use_layout(Some(l));
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 1000);
    buf.clear(theme.bg);
    // the pane draws; its scan starts and finishes
    fresh();
    draw_storage(&mut buf, &theme, &mut font, 20, 20, 700);
    wait_scan();
    buf.clear(theme.bg);
    fresh();
    draw_storage(&mut buf, &theme, &mut font, 20, 20, 700);
    let t = texts();
    for want in ["Clean Cache", "Apps", "Documents", "Media", "Cache", "Other", "film.mkv", "film2.mkv", "Reveal", "Delete"] {
        assert!(t.iter().any(|x| x == want), "the Storage pane says {want:?}: {t:?}");
    }
    assert!(t.iter().any(|x| x.to_lowercase() == "large files"), "{t:?}");
    // Clean Cache: 28 px high, the accent fill, at the right end of the headline row
    let clean = hits::all().into_iter().find(|h| h.act == Act::StorageCleanCache).unwrap();
    assert_eq!(clean.visual().h, 28.0);
    assert_eq!(clean.x + clean.w, 20 + 700 - 12);
    assert_eq!(pixel(&buf, clean.x + 3, clean.y + 14), theme.token("accent").unwrap());
    // the list: a Reveal and a Delete per file, 24 px high
    let del: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::StorageDeleteLarge(_))).collect();
    let rev: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::StorageReveal(_))).collect();
    assert_eq!((del.len(), rev.len()), (2, 2));
    assert!(del.iter().chain(rev.iter()).all(|h| h.visual().h == 24.0), "24 px buttons (their pointer targets are the 28 px minimum)");
    assert!(del[0].x > rev[0].x, "Reveal then Delete, left to right");
    assert!(del[1].y - del[0].y == 36, "36 px rows");
    storage_scan::use_layout(None);
}

#[test]
fn bl3338_clean_cache_and_delete_each_ask_in_a_dialog_with_the_specs_text() {
    let (_d, l) = tree();
    storage_scan::use_layout(Some(l.clone()));
    wait_scan();
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 600);
    // Clean Cache
    hits::perform(&Act::StorageCleanCache).unwrap();
    let d = current_dialog().unwrap();
    assert_eq!(d.title, "Clean Cache");
    assert_eq!(d.body, "This will clear application caches in ~/.cache and XDG_CACHE_HOME.");
    assert!(d.amount.as_deref().unwrap().ends_with(" will be freed."));
    assert_eq!((d.cancel.as_str(), d.confirm.as_str(), d.danger), ("Cancel", "Clean", false));
    buf.clear(theme.bg);
    fresh();
    draw_dialog(&mut buf, &theme, &mut font, 20, 20, 700);
    let t = texts();
    assert!(t.contains(&"Clean Cache".to_string()) && t.contains(&"Clean".to_string()) && t.contains(&"Cancel".to_string()), "{t:?}");
    // nothing is removed until it is confirmed; Esc cancels
    assert!(storage_scan::dir_size(&l.cache) > 0);
    dialog_key(sankasi_toolkit::focus::KEY_ESC).unwrap().unwrap();
    assert!(storage_scan::dir_size(&l.cache) > 0 && !dialog_open());
    hits::perform(&Act::StorageCleanCache).unwrap();
    hits::perform(&Act::StorageConfirm).unwrap();
    assert_eq!(storage_scan::dir_size(&l.cache), 0, "confirmed: the cache is cleaned");
    wait_scan();
    // Delete File: a danger confirm button
    hits::perform(&Act::StorageDeleteLarge(0)).unwrap();
    let d = current_dialog().unwrap();
    assert_eq!(d.title, "Delete File");
    assert!(d.body.starts_with("Delete 'film.mkv' (") && d.body.ends_with(")? This cannot be undone."), "{}", d.body);
    assert!(d.amount.is_none() && d.danger);
    assert_eq!((d.cancel.as_str(), d.confirm.as_str()), ("Cancel", "Delete"));
    buf.clear(theme.bg);
    fresh();
    draw_dialog(&mut buf, &theme, &mut font, 20, 20, 700);
    let confirm = hits::all().into_iter().find(|h| h.act == Act::StorageConfirm).unwrap();
    let cv = confirm.visual();
    assert_eq!(pixel(&buf, cv.x as i32 + 4, cv.y as i32 + 16), theme.token("danger").unwrap_or([217, 79, 79]), "the delete button is danger");
    assert!(l.home.join("Videos/film.mkv").exists());
    hits::perform(&Act::StorageConfirm).unwrap();
    assert!(!l.home.join("Videos/film.mkv").exists());
    wait_scan();
    assert_eq!(storage_scan::snapshot().unwrap().large.len(), 1, "the list updates");
    storage_scan::use_layout(None);
}

#[test]
fn bl3338_a_file_age_reads_as_a_short_relative_time() {
    assert_eq!(age_label(30), "1 min ago");
    assert_eq!(age_label(7_200), "2 h ago");
    assert_eq!(age_label(2 * 86_400), "2 d ago");
    assert_eq!(age_label(100 * 86_400), "3 mo ago");
    assert_eq!(age_label(800 * 86_400), "2 y ago");
    assert_eq!(dialog_height(1, true), 180);
    assert_eq!(dialog_height(3, false), 24 + 24 + 8 + 54 + 16 + 32 + 24);
}

#[test]
fn bl3338_an_empty_large_list_says_so() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 300);
    buf.clear(theme.bg);
    fresh();
    draw_large_files(&mut buf, &theme, &mut font, 20, 20, 700, &[]);
    assert!(texts().contains(&"No large files found.".to_string()));
}

// ---- BL3339 ---------------------------------------------------------------------------------------------------------------------

#[test]
fn bl3339_the_update_badge_appears_only_with_a_newer_version_and_opens_the_updates_pane() {
    let _guard = crate::os_version::NEWER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 200);
    crate::os_version::set_newer_version(None);
    buf.clear(theme.bg);
    fresh();
    draw_identity_extras(&mut buf, &theme, &mut font, 300, 20);
    assert!(!texts().iter().any(|t| t == "Update available"), "no badge when up to date");
    assert!(hits::centre_of(&Act::OpenUpdatesPane).is_none());
    crate::os_version::set_newer_version(Some("0.2.0".into()));
    fresh();
    let end = draw_identity_extras(&mut buf, &theme, &mut font, 300, 20);
    assert!(texts().iter().any(|t| t == "Update available"));
    let badge = hits::all().into_iter().find(|h| h.act == Act::OpenUpdatesPane).unwrap();
    assert_eq!(badge.visual().h, 20.0, "a 20 px pill");
    assert!(badge.x >= 300 + 12 - 4, "12 px right of what precedes it");
    assert_eq!(end, badge.visual().x as i32 + badge.visual().w as i32);
    // clicking it asks the window to open Settings > Updates
    assert_eq!(hits::perform(&Act::OpenUpdatesPane).unwrap(), "updates pane");
    let want = crate::state::PANELS.iter().position(|p| matches!(p, Panel::Updates));
    assert_eq!(hits::take_nav(), want);
    assert_eq!(hits::take_nav(), None, "the request is taken once");
    crate::os_version::set_newer_version(None);
}

#[test]
fn bl3339_the_about_pane_has_the_clickable_version_beside_the_name_and_the_copy_toast_text() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1000, 500);
    buf.clear(theme.bg);
    hits::clear();
    ABOUT_LOG.with(|l| l.borrow_mut().clear());
    draw_about_at(&mut buf, &theme, &mut font, 272, 20, 700, &crate::about_updates::UpdateFlow::new(), std::time::Instant::now());
    let version = ABOUT_LOG.with(|l| l.borrow().iter().find_map(|i| if let AboutItem::VersionLink(v) = i { Some(v.clone()) } else { None }));
    let version = version.expect("the identity line carries the version");
    // BL5304: the identity line is the build summary, which starts with the release
    assert!(version.starts_with(&format!("Sankasi OS {} (", crate::system_info::version_rows()[0].1)), "{version}");
    // clicking it copies the build details (the Build row's action)
    assert!(hits::all().iter().any(|h| h.act == Act::CopyVersionLine && h.y < 90), "the version is a click target on the identity line");
}

// ---- follow-up: motion, the cleanup suggestions and the bar's click-through -------------------------------------------------------

fn set_mtime(p: &std::path::Path, days_ago: u64) {
    let t = std::time::SystemTime::now() - std::time::Duration::from_secs(days_ago * 86_400);
    std::fs::OpenOptions::new().write(true).open(p).unwrap().set_modified(t).unwrap();
}

fn rich_tree() -> (tempfile::TempDir, Layout) {
    let (d, mut l) = tree();
    // old and new downloads, a duplicate pair beside a same-size stranger, and apps the launcher last saw long ago
    file(&l.home.join("Downloads/old.iso"), 5000);
    set_mtime(&l.home.join("Downloads/old.iso"), 40);
    file(&l.home.join("Downloads/new.zip"), 700);
    let dup = storage_scan::DUPLICATE_MIN as usize;
    file(&l.home.join("Documents/copy-a.bin"), dup);
    file(&l.home.join("Pictures/copy-b.bin"), dup);
    std::fs::File::create(l.home.join("Documents/stranger.bin")).unwrap().write_all(&vec![9u8; dup]).unwrap();
    l.installed = Some(vec![("old-app.desktop".into(), 2048), ("busy-app.desktop".into(), 4096), ("never.desktop".into(), 999)]);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let uses = serde_json::json!({"old-app": now - 200 * 86_400, "busy-app.desktop": now - 86_400});
    std::fs::create_dir_all(l.home.join(".local/share/sankasi")).unwrap();
    std::fs::write(l.home.join(".local/share/sankasi/launcher-recent.json"), uses.to_string()).unwrap();
    (d, l)
}

#[test]
fn bl3338_the_five_suggestions_are_measured_from_real_files() {
    let (_d, l) = rich_tree();
    let old = storage_scan::old_downloads(&l.home.join("Downloads"), std::time::SystemTime::now(), storage_scan::OLD_DOWNLOAD_DAYS);
    assert_eq!((old.items, old.bytes), (1, 5000), "only the 40-day-old item");
    let (dups, dir) = storage_scan::duplicates(&[l.home.join("Documents"), l.home.join("Pictures")], storage_scan::DUPLICATE_MIN);
    assert_eq!(dups.items, 1, "one extra copy: the same size is not the same content");
    assert_eq!(dups.bytes, storage_scan::DUPLICATE_MIN);
    assert!(dir.is_some());
    let uses = std::collections::HashMap::from([("old-app".to_string(), 1_000u64), ("busy-app.desktop".to_string(), 10_000_000_000u64)]);
    let un = storage_scan::unused_apps(l.installed.as_ref().unwrap(), &uses, 10_000_000_100, 90);
    assert_eq!((un.items, un.bytes), (1, 2048 * 1024), "an app last launched long ago; one the launcher never saw is not counted");
    storage_scan::use_layout(Some(l));
    wait_scan();
    let s = storage_scan::snapshot().unwrap().suggestions;
    assert_eq!(s.temp, 3000);
    assert_eq!(s.large.items, 2);
    assert_eq!((s.unused.items, s.old_downloads.items, s.duplicates.items), (1, 1, 1));
    storage_scan::use_layout(None);
}

#[test]
fn bl3338_the_suggestion_rows_show_what_there_is_to_save_and_each_does_its_thing() {
    let (_d, l) = rich_tree();
    storage_scan::use_layout(Some(l.clone()));
    wait_scan();
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 1400);
    buf.clear(theme.bg);
    fresh();
    draw_storage_additions(&mut buf, &theme, &mut font, 20, 20, 60, 700);
    let t = texts();
    for want in ["Temporary files", "Large files", "Unused applications", "Duplicate files", "Old downloads"] {
        assert!(t.iter().any(|x| x == want), "a suggestion row says {want:?}: {t:?}");
    }
    assert!(t.iter().any(|x| x.to_lowercase() == "cleanup suggestions"));
    let rows: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::StorageSuggestion(_))).collect();
    assert_eq!(rows.len(), 5, "at most five");
    assert!(rows.iter().all(|h| h.visual().h == 36.0 && h.visual().w == 700.0));
    // 1: Temporary files asks to clean the cache
    hits::perform(&Act::StorageSuggestion(0)).unwrap();
    assert!(matches!(storage_scan::confirm_state(), storage_scan::Confirm::Clean(_)));
    hits::perform(&Act::StorageCancel).unwrap();
    // 2: Large files highlights the list for a few seconds
    assert!(!storage_scan::highlighting());
    hits::perform(&Act::StorageSuggestion(1)).unwrap();
    assert!(storage_scan::highlighting());
    // 3: Unused applications opens Settings > Apps
    hits::perform(&Act::StorageSuggestion(2)).unwrap();
    assert_eq!(hits::take_nav(), crate::state::PANELS.iter().position(|p| matches!(p, Panel::Apps)));
    // 4 and 5 open a folder in Files
    assert!(hits::perform(&Act::StorageSuggestion(3)).unwrap().starts_with("open "));
    assert!(hits::perform(&Act::StorageSuggestion(4)).unwrap().ends_with("Downloads"));
    // nothing to save: no row
    let none = storage_scan::Suggestions { temp: 0, ..Default::default() };
    assert!(suggestion_rows(&none).is_empty());
    storage_scan::use_layout(None);
}

#[test]
fn bl3338_a_click_on_a_bar_segment_lists_that_categorys_biggest_files_and_a_second_click_goes_back() {
    let (_d, l) = rich_tree();
    storage_scan::use_layout(Some(l.clone()));
    wait_scan();
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 1500);
    buf.clear(theme.bg);
    fresh();
    draw_storage_additions(&mut buf, &theme, &mut font, 20, 20, 60, 700);
    let segs: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::StorageCategory(_))).collect();
    assert!(segs.len() >= 4, "a segment per category that holds something: {}", segs.len());
    assert!(segs.iter().all(|h| h.visual().h == 24.0), "the bar is 24 px high");
    // Media = category 2: its biggest files, largest first, any size
    hits::perform(&Act::StorageCategory(2)).unwrap();
    assert_eq!(storage_scan::selected_category(), Some(storage_scan::Category::Media));
    let shown = storage_scan::displayed();
    assert!(shown.iter().all(|f| f.path.starts_with(l.home.join("Videos")) || f.path.starts_with(l.home.join("Pictures"))));
    assert!(shown.windows(2).all(|w| w[0].size >= w[1].size));
    buf.clear(theme.bg);
    fresh();
    draw_storage_additions(&mut buf, &theme, &mut font, 20, 20, 60, 700);
    assert!(texts().iter().any(|x| x.to_lowercase() == "media files"), "the list is titled for the category: {:?}", texts());
    // its Delete asks about the file in the CATEGORY list
    hits::perform(&Act::StorageDeleteLarge(0)).unwrap();
    assert!(current_dialog().unwrap().body.contains(&shown[0].path.file_name().unwrap().to_string_lossy().to_string()));
    hits::perform(&Act::StorageCancel).unwrap();
    hits::perform(&Act::StorageCategory(2)).unwrap();
    assert_eq!(storage_scan::selected_category(), None, "a second click on the same segment goes back to the large files");
    storage_scan::use_layout(None);
}

fn dialog_pixel(_buf: &Renderer, d: &Dialog) -> (i32, i32) {
    // a point inside the popover surface, left of the title text and clear of the buttons
    let (x, y) = (20 + (700 - 400) / 2 + 8, 20 + 40 + 80);
    let _ = d;
    (x, y)
}

#[test]
fn bl3338_the_dialog_comes_in_over_360_ms_and_leaves_over_80_ms() {
    let _home = setup_channel("stable");
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let popover = theme.token("popover").unwrap_or([35, 38, 45]);
    let mut buf = Renderer::new(760, 500);
    let started = std::time::Instant::now();
    hits::perform(&Act::ChannelPick(UpdateChannel::Development)).unwrap();
    let d = current_dialog().unwrap();
    let (px, py) = dialog_pixel(&buf, &d);
    // the first frame: the dialog is barely there (the frame's own background shows through)
    buf.clear(theme.bg);
    draw_dialog(&mut buf, &theme, &mut font, 20, 20, 700);
    // BL3717: this test measures a 360 ms wall-clock entry, so it is load-dependent: when the host was so busy that the first frame came
    // after a third of the entry, there is no "start" to look at and the test says so and ends (run alone it always has one)
    if started.elapsed() > std::time::Duration::from_millis(120) {
        eprintln!("bl3338: load-dependent: the first frame came {:?} after the dialog opened; skipped", started.elapsed());
        teardown_channel();
        return;
    }
    assert!(animating(std::time::Instant::now()), "the entry is moving");
    assert_ne!(pixel(&buf, px, py), popover, "at the start the surface is not yet fully opaque");
    // 400 ms later it has settled
    // (BL3717: wall-clock motion, load-dependent: the sleeps follow the suite's load factor so a busy host settles; the first-frame assertions
    // above still need the frame inside the 360 ms entry, so run it alone if the host is saturated)
    std::thread::sleep(sankasi_test_timing::scaled(std::time::Duration::from_millis(400)));
    buf.clear(theme.bg);
    draw_dialog(&mut buf, &theme, &mut font, 20, 20, 700);
    assert_eq!(pixel(&buf, px, py), popover, "settled: the opaque popover surface");
    assert!(!animating(std::time::Instant::now()));
    // the answer closes it: an 80 ms fade-out from where it was, then nothing
    hits::perform(&Act::ChannelCancel).unwrap();
    buf.clear(theme.bg);
    draw_dialog(&mut buf, &theme, &mut font, 20, 20, 700);
    assert!(animating(std::time::Instant::now()), "the exit is moving");
    let mid = pixel(&buf, px, py);
    assert_ne!(mid, theme.bg, "the first frame of the fade still shows the dialog");
    std::thread::sleep(sankasi_test_timing::scaled(std::time::Duration::from_millis(100)));
    buf.clear(theme.bg);
    draw_dialog(&mut buf, &theme, &mut font, 20, 20, 700);
    assert_eq!(pixel(&buf, px, py), theme.bg, "gone");
    assert!(!animating(std::time::Instant::now()));
    teardown_channel();
}

#[test]
fn bl3338_under_reduce_motion_the_dialog_is_there_at_once_and_goes_at_once() {
    let _home = setup_channel("stable");
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let mut font = FontCache::new(13.0);
    let popover = theme.token("popover").unwrap_or([35, 38, 45]);
    let mut buf = Renderer::new(760, 500);
    hits::perform(&Act::ChannelPick(UpdateChannel::Development)).unwrap();
    let (px, py) = dialog_pixel(&buf, &current_dialog().unwrap());
    buf.clear(theme.bg);
    draw_dialog(&mut buf, &theme, &mut font, 20, 20, 700);
    assert_eq!(pixel(&buf, px, py), popover);
    hits::perform(&Act::ChannelCancel).unwrap();
    buf.clear(theme.bg);
    draw_dialog(&mut buf, &theme, &mut font, 20, 20, 700);
    assert_eq!(pixel(&buf, px, py), theme.bg);
    teardown_channel();
}

#[test]
fn bl3339_the_badge_comes_in_over_140_ms() {
    let _guard = crate::os_version::NEWER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 200);
    crate::os_version::set_newer_version(Some("0.2.0".into()));
    buf.clear(theme.bg);
    fresh();
    draw_identity_extras(&mut buf, &theme, &mut font, 300, 20);
    let badge = hits::all().into_iter().find(|h| h.act == Act::OpenUpdatesPane).unwrap();
    let v = badge.visual();
    let (px, py) = (v.x as i32 + 3, v.y as i32 + 10);
    let first = pixel(&buf, px, py);
    assert!(animating(std::time::Instant::now()));
    std::thread::sleep(std::time::Duration::from_millis(160));
    buf.clear(theme.bg);
    fresh();
    draw_identity_extras(&mut buf, &theme, &mut font, 300, 20);
    let settled = pixel(&buf, px, py);
    assert_ne!(first, settled, "the pill is fainter while it comes in");
    assert!(!animating(std::time::Instant::now()));
    crate::os_version::set_newer_version(None);
}

#[test]
fn bl3339_the_toast_has_a_140_ms_entry_two_seconds_and_an_80_ms_exit() {
    let t0 = std::time::Instant::now();
    mark_copied(t0);
    let at = |ms: u64| toast_phase(t0 + std::time::Duration::from_millis(ms));
    let (a, dy) = at(0).unwrap();
    assert!(a < 0.2 && dy > 5, "starts faint and low: {a} {dy}");
    let (a, dy) = at(70).unwrap();
    assert!(a > 0.5 && a < 1.0 && dy > 0 && dy < 8, "mid-entry");
    assert_eq!(at(140), Some((1.0, 0)), "settled");
    assert_eq!(at(1500), Some((1.0, 0)), "held");
    let (a, _) = at(2040).unwrap();
    assert!(a > 0.2 && a < 0.8, "leaving over 80 ms: {a}");
    assert_eq!(at(2090), None, "gone");
    // Reduce motion: shown whole while the copy is recent, no entry, no exit
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(600, 300);
    buf.clear(theme.bg);
    let before = buf.pixels().to_vec();
    mark_copied(std::time::Instant::now());
    super::spec3_ui::draw_copy_toast(&mut buf, &theme, &mut font, std::time::Instant::now());
    assert_ne!(buf.pixels(), &before[..], "the toast is drawn at once");
}
