//! Real PackageKit backend and AppStream metadata loader.
//!
//! The PackageKit backend uses `pkcon` CLI for reliable operation in containers
//! and on real systems. Polkit authentication is handled automatically.

pub mod packagekit;
pub mod appstream_loader;
pub mod pk_resolve;
pub mod package_search;
pub mod flatpak_cli;

#[allow(unused_imports)] // BL4845 warnings sweep: test-only re-exports
pub use packagekit::{RealPackageKit, list_installed_packages, list_installed_packages_sync};
#[allow(unused_imports)] // BL4845 warnings sweep
pub use packagekit::get_updates_sync;
#[allow(unused_imports)] // BL4845 warnings sweep: test-only re-exports
pub use appstream_loader::{load_appstream_catalog, load_repo_catalog, CatalogSources};