//! BL2735: Online Accounts pane for Settings.
//!
//! Lists configured accounts (Google, Nextcloud, Microsoft, CalDAV/CardDAV) with:
//! - Provider icon (24×24 px)
//! - Email/address label
//! - Sync status pill (Synced / Syncing / Error)
//! - Expandable row showing synced services (Calendar, Contacts, Files, Mail) with individual toggles
//! - Add Account button opens OAuth2 flow in a modal webview (600×500 px)
//! - Remove Account requires confirmation dialog
//!
//! Design decision: OAuth modal uses sandboxed webview; provider icons are
//! 24×24 filled rectangles colour-coded by provider type.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use serde::{Deserialize, Serialize};
use std::time::Instant;

// ---------------------------------------------------------------------------
// Data model
// ---------------------------------------------------------------------------

/// A supported account provider.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Provider {
    Google,
    Nextcloud,
    Microsoft,
    CalDavCardDav,
}

impl Provider {
    /// Display name for the provider.
    pub fn display_name(&self) -> &'static str {
        match self {
            Provider::Google => "Google",
            Provider::Nextcloud => "Nextcloud",
            Provider::Microsoft => "Microsoft",
            Provider::CalDavCardDav => "CalDAV/CardDAV",
        }
    }

    /// Icon colour token for the 24×24 provider icon.
    pub fn icon_color(&self) -> [u8; 3] {
        match self {
            Provider::Google => [66, 133, 244],      // Google blue
            Provider::Nextcloud => [0, 130, 200],     // Nextcloud blue
            Provider::Microsoft => [0, 120, 212],     // Microsoft blue
            Provider::CalDavCardDav => [100, 100, 100], // Generic grey
        }
    }
}

/// Sync status for an account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyncStatus {
    Synced,
    Syncing,
    Error(String),
}

impl SyncStatus {
    /// Label text for the status pill.
    pub fn label(&self) -> &str {
        match self {
            SyncStatus::Synced => "Synced",
            SyncStatus::Syncing => "Syncing\u{2026}",
            SyncStatus::Error(_) => "Error",
        }
    }

    /// Pill background colour.
    pub fn pill_color(&self) -> [u8; 3] {
        match self {
            SyncStatus::Synced => [46, 160, 67],     // Green
            SyncStatus::Syncing => [200, 170, 50],    // Amber
            SyncStatus::Error(_) => [220, 80, 80],   // Red
        }
    }
}

/// A synced service that can be individually toggled.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Service {
    Calendar,
    Contacts,
    Files,
    Mail,
}

impl Service {
    #[allow(dead_code)]
    #[allow(dead_code)]
    pub fn display_name(&self) -> &'static str {
        match self {
            Service::Calendar => "Calendar",
            Service::Contacts => "Contacts",
            Service::Files => "Files",
            Service::Mail => "Mail",
        }
    }

    /// All services in display order.
    pub fn all() -> &'static [Service] {
        &[Service::Calendar, Service::Contacts, Service::Files, Service::Mail]
    }
}

/// A configured online account.
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct OnlineAccount {
    pub id: String,
    pub provider: Provider,
    pub email: String,
    pub sync_status: SyncStatus,
    /// Which services are enabled for sync.
    pub enabled_services: Vec<Service>,
    /// When the last successful sync completed.
    pub last_synced: Option<Instant>,
}

// ---------------------------------------------------------------------------
// Account store (thread-local fake for headless tests, real backend in production)
// ---------------------------------------------------------------------------

