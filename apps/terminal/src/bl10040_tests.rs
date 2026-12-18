//! BL10040 (owner/terminal-missing-mac-features): what macOS Terminal has that Sankasi Terminal lacked, through the real key routing,
//! pointer routing and start-up arguments.
use super::*;

struct NoClip;
impl shortcuts::ClipboardIo for NoClip {
    fn set_text(&mut self, _: &str) {}
    fn read_text(&mut self) -> Option<String> {
        None
    }
}

/// Ctrl+Shift+<key> through the keymap, as a key press reaches it; the action it ran.
fn press(key: &str, tabs: &mut TabManager, config: &mut TermConfig) -> String {
    let combo = keymap::Combo::parse(&format!("Ctrl+Shift+{key}")).unwrap();
    let km = keymap::Keymap::defaults();
    let id = km.resolve(combo.key, true, true, false).unwrap_or_else(|| panic!("Ctrl+Shift+{key} is bound"));
    run_action(id, config, &mut FontCache::new(13.0), tabs, &mut NoClip, (800, 600), &mut PrefsDialog::default());
    id.to_string()
}

#[test]
fn bl10040_mac_keys_new_window_split_pane_and_tab_switching() {
    let mut config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    // Cmd+N
    let before = app_menu::OPENED.with(|n| n.get());
    assert_eq!(press("N", &mut tabs, &mut config), "new_window");
    assert_eq!(app_menu::OPENED.with(|n| n.get()), before + 1, "a new window is opened");
    // Cmd+D: the pane splits top and bottom
    assert_eq!(press("D", &mut tabs, &mut config), "split_pane");
    assert_eq!(tabs.active_pane_count(), 2);
    // Cmd+Shift+[ / ]: the tabs go round
    tabs.new_tab(&config);
    tabs.new_tab(&config);
    assert_eq!(tabs.active_index(), 2);
    let mut font = FontCache::new(13.0);
    let mut key = |k: u32, tabs: &mut TabManager| shortcuts::handle(k, true, true, &mut config, &mut font, tabs, &mut NoClip, (800, 600));
    key(shortcuts::KEY_LEFTBRACE, &mut tabs);
    assert_eq!(tabs.active_index(), 1, "Ctrl+Shift+[ is the tab before");
    key(shortcuts::KEY_RIGHTBRACE, &mut tabs);
    key(shortcuts::KEY_RIGHTBRACE, &mut tabs);
    assert_eq!(tabs.active_index(), 0, "Ctrl+Shift+] goes round to the first");
    // and the shell keeps plain Ctrl+D, Ctrl+K, Ctrl+N
    let km = keymap::Keymap::defaults();
    for k in ["D", "K", "N", "T", "F"] {
        let c = keymap::Combo::parse(k).unwrap();
        assert_eq!(km.resolve(c.key, true, false, false), None, "plain Ctrl+{k} is the shell's");
    }
}

#[test]
fn bl10040_ctrl_shift_up_and_down_jump_between_prompts() {
    let mut config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    {
        let s = &mut tabs.active_tab_mut().state;
        for i in 0..6 {
            s.feed_bytes(b"\x1b]133;A\x07");
            s.feed_line(&format!("$ command {i}"));
            for j in 0..20 {
                s.feed_line(&format!("output {i}-{j}"));
            }
        }
        assert!(s.prompt_marks.len() >= 6);
    }
    assert_eq!(press("Up", &mut tabs, &mut config), "prev_prompt");
    let up1 = tabs.active().unwrap().state.scroll_offset;
    assert!(up1 > 0, "the view went back to a prompt");
    press("Up", &mut tabs, &mut config);
    let up2 = tabs.active().unwrap().state.scroll_offset;
    assert!(up2 > up1, "and to the one before: {up1} then {up2}");
    let s = &tabs.active().unwrap().state;
    let top = s.scrollback.len() - s.scroll_offset;
    assert!(s.prompt_marks.contains(&top), "a prompt is the top line");
    assert_eq!(press("Down", &mut tabs, &mut config), "next_prompt");
    assert!(tabs.active().unwrap().state.scroll_offset < up2, "down goes forward again");
    // with a pane below, Ctrl+Shift+Down moves to it as before
    tabs.set_window(800, 600);
    tabs.split_horizontal(&config);
    assert!(tabs.focus_adjacent(shortcuts::KEY_UP), "there is a pane above the new one");
    let pane = tabs.active_pane_index();
    press("Down", &mut tabs, &mut config);
    assert_ne!(tabs.active_pane_index(), pane, "the pane below has the focus");
}

