//! Sankasi OS first-run welcome wizard binary entry point.
//!
//! Runs once after install as a regular xdg_toplevel window (the compositor
//! launches it on first boot via package_launcher). Renders the five-step
//! onboarding flow using WelcomeState::draw from lib.rs. Marks done on
//! completion so it never runs again.
//!
//! BL300: real Wayland window implementation replacing the previous stub
//! that logged and exited without mapping a surface.

use log::info;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
use sankasi_welcome::{Click, WelcomeState};

fn main() {
    // Ignore SIGPIPE before any I/O so the process doesn't enter
    // sigsuspend when launched over SSH or with piped stdout/stderr.
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN); }

    env_logger::init();

    // BL925: `--tour DIR [WxH]` renders every step to PNG (no window)
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--tour") {
        let dir = args.get(i + 1).cloned().unwrap_or_else(|| "welcome-tour".into());
        // BL4450: `WxH[@scale]`; without a scale, the session's display scale (the steps as the person sees them)
        let spec = args.get(i + 2).cloned().unwrap_or_default();
        let (size, scale) = match spec.split_once('@') {
            Some((s, k)) => (s.to_string(), k.parse::<f32>().ok()),
            None => (spec.clone(), None),
        };
        let (w, h) = size.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).unwrap_or((1920u32, 1080u32));
        let scale = scale.unwrap_or_else(sankasi_welcome::session_display_scale);
        match sankasi_welcome::tour_scaled(std::path::Path::new(&dir), w, h, scale, &sankasi_ui::theme::current_theme()) {
            Ok(files) => files.iter().for_each(|f| println!("{}", f.display())),
            Err(e) => {
                eprintln!("tour failed: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if sankasi_welcome::is_done() {
        info!("sankasi-welcome: already completed, exiting");
        return;
    }

    info!("sankasi-welcome: starting first-run wizard");

    let mut theme = sankasi_ui::theme::current_theme();
    let win_w: u32 = 1024;
    let win_h: u32 = 768;

    let mut window = Window::new(WindowConfig {
        title: "Welcome to Sankasi OS".into(),
        width: win_w,
        height: win_h,
        app_id: "sankasi-welcome".into(),
    })
    .expect("failed to create Wayland window");

    let mut scale = window.scale_f();
    let mut renderer = Renderer::new_scaled_f(win_w, win_h, scale);
    let mut glass_white = Renderer::new(1, 1);
    let mut font = FontCache::for_role(sankasi_toolkit::typography::Role::Body);
    let mut state = WelcomeState::new();
    // the languages of the locales installed on this computer
    state.languages = sankasi_welcome::installed_languages();
    state.sync_keyboard_to_language(); // BL4454
    // BL899: start on what the installer already asked (keyboard, language, the account it made)
    if let Some(h) = sankasi_welcome::handoff::Handoff::read() {
        h.apply(&mut state);
    }
    // BL3431: resume at the interrupted step after a crash. If the state file is missing or
    // corrupt, load_resume_state returns None and the wizard starts at step 1 (Language).
    if let Some(resumed) = sankasi_welcome::load_resume_state() {
        state.step = resumed;
        log::info!("sankasi-welcome: resuming at step {:?}", resumed);
    }
    // every choice is saved as it is made; step changes move unless Reduce motion is on
    state.persist = true;
    state.animate = !reduce_motion();
    let (mut lw, mut lh) = (win_w, win_h);
    // BL3037: the window is published to AT-SPI so that a screen reader reads the steps and the Wi-Fi controls
    let mut a11y = sankasi_a11y::provider::Lazy::new("sankasi-welcome");

    // BL5172 (owner/card-glass-adopt-system-dialogs): declare the dialog body as a frosted
    // card region (material 4) per docs/design/card-glass.md §3.2 (Dialogs: dialog body card).
    // Gutters between cards stay clear glass; window background stays clear.
    {
        let (rw, rh) = renderer.size();
        let margin_x = 12u32;
        let margin_top = 8u32;
        let margin_bottom = 12u32;
        let cw = rw.saturating_sub(margin_x * 2);
        let ch = rh.saturating_sub(margin_top + margin_bottom);
        // BL5172: declare card region only when dimensions are valid; do NOT
        // clear regions in the else branch — present_glass saves/restores
        // declared regions, and clearing here would wipe them on resize frames
        // where cw/ch momentarily reach zero before the next layout pass.
        if cw > 0 && ch > 0 {
            window.set_vibrancy(&[(margin_x as i32, margin_top as i32, cw, ch, sankasi_toolkit::vibrancy::MATERIAL_CARD)]);
        }
    }
    // BL4416: the window is glass: the one toolkit helper draws it twice (root black, white) and presents the alpha frame
    if !sankasi_toolkit::vibrancy::present_glass(&mut window, &mut renderer, &mut glass_white, &theme, |b, t| state.draw(b, t, &mut font)) {
        state.draw(&mut renderer, &theme, &mut font);
        window.present(renderer.pixels());
    }
    a11y.publish(&sankasi_welcome::a11y::window_tree(&state, (lw, lh)));

    let mut finished = false;
    while !window.is_closed() && !finished {
        // while a step change moves, wake every frame; otherwise sleep until an event
        let a11y_fds: Vec<std::os::fd::RawFd> = vec![a11y.wake_fd()].into_iter().filter(|fd| *fd >= 0).collect();
        let events = if state.is_animating() { window.wait_events_or_fds(&a11y_fds, 16) } else { window.wait_events_or_fds(&a11y_fds, 1000) };
        let mut needs_redraw = state.is_animating();
        // BL3037: what assistive technology asked (press a Wi-Fi row, Show, Connect, Skip, Next, Back)
        for req in a11y.take_requests() {
            if let sankasi_a11y::provider::Request::Activate(key) = req {
                needs_redraw |= sankasi_welcome::a11y::activate(&mut state, &key);
            }
        }

        for ev in &events {
            needs_redraw |= renderer.press.event(ev);
            match ev {
                WindowEvent::RedrawNeeded => needs_redraw = true,
                WindowEvent::Resized { width, height } => {
                    lw = (*width).max(1);
                    lh = (*height).max(1);
                    scale = window.scale_f();
                    renderer.rescale_f(lw, lh, scale);
                    needs_redraw = true;
                }
                WindowEvent::Closed => break,
                WindowEvent::PointerMotion { x, y } => {
                    if state.pointer_move(*x, *y, lw, lh) {
                        needs_redraw = true;
                    }
                }
                WindowEvent::PointerButton { button, pressed } => {
                    // 272 = BTN_LEFT
                    if *pressed && *button == 272 {
                        match state.click_here(lw, lh) {
                            Click::Finish => finished = true,
                            // BL3366: Skip All confirmed — mark remaining steps skipped and close Welcome.
                            Click::SkipAll => {
                                state.skip_all();
                                finished = true;
                            }
                            Click::Redraw | Click::ConfirmQuit => needs_redraw = true,
                            Click::None => {}
                        }
                    }
                }
                WindowEvent::Key { keycode, pressed, .. } => {
                    if !*pressed {
                        continue;
                    }
                    match *keycode {
                        // Escape: quit confirmation when a task is running, else go back one step.
                        1 => match state.escape() {
                            Click::ConfirmQuit | Click::Redraw => needs_redraw = true,
                            // BL3366: Skip All popover closed via Escape — redraw to hide it.
                            Click::SkipAll => needs_redraw = true,
                            Click::None | Click::Finish => {}
                        }
                        // Tab / Down / Right: move focus forward.
                        15 | 108 | 106 => {
                            state.focus_next();
                            needs_redraw = true;
                        }
                        // Up / Left: move focus backward.
                        103 | 105 => {
                            state.focus_prev();
                            needs_redraw = true;
                        }
                        // Space: select the focused choice or flip the focused switch.
                        57 => {
                            state.kbd = true;
                            // BL3037: a space typed into the Wi-Fi password is text, not a choice
                            if !state.wifi_entering() {
                                state.select_focused();
                            }
                            needs_redraw = true;
                        }
                        // Enter: keep the focused choice and continue; at Done, Finish.
                        28 | 96 => match state.enter() {
                            Click::Finish => finished = true,
                            _ => needs_redraw = true,
                        },
                        // BL2454: Backspace deletes from the password field on the Account step.
                        14 => {
                            if state.password_backspace() {
                                needs_redraw = true;
                            }
                        }
                        _ => {}
                    }
                }
                // BL2454: printable characters typed into the password field on the Account step.
                WindowEvent::TextInput { text } => {
                    if state.step == sankasi_welcome::WelcomeStep::Account || state.wifi_entering() {
                        let mut changed = false;
                        for c in text.chars() {
                            changed |= state.type_password_char(c);
                        }
                        if changed {
                            needs_redraw = true;
                        }
                    }
                }
                _ => {}
            }
        }

        // BL3037: the Wi-Fi connect runs on its own thread: collect its answer and move the spinner
        needs_redraw |= state.poll_wifi();

        if finished {
            // BL3039: persist privacy choices to gsettings org.sankasi.privacy before marking done.
            let _ = sankasi_welcome::write_privacy_gsettings(&state.privacy);
            // BL4702: persist the picked avatar as a real PNG (~/.face) so the lock
            // screen renders the same avatar Welcome showed, with the user's initial.
            if let Err(e) = sankasi_welcome::write_face_for(state.selected_avatar, &state.full_name)
            {
                log::warn!("sankasi-welcome: could not persist the account avatar: {e}");
            }
            match state
                .write_desktop_config()
                .and_then(|_| sankasi_welcome::mark_done().map_err(|e| e.to_string()))
            {
                Ok(()) => {
                    info!("sankasi-welcome: wizard completed");
                    // BL3393: launch Files after welcome completes. The compositor
                    // handles the slow-token (360 ms) window open animation automatically.
                    match sankasi_welcome::launch_files_after_welcome() {
                        Ok(()) => info!("sankasi-welcome: launched sankasi-files"),
                        Err(e) => log::warn!("sankasi-welcome: {e}"),
                    }
                    break;
                }
                Err(e) => {
                    log::error!("sankasi-welcome: setup was not saved; Finish can retry: {e}");
                    finished = false;
                    needs_redraw = true;
                }
            }
        }
        if needs_redraw {
            // Re-read the theme only when redrawing (reading it on every idle wake-up caused an 82% CPU loop on the test machine).
            theme = sankasi_ui::theme::current_theme();
            if (renderer.scale_f() - window.scale_f()).abs() > 1e-3 {
                scale = window.scale_f();
                renderer.rescale_f(lw, lh, scale);
            }
            // BL4416: the window is glass: the one toolkit helper draws it twice (root black, white) and presents the alpha frame
            if !sankasi_toolkit::vibrancy::present_glass(&mut window, &mut renderer, &mut glass_white, &theme, |b, t| state.draw(b, t, &mut font)) {
                state.draw(&mut renderer, &theme, &mut font);
                window.present(renderer.pixels());
            }
            a11y.publish(&sankasi_welcome::a11y::window_tree(&state, (lw, lh)));
        }
    }

}

/// Reduce motion from desktop.json (a missing file or key means motion is on).
fn reduce_motion() -> bool {
    let home = std::env::var("HOME").unwrap_or_default();
    std::fs::read_to_string(format!("{home}/.config/sankasi/desktop.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("reduce_motion").and_then(|b| b.as_bool()))
        .unwrap_or(false)
}
mod bl5172_tests;