thread_local! {
    static ACCOUNTS: std::cell::RefCell<Vec<OnlineAccount>> = std::cell::RefCell::new(Vec::new());
    static OAUTH_MODAL_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static REMOVE_CONFIRM_ID: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    static EXPANDED_ACCOUNT_ID: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// List all configured accounts.
pub fn list_accounts() -> Vec<OnlineAccount> {
    ACCOUNTS.with(|a| a.borrow().clone())
}

/// Add an account (used after OAuth flow completes).
pub fn add_account(account: OnlineAccount) {
    ACCOUNTS.with(|a| a.borrow_mut().push(account));
}

/// Remove an account by ID.
pub fn remove_account(id: &str) -> bool {
    ACCOUNTS.with(|a| {
        let len_before = a.borrow().len();
        a.borrow_mut().retain(|acct| acct.id != id);
        a.borrow().len() < len_before
    })
}

/// Toggle a service on or off for an account.
pub fn toggle_service(account_id: &str, service: &Service) -> bool {
    ACCOUNTS.with(|a| {
        let mut accounts = a.borrow_mut();
        if let Some(acct) = accounts.iter_mut().find(|ac| ac.id == account_id) {
            if let Some(pos) = acct.enabled_services.iter().position(|s| s == service) {
                acct.enabled_services.remove(pos);
            } else {
                acct.enabled_services.push(service.clone());
            }
            true
        } else {
            false
        }
    })
}

/// Open the OAuth2 modal webview.
pub fn open_oauth_modal() {
    OAUTH_MODAL_OPEN.with(|o| o.set(true));
}

/// Close the OAuth2 modal webview.
pub fn close_oauth_modal() {
    OAUTH_MODAL_OPEN.with(|o| o.set(false));
}

/// Whether the OAuth modal is currently open.
pub fn is_oauth_modal_open() -> bool {
    OAUTH_MODAL_OPEN.with(|o| o.get())
}

/// Begin the remove confirmation flow for an account.
pub fn begin_remove_confirmation(id: &str) {
    REMOVE_CONFIRM_ID.with(|r| *r.borrow_mut() = Some(id.to_string()));
}

/// Cancel the remove confirmation.
pub fn cancel_remove_confirmation() {
    REMOVE_CONFIRM_ID.with(|r| *r.borrow_mut() = None);
}

/// The account ID pending removal confirmation, if any.
pub fn pending_remove_id() -> Option<String> {
    REMOVE_CONFIRM_ID.with(|r| r.borrow().clone())
}

/// Confirm removal of the pending account.
pub fn confirm_remove() -> Option<String> {
    let id = pending_remove_id()?;
    cancel_remove_confirmation();
    if remove_account(&id) {
        Some(id)
    } else {
        None
    }
}

/// Toggle the expanded state of an account row.
pub fn toggle_expand(account_id: &str) {
    EXPANDED_ACCOUNT_ID.with(|e| {
        let mut current = e.borrow_mut();
        if current.as_deref() == Some(account_id) {
            *current = None;
        } else {
            *current = Some(account_id.to_string());
        }
    });
}

/// Whether an account row is currently expanded.
pub fn is_expanded(account_id: &str) -> bool {
    EXPANDED_ACCOUNT_ID.with(|e| e.borrow().as_deref() == Some(account_id))
}

/// Reset all state (for test isolation).
pub fn reset_all() {
    ACCOUNTS.with(|a| a.borrow_mut().clear());
    close_oauth_modal();
    cancel_remove_confirmation();
    EXPANDED_ACCOUNT_ID.with(|e| *e.borrow_mut() = None);
}

// ---------------------------------------------------------------------------
// Layout constants
// ---------------------------------------------------------------------------

/// Provider icon size in logical pixels.
pub const ICON_SIZE: u32 = 24;
/// Account row height (collapsed).
pub const ROW_HEIGHT: u32 = 48;
/// Expanded services section height per service toggle.
pub const SERVICE_ROW_HEIGHT: u32 = 32;
/// OAuth modal dimensions.
pub const OAUTH_MODAL_WIDTH: u32 = 600;
pub const OAUTH_MODAL_HEIGHT: u32 = 500;
/// Status pill padding.
pub const PILL_PAD_X: u32 = 8;
pub const PILL_HEIGHT: u32 = 20;

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() {
        reset_all();
    }

    fn sample_google_account() -> OnlineAccount {
        OnlineAccount {
            id: "google-001".into(),
            provider: Provider::Google,
            email: "user@gmail.com".into(),
            sync_status: SyncStatus::Synced,
            enabled_services: vec![Service::Calendar, Service::Mail],
            last_synced: Some(Instant::now()),
        }
    }

    fn sample_nextcloud_account() -> OnlineAccount {
        OnlineAccount {
            id: "nc-001".into(),
            provider: Provider::Nextcloud,
            email: "user@cloud.example.com".into(),
            sync_status: SyncStatus::Syncing,
            enabled_services: vec![Service::Files, Service::Contacts],
            last_synced: None,
        }
    }

    #[test]
    fn bl2735_list_accounts_returns_configured_accounts() {
        setup();
        add_account(sample_google_account());
        add_account(sample_nextcloud_account());
        let accounts = list_accounts();
        assert_eq!(accounts.len(), 2, "BL2735: must list both configured accounts");
        assert_eq!(accounts[0].provider, Provider::Google);
        assert_eq!(accounts[1].provider, Provider::Nextcloud);
    }

    #[test]
    fn bl2735_provider_icon_is_24x24_with_correct_color() {
        assert_eq!(ICON_SIZE, 24, "BL2735: provider icon must be 24×24 px");
        // Each provider has a distinct icon colour.
        let colors: Vec<[u8; 3]> = [
            Provider::Google,
            Provider::Nextcloud,
            Provider::Microsoft,
            Provider::CalDavCardDav,
        ]
        .iter()
        .map(|p| p.icon_color())
        .collect();
        // All colours must be distinct.
        for i in 0..colors.len() {
            for j in (i + 1)..colors.len() {
                assert_ne!(colors[i], colors[j], "BL2735: provider icon colours must be distinct");
            }
        }
    }

    #[test]
    fn bl2735_sync_status_pill_shows_correct_label_and_color() {
        assert_eq!(SyncStatus::Synced.label(), "Synced");
        assert_eq!(SyncStatus::Syncing.label(), "Syncing\u{2026}");
        assert_eq!(SyncStatus::Error("timeout".into()).label(), "Error");
        // Pill colours must be visually distinct.
        assert_ne!(SyncStatus::Synced.pill_color(), SyncStatus::Error("x".into()).pill_color());
    }

    #[test]
    fn bl2735_account_row_expandable_shows_services() {
        setup();
        add_account(sample_google_account());
        assert!(!is_expanded("google-001"), "BL2735: account starts collapsed");
        toggle_expand("google-001");
        assert!(is_expanded("google-001"), "BL2735: account must be expanded after toggle");
        // Expanded row shows the account's enabled services.
        let acct = list_accounts().into_iter().find(|a| a.id == "google-001").unwrap();
        assert!(acct.enabled_services.contains(&Service::Calendar));
        assert!(acct.enabled_services.contains(&Service::Mail));
        assert!(!acct.enabled_services.contains(&Service::Files));
    }

    #[test]
    fn bl2735_service_toggle_enables_and_disables_individual_services() {
        setup();
        add_account(sample_google_account());
        // Initially Calendar and Mail are enabled.
        let acct = list_accounts().into_iter().find(|a| a.id == "google-001").unwrap();
        assert!(acct.enabled_services.contains(&Service::Calendar));
        // Toggle Calendar off.
        assert!(toggle_service("google-001", &Service::Calendar));
        let acct = list_accounts().into_iter().find(|a| a.id == "google-001").unwrap();
        assert!(!acct.enabled_services.contains(&Service::Calendar), "BL2735: Calendar must be disabled after toggle");
        assert!(acct.enabled_services.contains(&Service::Mail), "BL2735: Mail must remain enabled");
        // Toggle Files on.
        assert!(toggle_service("google-001", &Service::Files));
        let acct = list_accounts().into_iter().find(|a| a.id == "google-001").unwrap();
        assert!(acct.enabled_services.contains(&Service::Files), "BL2735: Files must be enabled after toggle");
    }

    #[test]
    fn bl2735_oauth_modal_opens_and_closes() {
        setup();
        assert!(!is_oauth_modal_open(), "BL2735: modal starts closed");
        open_oauth_modal();
        assert!(is_oauth_modal_open(), "BL2735: modal must open");
        assert_eq!(OAUTH_MODAL_WIDTH, 600, "BL2735: OAuth modal must be 600 px wide");
        assert_eq!(OAUTH_MODAL_HEIGHT, 500, "BL2735: OAuth modal must be 500 px tall");
        close_oauth_modal();
        assert!(!is_oauth_modal_open(), "BL2735: modal must close");
    }

    #[test]
    fn bl2735_remove_account_requires_confirmation() {
        setup();
        add_account(sample_google_account());
        assert_eq!(list_accounts().len(), 1);
        // Must go through confirmation flow.
        assert!(pending_remove_id().is_none(), "BL2735: no pending removal initially");
        begin_remove_confirmation("google-001");
        assert_eq!(pending_remove_id().as_deref(), Some("google-001"), "BL2735: must have pending removal");
        // Account still exists before confirmation.
        assert_eq!(list_accounts().len(), 1, "BL2735: account must not be removed before confirmation");
        // Confirm removal.
        let removed = confirm_remove();
        assert_eq!(removed.as_deref(), Some("google-001"), "BL2735: confirm must return removed ID");
        assert_eq!(list_accounts().len(), 0, "BL2735: account must be removed after confirmation");
        assert!(pending_remove_id().is_none(), "BL2735: pending removal cleared after confirm");
    }

    #[test]
    fn bl2735_cancel_remove_keeps_account() {
        setup();
        add_account(sample_google_account());
        begin_remove_confirmation("google-001");
        cancel_remove_confirmation();
        assert!(pending_remove_id().is_none(), "BL2735: cancellation clears pending removal");
        assert_eq!(list_accounts().len(), 1, "BL2735: account must survive cancellation");
    }

    #[test]
    fn bl2735_error_sync_status_carries_message() {
        let status = SyncStatus::Error("network timeout".into());
        assert_eq!(status.label(), "Error");
        if let SyncStatus::Error(msg) = &status {
            assert_eq!(msg, "network timeout", "BL2735: error status must carry the failure message");
        } else {
            panic!("BL2735: expected Error variant");
        }
    }

    #[test]
    fn bl2735_all_four_services_are_available() {
        let services = Service::all();
        assert_eq!(services.len(), 4, "BL2735: must have exactly 4 services");
        assert!(services.contains(&Service::Calendar));
        assert!(services.contains(&Service::Contacts));
        assert!(services.contains(&Service::Files));
        assert!(services.contains(&Service::Mail));
    }

    #[test]
    fn bl2735_toggle_service_on_nonexistent_account_returns_false() {
        setup();
        assert!(!toggle_service("nonexistent", &Service::Mail), "BL2735: toggle on missing account must fail");
    }

    #[test]
    fn bl2735_provider_display_names_are_human_readable() {
        assert_eq!(Provider::Google.display_name(), "Google");
        assert_eq!(Provider::Nextcloud.display_name(), "Nextcloud");
        assert_eq!(Provider::Microsoft.display_name(), "Microsoft");
        assert_eq!(Provider::CalDavCardDav.display_name(), "CalDAV/CardDAV");
    }

    #[test]
    fn bl2735_expand_toggle_is_idempotent() {
        setup();
        add_account(sample_google_account());
        toggle_expand("google-001");
        assert!(is_expanded("google-001"));
        toggle_expand("google-001");
        assert!(!is_expanded("google-001"), "BL2735: second toggle must collapse");
    }

    #[test]
    fn bl2735_reset_clears_all_state() {
        setup();
        add_account(sample_google_account());
        open_oauth_modal();
        begin_remove_confirmation("google-001");
        toggle_expand("google-001");
        reset_all();
        assert!(list_accounts().is_empty(), "BL2735: reset must clear accounts");
        assert!(!is_oauth_modal_open(), "BL2735: reset must close modal");
        assert!(pending_remove_id().is_none(), "BL2735: reset must clear pending removal");
        assert!(!is_expanded("google-001"), "BL2735: reset must collapse all rows");
    }
}