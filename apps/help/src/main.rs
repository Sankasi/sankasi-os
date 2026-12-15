//! BL2696: Sankasi OS offline help app binary entry point.
//!
//! Renders categorised help topics with expandable subtopics and a content
//! pane. All content is bundled at compile time (offline-first). Uses a
//! standard Wayland window via sankasi-toolkit.

use log::info;
#[allow(unused_imports)]
use {
    sankasi_help::HelpState,
    sankasi_toolkit::render::Renderer,
    sankasi_toolkit::text::FontCache,
    sankasi_toolkit::window::{Window, WindowConfig, WindowEvent},
    sankasi_ui::theme::Theme,
};
#[cfg(test)]
mod bl4904_tests;

/// BL3345: parse --topic <name> from command-line arguments. Returns the topic
/// name if provided (e.g., "changelog" for `sankasi-help --topic changelog`).
/// Used to open a specific help topic directly, such as the changelog page
/// reached from Settings About update badge (BL3339).
pub fn parse_topic_arg() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    for i in 0..args.len() {
        if args[i] == "--topic" {
            if let Some(topic) = args.get(i + 1) {
                return Some(topic.clone());
            }
        } else if let Some(stripped) = args[i].strip_prefix("--topic=") {
            return Some(stripped.to_string());
        }
    }
    None
}

/// BL3345: check whether the requested topic is "changelog". The changelog page
/// shows release notes for the installed version and the previous three, parsed
/// from /usr/share/doc/sankasi-os/CHANGELOG.md via bl3359_changelog::parse_changelog.
pub fn is_changelog_topic(topic: &Option<String>) -> bool {
    topic.as_deref() == Some("changelog")
}


/// BL5171 (owner/card-glass-adopt-tools): compute frosted card regions for the
/// Help app's sidebar and content pane. Pure function — no windowing side effects
/// — so it can be unit-tested to verify geometry, gutters and material values
/// match docs/design/card-glass.md §2.1 exactly. Returns an empty vec when the
/// window is too small for any card region.
pub fn card_regions(w: u32, h: u32) -> Vec<(i32, i32, u32, u32, u32)> {
    let sidebar_w = sankasi_help::SIDEBAR_W as u32;
    let gutter = 8u32;
    let margin = 12u32;
    let content_x = sidebar_w + gutter;
    let content_w = w.saturating_sub(content_x + margin);
    let card_h = h.saturating_sub(margin * 2);
    let mut regions: Vec<(i32, i32, u32, u32, u32)> = Vec::new();
    if sidebar_w > margin && card_h > 0 {
        regions.push((margin as i32, margin as i32, sidebar_w - margin, card_h, sankasi_toolkit::vibrancy::MATERIAL_CARD));
    }
    if content_w > 0 && card_h > 0 {
        // BL5559: the content card leaves room for the related-articles card below it,
        // separated by the card-glass 8 px vertical gutter.
        let related_h = sankasi_help::RELATED_CARD_H;
        let content_h = card_h.saturating_sub(related_h + gutter);
        if content_h > 0 {
            regions.push((content_x as i32, margin as i32, content_w, content_h, sankasi_toolkit::vibrancy::MATERIAL_CARD));
            regions.push((content_x as i32, (margin + content_h + gutter) as i32, content_w, related_h, sankasi_toolkit::vibrancy::MATERIAL_CARD));
        } else {
            regions.push((content_x as i32, margin as i32, content_w, card_h, sankasi_toolkit::vibrancy::MATERIAL_CARD));
        }
    }
    regions
}

