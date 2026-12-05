//! Workspace recipe types for the Desktop Actions API.
//!
//! Recipes are stored as JSON files at `~/.config/sankasi/workspace-recipes/<name>.json`.
//! Each recipe describes a layout, apps to launch, post-launch commands and tags.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::types::LayoutSpec;
use crate::{DesktopActionsError, Result};

/// Metadata about a recipe (no full layout payload).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipeInfo {
    pub name: String,
    pub version: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// A post-launch command tied to an app role.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostLaunchCommand {
    pub app_role: String,
    pub command: String,
}

/// Full workspace recipe.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recipe {
    pub name: String,
    pub version: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub workspace: Option<i32>,
    pub layout: LayoutSpec,
    #[serde(default)]
    pub post_launch_commands: Vec<PostLaunchCommand>,
    #[serde(default)]
    pub tags: Vec<String>,
}

impl Recipe {
    /// Validate basic structural constraints. Returns an error describing
    /// what is wrong rather than panicking.
    pub fn validate(&self) -> Result<()> {
        if self.name.is_empty() {
            return Err(DesktopActionsError::MalformedRecipe(
                "recipe name is empty".into(),
            ));
        }
        if self.layout.slots.is_empty() {
            return Err(DesktopActionsError::MalformedRecipe(format!(
                "recipe '{}' has no layout slots",
                self.name
            )));
        }
        let valid_types = ["grid", "columns", "rows", "custom"];
        if !valid_types.contains(&self.layout.layout_type.as_str()) {
            return Err(DesktopActionsError::MalformedRecipe(format!(
                "recipe '{}' has invalid layout type '{}'",
                self.name, self.layout.layout_type
            )));
        }
        Ok(())
    }
}

/// Load a recipe from disk. Returns `RecipeNotFound` if the file is missing
/// and `MalformedRecipe` if it fails validation.
pub fn load_recipe(recipes_dir: &Path, name: &str) -> Result<Recipe> {
    let path = recipes_dir.join(format!("{}.json", name));
    if !path.exists() {
        return Err(DesktopActionsError::RecipeNotFound(name.to_string()));
    }
    let data = std::fs::read_to_string(&path)?;
    let recipe: Recipe = serde_json::from_str(&data)
        .map_err(|e| DesktopActionsError::MalformedRecipe(format!("{}: {}", name, e)))?;
    recipe.validate()?;
    Ok(recipe)
}

/// List all recipes in the directory, skipping malformed ones.
pub fn list_recipes(recipes_dir: &Path) -> Result<Vec<RecipeInfo>> {
    if !recipes_dir.exists() {
        return Ok(Vec::new());
    }
    let mut infos = Vec::new();
    for entry in std::fs::read_dir(recipes_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(recipe) = load_recipe(recipes_dir, &path.file_stem().unwrap().to_string_lossy()) {
            infos.push(RecipeInfo {
                name: recipe.name,
                version: recipe.version,
                created_at: recipe.created_at,
                updated_at: recipe.updated_at,
                tags: recipe.tags,
            });
        }
        // Malformed recipes are silently skipped per spec.
    }
    infos.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(infos)
}

/// Save a recipe to disk, creating the directory if needed.
pub fn save_recipe(recipes_dir: &Path, recipe: &Recipe) -> Result<()> {
    recipe.validate()?;
    std::fs::create_dir_all(recipes_dir)?;
    let path = recipes_dir.join(format!("{}.json", recipe.name));
    let json = serde_json::to_string_pretty(recipe)?;
    std::fs::write(&path, json)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::LayoutSlot;
    use tempfile::TempDir;

    fn sample_recipe(name: &str) -> Recipe {
        Recipe {
            name: name.into(),
            version: 1,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            workspace: Some(2),
            layout: LayoutSpec {
                layout_type: "columns".into(),
                slots: vec![
                    LayoutSlot {
                        app_id: "org.kde.konsole".into(),
                        role: Some("terminal".into()),
                        args: None,
                        x: 0.0,
                        y: 0.0,
                        w: 0.5,
                        h: 1.0,
                    },
                    LayoutSlot {
                        app_id: "org.kde.kate".into(),
                        role: Some("editor".into()),
                        args: None,
                        x: 0.5,
                        y: 0.0,
                        w: 0.5,
                        h: 1.0,
                    },
                ],
                gap_px: 8,
                respect_min_size: true,
            },
            post_launch_commands: vec![PostLaunchCommand {
                app_role: "terminal".into(),
                command: "cd ~/project && git pull".into(),
            }],
            tags: vec!["work".into(), "backend".into()],
        }
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = TempDir::new().unwrap();
        let recipe = sample_recipe("development");
        save_recipe(dir.path(), &recipe).unwrap();

        let loaded = load_recipe(dir.path(), "development").unwrap();
        assert_eq!(loaded.name, "development");
        assert_eq!(loaded.layout.slots.len(), 2);
        assert_eq!(loaded.post_launch_commands.len(), 1);
    }

    #[test]
    fn load_missing_returns_not_found() {
        let dir = TempDir::new().unwrap();
        let result = load_recipe(dir.path(), "nonexistent");
        assert!(matches!(
            result,
            Err(DesktopActionsError::RecipeNotFound(_))
        ));
    }

    #[test]
    fn malformed_recipe_rejected_on_load() {
        let dir = TempDir::new().unwrap();
        // Write a recipe with no slots
        let bad = r#"{
            "name": "broken",
            "version": 1,
            "created_at": "2026-10-31T10:00:00Z",
            "updated_at": "2026-10-31T10:00:00Z",
            "layout": {"type": "columns", "slots": [], "gap_px": 8}
        }"#;
        std::fs::write(dir.path().join("broken.json"), bad).unwrap();

        let result = load_recipe(dir.path(), "broken");
        assert!(matches!(
            result,
            Err(DesktopActionsError::MalformedRecipe(_))
        ));
    }

    #[test]
    fn list_recipes_skips_malformed() {
        let dir = TempDir::new().unwrap();
        save_recipe(dir.path(), &sample_recipe("alpha")).unwrap();
        save_recipe(dir.path(), &sample_recipe("beta")).unwrap();
        // Write a malformed file
        std::fs::write(dir.path().join("bad.json"), "{invalid json}").unwrap();

        let list = list_recipes(dir.path()).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "alpha");
        assert_eq!(list[1].name, "beta");
    }

    #[test]
    fn validate_rejects_empty_name() {
        let mut recipe = sample_recipe("");
        assert!(recipe.validate().is_err());
    }

    #[test]
    fn validate_rejects_invalid_layout_type() {
        let mut recipe = sample_recipe("test");
        recipe.layout.layout_type = "invalid".into();
        assert!(recipe.validate().is_err());
    }
}
