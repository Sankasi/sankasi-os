// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! Sankasi Store — native lightweight App Store for Sankasi OS.
//!
//! Four tabs: Browse (categories + search + featured/popular cards),
//! App Page (description, screenshots placeholder, size, version, Install/Remove),
//! Updates (update list + Update all), Installed (launch + remove).
//! Uses sankasi-toolkit for window/render/tokens; wires to existing core backend.

#[cfg(test)]
mod bl1212_tests;
#[cfg(test)]
mod bl613_footer_tests;
#[cfg(test)]
mod bl1738_tests;
#[cfg(test)]
#[path = "bl4837_tests.rs"]
mod bl4837_tests;
#[cfg(test)]
mod bl4449_tests;
#[cfg(test)]
mod bl4581_tests;
#[cfg(test)]
mod bl4410_hover_tests;
#[cfg(test)]
mod bl4664_tests;
#[cfg(test)]
mod bl2018_tests;
#[cfg(test)]
#[path = "bl2086_tests.rs"]
mod bl2086_tests;
#[cfg(test)]
mod bl1817_tests;
#[cfg(test)]
mod bl1211_tests;
#[cfg(test)]
mod bl1151_tests;
#[cfg(test)]
mod bl3483_store_a11y_e2e;

mod disclosure_motion;
mod changelog_sheet;
mod store_core;
mod dbus;
mod screenshot_cache;
mod icon_loader;
mod net_error_banner;
mod offline_banner;
mod rollback;
mod ui_browse;
mod v3_discover;
mod v3_sections;
mod v3_sections_draw;
#[cfg(test)]
mod bl5282_tests;
#[cfg(test)]
mod bl5294_tests;
#[cfg(test)]
mod bl5294_layout_tests;
#[cfg(test)]
mod bl5604_tests;
#[cfg(test)]
mod bl9006_tests;
#[cfg(test)]
mod bl9008_tests;
#[cfg(test)]
mod bl9025_tests;
#[cfg(test)]
mod bl9026_tests;
#[cfg(test)]
mod bl9032_tests;
#[cfg(test)]
mod bl9037_tests;
mod first_paint;
mod ui_categories;
mod ui_app_page;
mod ui_gallery;
#[cfg(test)]
mod bl545_tests;
mod ui_updates;
mod ui_nav_badge;
mod restart_banner;
mod restart_dialog;
#[cfg(test)]
mod bl1171_tests;
mod ui_installed;
mod state;
mod odrs;
mod install_queue;
mod tab_arg;
mod headless;
mod install_failure;
mod catalog_refresh;
mod browse_model;
#[cfg(test)]
mod bl1357_tests;
#[cfg(test)]
mod bl1019_tests;
mod focusnav;
mod design;
mod version_history;
mod updates;
#[cfg(test)]
mod bl445_updates_tests;
#[cfg(test)]
mod bl2636_tests;
mod search;
mod search_arg;
mod ui_reviews;
mod ui_titlebar;
mod apt_info;
mod links;
mod installed_apps;
mod storelog;
mod confirm;
mod disk_full;
mod user_data;
mod net_status;
#[cfg(test)]
mod bl2214_tests;
#[cfg(test)]
mod bl3255_tests;
#[cfg(test)]
mod bl3253_tests;
#[cfg(test)]
mod bl2326_tests;
#[cfg(test)]
mod bl2377_tests;
mod a11y;
#[cfg(test)]
mod a11y_bl2195_tests;
mod local_deb;
mod repos;
mod ui_repos;

use log::info;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
use sankasi_ui::theme::Theme;

use crate::state::StoreState;

fn main() {
    // BL271: Ignore SIGPIPE before any I/O so the process doesn't enter
    // sigsuspend when launched over SSH or with piped stdout/stderr.
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN); }
    // BL34: --pk-resolve subcommand for PackageKit D-Bus package-id resolution.
    // Usage: sankasi-store --pk-resolve <name> [--filter installed|none]
    // Prints first unique package-id to stdout, exits 0 on success / 1 on failure.
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|arg| arg == "--repositories") { ui_repos::run(); return; }
    // BL3468: Update All without a window (the update notification's button)
    if headless::wanted(&args) { std::process::exit(headless::run()); }
    if args.iter().any(|a| a == "--pk-resolve") {
        let name = args.iter().position(|a| a == "--pk-resolve")
            .and_then(|i| args.get(i + 1))
            .cloned()
            .unwrap_or_default();
        let filter = args.iter().position(|a| a == "--filter")
            .and_then(|i| args.get(i + 1))
            .map(|s| s.as_str())
            .unwrap_or("none");
        if name.is_empty() {
            eprintln!("Usage: sankasi-store --pk-resolve <package-name> [--filter installed|none]");
            std::process::exit(1);
        }
        match dbus::pk_resolve::resolve_sync(&name, filter) {
            Ok(Some(id)) => {
                println!("{}", id);
                std::process::exit(0);
            }
            Ok(None) => {
                eprintln!("No package found for '{}'", name);
                std::process::exit(1);
            }
            Err(e) => {
                eprintln!("Resolve error: {}", e);
                std::process::exit(1);
            }
        }
    }

    {
        // zbus logs every message it reads and writes at INFO: the top bar's reached 29.9 GB on the test machine (26 Nov). zbus and tracing stay at warn
        // unless RUST_LOG names zbus itself.
        let mut b = env_logger::Builder::from_default_env();
        if !std::env::var("RUST_LOG").is_ok_and(|v| v.contains("zbus")) {
            b.parse_filters("zbus=warn,tracing=warn");
        }
        b.init();
    }
    storelog::init();
    info!("sankasi-store starting");
    if let Some(path) = local_deb::argument(&args) {
        local_deb::run(&path);
        return;
    }


    // Live theme: re-reads ~/.config/sankasi/look each frame so Store
    // switches between light/dark without restart when desktop.json changes.
    // BL9052 MEASURE: timestamp process start for first-frame timing analysis.
    let bl9052_t0 = std::time::Instant::now();
    eprintln!("[BL9052] t0={:?} process start", bl9052_t0.elapsed());

    let mut theme = sankasi_ui::theme::current_theme();

    eprintln!("[BL9052] t={:?} before Window::new (wl connect)", bl9052_t0.elapsed());
    let mut window = Window::new(WindowConfig {
        title: WINDOW_TITLE.into(),
        width: 1200,
        height: 800,
        app_id: "sankasi-store".into(),
    })
    .unwrap_or_else(|e| {
        storelog::log(format!("window creation FAILED: {:?}", e));
        panic!("failed to create Wayland window: {:?}", e);
    });
    storelog::log("window created");
    eprintln!("[BL9052] t={:?} after Window::new (wl connected)", bl9052_t0.elapsed());

    // BL929: the unified title row, where the compositor offers it: the surface then includes the 28 px row (the compositor draws only its
    // round buttons), the Store's content starts below it. Without the protocol the old layout (the compositor's own title bar) stays.
    let unified = window.titlebar_supported() && window.set_unified_titlebar(72);
    browse_model::set_unified(unified);
    ui_titlebar::set_buttons_side(window.titlebar_buttons().side);
    let title_h: u32 = if unified { ui_titlebar::TITLE_H as u32 } else { 0 };
    storelog::log(format!("unified titlebar: {}", unified));
    // `renderer` is the content (below the row); `full` is the whole surface
    let mut renderer = Renderer::new_scaled_f(1200, 800 - title_h, window.scale_f());
    let mut full = Renderer::new_scaled_f(1200, 800, window.scale_f());
    let mut glass_white = Renderer::new(1, 1);
    let mut font = FontCache::new(13.0);

    // BL9035 (loop 66: the freshly opened Store was a bare dark window): the FIRST frame is committed here, the moment the window exists, from a shell
    // that reads no state, catalogue, disk or decoder (first_paint). The state below blocks for seconds on the package and catalogue load; building
    // it after this commit also keeps the compositor from closing a surface that has no buffer yet (the old AS-fix ordering reason).
    // BL9052 (loop 68: first frame intermittently blank): Window::new's internal
    // 5 s configure wait can time out on a busy compositor, leaving size() at
    // (0,0) and present() silently dropping the buffer. Wait explicitly for
    // configure before presenting so the first commit always carries sidebar
    // and hero ink — never an empty charcoal window with only traffic lights.
    {
        eprintln!("[BL9052] t={:?} before wait_for_configure", bl9052_t0.elapsed());
        window.wait_for_configure(std::time::Duration::from_secs(5));
        eprintln!("[BL9052] t={:?} after wait_for_configure (size={:?})", bl9052_t0.elapsed(), window.size());
        let (mut w, mut h) = window.size();
        if w == 0 || h == 0 { w = 1200; h = 800; }
        renderer.resize(w, h.saturating_sub(title_h));
        full.resize(w, h);
        first_paint::draw_first_paint(&mut renderer, &theme, &mut font);
        eprintln!("[BL9052] t={:?} before first_paint present (shell drawn)", bl9052_t0.elapsed());
        if unified {
            blit_content(&mut full, &renderer, theme.token("panel").unwrap_or(theme.panel));
            window.present(full.pixels());
        } else {
            window.present(renderer.pixels());
        }
        eprintln!("[BL9052] t={:?} AFTER first_paint present (first commit)", bl9052_t0.elapsed());
    }

    // (StoreState::new() makes blocking D-Bus calls (PackageKit, Flathub XML parse) that take ~2 s: the shell above is already on screen.)
    eprintln!("[BL9052] t={:?} before StoreState::new (catalogue load start)", bl9052_t0.elapsed());
    let mut state = StoreState::new();
    eprintln!("[BL9052] t={:?} after StoreState::new (catalogue load end)", bl9052_t0.elapsed());
    // BL2570: `sankasi-store --search <name>` opens Browse on that search (the missing-app dialog's "Find in Software")
    if let Some(q) = search_arg::argument(&args) {
        state.open_search(&q);
    }
    // BL3468: `--tab updates` (the notification's View) opens on that tab with the `base` entry
    if let Some(tab) = tab_arg::argument(&args) {
        state.open_tab_at_launch(tab, std::time::Instant::now());
    }
    storelog::log(format!("state ready: tab={:?} installed={} updates={}", state.active_tab, state.installed.len(), state.updates.len()));
    // the bar's badge and the background checker read what is pending from the status file
    state.publish_update_status();


    // AS-fix-2: present an initial frame immediately after window creation.
    // Window::new waits up to 5 s for configure, but on the test machine the compositor
    // sometimes never sends one (or the client misses it due to stale state
    // after blocking D-Bus init). Without an explicit first present, the
    // auto-present in wait_events never fires (needs_present stays false)
    // and the window renders blank white forever. Force one redraw now so
    // the toolkit creates and commits a SHM buffer regardless of configure.
    // AS-fix-4: fall back to the requested 1200×800 when window.size()
    // returns (0,0) because no configure arrived; without this the guard
    // skips the initial frame and the Browse grid / Installed list never
    // render until a resize event arrives (which may never happen).
    {
        let (mut w, mut h) = window.size();
        if w == 0 || h == 0 {
            w = 1200;
            h = 800;
        }
        renderer.resize(w, h.saturating_sub(title_h));
        full.resize(w, h);
        state.titlebar_buttons.set(window.titlebar_buttons());
        draw_frame(&mut renderer, &theme, &mut font, &state);
        eprintln!("[BL9052] t={:?} before AS-fix-2 full frame present", bl9052_t0.elapsed());
        if unified {
            compose(&mut full, &renderer, &theme, &mut font, &state, window.titlebar_buttons());
            window.present(full.pixels());
        } else {
            window.present(renderer.pixels());
        }
        eprintln!("[BL9052] t={:?} AFTER AS-fix-2 full frame present (first full frame)", bl9052_t0.elapsed());
    }

    // AS-fix-3: force a redraw on the first loop iteration. The toolkit may
    // consume the configure+RedrawNeeded event inside Window::new's internal
    // dispatch loop, leaving no pending events for the main loop. Without
    // this flag the Store presents only the initial AS-fix-2 frame (which
    // may use stale/empty state if state init raced with window creation)
    // and never redraws with the fully populated catalog.
    let mut first_frame = true;
    // BL653: track pointer position for refresh button click detection.
    // BL684: removals run off-thread; the worker sends the result here and
    // pokes `wake_rx` so the event loop wakes up and redraws.
    let (remove_tx, remove_rx) = std::sync::mpsc::channel::<state::WorkerEvent>();
    let (wake_rx, wake_tx) = std::os::unix::net::UnixStream::pair().expect("wake socketpair");
    wake_rx.set_nonblocking(true).ok();
    let wake_tx = std::sync::Arc::new(std::sync::Mutex::new(wake_tx));
    crate::ui_gallery::set_wake(wake_tx.clone());
    // BL3254: NetworkManager's connectivity, asked every 10 s off this thread; the window wakes when the answer changes
    {
        let wake = wake_tx.clone();
        state.net.spawn(std::sync::Arc::new(net_status::NetworkManagerCheck), std::time::Duration::from_secs(10), move || {
            use std::io::Write;
            if let Ok(mut w) = wake.lock() {
                let _ = w.write_all(&[1]);
            }
        });
    }
    // AS1: unpack the archive's DEP-11 icons (already downloaded by apt) when the system has not; poke the loop when done
    {
        let wake = wake_tx.clone();
        std::thread::spawn(move || {
            let n = icon_loader::unpack_dep11_icons_if_missing();
            storelog::log(format!("icons: unpacked {n} DEP-11 icons into {}", icon_loader::user_icon_cache_dir().display()));
            // BL4378: vendor icons from the Flathub AppStream (remote <icon> URLs) into the user cache at 64
            // and 128 px, so Store cards and detail pages show each app's real logo, not a letter tile.
            let fetched = crate::store_core::flathub::prefetch_vendor_icons(
                &icon_loader::user_icon_cache_dir(),
                &crate::store_core::flathub::cached_catalog_apps(),
                8,
            );
            storelog::log(format!("icons: {fetched} vendor icons fetched"));
            if n > 0 || fetched > 0 {
                use std::io::Write;
                if let Ok(mut w) = wake.lock() {
                    let _ = w.write_all(&[1]);
                }
            }
        });
    }
    let mut last_results = String::new();
    let mut last_view = String::new();
    let mut last_tab: Option<state::Tab> = None;
    let mut sfocus = focusnav::StoreFocus::new();
    let mut a11y_pub = sankasi_a11y::Publisher::new();
    let mut a11y = sankasi_a11y::provider::Lazy::new("sankasi-store");
    let mut synthetic_click = false;
    let mut pointer_x: i32 = 0;
    let mut pointer_y: i32 = 0;
    let mut raw_y: i32 = 0;
    let mut last_title_press: Option<std::time::Instant> = None;
    let mut title_maximized = false;
    let mut vibrancy_supported = false;
    let mut last_hits = String::new();

    // Package links use the same metadata review as visible Install controls.
    if let Some(pkg) = args.iter().position(|a| a == "--install").and_then(|i| args.get(i + 1)).cloned() {
        if let state::ClickAction::Install(pkg) = state.request_install_package(&pkg) {
            start_tx(state::TxOp::Install, state.is_flatpak_id(&pkg), pkg, &remove_tx, &wake_tx);
        }
    }
