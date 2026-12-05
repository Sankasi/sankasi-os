//! The Settings host (docs/design/settings-host.md): pane declarations, identity resolution, sidebar ordering,
//! search vocabulary, deep links and pane-scoped failures. The host places panes; panes render themselves.
#![allow(dead_code)]

pub mod broker;
pub mod index_model;
pub mod sandbox;
pub mod search_semantics;
pub mod capability;
pub mod declaration;
pub mod header;
pub mod mark;
pub mod loader;
#[cfg(feature = "panes")]
pub mod glue;
pub mod resolve;
pub mod ordering;
pub mod vocabulary;
pub mod failure;
pub mod link;
#[cfg(feature = "panes")]
pub mod sidebar;
pub mod roam;
pub mod audit;
