//! BL2214 to BL2220: the Store's remove preview and purge choice, cancellable Update All, licence, age rating, support links and
//! sizes. Backend: the Store's own `FakePackageKit` (store_core::packagekit), the same fake the install and update tests use; no
//! PackageKit daemon or D-Bus is involved. Statvfs is injected through `apt_info::set_test_free_space`, the browser through
//! `links::set_test_opener`.
use crate::confirm::{self, View};
use crate::state::{ClickAction, StoreState, UpdateEntry, UpdateHit, WorkerEvent, TxOp, Tab};
use crate::store_core::packagekit::{FakeOp, FakePackageKit, PackageKitBackend, PkError, RemoveOptions};
use crate::store_core::{AppInfo, Catalog};

fn app(name: &str, pkg: &str) -> AppInfo {
    AppInfo { id: format!("{pkg}.desktop"), name: name.into(), package_name: pkg.into(), summary: format!("{name} app"), origin: "debian-stable-main".into(), ..Default::default() }
}

fn with_catalog(apps: Vec<AppInfo>) -> StoreState {
    let mut s = StoreState::new_for_test();
    s.catalog = Catalog::new(apps);
    s
}

// ---------------------------------------------------------------- BL2214

fn gitg_fake() -> FakePackageKit {
    let pk = FakePackageKit::new();
    pk.set_installed("gitg", "44-2");
    pk.set_removal("gitg", 2_000_000, &[("libgitg-2.0-0", 800_000), ("gitg-common", 200_000)], &["libgtk-3-0"]);
    pk
}

#[tokio::test]
async fn bl2214_remove_previews_the_exclusive_dependencies_keeps_the_shared_one_and_a_failed_removal_changes_nothing() {
    let pk = gitg_fake();
    let mut s = StoreState::new_for_test();
    // the confirm card opens and the loop is asked for PackageKit's simulation
    s.open_confirm("gitg".into());
    assert_eq!(s.take_preview_request().as_deref(), Some("gitg"));
    assert_eq!(s.take_preview_request(), None, "asked once");
    let lines = confirm::lines("gitg", &View::default());
    assert!(lines.iter().any(|l| l.starts_with("Checking what else would be removed")), "{lines:?}");
    let preview = pk.simulate_remove("gitg").await.map_err(|e| e.user_message());
    s.apply_worker_event(WorkerEvent::RemovePreview { pkg: "gitg".into(), result: preview });
    let p = s.remove_preview.clone().expect("the preview arrived");
    let lines = confirm::lines("gitg", &View { preview: Some(&p), preview_error: None, purge: false });
    assert_eq!(lines[0], "Remove gitg?");
    assert_eq!(lines[1], "Also removes 2 packages nothing else needs (3.0 MB freed in all):");
    assert!(lines[2].contains("libgitg-2.0-0 (800 kB)") && lines[2].contains("gitg-common (200 kB)"), "{lines:?}");
    assert_eq!(lines[3], "Kept because other apps use them: libgtk-3-0");
    assert!(!lines[2].contains("libgtk-3-0"), "the shared library is not in the removed list");
    assert_eq!(p.freed_bytes(), 3_000_000);
    // the card draws with it
    let theme = sankasi_ui::theme::Theme::dark();
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    let mut buf = sankasi_toolkit::render::Renderer::new(1200, 800);
    confirm::draw(&mut buf, &theme, &mut font, "gitg", &View { preview: Some(&p), preview_error: None, purge: false });
    // Remove takes the previewed dependencies with it (autoremove) and keeps the settings
    let ClickAction::RemoveWith { pkg, options } = s.confirm_remove_accept() else { panic!("a removal with options") };
    assert_eq!((pkg.as_str(), options), ("gitg", RemoveOptions { autoremove: true, purge: false }));
    pk.remove_with(&pkg, options, |_| {}).await.unwrap();
    let left = pk.installed_packages();
    assert!(!left.contains_key("gitg") && !left.contains_key("libgitg-2.0-0") && !left.contains_key("gitg-common"));
    assert!(left.contains_key("libgtk-3-0"), "the shared one stays installed");

    // a forced failure: the error shows and nothing changed
    let pk = gitg_fake();
    let before = pk.installed_packages();
    pk.fail_next(PkError::TransactionFailed("dpkg was interrupted".into()));
    let mut s = StoreState::new_for_test();
    s.open_confirm("gitg".into());
    let _ = s.confirm_remove_accept();
    let err = pk.remove_with("gitg", RemoveOptions { autoremove: true, purge: false }, |_| {}).await.unwrap_err();
    s.apply_worker_event(WorkerEvent::Done { op: TxOp::Remove, pkg: "gitg".into(), result: Err(err.user_message()) });
    assert!(s.remove_error.as_deref().is_some_and(|e| e.contains("dpkg was interrupted")), "{:?}", s.remove_error);
    assert_eq!(pk.installed_packages(), before, "no package state changed");
    assert!(pk.operations().is_empty());
    // and a preview that failed says so, and removing stays possible
    let mut s = StoreState::new_for_test();
    s.open_confirm("gitg".into());
    s.apply_worker_event(WorkerEvent::RemovePreview { pkg: "gitg".into(), result: Err("no network".into()) });
    let lines = confirm::lines("gitg", &View { preview: None, preview_error: s.remove_preview_error.as_deref(), purge: false });
    assert!(lines[1].starts_with("Could not check what else would be removed (no network)"), "{lines:?}");
    assert!(matches!(s.confirm_remove_accept(), ClickAction::Remove(p) if p == "gitg"));
}