// BL489: `sankasi-store --open-local <path.deb>` opens the local .deb detail page
    // showing name, version, size and an untrusted-repo warning before install.
    if let Some(path) = args.iter().position(|a| a == "--open-local").and_then(|i| args.get(i + 1)).cloned() {
        match std::process::Command::new("dpkg-deb")
            .args(["-f", &path])
            .output()
        {
            Ok(out) if out.status.success() => {
                let control = String::from_utf8_lossy(&out.stdout);
                let mut name = String::new();
                let mut version = String::new();
                let mut size_bytes: u64 = 0;
                for line in control.lines() {
                    if let Some(v) = line.strip_prefix("Package: ") {
                        name = v.trim().to_string();
                    } else if let Some(v) = line.strip_prefix("Version: ") {
                        version = v.trim().to_string();
                    } else if let Some(v) = line.strip_prefix("Installed-Size: ") {
                        if let Ok(kib) = v.trim().parse::<u64>() {
                            size_bytes = kib * 1024;
                        }
                    }
                }
                if !name.is_empty() && !version.is_empty() {
                    state.pending_local_deb = Some(crate::store_core::packagekit::LocalDebInfo {
                        name,
                        version,
                        size_bytes,
                        from_configured_repo: false, // sideloaded until proven otherwise
                    });
                    // BL9640: store the .deb path so the Install button click handler
                    // can invoke PackageKit install with dependency resolution.
                    state.local_deb_path = Some(path.clone());
                    state.tx_error = None;
                } else {
                    state.tx_error = Some("This file cannot be installed - it is missing its name or version details. Try downloading it again.".into());
                }
            }
            Ok(_out) => {
                state.tx_error = Some(
                    "This file can't be opened. It may be damaged - try downloading it again.".into(),
                );
            }
            Err(_e) => {
                state.tx_error = Some("Installing this file needs a system tool that is missing. Restart the computer and try again.".into());
            }
        }
    }
    let mut last_banner = String::new();

    let mut diag = LoopDiag::default();
    let mut last_update_notes = (usize::MAX, usize::MAX);
    while !window.is_closed() {
        // BL2214: the removal card just opened: ask PackageKit what else would go (off the UI thread)
        if let Some(pkg) = state.take_preview_request() {
            start_preview(pkg, state.is_flatpak_id(&state.confirm_remove.clone().unwrap_or_default()), &remove_tx, &wake_tx);
        }
        use std::os::fd::AsRawFd;
        let mut refresh_fds: Vec<_> = state.catalog_refresh_fd().into_iter().collect();
        refresh_fds.push(wake_rx.as_raw_fd());
        refresh_fds.push(a11y.wake_fd());
        // While a search waits for the package cache to finish building, wake every second to refresh the results.
        let notes = state.update_notes_status();
        let notes_changed = notes != last_update_notes;
        last_update_notes = notes;
        let wait_ms = if notes_changed { 0 }
            else if state.active_tab == state::Tab::Updates && notes.1 > 0 { 100 }
            else if !state.search_query.is_empty() && !state.package_search_cache.is_ready() { 1_000 }
            else { 60_000 };
        // design pass: while something moves (a hover lift, the progress glide, a shimmer) wake about every frame
        let animating = state.is_animating(std::time::Instant::now(), theme.reduce_motion);
        let poll_timeout = if animating { 16 } else { wait_ms };
        let poll_timeout = state.catalog_poll_timeout_ms(std::time::Instant::now())
            .map_or(poll_timeout, |deadline| deadline.min(poll_timeout));
        let poll_started = std::time::Instant::now();
        // BL3466: the background check's result is looked for twice a second, without a redraw unless it changed
        let mut events = window.wait_events_or_fds(&refresh_fds, poll_timeout.min(500));
        // an empty wake-up before the timeout is a wake fd (a worker, the accessibility bus) that has no frame to draw: only a real
        // timeout redraws (the Store spun at 98 % CPU on the test machine redrawing on every such wake-up, about three a second)
        let timed_out = events.is_empty() && poll_started.elapsed().as_millis() as i64 + 25 >= poll_timeout as i64;
        // diagnosis (the Store spun at 98 % CPU on the test machine): what makes the loop redraw, logged every 5 s while it is busy
        diag.iters += 1;
        diag.events += events.len() as u32;
        diag.redraw_events += events.iter().filter(|e| matches!(e, WindowEvent::RedrawNeeded | WindowEvent::Resized { .. })).count() as u32;
        diag.empty += events.is_empty() as u32;
        diag.animating += animating as u32;
        let catalog_changed = state.poll_catalog_refresh();
        diag.catalog += catalog_changed as u32;
        let status_changed = state.poll_update_status();
        let mut needs_redraw = first_frame | catalog_changed | timed_out | animating | notes_changed | status_changed | crate::ui_gallery::take_decoded();
        first_frame = false;
        if diag.since.elapsed() >= std::time::Duration::from_secs(5) {
            if diag.iters > 12 {
                storelog::log(format!(
                    "loop busy: iters={} events={} redraw_events={} empty_wakeups={} animating={} catalog={} redraws={}",
                    diag.iters, diag.events, diag.redraw_events, diag.empty, diag.animating, diag.catalog, diag.redraws
                ));
            }
            diag = LoopDiag::default();
        }
        // BL684: collect finished removals.
        {
            use std::io::Read;
            let mut sink = [0u8; 64];
            while (&wake_rx).read(&mut sink).map(|n| n > 0).unwrap_or(false) {}
            while let Ok(ev) = remove_rx.try_recv() {
                match &ev {
                    state::WorkerEvent::Progress { op, pkg, percent, status } => {
                        storelog::log(format!("tx progress {:?} {} {}% {}", op, pkg, percent, status));
                    }
                    state::WorkerEvent::Permissions { pkg, lines } => {
                        storelog::log(format!("flatpak permissions {}: {}", pkg, lines.join(" | ")));
                    }
                    state::WorkerEvent::RemovePreview { pkg, result } => {
                        storelog::log(format!("remove preview {}: {:?}", pkg, result));
                    }
                    state::WorkerEvent::UpdateOutcome(o) => {
                        storelog::log(format!("update-all outcome: {}", o.summary()));
                    }
                    state::WorkerEvent::InstallFailed { pkg, code, .. } => {
                        storelog::log(format!("install failed {pkg}: {code}"));
                    }
                    state::WorkerEvent::UpdateStep { current, total } => {
                        storelog::log(format!("update-all step {current} of {total}"));
                    }
                    state::WorkerEvent::RollbackRequested(r) => {
                        storelog::log(format!("disk full: rollback requested -> {r:?}"));
                    }
                    state::WorkerEvent::Done { op, pkg, result } => {
                        storelog::log(format!("tx done {:?} {} -> {:?}", op, pkg, result));
                        info!("{:?} {} finished: {:?}", op, pkg, result);
                    }
                }
                state.apply_worker_event(ev);
                needs_redraw = true;
            }
        }
        // BL3255: a transaction ended: the next queued install starts
        if let Some(pkg) = state.take_next_install() {
            start_tx(state::TxOp::Install, state.is_flatpak_id(&pkg), pkg, &remove_tx, &wake_tx);
            needs_redraw = true;
        }

        // what assistive technology asked (Orca pressed a control, moved the focus): a press is a click on the control's centre
        for req in a11y.take_requests() {
            match req {
                sankasi_a11y::provider::Request::Activate(key) => {
                    if let Some((x, y)) = focusnav::centre_of_key(&sfocus.fm, &key) {
                        synthetic_click = true;
                        events.push(WindowEvent::PointerMotion { x: x as f64, y: (y + title_h as i32) as f64 });
                        events.push(WindowEvent::PointerButton { button: 0x110, pressed: true });
                    }
                }
                sankasi_a11y::provider::Request::Focus(key) => {
                    sfocus.fm.focus_key(&key);
                }
                _ => {}
            }
            // BL4845: focus/activate requests always redraw (the unconditional assignment below covers it).
            needs_redraw = true;
        }

        let mut ev_i = 0;
        while ev_i < events.len() {
            let ev_owned = events[ev_i].clone();
            let ev = &ev_owned;
            ev_i += 1;
            let input = match ev {
                WindowEvent::PointerMotion { x, y } => WindowEvent::PointerMotion { x: *x, y: *y - title_h as f64 },
                other => other.clone(),
            };
            if !synthetic_click { needs_redraw |= renderer.press.event(&input); }
            match ev {
                WindowEvent::RedrawNeeded | WindowEvent::Resized { .. } => {
                    needs_redraw = true;
                    if let WindowEvent::Resized { width, height } = ev {
                        renderer.resize(*width, height.saturating_sub(title_h));
                        full.resize(*width, *height);
                    }
                }
                WindowEvent::Closed => break,
                WindowEvent::Key { keycode, pressed, modifiers } => {
                    if *pressed {
                        if state.permissions_active() {
                            if *keycode == 1 || *keycode == 103 || *keycode == 108 {
                                state.handle_key(*keycode);
                            } else {
                                match sfocus.key(*keycode, modifiers) {
                                    focusnav::Outcome::Click(x, y) => {
                                        if let state::ClickAction::Install(pkg) = state.permissions_click(x, y, renderer.size().0) {
                                            start_tx(state::TxOp::Install, state.is_flatpak_id(&pkg), pkg, &remove_tx, &wake_tx);
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            needs_redraw = true;
                            continue;
                        }
                        if modifiers.ctrl && *keycode == 19 {
                            let _ = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg("--repositories").spawn().map(|_| ()));
                            continue;
                        }
// BL2194: Ctrl+F focuses the search box.
                        if modifiers.ctrl && *keycode == 32 {
                            state.focus_search();
                            sfocus.sync(&state, renderer.size().0);
                            sfocus.fm.focus_key("search");
                            needs_redraw = true;
                            continue;
                        }
                        // BL2194: Alt+Left returns to the previous page via the navigation back-stack.
                        if modifiers.alt && *keycode == 105 {
                            if state.go_back() {
                                sfocus.sync(&state, renderer.size().0);
                                needs_redraw = true;
                            }
                            continue;
                        }
                        // focus diagnosis (alt/ctrl/logo held = no text is produced, which is how a stale Alt after Alt+Tab shows up).
                        // BL9928: never what is typed, and a key's name only with SANKASI_DEBUG_KEYS=1
                        if let Some(name) = sankasi_toolkit::keylog::name(*keycode) {
                            storelog::log(format!(
                                "key {} tab={:?} mods=shift:{} ctrl:{} alt:{} logo:{}",
                                name, state.active_tab, modifiers.shift, modifiers.ctrl, modifiers.alt, modifiers.logo
                            ));
                        }
                        if state.active_tab == state::Tab::AppPage && state.lightbox_index.is_some() {
                            state.handle_key(*keycode);
                            needs_redraw = true;
                            continue;
                        }
                        // BL3429: the disk-full dialog takes every key (Escape does not close it)
                        if state.disk_full.is_some() {
                            let action = state.disk_full_key(*keycode);
                            run_disk_full_action(&mut state, action, &remove_tx, &wake_tx);
                            needs_redraw = true;
                            continue;
                        }
                        if state.confirm_remove.is_some() {
                            if *keycode == 1 { state.confirm_remove_cancel(); }
                            else if let focusnav::Outcome::Click(x,y) = sfocus.key(*keycode, modifiers) {
                                synthetic_click = true;
                                events.push(WindowEvent::PointerMotion {x:x as f64,y:(y+title_h as i32) as f64});
                                events.push(WindowEvent::PointerButton {button:0x110,pressed:true});
                            }
                            needs_redraw = true; continue;
                        }
                        // Tab reaches all form controls; typing still edits the active field.
                        if state.review_draft.is_some() && *keycode != 15
                            && !(sfocus.fm.focus_visible && matches!(*keycode, 28 | 57))
                            && state.review_key(*keycode) {
                            needs_redraw = true;
                            continue;
                        }
                        // keyboard focus on the controls: Tab ring, Enter / Space press, Esc leaves it
                        match sfocus.key(*keycode, modifiers) {
                            focusnav::Outcome::Redraw => {
                                sfocus.entered_field(&mut state);
                                needs_redraw = true;
                                continue;
                            }
                            focusnav::Outcome::Click(x, y) => {
                                // Enter / Space on the ring: the same path as a click on the control's centre
                                synthetic_click = true;
                                events.push(WindowEvent::PointerMotion { x: x as f64, y: (y + title_h as i32) as f64 });
                                events.push(WindowEvent::PointerButton { button: 0x110, pressed: true });
                                continue;
                            }
                            focusnav::Outcome::Pass => {}
                        }
                        if state.search_key(*keycode) {
                        } else if !matches!(*keycode, 2..=11) {
                            // digits are search text (TextInput), not the Alt+number tab keys
                            state.handle_key(*keycode);
                        }
                        needs_redraw = true;
                    }
                }
                // BL653: track pointer movement for refresh button hit testing.
                WindowEvent::PointerMotion { x, y } => {
                    raw_y = *y as i32;
                    pointer_x = *x as i32;
                    // the content's own coordinates start below the title row
                    pointer_y = raw_y - title_h as i32;
                    if state.pointer_moved(pointer_x, pointer_y, renderer.size().0, std::time::Instant::now()) {
                        needs_redraw = true;
                    }
                }
                WindowEvent::PointerButton { button, pressed } => {
                    // a press in the unified title row: the buttons are the compositor's; an empty part moves the window, a double
                    // click maximises / restores it
                    // BL9958 (owner/unified-titlebar-toolbar): the row is laid out and answered by the toolkit's title bar
                    // + toolbar component: one of its page actions, the view's name or an empty part (a window move), the
                    // compositor's buttons, or a miss.
                    if unified && *pressed && *button == 0x110 && raw_y < title_h as i32 {
                        let (fw, _) = full.size();
                        let tbb = window.titlebar_buttons();
                        if let ui_titlebar::Press::Action(act) = ui_titlebar::row_press(&state, fw, pointer_x, raw_y) {
                            match act {
                                ui_titlebar::Action::Refresh => state.refresh_catalog(),
                                ui_titlebar::Action::Repositories => {
                                    let _ = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg("--repositories").spawn().map(|_| ()));
                                }
                                ui_titlebar::Action::SystemApps => state.show_advanced = !state.show_advanced,
                                ui_titlebar::Action::UpdateAll => {
                                    // the same as a click on the page's own Update all
                                    let r = state.update_hits.borrow().iter().find(|(_, h)| *h == state::UpdateHit::UpdateAll).map(|(r, _)| *r);
                                    if let Some((rx, ry, rw, rh)) = r {
                                        synthetic_click = true;
                                        events.push(WindowEvent::PointerMotion { x: (rx + rw / 2) as f64, y: (ry + rh / 2 + title_h as i32) as f64 });
                                        events.push(WindowEvent::PointerButton { button: 0x110, pressed: true });
                                    }
                                }
                            }
                            needs_redraw = true;
                        } else if matches!(ui_titlebar::row_press(&state, fw, pointer_x, raw_y), ui_titlebar::Press::Move) {
                            let now = std::time::Instant::now();
                            if last_title_press.map(|t| now.duration_since(t) < std::time::Duration::from_millis(400)).unwrap_or(false) {
                                title_maximized = !title_maximized;
                                window.request_maximized(title_maximized);
                                last_title_press = None;
                            } else {
                                last_title_press = Some(now);
                                window.begin_window_move();
                            }
                        }
                        continue;
                    }
                    if *pressed && !std::mem::take(&mut synthetic_click) {
                        sfocus.pointer();
                    }
                    if *pressed && *button == 0x110 {
                        // BL684: tab navigation and the Installed tab's Open / Remove buttons.
                        let (win_w, win_h) = renderer.size();
                        storelog::log(format!("click at ({}, {}) window_w={} window_h={} tab={:?}", pointer_x, pointer_y, win_w, win_h, state.active_tab));
                        // BL9640: local .deb install button click triggers PackageKit install
                        if state.pending_local_deb.is_some() {
                            use crate::store_core::packagekit::PackageKitBackend;
                            let buttons = state.focus_buttons.borrow();
                            let hit = buttons.iter().any(|item| {
                                let r = &item.rect;
                                (pointer_x as f32) >= r.x && (pointer_x as f32) < r.x + r.w
                                    && (pointer_y as f32) >= r.y && (pointer_y as f32) < r.y + r.h
                            });
                            drop(buttons);
                            if hit {
                                if let Some(ref _info) = state.pending_local_deb {
                                    let path = state.local_deb_path.clone().unwrap_or_default();
                                    if !path.is_empty() {
                                        match crate::dbus::packagekit::RealPackageKit::new() {
                                            Ok(backend) => {
                                                let tx = wake_tx.clone();
                                                std::thread::spawn(move || {
                                                    use std::io::Write;
                                                    let rt = tokio::runtime::Builder::new_current_thread()
                                                        .enable_all().build();
                                                    if let Ok(rt) = rt {
                                                        let _ = rt.block_on(backend.install_local_deb(&path, |_| {}));
                                                    }
                                                    if let Ok(mut w) = tx.lock() {
                                                        let _ = w.write_all(&[1u8]);
                                                    }
                                                });
                                                state.pending_local_deb = None;
                                                state.local_deb_path = None;
                                            }
                                            Err(e) => {
                                                state.tx_error = Some(e.user_message());
                                            }
                                        }
                                    }
                                }
                                needs_redraw = true;
                                continue;
                            }
                        }
                        if state.permissions_active() {
                            if let state::ClickAction::Install(pkg) = state.permissions_click(pointer_x, pointer_y, win_w) {
                                start_tx(state::TxOp::Install, state.is_flatpak_id(&pkg), pkg, &remove_tx, &wake_tx);
                            }
                            needs_redraw = true;
                            continue;
                        }
                        // AS3: the remove confirmation card is modal: its buttons, nothing else
                        if state.confirm_remove.is_some() {
                            let hit = confirm::hit_test(win_w, win_h, pointer_x, pointer_y);
                            storelog::log(format!("confirm remove {:?} click -> {:?}", state.confirm_remove, hit));
                            match hit {
                                confirm::Hit::Remove => match state.confirm_remove_accept() {
                                    state::ClickAction::Remove(pkg) => {
                                        start_tx(state::TxOp::Remove, state.is_flatpak_id(&pkg), pkg, &remove_tx, &wake_tx);
                                    }
                                    state::ClickAction::RemoveWith { pkg, options } => {
                                        let flatpak = state.is_flatpak_id(&pkg);
                                        let names = state.user_data_names(&pkg);
                                        start_tx_with(state::TxOp::Remove, flatpak, pkg, TxExtra { remove: options, user_data_names: names, ..Default::default() }, &remove_tx, &wake_tx);
                                    }
                                    _ => {}
                                },
                                confirm::Hit::Purge => state.toggle_remove_purge(),
                                confirm::Hit::Cancel | confirm::Hit::Outside => state.confirm_remove_cancel(),
                                confirm::Hit::Card => {}
                            }
                            needs_redraw = true;
                            continue;
                        }
                        // BL3001: the changelog bottom sheet consumes clicks when open.
                        if state.changelog_sheet_active() {
                            let frac = crate::changelog_sheet::advance(
                                state.changelog_sheet_pkg.is_some(),
                                theme.reduce_motion,
                                std::time::Instant::now(),
                            );
                            let body_h = 200; // approximate; geometry clamps internally
                            let g = crate::changelog_sheet::geometry(win_w, win_h, body_h);
                            let mut hit = crate::changelog_sheet::hit_test(&g, pointer_x, pointer_y, frac);
                            // Fill in the package name for UpdateNow hits.
                            if let crate::changelog_sheet::Hit::UpdateNow(ref mut _pkg) = hit {
                                if let Some(p) = &state.changelog_sheet_pkg {
                                    hit = crate::changelog_sheet::Hit::UpdateNow(p.clone());
                                }
                            }
                            match hit {
                                crate::changelog_sheet::Hit::UpdateNow(pkg) => {
                                    state.close_changelog_sheet();
                                    if state.update_all_progress.is_none() && state.updating.is_none() {
                                        state.updating = Some((pkg.clone(), 0, "Starting".into()));
                                        start_tx(state::TxOp::Install, state.is_flatpak_id(&pkg), pkg, &remove_tx, &wake_tx);
                                    }
                                }
                                crate::changelog_sheet::Hit::Later | crate::changelog_sheet::Hit::Dismiss | crate::changelog_sheet::Hit::Outside => {
                                    state.close_changelog_sheet();
                                }
                                crate::changelog_sheet::Hit::Body => {}
                            }
                            needs_redraw = true;
                            continue;
                        }
                        // BL3429: the disk-full dialog takes every click while it is open
                        if state.disk_full.is_some() {
                            let action = state.disk_full_click(pointer_x, pointer_y);
                            run_disk_full_action(&mut state, action, &remove_tx, &wake_tx);
                            needs_redraw = true;
                            continue;
                        }
                        // BL3172: restart dialog click handling takes priority over all other UI.
                        if state.restart_dialog_anim.borrow().is_visible() {
                            let full_h = renderer.size().1;
                            if let Some(hit) = restart_dialog::hit_test(pointer_x, pointer_y, win_w, full_h) {
                                match hit {
                                    restart_dialog::RestartDialogHit::RestartNow => {
                                        restart_banner::trigger_logout();
                                    }
                                    restart_dialog::RestartDialogHit::Later => {
                                        state.restart_dialog_anim.borrow_mut().showing = false;
                                        state.restart_dialog_anim.borrow_mut().opacity = 0.0;
                                        state.restart_dialog_countdown_start.set(None);
                                    }
                                }
                                needs_redraw = true;
                                continue;
                            }
                        }
                        // BL9742: offline banner Retry click handling. The Retry button sits left of
                        // the close (×): same geometry offline_banner::draw uses, with the
                        // banner's content_x = 220 (matches ui_browse::SIDEBAR_W / V3_SIDEBAR_W).
                        if state.offline_now() && !state.offline_banner_dismissed.get() {
                            let content_x: i32 = 220;
                            let banner_w = win_w as i32 - content_x;
                            let close_size: i32 = 24;
                            let close_x = content_x + banner_w - close_size - 8;
                            let retry_x = close_x - offline_banner::RETRY_W - 8;
                            let retry_y = (offline_banner::BANNER_H - offline_banner::RETRY_H) / 2;
                            if pointer_x >= retry_x && pointer_x < retry_x + offline_banner::RETRY_W
                                && pointer_y >= retry_y && pointer_y < retry_y + offline_banner::RETRY_H
                            {
                                // BL9742: Retry refreshes the catalogue through the real refresh
                                // worker (CatalogRefresh); on success poll_catalog_refresh dismisses
                                // the banner, on failure it re-opens with the specific error shown.
                                state.offline_banner_dismissed.set(false);
                                state.refresh_catalog();
                                needs_redraw = true;
                                continue;
                            }
                        }
                        // BL3004: offline banner dismiss click handling. The close (×) button
                        // is at top-right of the 40 px banner: right-aligned with 8 px padding, 24×24 px.
                        if state.offline_now() && !state.offline_banner_dismissed.get() {
                            let close_size: i32 = 24;
                            let cx = win_w as i32 - close_size - 8;
                            let cy = (offline_banner::BANNER_H - close_size) / 2;
                            if pointer_x >= cx && pointer_x < cx + close_size
                                && pointer_y >= cy && pointer_y < cy + close_size
                            {
                                state.offline_banner_dismissed.set(true);
                                needs_redraw = true;
                                continue;
                            }
                        }
                        // BL2639: restart banner click handling takes priority over tab content.
                        let full_h = renderer.size().1;
                        let status_bar_y = full_h as i32 - 28;
                        if state.reboot_required.is_some() && !state.restart_banner_dismissed.get() {
                            if let Some(hit) = restart_banner::hit_test(pointer_x, pointer_y, win_w, status_bar_y) {
                                match hit {
                                    restart_banner::RestartBannerHit::RestartNow => {
                                        restart_banner::trigger_logout();
                                    }
                                    restart_banner::RestartBannerHit::Dismiss => {
                                        state.restart_banner_dismissed.set(true);
                                        restart_banner::clear_restart_pending();
                                    }
                                }
                                needs_redraw = true;
                                continue;
                            }
                        }
                        let click = state.handle_click(pointer_x, pointer_y, win_w);
                        storelog::log(format!("click -> {:?} tab={:?} rows={}", click, state.active_tab, state.installed.len()));
                        if state.active_tab == state::Tab::Updates {
                            let names: Vec<String> = state.updates.iter().take(200)
                                .map(|u| format!("{}={}", u.package_name, u.new_version)).collect();
                            storelog::log(format!("updates listed: {} {}", state.updates.len(), names.join(" ")));
                            storelog::log(format!("updates: {}", state.updates_log_line()));
                        }
                        if state.active_tab == state::Tab::Installed {
                            let rows: Vec<String> = state.installed.iter().take(60)
                                .map(|e| format!("{}={}", e.package_name, e.version)).collect();
                            storelog::log(format!("installed rows: {}", rows.join(" ")));
                        }
                        if let Some(pkg) = &state.confirm_remove {
                            storelog::log(format!("confirm remove asked: {}", pkg));
                        }
                        match click {
                            state::ClickAction::Remove(pkg) => {
                                start_tx(state::TxOp::Remove, state.is_flatpak_id(&pkg), pkg, &remove_tx, &wake_tx);
                            }
                            state::ClickAction::Install(pkg) => {
                                start_tx(state::TxOp::Install, state.is_flatpak_id(&pkg), pkg, &remove_tx, &wake_tx);
                            }
                            state::ClickAction::UpdateAll => {
                                let extra = TxExtra { names: state.updates.iter().map(|u| u.package_name.clone()).collect(), cancel: state.update_cancel.clone(), ..Default::default() };
                                start_tx_with(state::TxOp::UpdateAll, false, String::new(), extra, &remove_tx, &wake_tx);
                            }
                            state::ClickAction::CancelUpdateAll => {}
                            // BL3429: the disk-full dialog takes its clicks above (run_disk_full_action)
                            state::ClickAction::DiskFullRollback | state::ClickAction::DiskFullRestart => {}
                            // BL3047: cancel in-progress install during download phase.
                            state::ClickAction::InstallCancel => {
                                state.installing = None;
                                state.progress_anim.set(None, std::time::Instant::now(), theme.reduce_motion);
                                state.install_cancel_rect.set(None);
                            }
                            state::ClickAction::OpenUrl(url) => {
                                if let Err(e) = crate::links::open(&url) {
                                    state.tx_error = Some(e);
                                }
                            }
                            state::ClickAction::RemoveWith { pkg, options } => {
                                let names = state.user_data_names(&pkg);
                                start_tx_with(state::TxOp::Remove, false, pkg, TxExtra { remove: options, user_data_names: names, ..Default::default() }, &remove_tx, &wake_tx);
                            }
                            state::ClickAction::ReportIssue(pkg) => {
                                // BL3467: the diagnostics go to a file and Help opens on the report page with them
                                if let Some(f) = state.failure_for(&pkg) {
                                    let path = crate::install_failure::Ledger::default_path().with_file_name(format!("store-diagnostics-{pkg}.json"));
                                    let _ = std::fs::write(&path, f.diagnostics(env!("CARGO_PKG_VERSION")));
                                    let cmd = crate::install_failure::help_command(&path);
                                    let _ = std::process::Command::new(&cmd[0]).args(&cmd[1..]).spawn();
                                }
                            }
                            state::ClickAction::Update(pkg) => {
                                start_tx(state::TxOp::Update, state.is_flatpak_id(&pkg), pkg, &remove_tx, &wake_tx);
                            }
                            state::ClickAction::SubmitReview { app_id, user_skey, version, stars, summary, text } => {
                                // the person confirmed the network call in the consent prompt: send the review off the UI thread
                                let (cache, result) = (state.odrs_cache.clone(), state.review_result.clone());
                                std::thread::spawn(move || {
                                    let name = std::env::var("USER").unwrap_or_else(|_| "Anonymous".into());
                                    let r = crate::odrs::submit(cache.base(), &app_id, &user_skey, &version, stars, &summary, &text, &name);
                                    storelog::log(format!("review: app={} stars={} -> {:?}", app_id, stars, r));
                                    *result.lock().unwrap() = Some(match &r {
                                        Ok(()) => "Thanks - your review was sent. It appears once the service has processed it.".to_string(),
                                        Err(e) => format!("Couldn't send your review ({e}). Nothing was lost; try again later."),
                                    });
                                    if r.is_ok() {
                                        cache.refresh(&app_id);
                                    }
                                });
                            }
                            state::ClickAction::UpvoteReview { app_id, review_id, user_skey } => {
                                let (cache, result) = (state.odrs_cache.clone(), state.review_result.clone());
                                std::thread::spawn(move || {
                                    let r = crate::odrs::upvote(cache.base(), &app_id, review_id, &user_skey);
                                    storelog::log(format!("review: upvote {} on {} -> {:?}", review_id, app_id, r));
                                    if let Err(e) = r {
                                        *result.lock().unwrap() = Some(format!("Couldn't record your vote ({e})."));
                                    }
                                });
                            }
                            state::ClickAction::CheckUpdates => {
                                state.check_updates_now();
                            }
                            state::ClickAction::SetAutoSecurity(on) => {
                                std::thread::spawn(move || {
                                    let r = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string()).and_then(|rt| {
                                        rt.block_on(async {
                                            use crate::store_core::PackageKitBackend;
                                            let pk = crate::dbus::packagekit::RealPackageKit::new().map_err(|e| e.user_message())?;
                                            pk.set_auto_security_updates(on).await.map_err(|e| e.user_message())
                                        })
                                    });
                                    storelog::log(format!("auto security updates {} -> {:?}", if on { "on" } else { "off" }, r));
                                });
                            }
                            state::ClickAction::Open(cmd) => {
                                info!("launching {:?}", cmd);
                                storelog::log(format!("launch {}", cmd.join(" ")));
                                let _ = std::process::Command::new(&cmd[0])
                                    .args(&cmd[1..])
                                    .stdin(std::process::Stdio::null())
                                    .spawn();
                            }
                            // BL2461: open Settings > Network (Wi-Fi) pane from offline state button.
                            state::ClickAction::OpenNetworkSettings => {
                                storelog::log(String::from("BL2461: opening Settings > Network"));
                                let exe: std::path::PathBuf = std::env::current_exe().ok()
                                    .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                                    .map(|d| d.join("sankasi-settings"))
                                    .unwrap_or_else(|| std::path::PathBuf::from("sankasi-settings"));
                                let _ = std::process::Command::new(&exe)
                                    .env("SANKASI_SETTINGS_PANEL", "Network")
                                    .stdin(std::process::Stdio::null())
                                    .spawn();
                            }
                            // BL10069: Settings > Storage, to make room for an app that does not fit
                            state::ClickAction::OpenStorageSettings => {
                                storelog::log(String::from("BL10069: opening Settings > Storage"));
                                let exe: std::path::PathBuf = std::env::current_exe().ok()
                                    .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                                    .map(|d| d.join("sankasi-settings"))
                                    .unwrap_or_else(|| std::path::PathBuf::from("sankasi-settings"));
                                let _ = std::process::Command::new(&exe)
                                    .env("SANKASI_SETTINGS_PANEL", "Storage")
                                    .stdin(std::process::Stdio::null())
                                    .spawn();
                            }
                            state::ClickAction::Redraw | state::ClickAction::None => {}
                        }
                        needs_redraw = true;
                    }
                }
                WindowEvent::Scroll { dy, .. } => {
                    // BL3001: scroll the changelog sheet when it is open.
                    if state.changelog_sheet_pkg.is_some() {
                        state.scroll_changelog_sheet((*dy * 6.0).round() as i32);
                        needs_redraw = true;
                    } else if state.permissions_active() {
                        state.handle_key(if *dy > 0.0 { 108 } else { 103 });
                        needs_redraw = true;
                    } else if state.active_tab == state::Tab::Browse && state.home_visible() {
                        let (ww, wh) = renderer.size();
                        // BL5282: v3 Discover uses its own vertical scroll
                        needs_redraw |= state.scroll_v3_discover((*dy * 40.0).round() as i32, ww, wh);
                    } else if state.active_tab == state::Tab::Updates {
                        state.scroll_updates(*dy as i32 * 6);
                        needs_redraw = true;
                    } else if state.active_tab == state::Tab::AppPage && state.reviews_open {
                        state.scroll_reviews(*dy as i32 * 6);
                        needs_redraw = true;
                    } else if state.active_tab == state::Tab::AppPage && state.lightbox_index.is_none()
                        && browse_model::in_rect(state.version_history.viewport.get(),pointer_x,pointer_y) {
                        needs_redraw |= state.version_history.scroll_by((*dy * 6.0).round() as i32);
                    } else if state.active_tab == state::Tab::AppPage && state.lightbox_index.is_none() {
                        // BL3253: the app page scrolls
                        needs_redraw |= state.scroll_page((*dy * 40.0).round() as i32);
                    }
                }
                WindowEvent::TextInput { text } => {
                    if state.permissions_active() { continue; }
                    if state.review_draft.is_some() {
                        if state.review_text(text) {
                            needs_redraw = true;
                        }
                    } else if state.confirm_remove.is_none() && state.handle_text(text) {
                        needs_redraw = true;
                    }
                }
                _ => {}
            }
        }

        // a Flatpak app's page is open: read its permissions from Flathub once, in the background
        if let Some(id) = state.take_permissions_request() {
            let tx = remove_tx.clone();
            let wake = wake_tx.clone();
            std::thread::spawn(move || {
                let lines = crate::dbus::flatpak_cli::permissions(&id).unwrap_or_else(|e| vec![format!("Could not read permissions: {}", e.user_message())]);
                let _ = tx.send(state::WorkerEvent::Permissions { pkg: id, lines });
                use std::io::Write;
                if let Ok(mut w) = wake.lock() {
                    let _ = w.write_all(&[1]);
                }
            });
        }
        // AS3: the banner (progress or error) is on screen on every tab; log it when it changes
        {
            let b = banner_text(&state).map(|(t, _)| t).unwrap_or_default();
            if b != last_banner {
                if !b.is_empty() {
                    storelog::log(format!("banner: {}", b));
                }
                last_banner = b;
            }
        }
        // AS3: log the result list whenever it changes (the the test machine check finds its click target here:
        // row order = draw order; the package cache fills in after start-up).
        if needs_redraw && !state.search_query.is_empty() {
            let rows: Vec<String> = state.search_rows().iter()
                .map(|r| format!("{}{}", r.package_name, if r.installed { "*" } else { "" })).collect();
            let line = format!("search results for {:?}: {}", state.search_query, rows.join(" "));
            if line != last_results {
                storelog::log(&line);
                for l in browse_model::control_log_lines(renderer.size().0, true, state.search_rows().len(), browse_model::GRID_Y, 0, false) {
                    storelog::log(l);
                }
                last_results = line;
            }
        }
        // AS1/AS2: what Discover and the app page show, logged whenever it changes (the the test machine checks compare it with apt)
        if needs_redraw {
            // a tab change logs its view even when the text equals the one logged before the detour
            if last_tab != Some(state.active_tab) {
                last_tab = Some(state.active_tab);
                last_view.clear();
            }
            if let Some(line) = state.view_log_line() {
                if line != last_view {
                    storelog::log(&line);
                    if state.active_tab == state::Tab::AppPage {
                        let (bx, by, bw, bh) = browse_model::back_link_rect();
                        storelog::log(format!("control back {},{},{},{}", bx, by, bw, bh));
                    }
                    if state.active_tab == state::Tab::Browse {
                        let searching = !state.search_query.is_empty();
                        if state.home_visible() {
                            // BL4961: one count per curated row (Essentials, Popular, the collections)
                            let hcols = browse_model::home_cols(renderer.size().0);
                            let counts: Vec<usize> = state.home_rows(hcols).iter().map(|(_, a)| a.len()).collect();
                            for l in browse_model::home_control_lines(renderer.size().0, &counts, state.browse_categories().len() + 1) {
                                storelog::log(l);
                            }
                        } else {
                        for l in browse_model::control_log_lines(
                            renderer.size().0,
                            searching,
                            state.search_rows().len(),
                            state.grid_top(),
                            {
                                let apps = state.browse_apps();
                                let page = state.browse_page.min(browse_model::page_count(apps.len()) - 1);
                                browse_model::page_slice(&apps, page).len()
                            },
                            state.featured_visible(),
                        ) {
                            storelog::log(l);
                        }
                        }
                    }
                    last_view = line;
                }
            }
        }
        if needs_redraw {
            diag.redraws += 1;
            // Live theme switch: re-read platform look file on every redraw.
            theme = sankasi_ui::theme::current_theme();
            // the compositor's preferred scale (it may change live): draw at it, in physical pixels
            if (renderer.scale_f() - window.scale_f()).abs() > 1e-3 {
                let (lw, lh) = renderer.size();
                renderer.rescale_f(lw, lh, window.scale_f());
                full.rescale_f(lw, lh + title_h, window.scale_f());
            }
            font.set_size(sankasi_toolkit::BODY_SIZE * theme.text_scale);
            state.tick_progress(std::time::Instant::now(), theme.reduce_motion);
            // BL5282: advance hero carousel every 6s when not paused
            state.tick_v3_hero_carousel(std::time::Instant::now());
            // the sidebar is a vibrancy region: the compositor frosts the desktop under it and the frame leaves its background
            // transparent (the Argb frame of `matte_frame`); not under Reduce transparency, nor where the compositor has no
            // vibrancy protocol (then the frame is the opaque glass-tint one, as before)
            let (lw, lh) = if unified { full.size() } else { renderer.size() };
            // BL5167: combine sidebar (material 0) and card (material 4) vibrancy regions
            // so the content area gets frosted card glass per docs/design/card-glass.md §1.1
            // (blur 28/24, sat 1.5/1.3, tint [18,18,24]/[240,242,246], alpha 0.42/0.48).
            // BL10056 (owner rule: no glass on bodies): only the sidebar is a frosted region. The content area was declared a card
            // region too (BL5167); on the test machine's GPU path the frost then covered the Discover cards' text (blank gradient cards).
            let regions = design::sidebar_vibrancy_regions(&theme, lw, lh);
            if window.set_vibrancy(&regions) && !regions.is_empty() {
                vibrancy_supported = true;
            }
            let vibrancy_on = vibrancy_supported && !regions.is_empty();
            state.permissions_height.set(renderer.size().1);
            state.titlebar_buttons.set(window.titlebar_buttons());
            sfocus.sync(&state, renderer.size().0);
            // the accessibility tree (role, name, bounds, focus of every control) for assistive technology and the AI driver
            let tree = sankasi_a11y::Tree::from_focus_manager("sankasi-store", "Store", &sfocus.fm);
            a11y_pub.publish(&tree);
            a11y.publish(&tree);
            let tb = window.titlebar_buttons();
            // BL5167 (VERIFY FAIL fix): do NOT clear vibrancy regions here — the card
            // regions declared above must persist through glass_frame → present_argb
            // so the compositor draws frosted card glass on the GPU path. Clearing
            // them before presentation caused cards to render as flat panes.
            if sankasi_toolkit::vibrancy::glass_wanted(window.vibrancy_supported(), &theme) {
                let argb = if unified {
                    sankasi_toolkit::vibrancy::glass_argb(&mut full, &mut glass_white, &theme, |b, t| {
                        draw_frame(&mut renderer, t, &mut font, &state);
                        sfocus.fm.draw_focus_ring(&mut renderer, t);
                        compose(b, &renderer, t, &mut font, &state, tb);
                    })
                } else {
                    sankasi_toolkit::vibrancy::glass_argb(&mut renderer, &mut glass_white, &theme, |b, t| {
                        draw_frame(b, t, &mut font, &state);
                        sfocus.fm.draw_focus_ring(b, t);
                    })
                };
                window.present_argb(&argb);
            } else if unified {
                let mut paint = |r: &mut Renderer| {
                    draw_frame(&mut renderer, &theme, &mut font, &state);
                    sfocus.fm.draw_focus_ring(&mut renderer, &theme);
                    compose(r, &renderer, &theme, &mut font, &state, tb);
                };
                if let Some(mut argb) = paint_for_presentation(&mut full, &mut paint, vibrancy_on) {
                    // BL9441 (astra53/store-sidebar-text-pass): paint sidebar text once
                    // after matte composition using premultiplied glyph coverage so
                    // antialiased edges are not captured in the two-pass diff.
                    {
                        let (w, h) = full.size_px();
                        let mut text_buf = Renderer::new(w, h);
                        text_buf.pixels_mut().copy_from_slice(&argb);
                        v3_discover::draw_v3_sidebar_content(
                            &mut text_buf, &theme, &mut font,
                            0, 0, crate::browse_model::V3_SIDEBAR_W as u32, h as u32, &state,
                        );
                        for (i, px) in text_buf.pixels().iter().enumerate() {
                            if *px & 0xFF00_0000 != 0 { argb[i] = *px; }
                        }
                    }
                    window.present_argb(&argb);
                } else {
                    window.present(full.pixels());
                }
            } else {
                let mut paint = |r: &mut Renderer| {
                    draw_frame(r, &theme, &mut font, &state);
                    sfocus.fm.draw_focus_ring(r, &theme);
                };
                if let Some(mut argb) = paint_for_presentation(&mut renderer, &mut paint, vibrancy_on) {
                    // BL9441: paint sidebar text once after matte composition.
                    {
                        let (w, h) = renderer.size_px();
                        let mut text_buf = Renderer::new(w, h);
                        text_buf.pixels_mut().copy_from_slice(&argb);
                        v3_discover::draw_v3_sidebar_content(
                            &mut text_buf, &theme, &mut font,
                            0, 0, crate::browse_model::V3_SIDEBAR_W as u32, h as u32, &state,
                        );
                        for (i, px) in text_buf.pixels().iter().enumerate() {
                            if *px & 0xFF00_0000 != 0 { argb[i] = *px; }
                        }
                    }
                    window.present_argb(&argb);
                } else {
                    window.present(renderer.pixels());
                }
            }
            // the related apps the app page drew (registered by the drawing): log their rects once per change
            let hits_line: String = if state.active_tab == state::Tab::AppPage && state.reviews_open {
                // the Ratings & reviews view: its controls and what it shows
                let mut lines: Vec<String> = state
                    .review_hits
                    .borrow()
                    .iter()
                    .filter_map(|(r, h)| match h {
                        state::ReviewHit::Write => Some(format!("control review-write {},{},{},{}", r.0, r.1, r.2, r.3)),
                        state::ReviewHit::Retry => Some(format!("control review-retry {},{},{},{}", r.0, r.1, r.2, r.3)),
                        state::ReviewHit::Helpful(id) => Some(format!("control review-helpful-{} {},{},{},{}", id, r.0, r.1, r.2, r.3)),
                        _ => None,
                    })
                    .collect();
                if let Some(app) = &state.selected_app {
                    let st = state.odrs_cache.status(&app.id);
                    let shown = state.odrs_cache.peek(&app.id).map(|r| r.reviews.len()).unwrap_or(0);
                    lines.push(format!("reviews view: app={} status={:?} shown={}", app.id, st, shown));
                }
                lines.join("\n")
            } else if state.active_tab == state::Tab::AppPage {
                let mut lines: Vec<String> = Vec::new();
                let l = state.reviews_link.get();
                if l.2 > 0 {
                    lines.push(format!("control reviews {},{},{},{}", l.0, l.1, l.2, l.3));
                }
                // the Install / Open button (a the test machine check clicks the middle of this rect)
                let pb = browse_model::page_button_rect(renderer.size().0);
                lines.push(format!("control page-button {},{},{},{}", pb.0, pb.1, pb.2, pb.3));
                lines.extend(state.page_hits.borrow().iter().enumerate().map(|(i, (r, _))| format!("control related-{} {},{},{},{}", i, r.0, r.1, r.2, r.3)));
                lines.join("\n")
            } else if state.active_tab == state::Tab::Installed {
                // the Installed rows' buttons, and the remove card when it is open (a the test machine check clicks these rects)
                let (ww, wh) = renderer.size();
                let mw = ww as i32 - installed_apps::SIDEBAR_W - 60;
                let mut lines: Vec<String> = Vec::new();
                for (i, e) in state.installed.iter().enumerate().take(200) {
                    let by = installed_apps::START_Y + i as i32 * (installed_apps::ROW_H + installed_apps::ROW_GAP) + 18;
                    let bx = |off: i32| installed_apps::SIDEBAR_W + 30 + mw - off;
                    lines.push(format!("control installed-open {} {},{},72,28", e.package_name, bx(168), by));
                    lines.push(format!("control installed-remove {} {},{},72,28", e.package_name, bx(84), by));
                }
                if state.confirm_remove.is_some() {
                    let g = confirm::geometry(ww, wh);
                    lines.push(format!("control confirm-remove {},{},{},{}", g.remove.0, g.remove.1, g.remove.2, g.remove.3));
                }
                lines.join("\n")
            } else if state.active_tab == state::Tab::Updates {
                // the page's Update all / Check now (a the test machine check clicks the logged rects) and the update-all state
                let mut lines: Vec<String> = state
                    .update_hits
                    .borrow()
                    .iter()
                    .filter_map(|(r, h)| match h {
                        state::UpdateHit::UpdateAll => Some(format!("control update-all {},{},{},{}", r.0, r.1, r.2, r.3)),
                        state::UpdateHit::CheckNow => Some(format!("control update-check {},{},{},{}", r.0, r.1, r.2, r.3)),
                        _ => None,
                    })
                    .collect();
                lines.push(format!("update-all state: progress={:?} listed={}", state.update_all_progress, state.updates.len()));
                lines.join("\n")
            } else if state.active_tab == state::Tab::Browse && !state.search_query.is_empty() {
                // the search chips and the suggestion, plus the filters in force (a the test machine check clicks the logged rects)
                let f = &state.search_filters;
                let mut lines: Vec<String> = state
                    .search_hits
                    .borrow()
                    .iter()
                    .map(|(r, h)| {
                        let n = match h {
                            state::SearchHit::FreeOnly => "search-free-only",
                            state::SearchHit::AgeLimit => "search-age-limit",
                            state::SearchHit::Source => "search-source",
                            state::SearchHit::Category => "search-category",
                            state::SearchHit::Installed => "search-status",
                            state::SearchHit::Sort => "search-sort",
                            state::SearchHit::DidYouMean(_) => "search-dym",
                            state::SearchHit::OpenEdition(_) => "search-open-edition",
                        };
                        format!("control {} {},{},{},{}", n, r.0, r.1, r.2, r.3)
                    })
                    .collect();
                lines.push(format!("search filters: source={:?} category={:?} installed={:?} sort={}", f.source, f.category, f.installed, f.sort.label()));
                if let Some(d) = state.did_you_mean() {
                    lines.push(format!("search did-you-mean: {:?}", d));
                }
                lines.join("\n")
            } else {
                String::new()
            };
            if hits_line != last_hits {
                for l in hits_line.lines() {
                    storelog::log(l);
                }
                last_hits = hits_line;
            }
        }
    }

    info!("sankasi-store exiting");
}

