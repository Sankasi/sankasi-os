//! The Startup switch must agree with the session's Sankasi disable keys.
use super::*;

#[test]
fn bl573_real_startup_switch_reenables_vendor_disabled_system_entries() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config");
    let system = root.path().join("system");
    std::fs::create_dir_all(system.join("autostart")).unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", &config);
    crate::tenv::set_var("XDG_CONFIG_DIRS", &system);
    startup::cancel();
    for (id, flags) in [
        ("vendor-autostart", "X-Sankasi-Autostart=false\n"),
        (
            "vendor-enabled",
            "X-Sankasi-Autostart=true\nX-Sankasi-Enabled=FALSE\n",
        ),
        (
            "vendor-malformed",
            "X-Sankasi-Autostart=0\nX-Sankasi-Enabled=\n",
        ),
        (
            "both-disabled",
            "Hidden=true\nX-Sankasi-Autostart=false\nX-Sankasi-Enabled=false\n",
        ),
    ] {
        let text = format!("[Desktop Entry]\nType=Application\nName={id}\nExec=/usr/bin/helper --quiet\n# retain metadata\nX-Custom=kept\n{flags}\n[Desktop Action extra]\nName=Extra\nX-Sankasi-Enabled=false\n");
        let source = system.join("autostart").join(format!("{id}.desktop"));
        std::fs::write(&source, &text).unwrap();
        let current = || {
            crate::autostart::list()
                .into_iter()
                .find(|i| i.id == id)
                .unwrap()
        };
        assert!(
            !current().enabled,
            "{id}: the initial switch must reflect the session's disable key"
        );
        for mut theme in [Theme::dark(), Theme::light()] {
            // Compare the settled switch endpoints, not its incoming animation.
            theme.reduce_motion = true;
            let mut font = FontCache::new(13.0);
            let mut off = Renderer::new_scaled_f(640, 600, 1.25);
            off.clear(theme.bg);
            hits::clear();
            draw_startup(&mut off, &theme, &mut font, 20, 10, 600);
            let action = Act::Autostart(id.into());
            let (x, y) = hits::centre_of(&action).expect("the real row must expose its switch");
            assert!(hits::click(x, y));
            assert!(
                current().enabled,
                "{id}: clicking the disabled row must enable it"
            );
            let user_file = config.join("autostart").join(format!("{id}.desktop"));
            let saved = std::fs::read_to_string(&user_file).unwrap();
            let entry = saved.split("[Desktop Action extra]").next().unwrap();
            assert!(!entry.contains("Hidden=true"));
            assert!(!entry
                .to_ascii_lowercase()
                .contains("x-sankasi-autostart=false"));
            assert!(!entry
                .to_ascii_lowercase()
                .contains("x-sankasi-enabled=false"));
            assert!(!entry.contains("X-Sankasi-Autostart=0"));
            assert!(!entry.contains("X-Sankasi-Enabled=\n"));
            assert!(saved.contains("# retain metadata\nX-Custom=kept\n"));
            if id == "vendor-enabled" {
                assert!(
                    saved.contains("X-Sankasi-Autostart=true\n"),
                    "explicit enable keys are preserved"
                );
            }
            assert!(saved.contains("[Desktop Action extra]\nName=Extra\nX-Sankasi-Enabled=false\n"));
            assert_eq!(current().exec, "/usr/bin/helper --quiet");
            assert_eq!(
                std::fs::read_to_string(&source).unwrap(),
                text,
                "system entries are immutable"
            );
            let mut on = Renderer::new_scaled_f(640, 600, 1.25);
            on.clear(theme.bg);
            hits::clear();
            draw_startup(&mut on, &theme, &mut font, 20, 10, 600);
            let changed = off
                .pixels()
                .iter()
                .zip(on.pixels())
                .filter(|(a, b)| a != b)
                .count();
            assert!(changed > 20, "the rendered toggle must visibly change");
            let (x, y) = hits::centre_of(&action).unwrap();
            assert!(hits::click(x, y));
            assert!(
                !current().enabled,
                "the same real control must persist disable again"
            );
            assert!(std::fs::read_to_string(&user_file)
                .unwrap()
                .contains("Hidden=true"));
            assert_eq!(std::fs::read_to_string(&source).unwrap(), text);
        }
    }
    crate::tenv::remove_var("XDG_CONFIG_HOME");
    crate::tenv::remove_var("XDG_CONFIG_DIRS");
}