#[test]
fn bl10040_ctrl_click_opens_plain_files_and_folders() {
    const SIZE: (u32, u32) = (1040, 760);
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("photos")).unwrap();
    std::fs::write(dir.path().join("notes.txt"), "x").unwrap();
    let config = TermConfig::default();
    let mut tabs = TabManager::new_with_size(&config, SIZE.0, SIZE.1);
    tabs.new_tab(&config);
    tabs.set_window(SIZE.0, SIZE.1);
    let visible = "photos notes.txt missing.txt . ..";
    {
        let s = &mut tabs.active_tab_mut().state;
        s.current_cwd = dir.path().to_string_lossy().into_owned();
        s.feed_bytes(format!("\x1b[2J\x1b[H{visible}").as_bytes());
        s.cursor_visible = false;
    }
    let at = |tabs: &TabManager, needle: &str| {
        let col = visible.find(needle).unwrap() + 1;
        let s = &tabs.active().unwrap().state;
        let (rx, ry, _, _) = tabs.pane_rects_in(SIZE)[0];
        (rx as f64 + (TerminalState::LEFT_INSET_CELLS as f64 + col as f64) * s.cell_w as f64 + 0.5, ry as f64 + s.cell_h as f64 / 2.0)
    };
    let mut opened = vec![];
    for name in ["photos", "notes.txt"] {
        let (x, y) = at(&tabs, name);
        assert!(urls::press_link(&tabs, SIZE, x, y, 0x110, true, true, |l| opened.push(l.clone())), "{name} opens");
    }
    let p = |n: &str| dir.path().join(n).to_string_lossy().into_owned();
    assert_eq!(opened, vec![urls::Link::Path(p("photos")), urls::Link::Path(p("notes.txt"))]);
    let (x, y) = at(&tabs, "missing.txt");
    assert!(!urls::press_link(&tabs, SIZE, x, y, 0x110, true, true, |l| panic!("{l:?}")), "a name that is not there is not a link");
    // the default app opens it: `xdg-open <path>` (a folder opens in Files)
    let cmd = urls::open_command_for(&opened[0], "xdg-open".as_ref(), "sankasi-text".as_ref());
    assert_eq!(cmd.get_program(), "xdg-open");
    assert_eq!(cmd.get_args().collect::<Vec<_>>(), [std::ffi::OsStr::new(&p("photos"))]);
}

#[test]
fn bl10040_the_title_is_folder_process_and_size() {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    let tab = tabs.active_tab_mut();
    tab.title = "bash".into();
    tab.state.resize(80, 24);
    tab.state.current_cwd = "/srv/projects/sankasi".into();
    assert_eq!(tab.macos_title(), "sankasi — bash — 80×24");
    tab.state.current_cwd = "/".into();
    assert_eq!(tab.macos_title(), "/ — bash — 80×24");
    // what runs in front names the window, as `vim` does on a Mac
    let mut live = TabManager::new(&config);
    live.spawn_shells = true;
    live.new_tab_running(&config, "/bin/sleep", &["5".into()], "sleep-tab");
    let t = live.active().unwrap();
    assert_eq!(t.foreground_name().as_deref(), Some("sleep"));
    assert!(t.macos_title().contains(" — sleep — "), "{}", t.macos_title());
}

#[test]
fn bl10040_a_window_at_a_folder_or_another_window_does_not_restore_the_session() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().to_string_lossy().into_owned();
    let args = |a: &[&str]| app_menu::Launch::parse(a.iter().map(|s| s.to_string()));
    let at = args(&["--working-directory", &d]);
    assert_eq!(at.working_directory.as_deref(), Some(d.as_str()));
    assert!(at.fresh());
    assert_eq!(args(&[&format!("--working-directory={d}")]).working_directory.as_deref(), Some(d.as_str()));
    assert!(args(&["--new-window"]).fresh());
    assert!(!args(&[]).fresh(), "a plain start restores the last session");
    assert_eq!(args(&["--working-directory", "/no/such/folder"]).working_directory, None, "a folder that is not there is ignored");
}

