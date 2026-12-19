//! Exercise the real keymap/action route and on-disk preferences in a private process.
use super::*;

struct Clipboard;
impl shortcuts::ClipboardIo for Clipboard {
    fn set_text(&mut self, _: &str) {}
    fn read_text(&mut self) -> Option<String> {
        None
    }
}

#[test]
fn bl627_keyboard_zoom_renders_and_survives_restart() {
    if std::env::var_os("SANKASI_BL627_TEST_CHILD").is_none() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let home = std::env::temp_dir().join(format!("bl627-{}-{unique}", std::process::id()));
        std::fs::create_dir(&home).unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bl627_tests::bl627_keyboard_zoom_renders_and_survives_restart",
                "--nocapture",
            ])
            .env("HOME", &home)
            .env("SANKASI_BL627_TEST_CHILD", "1")
            .output()
            .unwrap();
        std::fs::remove_dir_all(&home).unwrap();
        assert!(
            output.status.success(),
            "isolated keyboard test failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let mut config = TermConfig::default();
    config.scrollback_lines = 7_500;
    config.line_height = 1.4;
    config.paste_confirm_lines = 5;
    config.save().unwrap();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    tabs.apply_config(&config, (1280, 800));
    tabs.active_tab_mut()
        .feed_line("MMMM terminal glyph fixture 0123456789");
    let mut font = FontCache::with_family(config.font_size, &config.font_family);
    let theme = Theme::dark();
    let mut before = Renderer::new(1280, 800);
    draw_frame(&mut before, &theme, &mut font, &tabs);
    let base = config.font_size;
    let base_advance = font.measure("MMMM");
    let base_cell = (
        tabs.active_tab_mut().state.cell_w,
        tabs.active_tab_mut().state.cell_h,
    );
    let base_cols = tabs.active_tab_mut().state.cols;
    let keymap = keymap::Keymap::defaults();
    let mut prefs = PrefsDialog::default();
    let mut clip = Clipboard;
    let action = keymap
        .resolve(shortcuts::KEY_EQUAL, true, true, false)
        .unwrap();
    assert_eq!(action, "zoom_in");
    // BL10085 re-derivation: at the owner's 11 px default one +1 px step keeps the
    // 7 px column advance and grows the line height; the column widens from the
    // third step (14 px, a 9 px column), which is what drops the column count.
    // 14 px also stays clear of the BL10085 migration set (13/16/17/18/20), so the
    // save -> load round trip below keeps the zoomed size.
    run_action(
        action,
        &mut config,
        &mut font,
        &mut tabs,
        &mut clip,
        (1280, 800),
        &mut prefs,
    );
    assert!(font.measure("MMMM") > base_advance);
    assert!(tabs.active_tab_mut().state.cell_h > base_cell.1);
    run_action(
        action,
        &mut config,
        &mut font,
        &mut tabs,
        &mut clip,
        (1280, 800),
        &mut prefs,
    );
    run_action(
        action,
        &mut config,
        &mut font,
        &mut tabs,
        &mut clip,
        (1280, 800),
        &mut prefs,
    );
    let effective = tabs.active_tab_mut().effective_font_size(config.font_size);
    assert_eq!(effective, base + 3.0);
    assert!(font.measure("MMMM") > base_advance);
    assert!(tabs.active_tab_mut().state.cell_h > base_cell.1);
    assert!(tabs.active_tab_mut().state.cols < base_cols);
    let mut after = Renderer::new(1280, 800);
    draw_frame(&mut after, &theme, &mut font, &tabs);
    assert!(
        before.pixels() != after.pixels(),
        "glyphs must change in the same frame"
    );

    let path = std::path::PathBuf::from(std::env::var_os("HOME").unwrap())
        .join(".config/sankasi/terminal.json");
    let disk: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        disk["font_size"].as_f64().unwrap(),
        effective as f64,
        "the displayed size must be persisted"
    );
    let loaded = TermConfig::load();
    assert_eq!(loaded.font_size, effective);
    assert_eq!(loaded.scrollback_lines, 7_500);
    assert_eq!(loaded.line_height, config.line_height);
    assert_eq!(loaded.paste_confirm_lines, 5);
    let mut fresh = TabManager::new(&loaded);
    fresh.new_tab(&loaded);
    fresh.apply_config(&loaded, (1280, 800));
    assert_eq!(
        fresh.active_tab_mut().state.cell_h,
        tabs.active_tab_mut().state.cell_h
    );
    assert_eq!(
        fresh.active_tab_mut().state.cols,
        tabs.active_tab_mut().state.cols
    );
    let restarted_font = FontCache::with_family(loaded.font_size, &loaded.font_family);
    assert_eq!(restarted_font.measure("MMMM"), font.measure("MMMM"));

    let action = keymap
        .resolve(shortcuts::KEY_MINUS, true, true, false)
        .unwrap();
    assert_eq!(action, "zoom_out");
    // BL10085: three steps back down, matching the three zoom-ins above.
    for _ in 0..3 {
        run_action(
            action,
            &mut config,
            &mut font,
            &mut tabs,
            &mut clip,
            (1280, 800),
            &mut prefs,
        );
    }
    assert_eq!(TermConfig::load().font_size, base);
    assert_eq!(font.measure("MMMM"), base_advance);
    assert_eq!(
        (
            tabs.active_tab_mut().state.cell_w,
            tabs.active_tab_mut().state.cell_h
        ),
        base_cell
    );

    // A second tab keeps its current zoom; the chosen size is the default of the next process.
    tabs.new_tab(&config);
    run_action(
        "zoom_in",
        &mut config,
        &mut font,
        &mut tabs,
        &mut clip,
        (1280, 800),
        &mut prefs,
    );
    tabs.set_active(0);
    assert_eq!(
        tabs.active_tab_mut().effective_font_size(config.font_size),
        base
    );
    assert_eq!(TermConfig::load().font_size, base + 1.0);
    tabs.set_active(1);
    run_action(
        "zoom_reset",
        &mut config,
        &mut font,
        &mut tabs,
        &mut clip,
        (1280, 800),
        &mut prefs,
    );
    assert_eq!(TermConfig::load().font_size, base);
}
