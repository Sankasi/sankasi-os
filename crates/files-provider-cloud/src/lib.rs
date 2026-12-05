//! Cloud storage for Files: a WebDAV (Nextcloud-style) provider with a per-account cache, on-demand placeholders, offline
//! pins, conflict handling, quota, resumable downloads and metered-link pause. See `provider::CloudProvider`.

pub mod accounts;
pub mod dav;
pub mod fixture;
pub mod provider;
pub mod util;

pub use accounts::{Accounts, AddError, SecretStore, SecretTool};
pub use provider::{Account, Availability, CloudProvider, DownloadError, Network, NetworkManager, OpenError, SyncOutcome};
