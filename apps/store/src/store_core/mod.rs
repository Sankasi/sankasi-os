//! Headless-testable core logic for the App Store.
//!
//! This module contains no Wayland or rendering code — it can be tested without a display server.
//! The UI layer (`ui/`) consumes these types and traits.

pub mod appstream;
pub mod catalog;
pub mod catalog_cache;
pub mod dep11;
pub mod repo_packages;
pub mod flatpak;
pub mod flathub;
pub mod licence;
pub mod packagekit;
pub mod rating;

pub use appstream::AppInfo;
#[allow(unused_imports)] // BL4845 warnings sweep: test-only re-exports
#[allow(unused_imports)] // BL4845 warnings sweep
pub use catalog::{Catalog, SearchFilter};
#[allow(unused_imports)] // BL4845 warnings sweep: test-only re-exports
pub use flatpak::FlatpakError;
pub use packagekit::{InstallProgress, PackageKitBackend};

/// Source of an application entry in the unified catalog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum AppSource {
    /// Debian package via apt/PackageKit.
    #[default]
    Deb,
    /// Flatpak app from Flathub or another remote.
    Flatpak,
}

impl AppSource {
    /// Human-readable display name for UI labels.
    pub fn display_name(&self) -> &'static str {
        match self {
            AppSource::Deb => "Debian",
            AppSource::Flatpak => "Flathub",
        }
    }
}