#[test]
fn bl10040_the_right_click_menu_has_clear_open_url_and_look_up() {
    const SIZE: (u32, u32) = (1040, 760);
    let config = TermConfig::default();
    let mut tabs = TabManager::new_with_size(&config, SIZE.0, SIZE.1);
    tabs.new_tab(&config);
    tabs.set_window(SIZE.0, SIZE.1);
    let visible = "see https://example.test/doc and more";
    {
        let s = &mut tabs.active_tab_mut().state;
        for i in 0..50 {
            s.feed_line(&format!("old {i}"));
        }
        s.feed_bytes(format!("\x1b[2J\x1b[H{visible}").as_bytes());
    }
    let at = |tabs: &TabManager, needle: &str| {
        let col = visible.find(needle).unwrap() + 1;
        let s = &tabs.active().unwrap().state;
        let (rx, ry, _, _) = tabs.pane_rects_in(SIZE)[0];
        (rx as f64 + (TerminalState::LEFT_INSET_CELLS as f64 + col as f64) * s.cell_w as f64 + 0.5, ry as f64 + s.cell_h as f64 / 2.0)
    };
    let item = |l: &str| TerminalState::CONTEXT_MENU_ITEMS.iter().position(|x| *x == l).unwrap();
    // over the URL: Open URL opens it; Look Up has nothing selected
    let (x, y) = at(&tabs, "https");
    let link = urls::link_at_point(&tabs, SIZE, x, y);
    assert_eq!(link, Some(urls::Link::Url("https://example.test/doc".into())));
    let s = &mut tabs.active_tab_mut().state;
    s.open_context_menu(x as i32, y as i32);
    s.context_link = link;
    assert!(s.context_item_enabled(item("Open URL")) && !s.context_item_enabled(item("Look Up")));
    assert!(matches!(menu_action(item("Open URL"), s, 0, 0), MenuAction::Open(urls::Link::Url(u)) if u == "https://example.test/doc"));
    assert!(matches!(menu_action(item("Look Up"), s, 0, 0), MenuAction::None));
    s.close_context_menu();
    assert_eq!(s.context_link, None, "the link goes with the menu");
    // over plain words, with a word selected: Look Up, and Open URL is dimmed
    s.open_context_menu(10, 10);
    s.select_all();
    assert!(s.context_item_enabled(item("Look Up")) && !s.context_item_enabled(item("Open URL")));
    let MenuAction::LookUp(q) = menu_action(item("Look Up"), s, 0, 0) else { panic!() };
    assert!(!q.is_empty() && q.len() <= 64 && !q.contains('\n'), "one line of the selection: {q:?}");
    // Look Up hands the words to Spotlight
    let rt = tempfile::tempdir().unwrap();
    assert!(urls::look_up_in(rt.path(), "grep"));
    assert_eq!(std::fs::read_to_string(rt.path().join("sankasi/launcher-search")).unwrap(), "grep");
    assert!(rt.path().join("sankasi/spotlight-open").exists());
    // Clear empties the scrollback
    assert!(s.scrollback.len() > 0);
    let mut prefs = PrefsDialog::default();
    s.close_context_menu();
    run_context_action(menu_action(item("Clear"), &tabs.active().unwrap().state, 0, 0), &mut tabs, &config, &mut prefs, &mut NoClip);
    assert_eq!(tabs.active().unwrap().state.scrollback.len(), 0);
}

#[test]
fn bl10040_the_screen_comes_back_after_a_relaunch_not_only_the_scrollback() {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    {
        let s = &mut tabs.active_tab_mut().state;
        s.resize(40, 10);
        for i in 0..15 {
            s.feed_line(&format!("line {i}"));
        }
        s.feed_text("$ ");
    }
    let saved = tabs.save_session();
    let text = &saved.tabs[0].scrollback_text;
    assert_eq!(text.last().map(String::as_str), Some("line 14"), "the last output on the screen is kept");
    assert!(text.iter().any(|l| l.trim_end() == "line 0"), "and what scrolled off: {text:?}");
    assert!(!text.iter().any(|l| l.starts_with('$')), "the prompt line is drawn again by the new shell, not kept");
    let mut back = TabManager::new(&config);
    back.restore_session(&saved, &config);
    let s = &back.active().unwrap().state;
    let shown: Vec<String> = s.scrollback.iter().map(|l| l.text()).chain(s.grid.iter().map(|r| r.iter().map(|c| c.text()).collect::<String>().trim_end().to_string())).collect();
    assert!(shown.iter().any(|l| l == "line 14"), "{shown:?}");
}

