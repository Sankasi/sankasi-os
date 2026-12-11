//! BL2632: the Files preferences that are kept between runs besides the Trash rule (which `trash_service` keeps): the thumbnail size
//! (Small, Medium, Large) and whether remote places get thumbnails. Written to `~/.config/sankasi/files.json`.

use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThumbSize {
    Small,
    Medium,
    Large,
}

impl ThumbSize {
    pub const ALL: [ThumbSize; 3] = [ThumbSize::Small, ThumbSize::Medium, ThumbSize::Large];
    pub fn label(self) -> &'static str {
        match self {
            ThumbSize::Small => "Small",
            ThumbSize::Medium => "Medium",
            ThumbSize::Large => "Large",
        }
    }
    fn key(self) -> &'static str {
        match self {
            ThumbSize::Small => "small",
            ThumbSize::Medium => "medium",
            ThumbSize::Large => "large",
        }
    }
    /// How big a grid thumbnail is drawn against the card: the tile itself is smaller or larger (view.rs), the thumbnail fills it alike.
    pub fn scale(self) -> f32 {
        1.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prefs {
    pub thumb: ThumbSize,
    pub remote_thumbs: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        // BL5285: default grid icon size is 64 px (Large) per files-icons spec;
        // Medium (48 px) was too small for the spec's "grid 64px icon sizes".
        Self { thumb: ThumbSize::Large, remote_thumbs: true }
    }
}

fn path() -> Option<PathBuf> {
    Some(PathBuf::from(crate::tenv::var("HOME").ok()?).join(".config/sankasi/files.json"))
}

pub fn load() -> Prefs {
    let v = path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    let Some(v) = v else { return Prefs::default() };
    // BL5285: when no saved preference exists, default to Large (64 px grid icons) per spec.
    let thumb = ThumbSize::ALL.into_iter().find(|t| v["thumb_size"].as_str() == Some(t.key())).unwrap_or(ThumbSize::Large);
    Prefs { thumb, remote_thumbs: v["remote_thumbs"].as_bool().unwrap_or(true) }
}

pub fn save(p: &Prefs) -> std::io::Result<()> {
    let Some(f) = path() else { return Ok(()) };
    if let Some(dir) = f.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(f, serde_json::json!({ "thumb_size": p.thumb.key(), "remote_thumbs": p.remote_thumbs }).to_string())
}