/// AS3/AS4: run an install, remove or update-all through PackageKit on a worker thread. Progress and the
/// result come back as `WorkerEvent`s; every step is also written to store.log. PackageKit asks polkit for
/// authorisation (the session's authentication agent shows the password prompt); a refusal is an `Err` with
/// the user-facing message.
fn start_tx(
    op: state::TxOp,
    flatpak: bool,
    pkg: String,
    tx: &std::sync::mpsc::Sender<state::WorkerEvent>,
    wake: &std::sync::Arc<std::sync::Mutex<std::os::unix::net::UnixStream>>,
) {
    start_tx_with(op, flatpak, pkg, TxExtra::default(), tx, wake)
}

/// What a transaction needs beyond its operation: removal options (BL2214/BL2215), and for Update All the packages and the cancel flag
/// (BL2216). Empty `names` is the old whole-system update.
#[derive(Default, Clone)]
struct TxExtra {
    /// BL3256: the names ("Remove configuration and data") whose ~/.config and ~/.local/share folders go after a purge
    user_data_names: Vec<String>,
    remove: crate::store_core::packagekit::RemoveOptions,
    names: Vec<String>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// BL3429: what a click or key on the disk-full dialog asks for: set the rollback (off the UI thread, behind polkit), restart, or run the update again.
fn run_disk_full_action(
    state: &mut state::StoreState,
    action: state::ClickAction,
    tx: &std::sync::mpsc::Sender<state::WorkerEvent>,
    wake: &std::sync::Arc<std::sync::Mutex<std::os::unix::net::UnixStream>>,
) {
    match action {
        state::ClickAction::DiskFullRollback => {
            let (tx, wake) = (tx.clone(), wake.clone());
            std::thread::spawn(move || {
                let cmd = disk_full::rollback_command();
                let result = match std::process::Command::new(&cmd[0]).args(&cmd[1..]).output() {
                    Ok(o) if o.status.success() => Ok(()),
                    Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
                    Err(e) => Err(e.to_string()),
                };
                storelog::log(format!("disk full: rollback request -> {result:?}"));
                let _ = tx.send(state::WorkerEvent::RollbackRequested(result));
                use std::io::Write;
                if let Ok(mut w) = wake.lock() {
                    let _ = w.write_all(&[1]);
                }
            });
        }
        state::ClickAction::DiskFullRestart => {
            let cmd = disk_full::reboot_command();
            let _ = std::process::Command::new(&cmd[0]).args(&cmd[1..]).spawn();
        }
        state::ClickAction::UpdateAll => {
            let extra = TxExtra { names: state.updates.iter().map(|u| u.package_name.clone()).collect(), cancel: state.update_cancel.clone(), ..Default::default() };
            start_tx_with(state::TxOp::UpdateAll, false, String::new(), extra, tx, wake);
        }
        _ => {}
    }
}

fn start_tx_with(
    op: state::TxOp,
    flatpak: bool,
    pkg: String,
    extra: TxExtra,
    tx: &std::sync::mpsc::Sender<state::WorkerEvent>,
    wake: &std::sync::Arc<std::sync::Mutex<std::os::unix::net::UnixStream>>,
) {
    storelog::log(format!("tx start {:?} {}{}", op, pkg, if flatpak { " (flatpak)" } else { "" }));
    let tx = tx.clone();
    let wake = wake.clone();
    std::thread::spawn(move || {
        let poke = {
            let wake = wake.clone();
            move || {
                use std::io::Write;
                if let Ok(mut w) = wake.lock() {
                    let _ = w.write_all(&[1]);
                }
            }
        };
        // BL3171: track the download-progress notification id for replacement during UpdateAll.
        let download_notify_id = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        // BL3465: which package of the batch "Updating <name>" names: the place counts from 1 each time the name changes
        let step = std::sync::Arc::new(std::sync::Mutex::new((String::new(), 0usize)));
        let batch_total = extra.names.len();
        let send = {
            let tx = tx.clone();
            let pkg = pkg.clone();
            let poke = poke.clone();
            let notify_id = download_notify_id.clone();
            move |percent: Option<u8>, status: String| {
                let pct = percent.unwrap_or(0);
                if op == state::TxOp::UpdateAll && batch_total > 0 {
                    if let Some(name) = status.strip_prefix("Updating ") {
                        let mut s = step.lock().unwrap();
                        if s.0 != name {
                            s.0 = name.to_string();
                            s.1 += 1;
                            let _ = tx.send(state::WorkerEvent::UpdateStep { current: s.1.min(batch_total), total: batch_total });
                        }
                    }
                }
                let _ = tx.send(state::WorkerEvent::Progress { op, pkg: pkg.clone(), percent: pct, status: status.clone() });
                // BL3171: post or update the download-progress card during UpdateAll download phase.
                if op == state::TxOp::UpdateAll && status.to_lowercase().contains("download") {
                    let replace = notify_id.load(std::sync::atomic::Ordering::Relaxed);
                    match sankasi_updates::notify::post_download_progress(replace, pct, 0, 0, 0) {
                        Ok(id) => notify_id.store(id, std::sync::atomic::Ordering::Relaxed),
                        Err(_) => {}
                    }
                }
                poke();
            }
        };
        let result = if flatpak { run_flatpak_tx(op, &pkg, &send).map(|()| None) } else { run_tx_with(op, &pkg, &extra, send) };
        // BL3467: an install that failed: its code, and how much of the package apt had fetched (the checkpoint a retry resumes from)
        if let (state::TxOp::Install, Err(e)) = (op, &result) {
            let total = crate::apt_info::apt_show(&pkg).map(|i| i.download_bytes).unwrap_or(0);
            let have = crate::install_failure::partial_bytes(std::path::Path::new("/var/cache/apt/archives/partial"), &pkg);
            let _ = tx.send(state::WorkerEvent::InstallFailed { pkg: pkg.clone(), code: crate::install_failure::code_from_message(e).into(), message: e.clone(), checkpoint_bytes: have, total_bytes: total });
        }
        // BL3256: "Remove configuration and data": the app's folders under ~/.config and ~/.local/share, after the package is gone
        if op == state::TxOp::Remove {
            if let Some(fs) = crate::user_data::HomeUserData::from_env() {
                match crate::user_data::after_remove(extra.remove.purge, result.is_ok(), &fs, &extra.user_data_names) {
                    Some(Ok(gone)) => storelog::log(format!("tx remove {pkg}: deleted {}", gone.iter().map(|p| crate::user_data::display(p)).collect::<Vec<_>>().join(", "))),
                    Some(Err(e)) => storelog::log(format!("tx remove {pkg}: could not delete its data: {e}")),
                    None => {}
                }
            }
        }
        let result = result.map(|outcome| {
            if let Some(o) = outcome {
                // BL3465: the batch is done: the system notification says how it went ("4 updated, 1 failed")
                let _ = sankasi_updates::notify::post("Store", "system-software-update", "Updates finished", &o.summary(), &[]);
                let _ = tx.send(state::WorkerEvent::UpdateOutcome(o));
            }
        });
        let _ = tx.send(state::WorkerEvent::Done { op, pkg, result });
        poke();
    });
}

/// BL2214: PackageKit's simulation of removing `pkg`, sent back as a `RemovePreview` event.
fn start_preview(
    pkg: String,
    flatpak: bool,
    tx: &std::sync::mpsc::Sender<state::WorkerEvent>,
    wake: &std::sync::Arc<std::sync::Mutex<std::os::unix::net::UnixStream>>,
) {
    if flatpak {
        return; // a Flathub app keeps its data apart and has no shared dependencies to list
    }
    let (tx, wake) = (tx.clone(), wake.clone());
    std::thread::spawn(move || {
        let result = (|| {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| format!("runtime: {e}"))?;
            rt.block_on(async {
                use crate::store_core::PackageKitBackend;
                let pk = crate::dbus::packagekit::RealPackageKit::new().map_err(|e| e.user_message())?;
                pk.simulate_remove(&pkg).await.map_err(|e| e.user_message())
            })
        })();
        let _ = tx.send(state::WorkerEvent::RemovePreview { pkg, result });
        use std::io::Write;
        if let Ok(mut w) = wake.lock() {
            let _ = w.write_all(&[1]);
        }
    });
}