// ---------------------------------------------------------------- BL2215

#[tokio::test]
async fn bl2215_remove_is_the_default_purge_is_a_confirmed_explained_choice_and_the_backend_gets_the_right_flags() {
    let theme = sankasi_ui::theme::Theme::dark();
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    // default: Remove, settings kept
    let pk = gitg_fake();
    let mut s = StoreState::new_for_test();
    s.open_confirm("gitg".into());
    assert!(!s.remove_purge, "never the default");
    assert!(confirm::lines("gitg", &View::default())[0] == "Remove gitg?");
    assert!(confirm::PURGE_EXPLANATION.iter().all(|l| !l.is_empty()) && confirm::PURGE_LABEL == "Remove configuration and data");
    assert!(confirm::PURGE_EXPLANATION[0].contains("keeps your settings") && confirm::PURGE_EXPLANATION[1].contains("cannot be undone"));
    let ClickAction::Remove(p) = s.confirm_remove_accept() else { panic!("a plain Remove") };
    pk.remove(&p, |_| {}).await.unwrap();
    assert_eq!(pk.operations(), vec![FakeOp::Remove("gitg".into())], "plain remove: the default call");

    // choosing the purge choice is not enough: only the button removes anything
    let pk = gitg_fake();
    let mut s = StoreState::new_for_test();
    s.open_confirm("gitg".into());
    let g = confirm::geometry(1200, 800);
    let mid = |r: confirm::Rect| (r.0 + r.2 / 2, r.1 + r.3 / 2);
    let (x, y) = mid(g.purge);
    assert_eq!(confirm::hit_test(1200, 800, x, y), confirm::Hit::Purge);
    s.toggle_remove_purge();
    assert!(s.remove_purge && s.confirm_remove.is_some() && s.removing.is_none(), "selected, nothing removed yet");
    assert!(pk.operations().is_empty());
    let view = View { preview: None, preview_error: None, purge: s.remove_purge };
    assert_eq!(confirm::lines("gitg", &view)[0], "Remove gitg and its data?");
    let mut buf = sankasi_toolkit::render::Renderer::new(1200, 800);
    confirm::draw(&mut buf, &theme, &mut font, "gitg", &view);
    // toggling again drops it
    s.toggle_remove_purge();
    assert!(!s.remove_purge);
    s.toggle_remove_purge();
    let ClickAction::RemoveWith { pkg, options } = s.confirm_remove_accept() else { panic!("a purge") };
    assert_eq!(options, RemoveOptions { autoremove: false, purge: true });
    pk.remove_with(&pkg, options, |_| {}).await.unwrap();
    assert_eq!(pk.operations(), vec![FakeOp::RemoveWith { package: "gitg".into(), autoremove: false, purge: true }]);
    assert!(!s.remove_purge, "the choice does not carry over to the next removal");
    s.open_confirm("gitg".into());
    assert!(!s.remove_purge);
}

// ---------------------------------------------------------------- BL2216

fn five_updates(pk: &FakePackageKit) -> (StoreState, Vec<String>) {
    let names: Vec<String> = (1..=5).map(|i| format!("pkg{i}")).collect();
    let mut s = StoreState::new_for_test();
    for n in &names {
        pk.set_installed(n, "1.0");
        pk.add_update(n, "1.1");
        s.updates.push(UpdateEntry { name: n.clone(), package_name: n.clone(), current_version: "1.0".into(), new_version: "1.1".into(), ..Default::default() });
    }
    (s, names)
}