#[test]
fn bl10040_basic_clear_dark_and_pro_and_basic_follows_light_and_dark() {
    use crate::colors::resolve_palette;
    let (light, dark) = (Theme::light(), Theme::dark());
    let b = |t: &Theme| { let p = resolve_palette("basic", t); (p.colors[0], p.colors[15]) };
    assert_eq!(b(&light), ([0xFF, 0xFF, 0xFF], [0, 0, 0]), "Basic in Light: black on white");
    assert_eq!(b(&dark), ([0x1E, 0x1E, 0x1E], [0xFF, 0xFF, 0xFF]), "Basic in Dark: white on near-black");
    for name in ["clear-dark", "pro"] {
        let (pl, pd) = (resolve_palette(name, &light), resolve_palette(name, &dark));
        assert_eq!(pl.colors, pd.colors, "{name} is the same in both looks");
        assert_eq!(pl.name, name);
        let lum = |c: [u8; 3]| c.iter().map(|v| *v as u32).sum::<u32>();
        assert!(lum(pl.colors[0]) < 120 && lum(pl.colors[15]) > 600, "{name}: light text on a dark body");
    }
    for name in ["basic", "clear-dark", "pro"] {
        assert!(crate::colors::PALETTE_NAMES.contains(&name) && crate::prefs_dialog::SCHEMES.contains(&name), "{name} can be picked");
    }
    // a profile can name one and keep it
    let mut store = crate::config::ProfileStore::default();
    store.profiles[0].color_palette = "pro".into();
    let back = crate::config::ProfileStore::from_json(&store.to_json()).unwrap();
    assert_eq!(back.profiles[0].color_palette, "pro");
}

#[test]
fn bl10040_secure_keyboard_entry_is_a_menu_toggle_that_is_kept() {
    let mut config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    assert!(!secure_entry::on());
    let label = |on: bool| {
        let m = app_menu::model(&keymap::Keymap::defaults());
        let edit: Vec<String> = m.groups[1].items.iter().map(|i| i.label.clone()).collect();
        assert_eq!(edit.last().map(String::as_str), Some(if on { "\u{2713} Secure Keyboard Entry" } else { "Secure Keyboard Entry" }));
        m.groups[1].items.last().unwrap().command.clone()
    };
    let command = label(false);
    run_action(&command, &mut config, &mut FontCache::new(13.0), &mut tabs, &mut NoClip, (800, 600), &mut PrefsDialog::default());
    assert!(secure_entry::on(), "the menu turns it on");
    label(true);
    assert!(palette::ENTRIES.iter().any(|e| e.id == secure_entry::ACTION), "and the command palette has it");
    run_action(&command, &mut config, &mut FontCache::new(13.0), &mut tabs, &mut NoClip, (800, 600), &mut PrefsDialog::default());
    assert!(!secure_entry::on());
    // kept across launches
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("sankasi-terminal/secure-keyboard-entry");
    assert!(secure_entry::toggle_in(&f));
    assert!(secure_entry::load_from(&f), "a new launch reads it on");
    assert!(!secure_entry::toggle_in(&f));
    assert!(!secure_entry::load_from(&f));
}

#[test]
fn bl10040_settings_choose_the_shell_new_tabs_open_with() {
    use crate::prefs_dialog::{shell_options, Field, ROWS};
    let etc = "# /etc/shells\n/bin/sh\n/usr/bin/sh\n/bin/sh\n/no/such/shell\n";
    let all = shell_options(etc, "/bin/sh");
    assert_eq!(all.first().map(String::as_str), Some("/bin/sh"));
    assert_eq!(all.iter().filter(|s| *s == "/bin/sh").count(), 1, "each once");
    assert!(!all.iter().any(|s| s == "/no/such/shell"), "only shells that are there");
    assert_eq!(shell_options("", "/opt/custom/fish"), ["/opt/custom/fish"], "the one in use stays a choice");
    let row = ROWS.iter().position(|r| r.2 == Field::Shell).expect("a Shell row");
    assert_eq!(ROWS[row].1, "Shell");
    let mut d = PrefsDialog::default();
    let mut config = TermConfig::default();
    config.shell = "/bin/sh".into();
    d.open(&config);
    assert_eq!(d.value_text(Field::Shell), "/bin/sh");
}