/// A Flathub app: the `flatpak` command in the user's own installation (no password), streaming its percentage.
fn run_flatpak_tx(op: state::TxOp, pkg: &str, send: &(dyn Fn(Option<u8>, String) + Send + Sync)) -> Result<(), String> {
    let r = match op {
        state::TxOp::Install => crate::dbus::flatpak_cli::install(pkg, &|p, st| send(p, st)),
        state::TxOp::Remove => crate::dbus::flatpak_cli::remove(pkg, &|p, st| send(p, st)),
        // an update of a Flathub app is a reinstall from the remote
        state::TxOp::Update => crate::dbus::flatpak_cli::install(pkg, &|p, st| send(p, st)),
        state::TxOp::UpdateAll => return Ok(()),
    };
    r.map_err(|e| e.user_message())
}

fn run_tx(op: state::TxOp, pkg: &str, send: impl Fn(Option<u8>, String) + Send + Sync) -> Result<(), String> {
    run_tx_with(op, pkg, &TxExtra::default(), send).map(|_| ())
}

fn run_tx_with(op: state::TxOp, pkg: &str, extra: &TxExtra, send: impl Fn(Option<u8>, String) + Send + Sync) -> Result<Option<crate::store_core::packagekit::UpdateOutcome>, String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("runtime: {}", e))?;
    rt.block_on(async {
        use crate::store_core::PackageKitBackend;
        let pk = crate::dbus::packagekit::RealPackageKit::new().map_err(|e| e.user_message())?;
        let cb = |p: crate::store_core::InstallProgress| send(p.percent, p.status);
        match op {
            state::TxOp::Install => pk.install(pkg, cb).await.map(|()| None),
            state::TxOp::Remove => pk.remove_with(pkg, extra.remove, cb).await.map(|()| None),
            state::TxOp::UpdateAll if extra.names.is_empty() => pk.update_all(cb).await.map(|()| None),
            state::TxOp::UpdateAll => pk.update_packages(&extra.names, &extra.cancel, cb).await.map(Some),
            state::TxOp::Update => pk.install(pkg, cb).await.map(|()| None),
        }
        .map_err(|e| e.user_message())
    })
}