#[tokio::test]
async fn bl2216_cancelling_update_all_during_the_third_package_leaves_the_rest_pending_and_names_the_counts() {
    for can_abort in [true, false] {
        let pk = FakePackageKit::new();
        pk.set_can_abort(can_abort);
        let (mut s, names) = five_updates(&pk);
        // the Update All click starts it; while it runs the header offers Cancel
        s.active_tab = Tab::Updates;
        let theme = sankasi_ui::theme::Theme::dark();
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let mut b = sankasi_toolkit::render::Renderer::new(1200, 800);
        crate::ui_updates::draw(&mut b, &theme, &mut font, 0, 0, 1200, 772, &s);
        let ua = s.update_hits.borrow().iter().find(|(_, h)| *h == UpdateHit::UpdateAll).map(|(r, _)| *r).unwrap();
        assert_eq!(s.handle_click(ua.0 + 5, ua.1 + 5, 1200), ClickAction::UpdateAll);
        crate::ui_updates::draw(&mut b, &theme, &mut font, 0, 0, 1200, 772, &s);
        let cancel = s.update_hits.borrow().iter().find(|(_, h)| *h == UpdateHit::CancelUpdateAll).map(|(r, _)| *r).expect("Cancel is offered while it runs");
        assert!(!s.update_hits.borrow().iter().any(|(_, h)| *h == UpdateHit::CheckNow), "Check now makes way for Cancel");
        // the worker runs the update; the person presses Cancel as the third package starts
        let flag = s.update_cancel.clone();
        let f2 = flag.clone();
        let out = pk
            .update_packages(&names, &flag, move |p| {
                // the person presses Cancel as the third package starts (the click handler sets this same flag)
                if p.status == "Updating pkg3" {
                    f2.store(true, std::sync::atomic::Ordering::SeqCst);
                }
            })
            .await
            .unwrap();
        assert_eq!(out.updated, if can_abort { vec!["pkg1", "pkg2"] } else { vec!["pkg1", "pkg2", "pkg3"] });
        assert_eq!(out.aborted.as_deref(), can_abort.then_some("pkg3"), "the third finished or was aborted, per the backend");
        assert_eq!(out.pending, vec!["pkg4", "pkg5"], "two pending");
        assert!(out.cancelled);
        assert_eq!(out.summary(), if can_abort { "Update cancelled: 2 updated, 1 stopped part-way, 2 still pending" } else { "Update cancelled: 3 updated, 2 still pending" });
        // the Cancel click itself reaches the state's flag
        let mut s2 = StoreState::new_for_test();
        s2.update_all_progress = Some(10);
        s2.updates = s.updates.clone();
        s2.active_tab = Tab::Updates;
        crate::ui_updates::draw(&mut b, &theme, &mut font, 0, 0, 1200, 772, &s2);
        let c2 = s2.update_hits.borrow().iter().find(|(_, h)| *h == UpdateHit::CancelUpdateAll).map(|(r, _)| *r).unwrap();
        assert_eq!(c2, cancel);
        assert_eq!(s2.handle_click(c2.0 + 5, c2.1 + 5, 1200), ClickAction::CancelUpdateAll);
        assert!(s2.update_cancel.load(std::sync::atomic::Ordering::SeqCst), "Cancel sets the flag the worker checks");
        // the backend state: updated packages are at the new version, the rest are still pending updates
        let installed = pk.installed_packages();
        for n in &out.updated {
            assert_eq!(installed[n], "1.1");
        }
        assert_eq!(pk.check_updates().await.unwrap().len(), 5 - out.updated.len());
        // the window: the updated ones leave the list, the others stay listed as pending, and the summary line says so
        s.apply_worker_event(WorkerEvent::UpdateOutcome(out.clone()));
        s.apply_worker_event(WorkerEvent::Done { op: TxOp::UpdateAll, pkg: String::new(), result: Ok(()) });
        let listed: Vec<&str> = s.updates.iter().map(|u| u.package_name.as_str()).collect();
        assert_eq!(listed, if can_abort { vec!["pkg3", "pkg4", "pkg5"] } else { vec!["pkg4", "pkg5"] }, "the rest stay listed");
        assert!(s.update_all_progress.is_none());
        assert_eq!(s.update_summary.as_deref(), Some(out.summary().as_str()));
    }
}

