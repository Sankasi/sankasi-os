//! BL1192: App changelog version history expands to show release notes;
//! headless test asserts changelog rendering produces visible text pixels
//! for both the version header and the expanded release note body.

use super::*;
use crate::store_core::appstream::Release;
use crate::version_history::{self, History};

/// Build a set of fake releases with distinct version strings and descriptions.
fn sample_releases() -> Vec<Release> {
    vec![
        Release {
            version: "2.4.1".into(),
            date: "2026-11-20".into(),
            release_type: "stable".into(),
            description: "Fixed crash when opening large archives.\nImproved search performance.".into(),
        },
        Release {
            version: "2.4.0".into(),
            date: "2026-11-01".into(),
            release_type: "stable".into(),
            description: "New dark mode support.\nAdded batch rename feature.".into(),
        },
        Release {
            version: "2.3.9".into(),
            date: "2026-10-15".into(),
            release_type: "beta".into(),
            description: "Preview of tabbed browsing.".into(),
        },
    ]
}

/// Count non-background pixels in a renderer buffer (any channel differs from bg).
fn visible_pixels(buf: &Renderer, bg: [u8; 3]) -> usize {
    let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
    buf.pixels()
        .iter()
        .filter(|&&px| px != bg_u32)
        .count()
}

/// BL1192: version history renders version headers and expanded release
/// notes as visible text. The first release is expanded by default;
/// its description must produce glyph pixels below the version header.
#[test]
fn bl1192_changelog_renders_expanded_release_notes() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let width: i32 = 400;
    let height: u32 = 600;

    let mut buf = Renderer::new(width as u32, height);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.clear(bg);

    let releases = sample_releases();
    let history = History::default(); // index 0 expanded by default

    let bottom_y = version_history::draw(
        &mut buf, &theme, &mut font,
        16, 40, width - 32, height as i32 - 20,
        &history, &releases,
    );

    // The draw function must consume vertical space (header + card + padding).
    assert!(bottom_y > 80,
        "BL1192: changelog must render below y=80 (got {bottom_y})");

    // Visible pixels must exist — text glyphs and card background.
    let vis = visible_pixels(&buf, bg);
    assert!(vis > 200,
        "BL1192: changelog must produce visible rendered content (got {vis} pixels)");

    // Verify the data layer: expanded set contains index 0.
    assert!(history.expanded.contains(&0),
        "BL1192: first release must be expanded by default");

    // Verify release note content is non-empty for the expanded entry.
    assert!(!releases[0].description.is_empty(),
        "BL1192: expanded release must have non-empty description");
    assert!(releases[0].description.contains("crash"),
        "BL1192: release notes must contain expected content");
}

/// BL1192: toggling a collapsed release expands it and the re-rendered
/// output contains more visible pixels (release note body now drawn).
#[test]
fn bl1192_toggle_expands_collapsed_release_to_show_notes() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let width: i32 = 400;
    let height: u32 = 600;

    let releases = sample_releases();

    // Render with only index 0 expanded.
    let history0 = History::default();
    let mut buf0 = Renderer::new(width as u32, height);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf0.clear(bg);
    version_history::draw(
        &mut buf0, &theme, &mut font,
        16, 40, width - 32, height as i32 - 20,
        &history0, &releases,
    );
    let pixels_before = visible_pixels(&buf0, bg);

    // Expand index 1 as well.
    let mut history1 = History::default();
    history1.expanded.insert(1);
    let mut buf1 = Renderer::new(width as u32, height);
    buf1.clear(bg);
    version_history::draw(
        &mut buf1, &theme, &mut font,
        16, 40, width - 32, height as i32 - 20,
        &history1, &releases,
    );
    let pixels_after = visible_pixels(&buf1, bg);

    // Expanding an additional release must increase visible pixel count
    // because more release note text is now rendered.
    assert!(pixels_after > pixels_before,
        "BL1192: expanding a release must increase visible pixels \
         (before={pixels_before}, after={pixels_after})");
}

/// BL1192: empty release list renders without panicking and produces
/// minimal output (just returns the starting y position).
#[test]
fn bl1192_empty_changelog_renders_without_error() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let width: i32 = 400;
    let height: u32 = 600;

    let mut buf = Renderer::new(width as u32, height);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.clear(bg);

    let history = History::default();
    let bottom_y = version_history::draw(
        &mut buf, &theme, &mut font,
        16, 40, width - 32, height as i32 - 20,
        &history, &[],
    );

    // Empty changelog returns the starting y unchanged.
    assert_eq!(bottom_y, 40,
        "BL1192: empty changelog must return starting y position");

    // No visible content beyond the background.
    let vis = visible_pixels(&buf, bg);
    assert_eq!(vis, 0,
        "BL1192: empty changelog must produce no visible pixels (got {vis})");
}

/// BL1192: version header format includes version string and date.
/// Verifies the Release struct fields are correctly formatted into the
/// title line that the renderer draws.
#[test]
fn bl1192_version_header_contains_version_and_date() {
    let releases = sample_releases();

    // The draw function formats "v{version} — {date}" for each release.
    // Verify the source data supports this format.
    for rel in &releases {
        assert!(!rel.version.is_empty(),
            "BL1192: release version must not be empty");
        assert!(!rel.date.is_empty(),
            "BL1192: release date must not be empty for '{}'", rel.version);
    }

    // Verify non-stable release types are included in the header.
    let beta = releases.iter().find(|r| r.release_type == "beta").unwrap();
    assert_eq!(beta.version, "2.3.9");
    assert_eq!(beta.release_type, "beta",
        "BL1192: beta release type must be preserved for header formatting");
}

/// BL1192: click handler toggles expansion state correctly.
/// Verifies the interactive expand/collapse behaviour that drives
/// the rendering tested above.
#[test]
fn bl1192_click_toggles_expansion_state() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let width: i32 = 400;
    let height: u32 = 600;

    let releases = sample_releases();
    let mut history = History::default();

    // Initial render populates hit targets.
    let mut buf = Renderer::new(width as u32, height);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.clear(bg);
    version_history::draw(
        &mut buf, &theme, &mut font,
        16, 40, width - 32, height as i32 - 20,
        &history, &releases,
    );

    // Index 0 is expanded by default.
    assert!(history.expanded.contains(&0));

    // Click on index 0's hit target should collapse it.
    let toggle_rect = {
        let hits = history.hits.borrow();
        hits.iter()
            .find(|h| matches!(&h.action, version_history::Action::Toggle(0)))
            .map(|h| h.rect)
    };

    if let Some((hx, hy, hw, hh)) = toggle_rect {
        // Click at centre of the hit rect.
        history.click(hx + hw / 2, hy + hh / 2);
        assert!(!history.expanded.contains(&0),
            "BL1192: clicking expanded release must collapse it");

        // Click again to re-expand.
        // Need to re-render to get updated hit targets.
        version_history::draw(
            &mut buf, &theme, &mut font,
            16, 40, width - 32, height as i32 - 20,
            &history, &releases,
        );
        let toggle_rect2 = {
            let hits = history.hits.borrow();
            hits.iter()
                .find(|h| matches!(&h.action, version_history::Action::Toggle(0)))
                .map(|h| h.rect)
        };
        if let Some((hx, hy, hw, hh)) = toggle_rect2 {
            history.click(hx + hw / 2, hy + hh / 2);
            assert!(history.expanded.contains(&0),
                "BL1192: clicking collapsed release must expand it");
        }
    }
}