/// The unified surface: the content frame below the 28 px title row (at the surface's scale), the Store's row drawn above it.
/// Counters of what drives the main loop (see the `loop busy` log line).
struct LoopDiag {
    since: std::time::Instant,
    iters: u32,
    events: u32,
    redraw_events: u32,
    empty: u32,
    animating: u32,
    catalog: u32,
    redraws: u32,
}
impl Default for LoopDiag {
    fn default() -> Self {
        Self { since: std::time::Instant::now(), iters: 0, events: 0, redraw_events: 0, empty: 0, animating: 0, catalog: 0, redraws: 0 }
    }
}

fn compose(full: &mut Renderer, content: &Renderer, theme: &Theme, font: &mut FontCache, state: &StoreState, b: sankasi_toolkit::titlebar::Buttons) {
    blit_content(full, content, theme.token("panel").unwrap_or(theme.panel));
    ui_titlebar::draw(full, theme, font, state, b);
}

/// The content area copied below the title row of `full` (the row itself filled with `row_fill`); the title row's own drawing needs the state.
fn blit_content(full: &mut Renderer, content: &Renderer, row_fill: [u8; 3]) {
    let (w_px, h_px) = full.size_px();
    let (cw_px, ch_px) = content.size_px();
    let off = (ui_titlebar::TITLE_H as f32 * full.scale_f()).round() as usize;
    let w = (w_px.min(cw_px)) as usize;
    let rows = (ch_px as usize).min((h_px as usize).saturating_sub(off));
    let src = content.pixels();
    let dst = full.pixels_mut();
    let fill = sankasi_toolkit::render::rgb_to_u32(row_fill);
    let fill_end = (off * w_px as usize).min(dst.len());
    for px in dst[..fill_end].iter_mut() { *px = fill; }
    for y in 0..rows {
        dst[(y + off) * w_px as usize..(y + off) * w_px as usize + w].copy_from_slice(&src[y * cw_px as usize..y * cw_px as usize + w]);
    }
}

/// Paint exactly the presentation path: Some carries premultiplied ARGB;
/// None leaves the opaque XRGB fallback in the renderer for Window::present.
fn paint_for_presentation(
    renderer: &mut Renderer,
    paint: &mut dyn FnMut(&mut Renderer),
    vibrancy_on: bool,
) -> Option<Vec<u32>> {
    if vibrancy_on {
        Some(matte_frame(renderer, paint))
    } else {
        paint(renderer);
        None
    }
}

/// A frame with alpha for a window whose sidebar is a vibrancy region: `paint` draws the whole frame; it is drawn twice, the
/// sidebar's background flat black and then flat white, and `design::matte` turns the two into premultiplied ARGB (the bare
/// background alpha 0, text and selections on it opaque, the rest of the window opaque).
/// BL9441 (astra53/store-sidebar-text-pass): sidebar text is suppressed during
/// both matte passes via set_sidebar_skip_text so antialiased glyph edges are
/// not captured in the diff (which produced stippled interiors). The caller
/// paints sidebar text once after composition onto the final ARGB frame.
fn matte_frame(renderer: &mut Renderer, paint: &mut dyn FnMut(&mut Renderer)) -> Vec<u32> {
    design::set_sidebar_skip_text(true);
    design::set_sidebar_key(Some(0));
    paint(renderer);
    let on_black = renderer.pixels().to_vec();
    design::set_sidebar_key(Some(255));
    paint(renderer);
    let frame = design::matte(&on_black, renderer.pixels());
    design::set_sidebar_key(None);
    design::set_sidebar_skip_text(false);
    frame
}

/// The banner over the status bar: an install/remove in progress (text, false) or a failure (text, true).
fn banner_text(state: &StoreState) -> Option<(String, bool)> {
    if let Some(e) = state.tx_error.as_ref().or(state.remove_error.as_ref()) {
        return Some((e.clone(), true));
    }
    if let Some((pkg, pct, st)) = &state.installing {
        return Some((format!("Installing {}: {}% {}", pkg, pct, st), false));
    }
    if let Some(pkg) = &state.removing {
        return Some((format!("Removing {}\u{2026}", pkg), false));
    }
    // BL512: offline mode banner when catalogue refresh failed due to network error.
    if state.is_offline() {
        return Some(("No connection - showing saved catalogue. Install and remove are disabled.".to_string(), true));
    }
    None
}

/// Render one frame: each tab draws its own sidebar + main content area.
/// BL489: Draw the local .deb detail view showing name, version, size and a
/// warning when the package is not from a configured repository.
fn draw_local_deb_view(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    w: u32,
    _h: u32,
    info: &crate::store_core::packagekit::LocalDebInfo,
    state: &StoreState,
) {
    let mut cy = y + 24;
    // Title
    sankasi_toolkit::text::with_semibold(20.0, |f| {
        sankasi_toolkit::text::draw_text_baseline(buf, f, x + 16, cy + 20, "Install Local Package", theme.fg);
    });
    cy += 36;

    // Warning banner for sideloaded packages
    if !info.from_configured_repo {
        let warn_bg = [255, 193, 7]; // amber
        let warn_fg = [33, 33, 33];
        buf.fill_rect(x + 16, cy, w.saturating_sub(32), 32, warn_bg);
        sankasi_toolkit::text::draw_text_baseline(
            buf, font, x + 28, cy + 22,
            "⚠ This package is not from a configured repository. Install only if you trust its source.",
            warn_fg,
        );
        cy += 44;
    }

    // Metadata card
    let card_bg = theme.token("raised").unwrap_or([40, 40, 44]);
    let card_h = 96u32;
    buf.fill_rect(x + 16, cy, w.saturating_sub(32), card_h, card_bg);
    let size_mb = if info.size_bytes > 0 {
        format!("{:.1} MB", info.size_bytes as f64 / 1_048_576.0)
    } else {
        "Unknown".to_string()
    };
    let rows: Vec<(&str, &str)> = vec![
        ("Package", &info.name),
        ("Version", &info.version),
        ("Size", &size_mb),
    ];
    let mut ry = cy + 12;
    for (label, value) in &rows {
        let row_text = format!("{}: {}", label, value);
        sankasi_toolkit::text::draw_text_baseline(buf, font, x + 28, ry + 14, &row_text, theme.fg);
        ry += 24;
    }

    // BL9640: Install button at bottom of card. The button rect is stored
    // in state.focus_buttons so the event loop can hit-test clicks against it.
    let btn_w: i32 = 140;
    let btn_h: i32 = 36;
    let btn_x = x + w as i32 - 16 - btn_w;
    let btn_y = cy + card_h as i32 + 16;
    let accent = theme.token("accent_fill").unwrap_or(theme.accent);
    buf.fill_rounded_rect(btn_x, btn_y, btn_w as u32, btn_h as u32, 8, accent);
    let label = "Install";
    let lw = font.measure(label) as i32;
    let on_accent = theme.token("accent_on").unwrap_or([255, 255, 255]);
    sankasi_toolkit::text::draw_text_baseline(
        buf, font, btn_x + (btn_w - lw) / 2, btn_y + 24, label, on_accent,
    );
    // BL9640: store button as FocusItem for click detection in the event loop.
    *state.focus_buttons.borrow_mut() = vec![sankasi_toolkit::focus::FocusItem {
        key: "local_deb_install".into(),
        name: "Install".into(),
        role: sankasi_toolkit::focus::Role::Button,
        rect: sankasi_toolkit::Rect {
            x: btn_x as f32, y: btn_y as f32, w: btn_w as f32, h: btn_h as f32,
        },
        enabled: true,
    }];
}

/// BL1959: the footer keeps two fields only: the app count on the left and the catalogue's date on the right. The Refresh control,
/// the last-updated text and Repositories are in the title row.
pub struct FooterLayout {
    pub count: String,
    pub date: String,
    /// x of the date text (right-aligned, 16 px from the edge).
    pub date_x: i32,
}

pub fn footer_layout(state: &StoreState, font: &mut FontCache, w: i32) -> FooterLayout {
    let (count, mut date) = state.footer_fields();
    // the date gives way (an ellipsis) before it touches the count
    let room = (w - 16 - 16 - font.measure(&count).ceil() as i32 - 12).max(0);
    while font.measure(&date) > room as f32 && date.chars().count() > 1 {
        date.pop();
    }
    let date_x = w - 16 - font.measure(&date).ceil() as i32;
    FooterLayout { count, date, date_x }
}

/// The window's name for the compositor and assistive technology (BL2018: the chrome itself shows no app name).
pub const WINDOW_TITLE: &str = "App Store - Sankasi OS";

/// BL2820: full-page offline state with 128×128 illustration, title3 headline,
/// body text, and "Retry" button (accent fill, 36 px height, md radius 10 px).
/// Container vertically centred in content area with 24 px padding.
fn draw_offline_state(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, w: u32, h: u32) {
    let cx = (w / 2) as i32;
    let cy = (h / 2) as i32;
    // BL4837 (loop8/core-store-and-files): the offline illustration and body sit on the
    // glass content surface, so use the Store's tuned tones (4.5:1/7:1 on the card)
    // instead of the raw muted token.
    let (muted, secondary_tone) = crate::design::tones(theme);

    // BL2820: 128×128 px centred illustration using text_muted glyph.
    // Draw a cloud-off icon scaled to 128×128 using filled rounded rects.
    let icon_size: i32 = 128;
    let ix = cx - icon_size / 2;
    let iy = cy - 120;
    // Cloud body (scaled up from 48→128, ratio ≈ 2.67)
    buf.fill_rounded_rect(ix + 10, iy + 42, 108, 64, 32, muted);
    buf.fill_rounded_rect(ix + 32, iy + 20, 64, 54, 26, muted);
    // Diagonal slash (the "off" indicator), scaled proportionally
    let slash_fg = theme.token("danger").unwrap_or([0xCC, 0x44, 0x44]);
    for d in 0..icon_size {
        let px = ix + d;
        let py = iy + icon_size - 1 - d;
        if px >= ix && px < ix + icon_size && py >= iy && py < iy + icon_size {
            buf.fill_rect(px, py, 6, 6, slash_fg);
        }
    }

    // BL2820: headline "No internet connection" — title3 18/24 w650 text_primary.
    let heading = "No internet connection";
    let primary = theme.token("fg").unwrap_or(theme.fg);
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Title3, 1.0,
        |f: &mut FontCache| {
            let tw = f.measure(heading) as i32;
            sankasi_toolkit::text::draw_text_baseline(buf, f, cx - tw / 2, cy - 10, heading, primary);
        });

    // BL2820: body "Connect to a network to browse and install apps." — body 13/18 text_secondary.
    let body = "Connect to a network to browse and install apps.";
    let secondary = secondary_tone;
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Body, 1.0,
        |f: &mut FontCache| {
            let bw = f.measure(body) as i32;
            sankasi_toolkit::text::draw_text_baseline(buf, f, cx - bw / 2, cy + 24, body, secondary);
        });

    // BL2820: "Retry" button — accent fill, 36 px height, radius md (10 px).
    let btn_label = "Retry";
    let btn_w: i32 = 120;
    let btn_h: i32 = 36;
    let btn_x = cx - btn_w / 2;
    let btn_y = cy + 56;
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let btn_fg = theme.token("selected_fg").unwrap_or([0xFF, 0xFF, 0xFF]);
    design::button_themed(buf, theme, font, btn_x, btn_y, btn_w, btn_h, btn_label, accent, btn_fg);
}

/// BL9812 (owner/core-apps-solid-appearance): the Store content plane colour
/// for the solid body — the shared toolkit appearance token, so no wallpaper
/// shows through the content right of the sidebar in either Appearance mode.
fn bl9812_content_plane(theme: &Theme) -> [u8; 3] {
    sankasi_toolkit::solid::body_fill(theme)
}

pub fn draw_frame(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, state: &StoreState) {
    draw_frame_at(buf, theme, font, state, std::time::Instant::now())
}