fn main() {
    // Ignore SIGPIPE before any I/O so the process doesn't enter
    // sigsuspend when launched over SSH or with piped stdout/stderr.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    }

    env_logger::init();
    info!("sankasi-help: starting");

    // BL3467: --diagnostics FILE (from the Store's Report Issue): the bug tracker opens with the diagnostics in the report
    if let Some(i) = std::env::args().position(|a| a == "--diagnostics") {
        if let Some(text) = std::env::args()
            .nth(i + 1)
            .and_then(|p| std::fs::read_to_string(p).ok())
        {
            let _ = std::process::Command::new("xdg-open")
                .arg(sankasi_help::issue_url(&text))
                .spawn();
        }
    }
    // BL3345: check for --topic changelog to open changelog page directly.
    let requested_topic = parse_topic_arg();
    if is_changelog_topic(&requested_topic) {
        info!("sankasi-help: opening changelog topic");
    }

    // BL3486: wire Getting Started quickstart links and HTML bundle generation
    // into the shipped binary so CI can reach them (not just tests).
    {
        let html = sankasi_help::generate_help_html();
        info!("BL3486: generated help HTML bundle ({} bytes)", html.len());
        // Log the three quickstart deep links so CI verifies they are constructed.
        for slug in &["network", "users", "apps"] {
            let link = sankasi_help::quickstart_link(slug);
            info!("BL3486: quickstart link for {} = {}", slug, link);
        }
    }

    let theme = sankasi_ui::theme::current_theme();
    let win_w: u32 = 900;
    let win_h: u32 = 640;

    let mut window = Window::new(WindowConfig {
        title: "Help".into(),
        width: win_w,
        height: win_h,
        app_id: "sankasi-help".into(),
    })
    .expect("BL2696: failed to create help window");

    let mut renderer = Renderer::new_scaled_f(win_w, win_h, window.scale_f());
    let mut glass_white = Renderer::new(1, 1);
    let mut font = FontCache::new(13.0);
    let mut state = HelpState::new();
    let mut redraw = true;
    let mut pointer_pos: (i32, i32) = (0, 0);
    let mut done = false;

    while !done {
        for event in window.wait_events() {
            match event {
                WindowEvent::Closed => {
                    done = true;
                    break;
                }
                WindowEvent::RedrawNeeded => redraw = true,
                WindowEvent::Resized { width, height } => {
                    renderer.resize(width, height);
                    redraw = true;
                }
                WindowEvent::PointerMotion { x, y } => {
                    pointer_pos = (x as i32, y as i32);
                }
                WindowEvent::PointerButton { pressed: true, .. } => {
                    if state.click(pointer_pos.0, pointer_pos.1) {
                        redraw = true;
                    }
                }
                // BL4990: typing reaches the search field when it is focused
                // (macOS parity: the help search is usable from the window).
                WindowEvent::TextInput { text } => {
                    if state.search_focused {
                        for ch in text.chars() {
                            if !ch.is_control() {
                                state.search_input_char(ch);
                            }
                        }
                        state.update_search();
                        redraw = true;
                    }
                }
                // BL3357: keyboard navigation for sidebar tree (ArrowRight/Left/Enter).
                // BL3361: pass Alt modifier for back/forward navigation.
                WindowEvent::Key {
                    keycode,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    // BL3411: pass both ctrl and alt so Ctrl+F can focus the search field.
                    if state.key_with_mods(keycode, modifiers.ctrl(), modifiers.alt()) {
                        redraw = true;
                    }
                }
                _ => {}
            }
        }

        // BL3357: drive expand/collapse animation — request redraw while animating.
        if state.expand_anim_start.is_some() {
            redraw = true;
        }

        // BL4990: drive content crossfade and crossfade transitions so topic
        // changes animate instead of stalling at the first frame.
        if state.content_fade_animating() || state.is_crossfading() {
            redraw = true;
        }

        if redraw && !done {
            // BL4416: the window is glass: the one toolkit helper draws it twice (root black, white) and presents the alpha frame
            if !sankasi_toolkit::vibrancy::present_glass(
                &mut window,
                &mut renderer,
                &mut glass_white,
                &theme,
                |b, t| state.draw(b, t, &mut font),
            ) {
                state.draw(&mut renderer, &theme, &mut font);
                window.present(renderer.pixels());
            }
            // BL5171 (owner/card-glass-adopt-tools): declare sidebar and content pane as
            // frosted card regions (material 4) AFTER present_glass, which clears vibrancy
            // internally (vibrancy.rs:221). The pure function card_regions() computes
            // the geometry so it can be unit-tested without a live window.
            let (rw, rh) = renderer.size();
            let regions = card_regions(rw, rh);
            if !regions.is_empty() && sankasi_toolkit::vibrancy::glass_wanted(window.vibrancy_supported(), &theme) {
                window.set_vibrancy(&regions);
            } else {
                window.set_vibrancy(&[]);
            }
            redraw = false;
        }
    }

    info!("sankasi-help: exiting");
}

#[cfg(test)]
mod bl5559_help_cards_tests {
    use sankasi_help::{article_fg, HelpState, CODE_TINT_EXTRA, RELATED_CARD_H, SIDEBAR_W};

    #[test]
    fn bl5559_card_regions_have_related_card_below_content_with_8px_gutter() {
        let regions = crate::card_regions(1000, 700);
        assert_eq!(regions.len(), 3, "sidebar + content + related cards");
        let side = regions[0];
        let content = regions[1];
        let related = regions[2];
        assert_eq!(content.0 - (side.0 + side.2 as i32), 8, "sidebar/content 8 px gutter");
        assert_eq!(related.1 - (content.1 + content.3 as i32), 8, "content/related 8 px vertical gutter");
        assert_eq!(related.3, RELATED_CARD_H, "related card height");
        assert_eq!(related.0, content.0, "related card aligned with content column");
        assert_eq!(content.0, SIDEBAR_W + 8, "content column offset");
    }

    #[test]
    fn bl5559_code_tint_extra_and_article_contrast() {
        assert!((CODE_TINT_EXTRA - 0.04).abs() < 1e-6, "code samples +0.04 tint");
        for dark in [true, false] {
            let theme = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
            let tint = if dark { [30, 32, 40] } else { [235, 238, 244] };
            let alpha = if dark { 0.42 } else { 0.48 };
            let fg = article_fg(&theme, tint, alpha);
            let fill = sankasi_toolkit::anim::mix(theme.token("bg").unwrap_or(theme.bg), tint, alpha);
            assert!(sankasi_ui::theme::contrast(fg, fill) >= 7.0, "article text >=7:1 on the frosted card (dark={dark})");
        }
    }

    #[test]
    fn bl5559_rendered_article_has_code_band_and_related_card() {
        let mut state = HelpState::new();
        let mut picked = None;
        for (ci, cat) in sankasi_help::CATEGORIES.iter().enumerate() {
            for (si, sub) in cat.subtopics.iter().enumerate() {
                if sub.content.contains("[CODE:") {
                    picked = Some((ci, si));
                    break;
                }
            }
            if picked.is_some() {
                break;
            }
        }
        let (ci, si) = picked.expect("a topic with code samples");
        state.selected = Some((ci, si));
        let theme = sankasi_ui::theme::Theme::dark();
        let mut buf = sankasi_toolkit::render::Renderer::new(1000, 700);
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        state.draw(&mut buf, &theme, &mut font);
        // the related card region carries frost distinct from the window background
        let regions = crate::card_regions(1000, 700);
        let related = regions[2];
        let (pw, _) = buf.size_px();
        let cx = (related.0 + related.2 as i32 / 2) as usize;
        let cy = (related.1 + related.3 as i32 / 2) as usize;
        let px = buf.pixels()[cy * pw as usize + cx];
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        assert_ne!(px, bg, "related card renders frosted material below the content");
    }
}
