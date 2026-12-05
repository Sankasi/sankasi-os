//! DP1 / GD2: the theme the service starts from is Obsidian Black, the guide's roles as design/tokens.json has them: the
//! shipped `themes/default/theme.json` (what the deb installs and the compositor's own bars and switcher then draw
//! with), the other default file, and the service's built-in default are all equal to the tokens, and every one of them
//! reads and validates as the schema the compositor takes. Mercury and Titanium stay installable themes.
use sankasi_theme_service::{load_theme_file, validate_theme, Theme};
use serde_json::Value;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tokens_base() -> Value {
    let t: Value =
        serde_json::from_str(&std::fs::read_to_string(root().join("design/tokens.json")).unwrap())
            .unwrap();
    // design review 22 Nov 03:46 MST: no separate app default; the platform default is the atlas default
    assert!(t.get("default_theme").is_none());
    assert_eq!(t["atlas"]["default"]["dark"], "obsidian-black");
    t["theme"]["obsidian-black"]["base"].clone()
}

fn same(label: &str, got: &str, base: &Value, key: &str) {
    assert_eq!(
        got.to_uppercase(),
        base[key].as_str().unwrap().to_uppercase(),
        "{label}: {key}"
    );
}

#[test]
fn the_default_themes_are_obsidian_black_as_the_tokens_have_it() {
    let base = tokens_base();
    let opacity = {
        let t: Value = serde_json::from_str(
            &std::fs::read_to_string(root().join("design/tokens.json")).unwrap(),
        )
        .unwrap();
        t["material"]["dock"]["tint_alpha"]["dark"]
            .as_f64()
            .unwrap()
    };
    for (label, theme) in [
        ("built-in", Theme::default()),
        (
            "themes/default",
            load_theme_file(&root().join("platform/theme-service/themes/default/theme.json"))
                .unwrap(),
        ),
        (
            "default-theme.json",
            load_theme_file(&root().join("platform/themes/sankasi-theme/default-theme.json"))
                .unwrap(),
        ),
    ] {
        assert_eq!(
            (theme.id.as_str(), theme.variant.as_str()),
            ("obsidian-black", "dark"),
            "{label}"
        );
        validate_theme(&theme).unwrap_or_else(|e| panic!("{label}: {e}"));
        let c = &theme.colours;
        same(label, &c.accent, &base, "accent_neutral");
        same(label, &c.surface, &base, "menu");
        same(label, &c.surface_alt, &base, "toolbar");
        same(label, &c.on_surface, &base, "text_primary");
        same(label, &c.outline, &base, "border");
        same(label, &c.error, &base, "danger");
        same(label, &c.glass_tint, &base, "menu");
        assert!(
            (0.75..=0.88).contains(&c.glass_opacity) && (c.glass_opacity - opacity).abs() < 0.001,
            "{label}: glass opacity"
        );
    }
}

#[test]
fn the_other_themes_are_still_there_to_choose() {
    for (id, dir) in [("mercury", "mercury"), ("titanium", "titanium")] {
        let p = root().join("platform/themes").join(dir).join("theme.json");
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(v["id"], id);
    }
}