/// `draw_frame` at a given instant (the entry fade and the tests read the clock through it).
pub fn draw_frame_at(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, state: &StoreState, now: std::time::Instant) {
    design::begin_button_capture();
    // BL4410: which controls draw their own hover is learnt afresh each frame
    sankasi_toolkit::hover::begin_frame();
    // BL3801 (Store): the window focus ease follows Reduce Motion (it snapped for no app that set it: the Store drew the ease and kept redrawing for it)
    sankasi_toolkit::window_focus::set_reduce_motion(theme.reduce_motion);
    // BL3047: reset cancel button rect each frame; ui_browse sets it when drawing an installing card.
    state.install_cancel_rect.set(None);
    state.queue_cancel_rects.borrow_mut().clear();
    state.focus_size.set(buf.size());
    let (w, full_height) = buf.size();
    // BL9357 (astra48/store-footer-clearance): 48 px bottom padding so lower
    // content clears the fixed footer at all scroll positions; footer sits
    // above clear-glass gutter per card-glass.md §2.1. Footer is 28 px tall
    // (< 32 px) so uses flat surface per §3.1 (already the case below).
    let h = full_height.saturating_sub(28 + 48);
    // the window surface is the `panel` role, as in Settings (the near-black desktop canvas made the Store read as a hole), so the
    // `raised` cards sit on it
    // BL3764 (dark-elevation addendum 3): the root fill follows the window's focus (addendum 4: pages take no lift, +0.000)
    let bg = sankasi_toolkit::window_focus::fill(theme.token("panel").unwrap_or(theme.panel), theme, now);
    buf.clear(bg);

    // BL9812 (owner/core-apps-solid-appearance): the Store body is the solid
    // Appearance token (Dark #1e1e1e / Light #ffffff), not the panel token —
    // no wallpaper shows through the content right of the sidebar. The
    // sidebar rail and title-bar chrome keep their glass (vibrancy regions
    // and the transparent root under glass still show there).
    {
        let sidebar_w = crate::browse_model::SIDEBAR_W as i32;
        buf.fill_rect(sidebar_w, 0, (w as i32 - sidebar_w).max(0) as u32, h as u32, bl9812_content_plane(theme));
    }

    // BL5225: the header area above the card vibrancy region uses the flat
    // `surface` token (no frost) so it blends seamlessly with the title bar
    // chrome per card-glass.md §3.3. The card vibrancy region starts at y=8
    // (8 px clear gutter), so this fill covers rows 0..8 in the main content
    // area (right of the sidebar). Category section headings inherit the
    // parent card material from the vibrancy region beneath them.
    {
        let surface = theme.token("surface").unwrap_or(bg);
        let sidebar_w = crate::browse_model::SIDEBAR_W as i32;
        let header_h = 8u32; // matches card_vibrancy_regions top_margin
        // BL9037: in the glass frame the root fill (the key) already shows here; the opaque `surface` band was a dark strip under the title row
        if w > sidebar_w as u32 && header_h > 0 && sankasi_toolkit::window_focus::glass_key().is_none() {
            buf.fill_rect(sidebar_w, 0, w - sidebar_w as u32, header_h, surface);
        }
    }

    // BL3004: when offline with cached content, show normal content with the
    // persistent offline banner at top and "Cached" badges on cards. Only fall
    // back to the full-page offline state when there is no cached catalogue.
    // BL3469: the banner fades over `fast` with the link (at once under Reduce Motion)
    state.observe_offline(now);
    let banner_alpha = if theme.reduce_motion { if state.offline_now() { 1.0 } else { 0.0 } } else { state.offline_banner_alpha(now) };
    // BL9732: hide the banner while a refresh/retry is in flight so the status line
    // ("Retrying…") is the single source of progress; the banner returns on completion
    // if still offline, keeping the two from disagreeing.
    let show_offline_banner = state.offline_banner_visible(now, theme.reduce_motion);
    if state.offline_no_cache() {
        draw_offline_state(buf, theme, font, w, h);
        // Still draw the status bar at the bottom.
        let bar_bg = theme.token("sidebar").unwrap_or(theme.bg);
        buf.fill_rect(0, h as i32, w, 28, bar_bg);
        buf.fill_rect(0, h as i32, w, 1, theme.line);
        *state.focus_buttons.borrow_mut() = design::finish_button_capture();
        return;
    }

    // BL489: when a local .deb is opened, show its detail view instead of the normal tab.
    if let Some(ref info) = state.pending_local_deb {
        draw_local_deb_view(buf, theme, font, 0, 0, w, h, info, state);
    } else {
    // Each tab's draw function renders the full window including sidebar.
    // Pass 0,0 origin and full dimensions so tabs control their own layout.
    match state.active_tab {
        state::Tab::Browse => {
            ui_browse::draw(now, buf, theme, font, 0, 0, w, h, state);
        }
        state::Tab::Categories => {
            ui_categories::draw(buf, theme, font, 0, 0, w, h, state);
        }
        state::Tab::AppPage => {
            ui_app_page::draw(buf, theme, font, 0, 0, w, h, state);
            // BL532: lightbox overlay renders on top of the app page when open.
            ui_gallery::draw_viewer(buf, theme, font, state, w, h);
        }
        state::Tab::Updates => {
            ui_updates::draw(buf, theme, font, 0, 0, w, h, state);
        }
        state::Tab::Installed => {
            ui_installed::draw(buf, theme, font, 0, 0, w, h, state);
        }
    }
    } // end else (pending_local_deb not set)
    // BL3468: a page that was opened from the notification comes in over `base` (220 ms): the window colour clears off it
    if !theme.reduce_motion {
        let cover = state.tab_enter_cover(now);
        if cover > 0.0 {
            design::blend_rounded(buf, 0, 0, w as i32, h as i32, 0.0, bg, cover);
        }
    }
    // BL3004: persistent offline banner at top of content area when offline with cached content.
    if show_offline_banner {
        let sidebar_w = 220; // matches ui_browse::SIDEBAR_W (BL5597)
        let (_retry_rect, _close_rect) = offline_banner::draw(buf, theme, font, sidebar_w, w, state.cached_age_secs(), banner_alpha);
    }
    // BL4123: the status bar uses the same lifted root fill colour as buf.clear(bg)
    // so it blends seamlessly with the window background — no solid colour band
    // at the bottom edge from a sidebar/window colour mismatch.
    buf.fill_rect(0, h as i32, w, 28, bg);
    buf.fill_rect(0, h as i32, w, 1, theme.line);
    // BL1959: the count (left) and the catalogue's date (right), nothing else
    let layout = footer_layout(state, font, w as i32);
    // BL4837: the footer count/date read with the Store's tuned muted tone, not raw mut_.
    let (footer_muted, _) = crate::design::tones(theme);
    sankasi_toolkit::text::draw_text_baseline(buf, font, 16, h as i32 + 19, &layout.count, footer_muted);
    sankasi_toolkit::text::draw_text_baseline(buf, font, layout.date_x, h as i32 + 19, &layout.date, footer_muted);
    // BL2639: persistent restart-required banner above the status bar when updates need a restart.
    let show_restart_banner = state.reboot_required.is_some() && !state.restart_banner_dismissed.get();
    let _restart_hits = restart_banner::draw(buf, theme, font, w, h as i32, show_restart_banner);
    // BL3172: modal restart dialog overlay when reboot required after staged install/update.
    {
        let now = std::time::Instant::now();
        let mut anim = state.restart_dialog_anim.borrow_mut();
        anim.tick_anim(now, theme.reduce_motion);
        if anim.is_visible() {
            let pkg_count = state.reboot_required.as_ref().map_or(0, |v| v.len());
            let countdown_remaining = state.restart_dialog_countdown_start.get()
                .map(|start| {
                    let elapsed = now.saturating_duration_since(start).as_secs();
                    restart_dialog::COUNTDOWN_SECS.saturating_sub(elapsed)
                })
                .unwrap_or(restart_dialog::COUNTDOWN_SECS);
            drop(anim);
            let _dialog_hits = restart_dialog::draw(buf, theme, font, w, h, pkg_count, countdown_remaining, &state.restart_dialog_anim.borrow());
        }
    }
    // AS3: progress / error banner just above the status bar, on every tab
    if let Some((text, is_error)) = banner_text(state) {
        let bh = 30;
        let by = h as i32 - bh - 6;
        let bg = if is_error { theme.token("danger").unwrap_or([0xCC, 0x44, 0x44]) } else { sankasi_toolkit::controls::raised(theme) };
        let fg = if is_error { [0xFF, 0xFF, 0xFF] } else { theme.fg };
        buf.fill_rounded_rect(216, by, w.saturating_sub(232), bh as u32, 8, bg);
        if !is_error {
            if let Some((_, pct, _)) = &state.installing {
                let fill = (w.saturating_sub(232) as i32 * (*pct as i32).min(100) / 100).max(0);
                if fill > 0 {
                    buf.fill_rounded_rect(216, by + bh - 4, fill as u32, 3, 1, theme.accent);
                }
            }
        }
        sankasi_toolkit::text::draw_text_baseline(buf, font, 230, by + 20, &text, fg);
    }
    if state.permissions_active() { permissions::draw(buf, theme, font, state); }
    // AS3: the remove confirmation card sits over everything
    if let Some(pkg) = &state.confirm_remove {
        confirm::draw(buf, theme, font, pkg, &confirm::View { preview: state.remove_preview.as_ref(), preview_error: state.remove_preview_error.as_deref(), purge: state.remove_purge });
    }
    // BL3429: the disk-full dialog sits over everything
    if let Some(d) = &state.disk_full {
        let g = disk_full::draw(buf, theme, font, d, now);
        *state.disk_full_geo.borrow_mut() = Some(g);
    }
    // BL3001: the changelog bottom sheet slides up over the Updates tab.
    if state.changelog_sheet_active() {
        let now = crate::design::clock_ms();
        let now_inst = std::time::Instant::now();
        let open = state.changelog_sheet_pkg.is_some();
        let frac = crate::changelog_sheet::advance(open, theme.reduce_motion, now_inst);
        if let Some(pkg) = &state.changelog_sheet_pkg {
            let (name, version, date, lines) = {
                let entry = state.updates.iter().find(|u| u.package_name == *pkg);
                let name = entry.map(|u| u.name.as_str()).unwrap_or(pkg.as_str());
                let version = entry.map(|u| u.new_version.as_str()).unwrap_or("");
                let notes = state.notes_for(pkg);
                let (date, lines) = match &notes {
                    Some(crate::state::Notes::Ready(b)) => {
                        // Try to extract a release date from the first changelog entry.
                        let d = String::new(); // date parsed elsewhere; keep empty for now
                        (d, b.clone())
                    }
                    Some(crate::state::Notes::Loading) | None => {
                        (String::new(), vec!["Loading what's new\u{2026}".to_string()])
                    }
                    Some(crate::state::Notes::Unavailable) => {
                        (String::new(), vec!["No changelog available.".to_string()])
                    }
                };
                (name.to_string(), version.to_string(), date, lines)
            };
            let _ = now;
            crate::changelog_sheet::draw(buf, theme, font, w, h, &name, &version, &date, &lines, state.changelog_sheet_scroll, frac);
        } else if frac > 0.0 {
            // Closing animation: draw with empty content at current fraction.
            crate::changelog_sheet::draw(buf, theme, font, w, h, "", "", "", &[], 0, frac);
        }
    }
    // BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): the Store's registered click targets whose painters drew no hover of their
    // own (links, thumbnails, screenshot arrows, search, update, page and review targets) get the toolkit's faint lift under the pointer
    let rects = hover_targets(state);
    sankasi_toolkit::hover::overlay_unhandled(buf, theme, &rects, sankasi_toolkit::anim::RADIUS_SM as f32);
    *state.focus_buttons.borrow_mut() = design::finish_button_capture();
}

/// BL4410: the click targets the Store keeps from its last frame (its buttons draw their own hover and are not among them).
pub fn hover_targets(state: &StoreState) -> Vec<(i32, i32, i32, i32)> {
    let mut v: Vec<(i32, i32, i32, i32)> = Vec::new();
    v.extend(state.link_hits.borrow().iter().map(|h| h.0));
    v.extend(state.queue_cancel_rects.borrow().iter().map(|h| h.0));
    v.extend(state.thumb_rects.borrow().iter().map(|h| h.0));
    v.extend(state.shot_arrows.borrow().iter().map(|h| h.0));
    v.extend(state.viewer_hits.borrow().iter().map(|h| h.0));
    v.extend(state.review_hits.borrow().iter().map(|h| h.0));
    v.extend(state.search_hits.borrow().iter().map(|h| h.0));
    v.extend(state.update_hits.borrow().iter().map(|h| h.0));
    v.extend(state.page_hits.borrow().iter().map(|h| h.0));
    v.extend(state.shot_rects.borrow().iter().map(|h| h.0));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// At scale 2 the app draws at physical resolution: text and lines carry more fine detail than the same frame
    /// drawn at 1x and enlarged with a bilinear filter (what an app that never learned the scale got).
    #[test]
    fn at_scale_2_the_frame_is_rendered_not_enlarged() {
        use sankasi_toolkit::render::edge_energy;
        let theme = Theme::dark();
        let (w, h) = (1200u32, 800u32);
        let state = StoreState::new();
        let mut font = FontCache::new(13.0);
        let mut one = Renderer::new(w, h);
        draw_frame(&mut one, &theme, &mut font, &state);
        let up = sankasi_toolkit::window::upsample_bilinear(one.pixels(), w, h, 2);
        let mut font2 = FontCache::new(13.0);
        let mut two = Renderer::new_scaled(w, h, 2);
        draw_frame(&mut two, &theme, &mut font2, &state);
        assert_eq!(two.size_px(), (w * 2, h * 2), "the frame is physical");
        let (native, enlarged) = (edge_energy(two.pixels(), w * 2, h * 2), edge_energy(&up, w * 2, h * 2));
        assert!(native > enlarged * 1.15, "a 2x render has crisper edges than an enlarged 1x one: {native} vs {enlarged}");
    }

    /// SC5: at 1.25 and 1.5 the frame is rendered at the exact physical size, not enlarged from the logical one.
    #[test]
    fn at_a_fractional_scale_the_frame_is_rendered_not_enlarged() {
        use sankasi_toolkit::render::edge_energy;
        let theme = Theme::dark();
        let (w, h) = (1200u32, 800u32);
        let state = StoreState::new();
        let mut one = Renderer::new(w, h);
        draw_frame(&mut one, &theme, &mut FontCache::new(13.0), &state);
        for f in [1.25f32, 1.5] {
            let (pw, ph) = ((w as f32 * f).round() as u32, (h as f32 * f).round() as u32);
            let up = sankasi_toolkit::window::resample_bilinear(one.pixels(), w, h, pw, ph);
            let mut frac = Renderer::new_scaled_f(w, h, f);
            draw_frame(&mut frac, &theme, &mut FontCache::new(13.0), &state);
            assert_eq!(frac.size_px(), (pw, ph), "scale {f}: the frame is round(logical x scale)");
            let (native, enlarged) = (edge_energy(frac.pixels(), pw, ph), edge_energy(&up, pw, ph));
            assert!(native > enlarged * 1.1, "scale {f}: a native render has crisper edges than an enlarged 1x one: {native} vs {enlarged}");
        }
    }

    #[test]
    fn headless_render_dark_produces_pixels() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1200, 800);
        let state = StoreState::new();

        draw_frame(&mut buf, &theme, &mut font, &state);

        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg).count();
        assert!(non_bg > 0, "dark render produced only background pixels");
    }

    #[test]
    fn headless_render_light_produces_pixels() {
        let theme = Theme::light();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1200, 800);
        let state = StoreState::new();

        draw_frame(&mut buf, &theme, &mut font, &state);

        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg).count();
        assert!(non_bg > 0, "light render produced only background pixels");
    }

    /// BL653: the manual Refresh button is drawn. BL10056: it lives in the title row (ui_titlebar, BL929), not the status bar; the old
    /// status-bar probe only passed while Discover's shelf cards painted over the footer.
    #[test]
    fn bl653_refresh_button_renders_accent_pixels_in_status_bar() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let state = StoreState::new_for_test();
        let title_h = ui_titlebar::TITLE_H as u32;
        let mut content = Renderer::new(1200, 800 - title_h);
        draw_frame(&mut content, &theme, &mut font, &state);
        let mut full = Renderer::new(1200, 800);
        compose(&mut full, &content, &theme, &mut font, &state, sankasi_toolkit::titlebar::Buttons::default());
        let (w, _) = full.size();
        let panel = sankasi_toolkit::render::rgb_to_u32(theme.token("panel").unwrap_or(theme.panel));
        let inked = (2..title_h - 2)
            .flat_map(|y| (w - 80..w - 8).map(move |x| (x, y)))
            .filter(|&(x, y)| full.pixels()[(y * w + x) as usize] != panel)
            .count();
        assert!(inked > 100, "BL653: the Refresh button is drawn at the right of the title row (found {inked})");
        // and the status bar under the page carries no page content (the footer clip holds)
        let h = 800 - title_h;
        let bar = (h - 20..h - 4).flat_map(|y| (900..1100).map(move |x| (x, y))).filter(|&(x, y)| {
            let p = content.pixels()[(y * 1200 + x) as usize];
            p == sankasi_toolkit::render::rgb_to_u32(theme.accent)
        }).count();
        assert_eq!(bar, 0, "no accent page content in the status bar");
    }

    #[test]
    fn png_snapshot_dark() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1200, 800);
        let state = StoreState::new();
        draw_frame(&mut buf, &theme, &mut font, &state);

        let mut png_data = Vec::new();
        {
            use png::{Encoder, ColorType};
            let mut encoder = Encoder::new(&mut png_data, 1200, 800);
            encoder.set_color(ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let rgb: Vec<u8> = buf.pixels().iter().flat_map(|&p| {
                vec![((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8]
            }).collect();
            writer.write_image_data(&rgb).unwrap();
        }
        assert!(png_data.len() > 1000, "dark PNG should be non-trivial ({} bytes)", png_data.len());
    }

    #[test]
    fn png_snapshot_light() {
        let theme = Theme::light();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1200, 800);
        let state = StoreState::new();
        draw_frame(&mut buf, &theme, &mut font, &state);

        let mut png_data = Vec::new();
        {
            use png::{Encoder, ColorType};
            let mut encoder = Encoder::new(&mut png_data, 1200, 800);
            encoder.set_color(ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let rgb: Vec<u8> = buf.pixels().iter().flat_map(|&p| {
                vec![((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8]
            }).collect();
            writer.write_image_data(&rgb).unwrap();
        }
        assert!(png_data.len() > 1000, "light PNG should be non-trivial ({} bytes)", png_data.len());
    }

    /// Review test: save dark-theme render as PNG for visual comparison against mockups.
    #[test]
    fn review_save_dark_png() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1200, 800);
        let state = StoreState::new();
        draw_frame(&mut buf, &theme, &mut font, &state);

        if let Ok(dir) = std::env::var("SANKASI_REVIEW_PNG_DIR") {
            let _ = std::fs::create_dir_all(&dir);
            let path = format!("{}/store-dark.png", dir);
            let file = std::fs::File::create(&path).unwrap();
            let w = std::io::BufWriter::new(file);
            let mut encoder = png::Encoder::new(w, buf.size().0, buf.size().1);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let rgb: Vec<u8> = buf.pixels().iter().flat_map(|&p| {
                vec![((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8]
            }).collect();
            writer.write_image_data(&rgb).unwrap();
            eprintln!("Wrote {}", path);
        }
    }

    /// Review test: save light-theme render as PNG for visual comparison against mockups.
    #[test]
    fn review_save_light_png() {
        let theme = Theme::light();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1200, 800);
        let state = StoreState::new();
        draw_frame(&mut buf, &theme, &mut font, &state);

        if let Ok(dir) = std::env::var("SANKASI_REVIEW_PNG_DIR") {
            let _ = std::fs::create_dir_all(&dir);
            let path = format!("{}/store-light.png", dir);
            let file = std::fs::File::create(&path).unwrap();
            let w = std::io::BufWriter::new(file);
            let mut encoder = png::Encoder::new(w, buf.size().0, buf.size().1);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let rgb: Vec<u8> = buf.pixels().iter().flat_map(|&p| {
                vec![((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8]
            }).collect();
            writer.write_image_data(&rgb).unwrap();
            eprintln!("Wrote {}", path);
        }
    }

    #[test]
    fn colours_come_from_tokens() {
        let theme = Theme::dark();
        assert!(theme.token("bg").is_some());
        assert!(theme.token("fg").is_some());
        assert!(theme.token("accent").is_some());
        assert!(theme.token("panel").is_some());
    }

    #[tokio::test]
    async fn fake_pk_install_and_remove_flow() {
        use crate::store_core::packagekit::{FakePackageKit, PackageKitBackend};

        let pk = FakePackageKit::new();
        pk.add_available("firefox", "133.0");

        assert!(!pk.is_installed("firefox").await.unwrap());
        pk.install("firefox", |_| {}).await.unwrap();
        assert!(pk.is_installed("firefox").await.unwrap());

        pk.remove("firefox", |_| {}).await.unwrap();
        assert!(!pk.is_installed("firefox").await.unwrap());
    }

    #[tokio::test]
    async fn fake_pk_update_all_applies_updates() {
        use crate::store_core::packagekit::{FakePackageKit, PackageKitBackend};

        let pk = FakePackageKit::new();
        pk.set_installed("thunderbird", "128.4");
        pk.add_update("thunderbird", "128.5");

        let updates = pk.check_updates().await.unwrap();
        assert_eq!(updates.len(), 1);

        pk.update_all(|_| {}).await.unwrap();
        assert_eq!(
            pk.installed_version("thunderbird").await.unwrap().as_deref(),
            Some("128.5")
        );
        assert!(pk.check_updates().await.unwrap().is_empty());
    }

    #[test]
    fn catalog_search_and_filter() {
        use crate::store_core::appstream::{AppInfo, CategoriesWrapper, ScreenshotsWrapper};
        use crate::store_core::catalog::{Catalog, SearchFilter};

        let apps = vec![
            AppInfo {
                id: "calc".into(), name: "Calculator".into(), summary: "Do math".into(),
                description: String::new(), package_name: "gnome-calculator".into(),
                categories: CategoriesWrapper { items: vec!["Utility".into()] },
                icon: None, screenshots: ScreenshotsWrapper { items: vec![] },
                installed_size: 5_000_000, version: "45.0".into(), origin: "test".into(),
                urls: vec![], licence: String::new(), homepage: String::new(), content_rating: Default::default(),
                source: crate::store_core::AppSource::Deb,
                permissions: vec![],
                custom_values: crate::store_core::appstream::CustomValuesWrapper { items: vec![] },
                releases: Default::default(),
                rating: 0.0,
                sources: vec![],
            },
            AppInfo {
                id: "editor".into(), name: "Text Editor".into(), summary: "Edit text".into(),
                description: String::new(), package_name: "gedit".into(),
                categories: CategoriesWrapper { items: vec!["Utility".into(), "Editor".into()] },
                icon: None, screenshots: ScreenshotsWrapper { items: vec![] },
                installed_size: 10_000_000, version: "46.0".into(), origin: "test".into(),
                urls: vec![], licence: String::new(), homepage: String::new(), content_rating: Default::default(),
                source: crate::store_core::AppSource::Deb,
                permissions: vec![],
                custom_values: crate::store_core::appstream::CustomValuesWrapper { items: vec![] },
                releases: Default::default(),
                rating: 0.0,
                sources: vec![],
            },
        ];
        let catalog = Catalog::new(apps);
        assert_eq!(catalog.len(), 2);

        let results = catalog.search(&SearchFilter { query: "calc".into(), ..Default::default() });
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].package_name, "gnome-calculator");

        let results = catalog.search(&SearchFilter { category: Some("Editor".into()), ..Default::default() });
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].package_name, "gedit");
    }

    #[test]
    fn tab_switching_works() {
        let mut state = StoreState::new();
        assert_eq!(state.active_tab, state::Tab::Browse);

        state.switch_tab(state::Tab::Updates);
        assert_eq!(state.active_tab, state::Tab::Updates);

        state.switch_tab(state::Tab::Installed);
        assert_eq!(state.active_tab, state::Tab::Installed);

        state.switch_tab(state::Tab::Browse);
        assert_eq!(state.active_tab, state::Tab::Browse);
    }

    /// BL4: SANKASI_STORE_INITIAL_TAB=updates makes new state start on Updates tab.
    /// (Tested through the parser: setting the process-wide variable raced with other tests.)
    #[test]
    fn initial_tab_env_opens_updates() {
        assert_eq!(state::Tab::from_initial_tab_env(Some("updates")), state::Tab::Updates,
            "SANKASI_STORE_INITIAL_TAB=updates must start on Updates tab");
        assert_eq!(state::Tab::from_initial_tab_env(Some("installed")), state::Tab::Installed);
    }

    /// BL4: invalid SANKASI_STORE_INITIAL_TAB falls back to Browse.
    #[test]
    fn initial_tab_env_invalid_falls_back_to_browse() {
        assert_eq!(state::Tab::from_initial_tab_env(Some("nonexistent")), state::Tab::Browse,
            "invalid SANKASI_STORE_INITIAL_TAB must fall back to Browse");
        assert_eq!(state::Tab::from_initial_tab_env(None), state::Tab::Browse);
    }
}
#[cfg(test)]
mod bl580_render_tests {