#[tokio::test]
async fn bl2216_an_uncancelled_update_all_updates_everything_and_a_cancel_before_the_start_updates_nothing() {
    let pk = FakePackageKit::new();
    let (_, names) = five_updates(&pk);
    let flag = std::sync::atomic::AtomicBool::new(false);
    let out = pk.update_packages(&names, &flag, |_| {}).await.unwrap();
    assert_eq!((out.updated.len(), out.pending.len(), out.cancelled), (5, 0, false));
    assert_eq!(out.summary(), "5 updated");
    let pk = FakePackageKit::new();
    let (_, names) = five_updates(&pk);
    let out = pk.update_packages(&names, &std::sync::atomic::AtomicBool::new(true), |_| {}).await.unwrap();
    assert_eq!((out.updated.len(), out.pending.len(), out.cancelled), (0, 5, true));
}

// ---------------------------------------------------------------- BL2217

fn licensed(name: &str, pkg: &str, licence: &str) -> AppInfo {
    AppInfo { licence: licence.into(), ..app(name, pkg) }
}

fn rows_of(s: &StoreState, a: &AppInfo) -> Vec<(&'static str, String)> {
    crate::ui_app_page::info_rows(s, a).into_iter().map(|(k, v, _)| (k, v)).collect()
}

fn row<'a>(rows: &'a [(&'static str, String)], key: &str) -> Option<&'a str> {
    rows.iter().find(|(k, _)| *k == key).map(|(_, v)| v.as_str())
}

#[test]
fn bl2217_the_page_labels_the_licence_the_free_filter_hides_unknown_and_proprietary_and_unfiltered_shows_all() {
    let mut s = with_catalog(vec![licensed("Freedom", "freedom", "GPL-3.0-or-later"), licensed("Closed", "closed", "LicenseRef-proprietary"), licensed("Unsure", "unsure", "")]);
    let by_pkg = |s: &StoreState, p: &str| s.catalog.find_by_package(p).unwrap().clone();
    assert_eq!(row(&rows_of(&s, &by_pkg(&s, "freedom")), "Licence"), Some("GPL-3.0-or-later \u{00B7} Free software"));
    assert_eq!(row(&rows_of(&s, &by_pkg(&s, "closed")), "Licence"), Some("LicenseRef-proprietary \u{00B7} Proprietary"));
    assert_eq!(row(&rows_of(&s, &by_pkg(&s, "unsure")), "Licence"), Some("Licence unknown"), "unspecified is unknown, never assumed free");
    // browse: everything without the filter, only the free one with it
    let names = |s: &StoreState| s.browse_apps().iter().map(|a| a.package_name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&s), vec!["closed", "freedom", "unsure"]);
    s.free_only = true;
    assert_eq!(names(&s), vec!["freedom"]);
    // search: the same
    s.search_query = "app".into();
    let found = |s: &StoreState| s.search_rows().into_iter().map(|r| r.package_name).filter(|p| ["freedom", "closed", "unsure"].contains(&p.as_str())).collect::<Vec<_>>();
    assert_eq!(found(&s), vec!["freedom"], "the unspecified one is excluded by the filter");
    s.free_only = false;
    let mut all = found(&s);
    all.sort();
    assert_eq!(all, vec!["closed", "freedom", "unsure"], "and visible without it");
}

#[test]
fn bl2217_the_free_only_chip_toggles_through_the_search_chips() {
    let theme = sankasi_ui::theme::Theme::dark();
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    let mut s = with_catalog(vec![licensed("Freedom", "freedom", "MIT"), licensed("Closed", "closed", "LicenseRef-proprietary")]);
    s.active_tab = Tab::Browse;
    s.search_query = "app".into();
    let mut b = sankasi_toolkit::render::Renderer::new(1200, 800);
    crate::ui_browse::draw(std::time::Instant::now(), &mut b, &theme, &mut font, 0, 0, 1200, 772, &s);
    let r = s.search_hits.borrow().iter().find(|(_, h)| *h == crate::state::SearchHit::FreeOnly).map(|(r, _)| *r).expect("a Free software only chip");
    assert_eq!(s.search_rows().len(), 2);
    s.handle_click(r.0 + r.2 / 2, r.1 + r.3 / 2, 1200);
    assert!(s.free_only);
    assert_eq!(s.search_rows().iter().map(|r| r.package_name.as_str()).collect::<Vec<_>>(), vec!["freedom"]);
}

// ---------------------------------------------------------------- BL2218

fn rated(name: &str, pkg: &str, level: Option<&str>) -> AppInfo {
    let mut a = app(name, pkg);
    if let Some(l) = level {
        a.content_rating.attributes.push(crate::store_core::rating::ContentAttribute { id: "violence-bloodshed".into(), level: l.into() });
    }
    a
}

#[test]
fn bl2218_the_page_says_the_age_rating_in_text_the_family_limit_hides_older_entries_and_unrated_says_not_rated() {
    let mut s = with_catalog(vec![rated("Kids", "kids", Some("none")), rated("Teens", "teens", Some("moderate")), rated("Adults", "adults", Some("intense")), rated("Mystery", "mystery", None)]);
    let page = |s: &StoreState, p: &str| row(&rows_of(s, &s.catalog.find_by_package(p).unwrap().clone()), "Age rating").map(str::to_string);
    assert_eq!(page(&s, "kids").as_deref(), Some("Ages 3 and up: nothing of concern declared"));
    assert_eq!(page(&s, "teens").as_deref(), Some("Ages 12 and up: moderate violence bloodshed"));
    assert_eq!(page(&s, "adults").as_deref(), Some("Ages 18 and up: intense violence bloodshed"));
    assert_eq!(page(&s, "mystery").as_deref(), Some("Not rated"));
    let names = |s: &StoreState| s.browse_apps().iter().map(|a| a.package_name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&s).len(), 4);
    s.age_limit = Some(12);
    assert_eq!(names(&s), vec!["kids", "mystery", "teens"], "browse: the 18 entry is hidden, the unrated one shown");
    s.search_query = "app".into();
    let found = |s: &StoreState| { let mut v: Vec<String> = s.search_rows().into_iter().map(|r| r.package_name).filter(|p| ["kids", "teens", "adults", "mystery"].contains(&p.as_str())).collect(); v.sort(); v };
    assert_eq!(found(&s), vec!["kids", "mystery", "teens"], "search: the same");
    s.age_limit = Some(3);
    assert_eq!(found(&s), vec!["kids", "mystery"]);
    s.age_limit = None;
    assert_eq!(found(&s).len(), 4);
    assert_eq!([None, Some(3), Some(7), Some(12), Some(18)].map(StoreState::next_age_limit), [Some(3), Some(7), Some(12), Some(18), None], "the chip steps through the limits and back to none");
}

