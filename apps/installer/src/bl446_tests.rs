use super::*;

fn frame(state: &InstallerState, w: u32, h: u32, dark: bool) -> (Renderer, serde_json::Value) {
    let theme = if dark { Theme::dark() } else { Theme::light() };
    let mut image = Renderer::new(w, h);
    draw_frame(&mut image, &theme, &mut FontCache::new(16.0), state);
    let report =
        serde_json::from_str(&interact::dump_json(&format!("{:?}", state.step), (0., 0.))).unwrap();
    (image, report)
}
fn rect(hit: &serde_json::Value) -> (i32, i32, i32, i32) {
    (
        hit["x"].as_i64().unwrap() as i32,
        hit["y"].as_i64().unwrap() as i32,
        hit["w"].as_i64().unwrap() as i32,
        hit["h"].as_i64().unwrap() as i32,
    )
}
#[test]
fn bl446_first_screen_has_visible_independent_keyboard_and_all_languages() {
    let mut state = InstallerState::new(true);
    state.step = Step::Welcome; // BL4328: the language list is the second screen
    for (w, h) in [(900, 640), (1280, 800), (1920, 1080)] {
        for dark in [true, false] {
            let (_, report) = frame(&state, w, h, dark);
            let hits = report["hits"].as_array().unwrap();
            let languages: Vec<_> = hits
                .iter()
                .filter(|r| r["hit"].as_str().unwrap().starts_with("Language("))
                .collect();
            // BL3510: ten rows are visible, the rest by scrolling
            assert!((6..=10).contains(&languages.len()), "{} rows visible", languages.len());
            for hit in &languages {
                let (x, y, rw, rh) = rect(hit);
                assert!(
                    x >= 0 && y >= 0 && x + rw <= w as i32 && y + rh <= h as i32 - 72,
                    "language clipped at {w}x{h}: {hit}"
                );
            }
        }
    }
    state.apply_hit(interact::Hit::Keyboard("gb".into()));
    assert_eq!(state.locale, "en_US.UTF-8");
    assert_eq!(state.user.keyboard_layout, "gb");
    state.apply_hit(interact::Hit::Next);
    state.apply_hit(interact::Hit::Back);
    assert_eq!(state.step, Step::Welcome);
    assert_eq!(state.user.keyboard_layout, "gb");
    state.focus = 0;
    state.tab(1);
    assert_eq!(state.focus, 1);
    state.side(1);
    assert_eq!(state.user.keyboard_layout, "de");
    assert_eq!(state.locale, "en_US.UTF-8");
}
#[test]
fn bl446_confirmation_data_changes_pixels_and_erase_controls_stay_visible() {
    let mut state = InstallerState::new(true);
    state.step = Step::ConfirmErase;
    state.disks = vec![state::DiskInfo {
        device: "/dev/vda".into(),
        model: "BL446 test disk".into(),
        size_bytes: 16 << 30,
        is_removable: false,
        partitions: vec!["/dev/vda1".into(), "/dev/vda2".into()],
        is_live_system: false,
        detected_oses: vec![],
    }];
    state.selected_disk = Some(0);
    for dark in [true, false] {
        for (w, h) in [(900, 640), (1280, 800), (1920, 1080)] {
            let (_, report) = frame(&state, w, h, dark);
            for hit in report["hits"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|r| r["hit"] == "Focus(0)" || r["hit"] == "ToggleEncrypt")
            {
                let (x, y, rw, rh) = rect(hit);
                assert!(
                    x >= 0 && x + rw <= w as i32 && y + rh <= h as i32 - 72,
                    "confirmation control clipped at {w}x{h}: {hit}"
                );
            }
        }
        let (before, report) = frame(&state, 900, 640, dark);
        for hit in report["hits"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|h| h["hit"] == "Focus(0)" || h["hit"] == "ToggleEncrypt")
        {
            let (_, y, _, h) = rect(hit);
            assert!(
                y + h <= 568,
                "confirmation control outside the visible body: {hit}"
            );
        }
        for field in 0..2 {
            let original = state.disks[0].clone();
            match field {
                0 => state.disks[0].model = "A different model".into(),
                1 => state.disks[0].size_bytes = 32 << 30,
                _ => state.disks[0].partitions[1] = "/dev/vda9".into(),
            }
            let (after, _) = frame(&state, 900, 640, dark);
            let changed = (90usize..480)
                .flat_map(|y| (180usize..720).map(move |x| y * 900 + x))
                .filter(|&i| before.pixels()[i] != after.pixels()[i])
                .count();
            assert!(
                changed > 10,
                "disk detail {field} must change actually visible confirmation pixels"
            );
            state.disks[0] = original;
        }
        assert!(
            !state.advance(),
            "blank erase confirmation must not proceed"
        );
        assert!(state.commands_log.is_empty());
    }
}

#[test]
fn bl446_every_language_default_is_a_selectable_keyboard_layout() {
    let layouts = state::KeyboardLayoutEntry::all();
    for (i, (_, _, code, _greeting)) in interact::LANGUAGES.iter().enumerate() {
        let mut state = InstallerState::new(true);
        state.apply_hit(interact::Hit::Language(i));
        assert_eq!(&state.user.keyboard_layout, code);
        assert!(
            layouts.iter().any(|l| l.code == *code),
            "missing first-screen layout {code}"
        );
    }
}