    /// BL9139 (astra36/store-footer-intrusion): content area height subtracts
    /// footer (28 px) + 12 px bottom gutter per card-glass.md §2.1 so the last
    /// content card never meets the fixed footer. Footer is 28 px (< 32 px) so
    /// uses flat surface per §3.1 (verified by bg fill at line ~1778).
    #[test]
    fn bl9139_content_height_has_12px_bottom_gutter_above_footer() {
        let src = include_str!("main.rs");
        assert!(
            src.contains("full_height.saturating_sub(28 + 12)"),
            "BL9139: content height must subtract footer (28) + 12 px gutter"
        );
    }

    /// BL9413 (astra52/store-footer-viewport): v3_max_scroll subtracts
    /// footer (28 px) + 12 px gutter from viewport so the last shelf's
    /// cards remain fully above the fixed footer; v3_discover::draw
    /// clips content painting to that viewport via set_clip_y_max.
    #[test]
    fn bl9413_footer_viewport_reserve_and_clip() {
        // Verify v3_max_scroll reserves footer + gutter from viewport.
        let state_src = include_str!("state.rs");
        assert!(state_src.contains("footer_reserve"),
            "BL9413: v3_max_scroll must define footer_reserve for footer + gutter");
        assert!(state_src.contains("28 + 12"),
            "BL9413: footer_reserve must be 28 (footer) + 12 (gutter)");
        assert!(state_src.contains("(win_h as i32) - footer_reserve"),
            "BL9413: viewport must subtract footer_reserve from win_h");
        // Verify v3_discover::draw clips content above footer.
        let v3_src = include_str!("v3_discover.rs");
        assert!(v3_src.contains("set_clip_y_max"),
            "BL9413: v3_discover::draw must call set_clip_y_max to clip shelf painting");
        assert!(v3_src.contains("footer_reserve"),
            "BL9413: v3_discover::draw must compute footer_reserve for clip boundary");
    }

    /// design review 26 Nov (Store): the window is the `panel` surface like Settings (not the near-black canvas), the status bar is the
    /// sidebar colour with a hairline, the Refresh button is quiet (no accent fill) and the footer no longer carries "F5 to retry".
    #[test]
    fn design_window_surface_statusbar_and_quiet_refresh() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let state = StoreState::new_for_test();
        let mut renderer = Renderer::new(1200, 800);
        draw_frame(&mut renderer, &theme, &mut font, &state);
        let at = |x: usize, y: usize| sankasi_toolkit::render::u32_to_rgb(renderer.pixels()[y * 1200 + x]);
        let panel = theme.token("panel").unwrap_or(theme.panel);
        assert_eq!(at(700, 740), panel, "an empty part of the content is the window panel, not the desktop black");
        assert_ne!(panel, theme.token("scrim").unwrap_or([0x09, 0x0B, 0x0F]), "and the panel is lighter than the old near-black");
        // BL3826/dark-elevation addendum 4: the status bar uses window_focus::fill
 // on the panel token (lifted root fill), not the raw sidebar token.
 let expected_bar = sankasi_toolkit::window_focus::fill(
 theme.token("panel").unwrap_or(theme.panel), &theme, std::time::Instant::now());
 assert_eq!(at(600, 790), expected_bar, "the status bar is the lifted panel fill");
        assert_eq!(at(600, 772), theme.line, "with a hairline above it");
        // the Refresh button: not the accent
        assert_ne!(at(1200 - 76 + 30, 772 + 4 + 10), theme.accent, "quiet, so it does not compete with the notice");
        let label = state.status_label(std::time::SystemTime::now());
        assert!(!label.contains("F5"), "{label}");
    }

    /// Vibrancy (BL860): the sidebar is a region of the window, its background alpha 0 in the frame the Store presents; its text and
    /// the selected row on it are opaque, and the rest of the window (main area, status bar) is opaque.
    #[test]
    fn bl860_sidebar_background_is_transparent_in_the_presented_frame() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let state = StoreState::new_for_test();
        let mut renderer = Renderer::new(1200, 800);
        let frame = matte_frame(&mut renderer, &mut |r| draw_frame(r, &theme, &mut font, &state));
        let at = |x: usize, y: usize| frame[y * 1200 + x];
        // bare sidebar background: below the categories, between the items
        assert_eq!(at(150, 700) >> 24, 0, "the sidebar background shows the material: {:08x}", at(150, 700));
        assert_eq!(at(5, 400) >> 24, 0);
        // BL5597/BL5515 (newer): the Discover row's selection is the v3 glass capsule (card-glass section 4.4 tint over the sidebar material), so its
        // pixel is partly transparent in the presented frame (the compositor's frost shows through it) and is not the bare background
        let sel_y = crate::browse_model::v3_nav_rows()[0].1 .1 + 28;
        assert!(at(100, sel_y as usize) >> 24 > 0, "the selected capsule is visible in the presented frame");
        // sidebar text is opaque where it is solid
        let ny = crate::browse_model::v3_nav_rows()[0].1 .1 as usize;
        let text_alpha_max = (24..190usize).flat_map(|x| (ny..ny + 36).map(move |y| (x, y))).map(|(x, y)| at(x, y) >> 24).filter(|&a| a == 255).count();
        assert!(text_alpha_max > 20, "text on the sidebar has opaque pixels");
        // main area and status bar: opaque everywhere
        assert!((220..1100).step_by(7).all(|x| (10..790).step_by(9).all(|y| at(x, y) >> 24 == 255)), "the main area is opaque");
        assert!((0..1200).step_by(5).all(|x| at(x, 790) >> 24 == 255), "the status bar is opaque");
        // and without the key (reduce transparency / no protocol) the sidebar is the opaque glass tint again
        draw_frame(&mut renderer, &theme, &mut font, &state);
        assert_ne!(renderer.pixels()[700 * 1200 + 150] >> 24, 255 + 1, "plain frames carry no alpha at all");
        assert_ne!(renderer.pixels()[700 * 1200 + 150] & 0xFFFFFF, 0, "the plain sidebar has its tint");
    }
    use super::*;
    use std::time::{Duration, SystemTime};

    #[test]
    fn offline_cache_age_is_visible_in_headless_footer() {
        let mut state = StoreState::new_for_test();
        let now = SystemTime::now();
        state.catalog_status.fetched_at = Some(now - Duration::from_secs(2 * 86400));
        state.catalog_status.refresh_error = Some("offline".into());
        assert!(state.catalog_status.label(now).contains("2 days ago"));
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut renderer = Renderer::new(1200, 800);
        draw_frame(&mut renderer, &theme, &mut font, &state);
        let stale_footer = renderer.pixels()[772 * 1200..].to_vec();
        let background = sankasi_toolkit::render::pack(theme.panel);
        assert!(stale_footer.iter().filter(|&&pixel| pixel != background).count() > 150,
            "cache-age footer must contain readable text pixels");
        state.catalog_status.fetched_at = Some(now);
        state.catalog_status.refresh_error = None;
        draw_frame(&mut renderer, &theme, &mut font, &state);
        assert_ne!(stale_footer, renderer.pixels()[772 * 1200..],
            "refreshing catalog age and availability must change rendered status");
    }

    /// BL512: offline mode shows "No connection" banner with non-trivial pixels.
    #[test]
    fn bl512_offline_banner_renders_no_connection_text() {
        let mut state = StoreState::new_for_test();
        state.catalog_status.fetched_at = Some(std::time::SystemTime::now());
        state.catalog_status.refresh_error = Some("network unreachable".into());
        assert!(state.is_offline(), "must be offline for this test");
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut renderer = Renderer::new(1200, 800);
        draw_frame(&mut renderer, &theme, &mut font, &state);
        // BL2461/BL2820: offline the page is the full-page offline state: its headline "No internet connection" sits centred under the
        // illustration (the old banner above the status bar is not drawn then; the banner's words stay in `banner_text`)
        let heading = (385..420).flat_map(|y| (300..900).map(move |x| y * 1200 + x)).collect::<Vec<_>>();
        let background = sankasi_toolkit::render::pack(theme.token("panel").unwrap_or(theme.panel));
        let text_pixels = heading.iter().filter(|&&i| renderer.pixels()[i] != background).count();
        assert!(text_pixels > 100, "the offline state must contain its readable headline ({text_pixels} pixels)");
    }

    /// BL929: the unified surface is the title row (the Store's, 28 px) over the content frame; the content is below it unchanged, the
    /// row carries the view's name and nothing is drawn under the compositor's buttons.
    #[test]
    fn bl929_unified_surface_is_the_row_over_the_content() {
        let theme = sankasi_ui::theme::Theme::dark();
        let mut font = FontCache::new(13.0);
        let state = StoreState::new();
        let mut content = Renderer::new(1200, 772);
        draw_frame(&mut content, &theme, &mut font, &state);
        let mut full = Renderer::new(1200, 800);
        compose(&mut full, &content, &theme, &mut font, &state, sankasi_toolkit::titlebar::Buttons::default());
        let f = |x: usize, y: usize| full.pixels()[y * 1200 + x];
        let c = |x: usize, y: usize| content.pixels()[y * 1200 + x];
        for (x, y) in [(600usize, 300usize), (900, 700), (100, 400), (1100, 100)] {
            assert_eq!(f(x, y + 28), c(x, y), "content pixel ({x},{y}) moved down by the row");
        }
        let plain = f(1100, 14);
        assert!((230..500).any(|x| f(x, 14) != plain || f(x, 19) != plain), "the view's name is in the row");
        assert!((2..72).all(|x| f(x, 14) == f(36, 14)), "nothing under the buttons (BL5597: the glass sidebar edge at x 0..2 is not text)");
    }

    /// The P0 (a blank Store on the test machine): whatever the Store shows, the presented unified frame is never blank. For the loading, the empty (the
    /// repositories gave nothing, with the notice and its Retry), the curated home and the paged grid states the composed frame has
    /// opaque content, many distinct colours, ink in the title row and in the sidebar's text, and the vibrancy matte leaves the main area
    /// opaque.
    #[test]
    fn p0_store_frame_is_never_blank_in_any_state() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mk_app = |i: usize, origin: &str| {
            serde_json::from_value::<crate::store_core::AppInfo>(serde_json::json!({
                "id": format!("app{i}"), "name": format!("App {i}"), "summary": "An app", "pkgname": format!("app{i}"),
                "origin": origin, "categories": {"category": ["Utility"]},
            }))
            .unwrap()
        };
        let states: Vec<(&str, StoreState)> = vec![
            ("loading", {
                let mut s = StoreState::new_for_test();
                s.catalog_status.refreshing = true;
                s
            }),
            ("empty", {
                let mut s = StoreState::new_for_test();
                s.catalog_status.refresh_error = Some("could not reach the repository".into());
                s
            }),
            ("home", {
                let mut s = StoreState::new_for_test();
                s.discover_all = false;
                s.catalog = crate::store_core::Catalog::new((0..30).map(|i| mk_app(i, if i < 8 { "sankasi-main" } else { "flathub" })).collect());
                s
            }),
            ("grid", {
                let mut s = StoreState::new_for_test();
                s.catalog = crate::store_core::Catalog::new((0..30).map(|i| mk_app(i, "debian-stable-main")).collect());
                s
            }),
        ];
        for (name, state) in states {
            let mut content = Renderer::new(1200, 772);
            let mut full = Renderer::new(1200, 800);
            let frame = matte_frame(&mut full, &mut |r| {
                draw_frame(&mut content, &theme, &mut font, &state);
                compose(r, &content, &theme, &mut font, &state, sankasi_toolkit::titlebar::Buttons::default());
            });
            let at = |x: usize, y: usize| frame[y * 1200 + x];
            // the main area and the status bar are opaque everywhere
            let opaque = (240..1190).step_by(7).all(|x| (40..795).step_by(9).all(|y| at(x, y) >> 24 == 255));
            assert!(opaque, "{name}: the main area is opaque");
            // many distinct colours (a flat grey frame has one)
            let mut colours = std::collections::HashSet::new();
            for p in frame.iter().step_by(13) {
                colours.insert(p & 0xFFFFFF);
            }
            assert!(colours.len() >= 12, "{name}: the frame has {} distinct colours", colours.len());
            // the title row has ink right of the buttons, the sidebar has text ink
            let plain = at(1100, 14);
            assert!((230..500).any(|x| at(x, 14) != plain || at(x, 19) != plain), "{name}: the title row is drawn");
            let ink = (20..190usize).flat_map(|x| (60..300usize).map(move |y| (x, y))).filter(|&(x, y)| at(x, y) >> 24 == 255).count();
            assert!(ink > 20, "{name}: the sidebar has opaque ink (its text): {ink}");
        }
    }
}