#[test]
fn bl2218_oars_attributes_in_appstream_xml_and_dep11_become_the_rating() {
    let xml = r#"<components><component type="desktop"><id>x.desktop</id><name>X</name><pkgname>x</pkgname>
        <content_rating type="oars-1.1"><content_attribute id="violence-cartoon">mild</content_attribute><content_attribute id="language-profanity">moderate</content_attribute><content_attribute id="drugs-alcohol">none</content_attribute></content_rating>
        </component></components>"#;
    let apps = crate::store_core::appstream::parse_appstream_xml(xml).unwrap();
    assert_eq!(apps[0].content_rating.age(), Some(12));
    assert_eq!(apps[0].content_rating.text(), "Ages 12 and up: moderate language profanity, mild violence cartoon");
}

// ---------------------------------------------------------------- BL2219

#[test]
fn bl2219_the_page_offers_homepage_report_and_help_with_hosts_and_opens_the_exact_url_only_on_activation() {
    let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let o = opened.clone();
    crate::links::set_test_opener(Some(std::rc::Rc::new(move |u: &str| o.borrow_mut().push(u.to_string()))));
    let mut full = app("Linked", "linked");
    full.urls = vec![
        crate::store_core::appstream::UrlEntry { url_type: "homepage".into(), text: "https://example.org/linked".into() },
        crate::store_core::appstream::UrlEntry { url_type: "bugtracker".into(), text: "https://bugs.example.net/linked/issues?new=1".into() },
    ];
    let mut bare = app("Bare", "bare");
    bare.urls = vec![crate::store_core::appstream::UrlEntry { url_type: "homepage".into(), text: "https://example.org/bare".into() }];
    let mut s = with_catalog(vec![full.clone(), bare.clone()]);
    let rows = rows_of(&s, &full);
    assert_eq!(row(&rows, "Homepage"), Some("example.org"), "the host is what the page shows");
    assert_eq!(row(&rows, "Report an issue"), Some("bugs.example.net"));
    assert_eq!(row(&rows, "Help"), None, "a missing link is not shown");
    assert!(opened.borrow().is_empty(), "showing a link opens nothing");
    // draw the page, click the Report row: the exact URL goes to the opener only then
    let theme = sankasi_ui::theme::Theme::dark();
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    let mut b = sankasi_toolkit::render::Renderer::new(1200, 900);
    s.open_app_page("linked");
    crate::ui_app_page::draw(&mut b, &theme, &mut font, 0, 0, 1200, 872, &s);
    let hits = s.link_hits.borrow().clone();
    assert_eq!(hits.len(), 2);
    let (r, url) = hits.iter().find(|(_, u)| u.contains("bugs.example.net")).cloned().unwrap();
    assert_eq!(url, "https://bugs.example.net/linked/issues?new=1");
    let ClickAction::OpenUrl(u) = s.handle_click(r.0 + 40, r.1 + r.3 / 2, 1200) else { panic!("an activation opens the link") };
    assert_eq!(u, url);
    crate::links::open(&u).unwrap();
    assert_eq!(*opened.borrow(), vec![url.clone()]);
    // an app without a bugtracker has no Report link
    let rows = rows_of(&s, &bare);
    assert_eq!(row(&rows, "Homepage"), Some("example.org"));
    assert_eq!(row(&rows, "Report an issue"), None);
    // anything but a web address is refused
    assert!(crate::links::open("file:///etc/passwd").is_err());
    assert_eq!(opened.borrow().len(), 1);
    crate::links::set_test_opener(None);
}

