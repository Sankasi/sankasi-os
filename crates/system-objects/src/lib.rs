//! System Object Model (row 690): expose the Sankasi OS as platform objects.
//!
//! Objects are reachable uniformly from the UI, REST, GraphQL, MCP server,
//! automation workflows and the Desktop Actions API. This crate provides the
//! core [`Object`] trait, the [`ObjectRegistry`], error types, event primitives
//! and the first-slice object type definitions (Window, Workspace, App, Setting).

pub mod adapters;
pub mod app_setting_adapters;
pub mod audit;
pub mod error;
pub mod event_bus;
pub mod events;
pub mod permissions;
pub mod registry;
pub mod traits;
pub mod types;

#[cfg(test)]
mod integration;

pub use audit::{AuditEntry, AuditFilter, AuditLog, AuditOperation, AuditOutcome};
pub use error::ObjectError;
pub use event_bus::{EventBus, EventDelivery, SubscriberHandle};
pub use events::{ObjectEvent, Subscription};
pub use permissions::{
    AccessLevel, CapabilityToken, ConsentPolicy, PermissionChecker, PermissionDecision, PolicyGrant,
};
pub use registry::ObjectRegistry;
pub use traits::{ActionSpec, FieldDef, Object, QueryFilter};
pub use types::*;
