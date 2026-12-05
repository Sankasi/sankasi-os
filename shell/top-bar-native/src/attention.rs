//! Attention belongs to the app icon, and clears when the user focuses it.
pub fn requested(apps: &[String], app: &str, active: bool) -> bool {
    !active && apps.iter().any(|a| crate::bar::same_app(a, app))
}
#[cfg(test)]
mod tests {
    #[test]
    fn bl431_only_requested_background_app_highlights_and_clear_is_observed() {
        let apps = vec!["sankasi-files".to_string()];
        assert!(super::requested(&apps, "sankasi-files", false));
        assert!(!super::requested(&apps, "sankasi-files", true));
        assert!(!super::requested(&apps, "sankasi-settings", false));
        assert!(!super::requested(&[], "sankasi-files", false));
    }
}