// ---------------------------------------------------------------- BL2220

#[tokio::test]
async fn bl2220_the_page_shows_download_and_installed_size_from_packagekit_and_warns_with_the_shortfall_when_space_is_low() {
    let pk = FakePackageKit::new();
    pk.set_sizes("bigapp", 120_000_000, 480_000_000);
    let mut s = with_catalog(vec![app("Big", "bigapp")]);
    let sizes = pk.package_sizes("bigapp").await.unwrap();
    // plenty of room: sizes shown, no warning
    s.open_app_page("bigapp");
    s.set_package_sizes(sizes, Some(5_000_000_000));
    let info = s.app_page_info.clone().unwrap();
    assert_eq!((info.download_bytes, info.installed_bytes), (120_000_000, 480_000_000));
    let theme = sankasi_ui::theme::Theme::dark();
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    let mut b = sankasi_toolkit::render::Renderer::new(1200, 900);
    crate::ui_app_page::draw(&mut b, &theme, &mut font, 0, 0, 1200, 872, &s);
    assert_eq!(s.space_warning(), None);
    assert!(!rows_of(&s, &s.selected_app.clone().unwrap()).iter().any(|(k, _)| *k == "Free space"));
    assert_eq!(crate::apt_info::format_size(info.download_bytes), "120.0 MB");
    assert_eq!(crate::apt_info::format_size(info.installed_bytes), "480.0 MB");
    // low space: free 500 MB, needs 480 MB + 100 MB margin: 80 MB short
    s.set_package_sizes(sizes, Some(500_000_000));
    let w = s.space_warning().expect("a warning");
    assert!(w.starts_with("Not enough free space: 80.0 MB more is needed"), "{w}");
    assert!(rows_of(&s, &s.selected_app.clone().unwrap()).iter().any(|(k, v)| *k == "Free space" && v.contains("80.0 MB more")));
    crate::ui_app_page::draw(&mut b, &theme, &mut font, 0, 0, 1200, 872, &s);
    // exactly enough with the margin is fine
    s.set_package_sizes(sizes, Some(580_000_000));
    assert_eq!(s.space_warning(), None);
    // opening the page reads the free space through the injected statvfs
    crate::apt_info::set_test_free_space(Some(123_000_000));
    s.open_app_page("bigapp");
    assert_eq!(s.free_space, Some(123_000_000));
    crate::apt_info::set_test_free_space(None);
    // a package PackageKit does not know is an error, not a zero size
    assert!(matches!(pk.package_sizes("nonesuch").await, Err(PkError::NotFound(_))));
}

#[test]
fn bl2214_the_real_backend_reads_apts_simulation_and_dependency_output() {
    let sim = "Reading package lists...\nThe following packages will be REMOVED:\n  gitg libgitg-2.0-0\nRemv gitg [44-2]\nRemv libgitg-2.0-0:amd64 [44-2]\nRemv gitg-common [44-2]\n";
    assert_eq!(crate::dbus::packagekit::parse_apt_removals(sim), vec!["gitg", "libgitg-2.0-0", "gitg-common"]);
    let dep = "gitg\n  Depends: libgtk-3-0\n  Depends: libgitg-2.0-0\n  Depends: <debconf-2.0>\n";
    assert_eq!(crate::dbus::packagekit::parse_apt_depends(dep), vec!["libgtk-3-0", "libgitg-2.0-0", "debconf-2.0"]);
}
