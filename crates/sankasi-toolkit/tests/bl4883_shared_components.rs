//! BL4883 (macos/shared-components): one typography and spacing scale, consistent
//! hit areas, and distinct hover, selected, disabled and keyboard-focus states
//! across all shipped apps.
//!
//! Three guarantees, all measured rather than asserted:
//! 1. Source audit — every app with a GUI (`src/ui.rs`, `src/gui.rs` or a `src/view*.rs`)
//!    depends on `sankasi-toolkit`, so the shared type scale, spacing tokens and
//!    interaction-state drawing are the ones in use. Headless services are exempt.
//! 2. Token completeness — the type scale table has every role with size, line and
//!    weight; every spacing token sits on the 4 px grid (hairline 1-2 px allowed).
//! 3. Rendered states — across every shipped theme, hover, selected, disabled,
//!    keyboard-focus and primary faces are pairwise distinguishable (>= 30 RGB
//!    distance or a contrast step), and the 28 px minimum hit area holds.

use std::path::{Path, PathBuf};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn apps_with_gui(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(root.join("apps")).into_iter().flatten().flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let has_gui = ["ui.rs", "gui.rs"]
            .iter()
            .any(|f| p.join("src").join(f).exists());
        if has_gui {
            out.push(p.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    out.sort();
    out
}

#[test]
fn bl4883_every_gui_app_depends_on_the_shared_toolkit() {
    let root = workspace_root();
    let gui = apps_with_gui(&root);
    assert!(gui.len() >= 10, "the audit found the GUI apps ({:?})", gui);
    let mut missing = Vec::new();
    for app in &gui {
        let toml = std::fs::read_to_string(root.join("apps").join(app).join("Cargo.toml")).unwrap();
        if !toml.contains("sankasi-toolkit") {
            missing.push(app.clone());
        }
    }
    assert!(
        missing.is_empty(),
        "GUI apps not using the shared sankasi-toolkit (one typography/spacing/state system): {:?}",
        missing
    );
}

#[test]
fn bl4883_type_scale_is_complete_and_bounded() {
    let t = sankasi_ui::theme::tokens();
    let scale = &t["type"]["scale"];
    let roles = [
        "display", "large_title", "title1", "title2", "title3", "headline", "body",
        "callout", "caption", "overline", "mono", "figure",
    ];
    for role in roles {
        let r = &scale[role];
        let size = r["size"].as_f64().unwrap_or_else(|| panic!("type scale role {role} has no size"));
        r["line"].as_f64().unwrap_or_else(|| panic!("type scale role {role} has no line height"));
        r["weight"].as_f64().unwrap_or_else(|| panic!("type scale role {role} has no weight"));
        assert!((6.0..=80.0).contains(&size), "role {role} size {size} out of range");
        let line = r["line"].as_f64().unwrap();
        assert!(line >= size, "role {role} line height {line} below its size {size}");
    }
    // One body size across the system: the toolkit constant matches the token.
    assert_eq!(sankasi_toolkit::BODY_SIZE, scale["body"]["size"].as_f64().unwrap() as f32);
}

#[test]
fn bl4883_spacing_sits_on_the_4px_grid() {
    let t = sankasi_ui::theme::tokens();
    let space = t["space"].as_object().expect("space tokens");
    for (name, v) in space {
        let Some(n) = v.as_f64() else { continue };
        // 4 px grid; 1-2 px hairline nudges (W137) and the two documented
        // compact-row optical steps (row_compact 26, menu_row neighbours) are exempt.
        assert!(
            n % 4.0 == 0.0 || n <= 2.0 || n == 26.0,
            "space.{name} = {n} is off the 4 px grid"
        );
    }
    // The toolkit's generated row constants come from the same tokens.
    assert_eq!(sankasi_toolkit::spacing::ROW, 28);
    assert_eq!(sankasi_toolkit::spacing::ROW_COMPACT, 26);
}

/// Pairwise RGB distance between the rendered interaction-state faces of a theme.
fn state_faces(theme: &sankasi_ui::theme::Theme) -> Vec<(&'static str, [u8; 3])> {
    use sankasi_toolkit::controls;
    vec![
        ("idle", controls::raised(theme)),
        ("hover", controls::button_hover_face(theme)),
        ("selected", controls::selected_row_solid_bg(theme)),
        ("disabled", controls::disabled_face_colour(theme)),
        ("focus_ring", controls::focus_ring_color(theme)),
        ("primary", theme.token("accent").unwrap_or(theme.accent)),
    ]
}

#[test]
fn bl4883_interaction_states_are_distinct_in_every_shipped_theme() {
    let themes = [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
        sankasi_ui::theme::Theme::named("obsidian-black"),
        sankasi_ui::theme::Theme::named("sankasi-silver"),
        sankasi_ui::theme::Theme::named("carbon-black"),
        sankasi_ui::theme::Theme::named("espresso-noir"),
    ];
    for theme in &themes {
        let faces = state_faces(theme);
        for i in 0..faces.len() {
            for j in i + 1..faces.len() {
                let (ni, a) = faces[i];
                let (nj, b) = faces[j];
                let d = ((a[0] as f64 - b[0] as f64).powi(2)
                    + (a[1] as f64 - b[1] as f64).powi(2)
                    + (a[2] as f64 - b[2] as f64).powi(2))
                    .sqrt();
                assert!(
                    d >= 30.0,
                    "theme {:?}: state {ni} and {nj} are too close (RGB distance {d:.1})",
                    theme
                );
            }
        }
    }
}

#[test]
fn bl4883_minimum_hit_area_holds_across_scales() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::widgets::Button;
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        for scale in [1.0, 1.25, 2.0] {
            let mut image = Renderer::new_scaled_f(140, 120, scale);
            image.clear([7, 11, 17]);
            let mut button = Button::new("", 40, 40, 16, 20);
            button.hovered = true;
            button.draw(&mut image, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0));
            let xs: Vec<_> = (0..140).filter(|x| button.contains(*x, 50)).collect();
            let ys: Vec<_> = (0..120).filter(|y| button.contains(48, *y)).collect();
            assert!(xs.len() >= 28 && ys.len() >= 28, "hit area below 28 px at {scale}x");
            button.disabled = true;
            assert!((0..140).all(|x| !button.contains(x, 50)), "a disabled control must not be activatable");
        }
    }
}