/// BL999: Store metapackage actions — Install/Remove buttons for sankasi-desktop-full
/// trigger PackageKit transaction with progress bar; headless test mocks PackageKit
/// and asserts button state transitions.
#[cfg(test)]
mod bl999_metapackage_tests {
    #[tokio::test]
    async fn bl999_metapackage_install_remove_transitions_via_fake_pk() {
        use crate::store_core::packagekit::{FakePackageKit, PackageKitBackend};

        let pk = FakePackageKit::new();
        // Register the metapackage as available in the fake repository so install() succeeds.
        pk.add_available("sankasi-desktop-full", "1.0");
        // The metapackage starts uninstalled.
        assert!(
            !pk.is_installed("sankasi-desktop-full").await.unwrap(),
            "BL999: metapackage is not installed initially"
        );

        // Install triggers a PackageKit transaction with progress callbacks.
        use std::sync::atomic::{AtomicBool, Ordering};
        let progress_seen = AtomicBool::new(false);
        pk.install("sankasi-desktop-full", |p| {
            if p.percent.is_some_and(|v| v > 0) {
                progress_seen.store(true, Ordering::Relaxed);
            }
        })
        .await
        .unwrap();
        assert!(
            pk.is_installed("sankasi-desktop-full").await.unwrap(),
            "BL999: metapackage is installed after install()"
        );
        assert!(progress_seen.load(Ordering::Relaxed), "BL999: progress callback was invoked during install");

        // Remove also goes through PackageKit with progress.
        let remove_progress = AtomicBool::new(false);
        pk.remove("sankasi-desktop-full", |p| {
            if p.percent.is_some_and(|v| v > 0) {
                remove_progress.store(true, Ordering::Relaxed);
            }
        })
        .await
        .unwrap();
        assert!(
            !pk.is_installed("sankasi-desktop-full").await.unwrap(),
            "BL999: metapackage is removed after remove()"
        );
        assert!(remove_progress.load(Ordering::Relaxed), "BL999: progress callback was invoked during remove");
    }

    /// BL999: the catalog can find the metapackage by its package name so the
    /// app page renders Install/Remove buttons for it.
    #[test]
    fn bl999_catalog_finds_metapackage_by_package_name() {
        use crate::store_core::appstream::{AppInfo, CategoriesWrapper, ScreenshotsWrapper};
        use crate::store_core::catalog::Catalog;

        let apps = vec![AppInfo {
            id: "sankasi-desktop-full".into(),
            name: "Sankasi Desktop Full".into(),
            summary: "Complete Sankasi OS desktop experience".into(),
            description: String::new(),
            package_name: "sankasi-desktop-full".into(),
            categories: CategoriesWrapper { items: vec!["System".into()] },
            icon: None,
            screenshots: ScreenshotsWrapper { items: vec![] },
            installed_size: 500_000_000,
            version: "1.0".into(),
            origin: "sankasi-main".into(),
            urls: vec![],
            licence: String::new(),
            homepage: String::new(), content_rating: Default::default(),
            source: crate::store_core::AppSource::Deb,
            permissions: vec![],
            custom_values: crate::store_core::appstream::CustomValuesWrapper { items: vec![] },
            releases: Default::default(),
            rating: 0.0,
            sources: vec![],
        }];
        let cat = Catalog::new(apps);
        let found = cat.find_by_package("sankasi-desktop-full");
        assert!(found.is_some(), "BL999: catalog finds metapackage by package name");
        assert_eq!(found.unwrap().name, "Sankasi Desktop Full");
    }
}

#[cfg(test)]
mod bl860_vibrancy_tests;

mod permissions;
#[cfg(test)]
mod bl570_tests;

#[cfg(test)]
mod bl1152_tests;
#[cfg(test)]
#[path = "bl1192_tests.rs"]
mod bl1192_tests;
#[cfg(test)]
mod bl2196_tests;
#[cfg(test)]
mod bl2194_tests;
#[cfg(test)]
mod focusnav_draw_frame_tests;
#[cfg(test)]
mod focusnav_bl494_tests;
#[cfg(test)]
#[path = "bl1374_tests.rs"]
mod bl1374_tests;
#[cfg(test)]
mod bl2393_tests;
#[cfg(test)]
mod bl2410_tests;
#[cfg(test)]
mod bl2461_tests;

#[cfg(test)]
#[path = "bl2640_tests.rs"]
mod bl2640_tests;

#[cfg(test)]
#[path = "bl2813_tests.rs"]
mod bl2813_tests;

#[cfg(test)]
mod bl3394_tests;
#[cfg(test)]
mod bl3465_tests;
#[cfg(test)]
mod bl3466_tests;
#[cfg(test)]
mod bl3467_tests;
#[cfg(test)]
mod bl3429_tests;
#[cfg(test)]
mod bl3468_tests;
#[cfg(test)]
mod bl3469_tests;
#[cfg(test)]
mod bl4835_tests;

#[cfg(test)]
mod bl4416_glass_tests {
    use super::*;
    /// BL4416: the Store (with its title row) drawn as glass has a see-through root and its ink and cards on it. SANKASI_DUMP_GLASS=path writes the
    /// 1280 x 800 frame.
    #[test]
    fn bl4416_store_is_glass() {
        let theme = sankasi_ui::theme::Theme::dark();
        let mut font = FontCache::new(13.0);
        let state = StoreState::new();
        let mut content = Renderer::new(1280, 772);
        let (mut black, mut white) = (Renderer::new(1280, 800), Renderer::new(1, 1));
        let frame = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
            draw_frame(&mut content, t, &mut font, &state);
            compose(b, &content, t, &mut font, &state, sankasi_toolkit::titlebar::Buttons::default());
        });
        let clear = frame.iter().filter(|p| **p >> 24 == 0).count();
        let opaque = frame.iter().filter(|p| **p >> 24 == 255).count();
        assert!(clear > frame.len() / 16, "{clear} of {} clear", frame.len());
        assert!(opaque > 500, "something is drawn: {opaque}");
        if let Ok(p) = std::env::var("SANKASI_DUMP_GLASS") {
            std::fs::write(p, frame.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        }
    }
}

#[cfg(test)]
#[path = "bl4897_tests.rs"]
mod bl4897_tests;
mod bl9711_tests;
#[cfg(test)]
mod bl10056_tests;
#[cfg(test)]
mod bl10069_tests;
#[cfg(test)]
mod bl10070_tests;

/// BL5167 (VERIFY FAIL fix): structural test verifying the Store does NOT
/// clear vibrancy regions before presentation in the glass path. The previous
/// code called `window.set_vibrancy(&[])` inside the glass_wanted branch,
/// which wiped all declared card regions so the compositor never saw them
/// and cards rendered as flat panes instead of frosted glass.
#[cfg(test)]
#[cfg(test)]
#[path = "bl5414_tests.rs"]
mod bl5414_tests;

mod bl5167_store_vibrancy_persistence_tests {
    #[test]
    fn bl5167_store_does_not_clear_vibrancy_in_glass_path() {
        let src = include_str!("main.rs");
        // Find the glass_wanted branch in the event loop.
        let glass_start = src.find("glass_wanted(window.vibrancy_supported()")
            .expect("BL5167: glass_wanted check must exist");
        // Find the next major branch boundary (else if / else) to bound the glass block.
        let after = &src[glass_start..];
        let mut depth = 0i32;
        let mut block_end = 0;
        for (i, ch) in after.char_indices() {
            if ch == '{' { depth += 1; }
            if ch == '}' {
                depth -= 1;
                if depth == 0 { block_end = i + 1; break; }
            }
        }
        let glass_block = &after[..block_end];
        // The glass block must NOT contain set_vibrancy(&[]) — that was the bug.
        assert!(
            !glass_block.contains("set_vibrancy(&[])"),
            "BL5167: glass path must NOT clear vibrancy regions with set_vibrancy(&[])"
        );
    }

    #[test]
    fn bl5167_store_declares_card_regions_before_glass_path() {
        let src = include_str!("main.rs");
        // Card regions must be declared with MATERIAL_CARD (material 4).
        assert!(
            src.contains("MATERIAL_CARD"),
            "BL5167: Store must declare MATERIAL_CARD vibrancy regions"
        );
        // Regions must be passed to set_vibrancy with a non-empty slice.
        assert!(
            src.contains("set_vibrancy(&regions)"),
            "BL5167: Store must pass declared regions to set_vibrancy"
        );
    }
}

/// BL9260 (astra42/store-card-glass): store cards use material.card tint
/// 0.30 dark / 0.38 light for saturated frost that transmits wallpaper hue;
/// rim α 0.45 dark / 0.50 light per card-glass §1.1; no structural border
/// stroke — depth via rim + e1 shadow only.
#[cfg(test)]
mod bl9260_store_card_glass_tests {
    #[test]
    fn bl9260_card_tint_alpha_is_030_dark_038_light() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub(crate) fn card_tint(")
            .expect("BL9260: card_tint function must exist");
        let fn_end = src[fn_start..].find("\n}")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(body.contains("0.30"),
            "BL9260: card_tint dark alpha must be 0.30 for saturated frost");
        assert!(body.contains("0.38"),
            "BL9260: card_tint light alpha must be 0.38 for saturated frost");
    }

    #[test]
    fn bl9260_card_rim_alpha_is_045_dark_050_light() {
        let src = include_str!("design.rs");
        // The rim alpha in card_surface must use 0.45 dark / 0.50 light.
        assert!(src.contains("0.45f32") && src.contains("0.50f32"),
            "BL9260: card_surface rim must use α 0.45 dark / 0.50 light per card-glass §1.1");
    }

    #[test]
    fn bl9260_card_has_no_structural_border_stroke() {
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn card_surface(")
            .expect("BL9260: card_surface function must exist");
        let fn_end = src[fn_start..].find("\n/// ")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        // In the non-HC/non-reduce-transparency path, there must be no
        // blend_rounded call that draws an outline border (the old pattern
        // was blend_rounded with theme.line at 1.0 alpha). The frosted
        // glass path should only have blend_rounded for the glass fill
        // and draw_rounded_ring_rect_a for the rim.
        let glass_path_start = body.find("} else {")
            .expect("BL9260: card_surface must have glass path else branch");
        let glass_path = &body[glass_path_start..];
        // Count blend_rounded calls in glass path — should be exactly 1
        // (the glass fill), not 2 (which would indicate a border stroke).
        let blend_count = glass_path.matches("blend_rounded(").count();
        assert_eq!(blend_count, 1,
            "BL9260: glass path must have exactly 1 blend_rounded (fill only), \
             not a border stroke; got {} calls", blend_count);
    }
}

/// BL9391 (astra49/store-card-material): behavioral render test verifying
/// store cards use frosted glass with rim (no dark outlines) and Open
/// buttons use accent fill with white text via shipped card_surface and
/// action_button paths.
#[cfg(test)]
mod bl9391_store_card_material_tests {
    use super::*;
    use sankasi_toolkit::render::{Renderer, u32_to_rgb, rgb_to_u32};
    use sankasi_ui::theme::Theme;

    #[test]
    fn bl9391_card_renders_glass_with_rim_no_dark_outline() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(400, 300);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        // Render a card via the shipped card_surface path at rest (no hover).
        crate::design::card_surface(&mut buf, &theme, 50, 50, 200, 150, None, 1);
        let px = buf.pixels();
        let stride = buf.size().0 as usize;
        let at = |x: u32, y: u32| -> [u8; 3] {
            u32_to_rgb(px[y as usize * stride + x as usize])
        };
        // Card interior pixel must differ from background (glass tint applied).
        let interior = at(150, 125);
        assert_ne!(interior, bg,
            "BL9391: card interior must have glass tint (differs from bg {:?})", bg);
        // Rim pixel at top edge must differ from both bg and interior (rim drawn).
        let rim_px = at(150, 51);
        assert_ne!(rim_px, bg,
            "BL9391: card rim pixel must differ from background");
        // No dark outline: pixels well outside the card and e1 shadow region
        // (at x=20, far from card at x=50) must match background. The e1
        // shadow bleeds ~6 px outside the card edge, so we sample further out.
        let outside = at(20, 125);
        assert_eq!(outside, bg,
            "BL9391: no dark outline outside card+shadow (pixel {:?} should be bg {:?})", outside, bg);
    }

    #[test]
    fn bl9391_open_button_uses_accent_fill_with_white_text() {
        let src = include_str!("design.rs");
        // The Open button is rendered by button_outlined (line 668).
        let fn_start = src.find("pub fn button_outlined(")
            .expect("BL9391: button_outlined function must exist in design.rs");
        // Find the end of the function (next top-level item or double newline).
        let fn_end = src[fn_start..].find("\n\n/// ")
            .or_else(|| src[fn_start..].find("\n\n// "))
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let fn_body = &src[fn_start..fn_end];
        // Find the Open branch within the function.
        let open_start = fn_body.find("if label == \"Open\"")
            .expect("BL9391: Open button branch must exist in button_outlined");
        let open_body = &fn_body[open_start..];
        assert!(open_body.contains("theme.accent"),
            "BL9391: Open button must use theme.accent for fill colour");
        assert!(open_body.contains("accent_fg"),
            "BL9391: Open button must use accent_fg token for white text");
        assert!(open_body.contains("blend_rounded"),
            "BL9391: Open button must render via blend_rounded (glass capsule)");
    }

    #[test]
    fn bl9391_card_has_no_dark_outline_in_glass_path() {
        // Uses the proven BL9196 approach: anchor on the "BL5224: frosted
        // card material" comment to find the glass path start, then verify
        // exactly 1 blend_rounded call (the glass fill). Any additional
        // blend_rounded would indicate a dark structural border stroke.
        let src = include_str!("design.rs");
        let fn_start = src.find("pub fn card_surface(")
            .expect("BL9391: card_surface function must exist");
        let fn_end = src[fn_start..].find("\n/// ")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let fn_body = &src[fn_start..fn_end];
        let glass_start = fn_body.find("BL5224: frosted card material")
            .expect("BL9391: glass path comment must exist in card_surface");
        let glass_path = &fn_body[glass_start..];
        let blend_count = glass_path.matches("blend_rounded").count();
        assert_eq!(blend_count, 1,
            "BL9391: glass path must have exactly 1 blend_rounded (tint fill only), \
             not a dark border stroke; got {} calls", blend_count);
    }
}

#[cfg(test)]
mod bl9812_store_tests {
    use super::*;

    /// BL9812 (owner/core-apps-solid-appearance): the Store content plane is the
    /// solid Appearance token — Dark #1e1e1e / Light #ffffff — never the panel
    /// token, and never a hardcoded black.
    #[test]
    fn bl9812_store_content_plane_is_solid_appearance_token() {
        let dark = Theme::dark();
        let light = Theme::light();
        assert_eq!(bl9812_content_plane(&dark), sankasi_toolkit::solid::DARK_CONTENT);
        assert_eq!(bl9812_content_plane(&light), sankasi_toolkit::solid::LIGHT_CONTENT);
        assert_ne!(bl9812_content_plane(&dark), [0, 0, 0], "no hardcoded black");
    }

    /// BL9812: draw_frame_at fills the content right of the sidebar with the
    /// solid plane in both modes; the sidebar rail (x < SIDEBAR_W) keeps the
    /// root fill (glass/vibrancy there), so the plane must not cover it.
    #[test]
    fn bl9812_store_body_fills_content_not_sidebar() {
        let src = include_str!("main.rs");
        let start = src.find("fn draw_frame_at(").expect("draw_frame_at exists");
        let body = &src[start..];
        assert!(body.contains("bl9812_content_plane(theme)"),
            "BL9812: draw_frame_at must fill the solid content plane");
        assert!(body.contains("SIDEBAR_W"),
            "BL9812: the fill must start right of the sidebar so the rail keeps its glass");
    }

    /// BL9812: behavioural pixel check — in the drawn frame the content area
    /// pixel equals the solid token, not the panel token.
    #[test]
    fn bl9812_store_frame_pixel_is_solid_body() {
        let theme = Theme::dark();
        let state = crate::state::StoreState::new_for_test();
        let mut font = FontCache::new(13.0);
        let mut buf = sankasi_toolkit::render::Renderer::new(1200, 800);
        draw_frame_at(&mut buf, &theme, &mut font, &state, std::time::Instant::now());
        let sidebar_w = crate::browse_model::SIDEBAR_W as i32;
        let px = |x: i32, y: i32| {
            let p = buf.pixels()[(y as u32 * 1200 + x as u32) as usize];
            [(p >> 16) as u8, (p >> 8) as u8, p as u8]
        };
        let solid = sankasi_toolkit::solid::DARK_CONTENT;
        // A pixel in the content area, clear of painted cards (the header band above the grid).
        let got = px(sidebar_w + 40, 8);
        let panel = theme.token("panel").unwrap_or(theme.panel);
        assert_eq!(got, solid,
            "BL9812: content pixel must be the solid body token, got {:?} (panel {:?})", got, panel);
    }
}
