//! Shared types for the Desktop Actions API.

use serde::{Deserialize, Serialize};

/// Result of a desktop action.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionResult {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undo_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audit_id: Option<String>,
}

impl ActionResult {
    pub fn success(undo_token: Option<String>, audit_id: String) -> Self {
        Self {
            ok: true,
            undo_token,
            error: None,
            audit_id: Some(audit_id),
        }
    }

    pub fn denied(audit_id: String) -> Self {
        Self {
            ok: false,
            undo_token: None,
            error: Some("permission_denied".into()),
            audit_id: Some(audit_id),
        }
    }
}

/// Window metadata returned by list_windows.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowInfo {
    pub id: String,
    pub app_id: String,
    pub title: String,
    pub workspace: i32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub focused: bool,
}

/// Workspace metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceInfo {
    pub index: i32,
    pub name: String,
    pub active: bool,
}

/// Layout specification for arrange_windows / preview_layout.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutSpec {
    #[serde(rename = "type")]
    pub layout_type: String,
    pub slots: Vec<LayoutSlot>,
    #[serde(default)]
    pub gap_px: i32,
    #[serde(default)]
    pub respect_min_size: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutSlot {
    pub app_id: String,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub args: Option<Vec<String>>,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub w: f64,
    #[serde(default)]
    pub h: f64,
}

/// Search result from the search provider surface.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub id: String,
    pub provider: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// System toggle state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToggleInfo {
    pub name: String,
    pub value: bool,
    pub label: String,
}

pub type ToggleState = ToggleInfo;
