//! BL2823 (settings/permission-denied, P1): restricted panes show a permission-denied overlay
//! with shield-lock icon, headline and body text when the current user lacks admin access.
//! All controls are disabled (hits cleared) and no action buttons are shown.

use crate::accounts::{self, FakeAccountsService};
use crate::panels::{self, Panel};
use crate::state::SettingsState;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn with_fake_deny<F: FnOnce()>(f: F) {
    let fa = FakeAccountsService::new();
    fa.set_polkit_allows(false);
    accounts::install_fake_accounts(fa);
    f();
    accounts::remove_fake_accounts();
}

fn with_fake_allow<F: FnOnce()>(f: F) {
    let fa = FakeAccountsService::new();
    fa.set_polkit_allows(true);
    accounts::install_fake_accounts(fa);
    f();
    accounts::remove_fake_accounts();
}

/// BL2823: Users pane is restricted when polkit denies.
#[test]
fn bl2823_users_pane_is_restricted_when_polkit_denies() {
    with_fake_deny(|| {
        assert!(panels::is_restricted_pane(Panel::Users));
    });
}

/// BL2823: Power pane is restricted when polkit denies.
#[test]
fn bl2823_power_pane_is_restricted_when_polkit_denies() {
    with_fake_deny(|| {
        assert!(panels::is_restricted_pane(Panel::Power));
    });
}

/// BL2823: non-restricted panes are never flagged regardless of polkit state.
#[test]
fn bl2823_non_restricted_panes_are_never_flagged() {
    with_fake_deny(|| {
        assert!(!panels::is_restricted_pane(Panel::Display));
        assert!(!panels::is_restricted_pane(Panel::Network));
        assert!(!panels::is_restricted_pane(Panel::Sound));
        assert!(!panels::is_restricted_pane(Panel::Appearance));
        assert!(!panels::is_restricted_pane(Panel::About));
    });
}

/// BL2823: restricted panes are not flagged when polkit allows.
#[test]
fn bl2823_restricted_panes_allowed_when_polkit_allows() {
    with_fake_allow(|| {
        assert!(!panels::is_restricted_pane(Panel::Users));
        assert!(!panels::is_restricted_pane(Panel::Power));
    });
}

/// BL2823: the permission-denied overlay clears all hit targets so no control is interactive.
#[test]
fn bl2823_permission_denied_clears_hits() {
    use crate::panels::hits;
    // Register a dummy hit target.
    hits::clear();
    hits::add(10, 10, 100, 40, hits::Act::Ntp);
    assert!(!hits::all().is_empty(), "precondition: a hit target exists");

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 600);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));

    panels::draw_permission_denied(&mut buf, &theme, &mut font, 0, 0, 800);
    assert!(hits::all().is_empty(), "BL2823: draw_permission_denied must clear all hit targets");
}

/// BL2823: the permission-denied overlay paints pixels (not blank) in the content area.
#[test]
fn bl2823_permission_denied_paints_content() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 600);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.clear(bg);
    let blank = buf.pixels().to_vec();

    panels::draw_permission_denied(&mut buf, &theme, &mut font, 0, 0, 800);
    assert_ne!(buf.pixels(), &blank[..], "BL2823: overlay must paint visible content");
}

/// BL2823: when restricted, draw_active_panel shows the overlay instead of interactive controls.
#[test]
fn bl2823_restricted_pane_shows_overlay_not_controls() {
    with_fake_deny(|| {
        let mut state = SettingsState::new();
        state.jump_to_panel(SettingsState::panel_from_env(Some("Users")).unwrap());

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1280, 800);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));

        state.draw_active_panel(&mut buf, &theme, &mut font, 272, 16, 976);

        // No interactive controls should be registered.
        assert!(
            crate::panels::hits::all().is_empty(),
            "BL2823: restricted pane must not register any interactive controls"
        );
    });
}

/// BL2823: when allowed, draw_active_panel shows normal controls (not the overlay).
#[test]
fn bl2823_allowed_pane_shows_normal_controls() {
    with_fake_allow(|| {
        let mut state = SettingsState::new();
        state.jump_to_panel(SettingsState::panel_from_env(Some("Users")).unwrap());

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1280, 800);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));

        state.draw_active_panel(&mut buf, &theme, &mut font, 272, 16, 976);

        // Normal controls should be registered (the Users pane has interactive elements).
        assert!(
            !crate::panels::hits::all().is_empty(),
            "BL2823: allowed pane must register interactive controls"
        );
    });
}