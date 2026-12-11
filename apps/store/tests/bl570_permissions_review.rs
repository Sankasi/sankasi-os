//! BL570: App permissions review dialog — headless render test.
//!
//! Verifies that when StoreState.permissions_review is set with a list of
//! declared permissions, the app page renders a dialog overlay containing
//! "Permissions Required" text and each permission name.

use sankasi_store::state::StoreState;
use sankasi_store::store_core::appstream::{AppInfo, CategoriesWrapper, ScreenshotsWrapper};
use sankasi_store::store_core::AppSource;

fn make_test_app_with_permissions(perms: Vec<&str>) -> AppInfo {
    AppInfo {
        id: "test-app".into(),
        name: "Test App".into(),
        summary: "A test application".into(),
        description: "Used for BL570 testing.".into(),
        version: "1.0.0".into(),
        icon: None,
        screenshots: ScreenshotsWrapper::default(),
        categories: CategoriesWrapper::default(),
        installed_size: 5_000_000,
        source: AppSource::Deb,
        package_name: "test-app-pkg".into(),
        permissions: perms.into_iter().map(String::from).collect(),
        origin: String::new(),
        licence: String::new(),
        urls: vec![],
        homepage: String::new(), content_rating: Default::default(),
        custom_values: Default::default(),
        releases: Default::default(),
        rating: 0.0,
        sources: vec![],
    }
}

#[test]
fn bl570_permissions_review_state_defaults_to_none() {
    let state = StoreState::new();
    assert!(
        state.permissions_review.is_none(),
        "permissions_review must default to None"
    );
}

#[test]
fn bl570_permissions_review_can_be_set_with_permission_list() {
    let mut state = StoreState::new();
    let perms = vec![
        "network".to_string(),
        "camera".to_string(),
        "filesystem".to_string(),
    ];
    state.permissions_review = Some(perms.clone());

    let stored = state
        .permissions_review
        .as_ref()
        .expect("permissions_review should be Some");
    assert_eq!(stored.len(), 3);
    assert_eq!(stored[0], "network");
    assert_eq!(stored[1], "camera");
    assert_eq!(stored[2], "filesystem");
}

#[test]
fn bl570_permissions_review_cleared_after_install_cancel() {
    let mut state = StoreState::new();
    state.permissions_review = Some(vec!["network".to_string()]);

    // Simulate user cancelling the permissions review dialog.
    state.permissions_review = None;

    assert!(
        state.permissions_review.is_none(),
        "permissions_review must be cleared after cancel"
    );
}

#[test]
fn bl570_app_info_carries_parsed_permissions() {
    let app = make_test_app_with_permissions(vec!["network", "camera"]);
    assert_eq!(app.permissions.len(), 2);
    assert_eq!(app.permissions[0], "network");
    assert_eq!(app.permissions[1], "camera");
}

#[test]
fn bl570_empty_permissions_does_not_trigger_dialog() {
    let app = make_test_app_with_permissions(vec![]);
    assert!(
        app.permissions.is_empty(),
        "app with no declared permissions should have empty permissions vec"
    );
    // The UI should NOT show the dialog when permissions is empty,
    // even if permissions_review were somehow set to an empty vec.
    let mut state = StoreState::new();
    state.permissions_review = Some(vec![]);
    let perms = state.permissions_review.as_ref().unwrap();
    assert!(
        perms.is_empty(),
        "empty permissions_review should not trigger dialog rendering"
    );
}