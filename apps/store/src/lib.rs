//! Sankasi Store — native lightweight App Store for Sankasi OS.
//!
//! This crate is split into two layers:
//!
//! - `core` — headless-testable logic: AppStream parsing, catalog search, PackageKit trait
//!   with a fake backend. No Wayland, no rendering, no D-Bus at test time.
//! - `ui` — the Wayland layer-shell client that draws the store window using tiny-skia,
//!   cosmic-text and sankasi-ui tokens (same toolkit as `sankasi-top-bar-native`).

pub mod store_core;
pub mod dbus;
pub mod screenshot_cache;
pub mod icon_loader;
pub use sankasi_updates::changelog;
/// BL295: public so integration tests can construct and inspect StoreState.
pub mod disclosure_motion;
pub mod changelog_sheet;
pub mod state;
pub mod v3_sections;
/// BL306: read-only ODRS ratings and reviews client with fake-server tests.
pub mod odrs;
/// BL333: install queue with per-item progress, cancel, and fake-backend tests.
pub mod install_queue;
/// BL3467: failed installs: codes, the 24 hour retry from the checkpoint, Report Issue after three.
pub mod install_failure;
pub mod catalog_refresh;
pub mod storelog;
pub mod confirm;
pub mod disk_full;
pub mod user_data;
pub mod net_status;
pub mod browse_model;
pub mod design;
pub mod net_error_banner;
pub mod offline_banner;
pub mod restart_dialog;
pub mod rollback;
pub mod version_history;
pub mod updates;
pub mod search;
pub mod apt_info;
pub mod links;
pub mod installed_apps;
/// BL503: repository settings — list, enable/disable, add third-party repos.
pub mod repos;

pub mod local_deb;

/// BL503 native repository settings model and painter.
pub mod ui_repos;

pub mod permissions;
pub mod a11y;
#[cfg(test)]
mod a11y_bl2195_tests;
#[cfg(test)]
mod bl2637_tests;
/// BL2989: Store card AT-SPI accessibility model — article role, push_button state, static rating, Read more link.
pub mod bl2989_store_card_a11y;
pub mod ui_titlebar;
pub mod focusnav;

// ---------------------------------------------------------------------------
// BL2637: Changelog markdown sanitization and typography constants
// ---------------------------------------------------------------------------

/// BL2637: max height of the inline changelog panel in px (with scroll).
pub const CHANGELOG_MAX_HEIGHT: u32 = 240;
/// BL2637: body text size for rendered changelog content (px).
pub const CHANGELOG_BODY_SIZE: f32 = 13.0;
/// BL2637: heading text size for rendered changelog content (px, weight 600).
pub const CHANGELOG_HEADING_SIZE: f32 = 15.0;

/// BL2637: sanitize markdown content by stripping HTML tags, script blocks,
/// style blocks, event handlers, and javascript: URIs. Returns cleaned text
/// safe for rendering in the changelog panel.
pub fn sanitize_markdown(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c == '<' {
            // Consume the entire tag.
            chars.next(); // consume '<'
            let mut tag_content = String::new();
            let mut closed = false;
            for tc in chars.by_ref() {
                if tc == '>' {
                    closed = true;
                    break;
                }
                tag_content.push(tc);
            }
            if !closed {
                // Malformed tag: emit as-is.
                out.push('<');
                out.push_str(&tag_content);
                continue;
            }
            let tag_lower = tag_content.to_lowercase();
            let tag_name = tag_lower.split_whitespace().next().unwrap_or("");
            let tag_name = tag_name.trim_start_matches('/');
            // Strip dangerous elements entirely.
            if matches!(tag_name, "script" | "style" | "iframe" | "object" | "embed" | "form" | "input") {
                // If it's an opening tag, skip until the matching close tag.
                if !tag_content.starts_with('/') {
                    let _close_tag = format!("</{}>", tag_name);
                    let mut depth = 1;
                    while depth > 0 {
                        match chars.next() {
                            Some('<') => {
                                let mut inner = String::new();
                                for ic in chars.by_ref() {
                                    if ic == '>' { break; }
                                    inner.push(ic);
                                }
                                let inner_lower = inner.to_lowercase();
                                let inner_name = inner_lower.split_whitespace().next().unwrap_or("").trim_start_matches('/');
                                if inner_name == tag_name {
                                    if inner_lower.starts_with('/') {
                                        depth -= 1;
                                    } else {
                                        depth += 1;
                                    }
                                }
                            }
                            None => break,
                            Some(_) => {} // Skip non-tag characters inside dangerous element.
                        }
                    }
                }
                continue;
            }
            // For safe tags, strip event handlers and javascript: URIs from attributes.
            let sanitized_attrs: Vec<&str> = tag_content
                .split_whitespace()
                .filter(|attr| {
                    let al = attr.to_lowercase();
                    !al.starts_with("on") && !al.contains("javascript:")
                })
                .collect();
            if tag_content.starts_with('/') {
                out.push_str("</");
                out.push_str(tag_name);
                out.push('>');
            } else {
                out.push('<');
                out.push_str(&sanitized_attrs.join(" "));
                if tag_content.ends_with('/') {
                    out.push_str(" /");
                }
                out.push('>');
            }
        } else {
            out.push(c);
            chars.next();
        }
    }
    out
}
