//! BL1250: actual Keyboard pane pixels, controls and persisted configuration.
use super::*;
use crate::desktop_config::{self as dc, DesktopConfig};
use sankasi_toolkit::render::rgb_to_u32;

fn config() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", root.path());
    let mut cfg = DesktopConfig::default();
    cfg.keyboard_layouts = vec!["us".into(), "de".into()];
    cfg.keyboard_layout = "de".into();
    dc::save(&cfg).unwrap();
    hits::stop_recording();
    hits::set_note(None);
    root
}
fn frame(theme: &Theme) -> Renderer {
    // BL9899: this test's subject is the shortcut table, which lives in the pane's Keyboard Shortcuts sheet.
    frame_shortcuts(theme)
}

/// The Keyboard pane with a sheet open (BL9899), drawn as the pane's own draw() draws it.
fn frame_with_sheet(theme: &Theme, sheet: u8) -> Renderer {
    crate::panels::keyboard::set_sheet(sheet);
    let image = frame_sheet(theme);
    crate::panels::keyboard::set_sheet(0);
    image
}

/// The Keyboard Shortcuts sheet (BL9899): the shortcut table and the key-repeat switch.
fn frame_shortcuts(theme: &Theme) -> Renderer {
    frame_with_sheet(theme, 1)
}

/// The Input Sources sheet (BL9899): the layout rows with Add Source and Remove.
fn frame_sources(theme: &Theme) -> Renderer {
    frame_with_sheet(theme, 2)
}

/// The Keyboard pane with whichever sheet is open, as the window draws it.
fn frame_sheet(theme: &Theme) -> Renderer {
    let mut image = Renderer::new(1000, 2800);
    image.clear(theme.bg);
    hits::clear();
    draw_keyboard(&mut image, theme, &mut FontCache::new(13.0), 260, 20, 700);
    image
}
// Count the actual action-label glyphs at their label column. Solid glyph
// cores are independent of the card background and other badge/hover fills.
fn label_occurrences(image: &Renderer, text: &str, theme: &Theme) -> usize {
    let mut font = FontCache::new(13.0);
    let mut reference = Renderer::new(500, 32);
    reference.clear(theme.bg);
    let baseline = font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(
        &mut reference,
        &mut font,
        0,
        baseline,
        text,
        theme.fg,
    );
    let ink = rgb_to_u32(theme.fg);
    let core: Vec<_> = reference
        .pixels()
        .iter()
        .enumerate()
        .filter_map(|(i, &p)| (p == ink).then_some((i as u32 % 500, i as u32 / 500)))
        .collect();
    assert!(core.len() > 30, "the label probe must contain real glyphs");
    let (w, h) = image.size();
    (0..h - 32)
        .filter(|&y| {
            core.iter()
                .all(|&(dx, dy)| image.pixels()[((y + dy) * w + 272 + dx) as usize] == ink)
        })
        .count()
}
#[test]
fn bl1250_terminal_action_is_painted_once_with_both_bindings_retained() {
    let _root = config();
    let theme = Theme::dark();
    // BL9899: the shortcut rows live in the Keyboard Shortcuts sheet (frame() opens it).
    let image = frame(&theme);
    assert_eq!(
        label_occurrences(&image, "Launch terminal", &theme),
        1,
        "alternate bindings belong to one action row"
    );
}
/// BL3752: pills flow-wrap by label size (BL4056); the first chip row starts after
/// the section heading and hint lines, but exact Y depends on pill sizing. Verify
/// chips exist and each layout code appears exactly once (no duplicates).
#[test]
fn bl1250_layout_chips_start_without_a_duplicate_enabled_layouts_card() {
    let _root = config();
    // BL9899: the chips are the Input Sources sheet's rows.
    let _image = frame_sources(&Theme::dark());
    KEYBOARD_CHIPS.with(|chips| {
        let chips = chips.borrow();
        // BL3752: chips are drawn; exact Y varies with pill flow layout.
        assert!(!chips.is_empty(), "layout chips must be drawn");
        let min_y = chips.iter().map(|c| c.1).min().unwrap();
        // BL9899: the sheet's heading sits at y, then its hint line, then the rows.
        assert!(min_y >= 20 + section_h() + 20, "chips start after the sheet's heading");
        for code in ["us", "de"] {
            assert_eq!(chips.iter().filter(|c| c.4 == code).count(), 1);
        }
    });
}

#[test]
fn bl1250_grouping_retains_every_shared_chord_and_custom_primary_without_duplicates() {
    let _root = config();
    let mut cfg = dc::load();
    let groups = super::keyboard::groups(&cfg);
    let mut actual = Vec::new();
    for (category, rows) in &groups {
        let mut names = std::collections::HashSet::new();
        for row in rows {
            assert!(
                names.insert(&row.label),
                "one visual row per action within {category}"
            );
            if category != "Other" {
                actual.extend(row.bindings.iter().map(|b| b.text.clone()));
            }
        }
    }
    let mut expected: Vec<_> = sankasi_shortcuts::SHORTCUTS
        .iter()
        .map(|s| s.chord.to_string())
        .collect();
    actual.sort();
    expected.sort();
    assert_eq!(
        actual, expected,
        "grouping must not discard fixed or editable alternatives"
    );
    let terminal = groups
        .iter()
        .flat_map(|(_, r)| r)
        .find(|r| r.label == "Launch terminal")
        .unwrap();
    assert_eq!(
        terminal
            .bindings
            .iter()
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>(),
        ["Ctrl+Alt+T", "Super+T"]
    );
    assert_eq!(
        terminal
            .bindings
            .iter()
            .filter(|b| b.id.as_deref() == Some("terminal"))
            .count(),
        1
    );
    let binding = cfg
        .shortcuts
        .iter_mut()
        .find(|s| s.action == "terminal")
        .unwrap();
    binding.key = 59;
    let groups = super::keyboard::groups(&cfg);
    let terminal = groups
        .iter()
        .flat_map(|(_, r)| r)
        .find(|r| r.label == "Launch terminal")
        .unwrap();
    assert_eq!(
        terminal
            .bindings
            .iter()
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>(),
        ["Ctrl+Alt+F1", "Super+T"]
    );
    assert!(terminal.bindings[0].modified && !terminal.bindings[1].modified);
}

fn glyphs_in_band(image: &Renderer, text: &str, theme: &Theme, y: i32) -> usize {
    let mut font = FontCache::new(13.0);
    let mut probe = Renderer::new(500, 32);
    probe.clear(theme.bg);
    let baseline = font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(&mut probe, &mut font, 0, baseline, text, theme.fg);
    let ink = rgb_to_u32(theme.fg);
    let points: Vec<_> = probe
        .pixels()
        .iter()
        .enumerate()
        .filter_map(|(i, &p)| (p == ink).then_some((i as u32 % 500, i as u32 / 500)))
        .collect();
    assert!(points.len() > 20);
    (y as u32..y as u32 + 36 - 20)
        .flat_map(|py| {
            (272..960 - probe.px(font.measure(text).ceil() as i32) as u32).map(move |px| (px, py))
        })
        .filter(|&(x, y)| {
            points.iter().all(|&(dx, dy)| {
                image.pixels()[((y + dy) * image.size_px().0 + x + dx) as usize] == ink
            })
        })
        .count()
}
#[test]
fn bl1250_actual_primary_badge_records_resets_and_keeps_the_fixed_alternative_visible() {
    let _root = config();
    let theme = Theme::dark();
    let image = frame(&theme);
    let mut state = crate::state::SettingsState::new();
    state.set_active_panel(
        crate::state::PANELS
            .iter()
            .position(|p| matches!(p, Panel::Keyboard))
            .unwrap(),
    );
    let hit = hits::all()
        .into_iter()
        .find(|h| matches!(&h.act,Act::RecordShortcut(id) if id=="terminal"))
        .unwrap();
    assert_eq!(glyphs_in_band(&image, "Ctrl+Alt+T", &theme, hit.y), 1);
    assert_eq!(
        glyphs_in_band(&image, "Super+T", &theme, hit.y),
        1,
        "both keycaps must occupy the same action row"
    );
    state.handle_click(hit.x + hit.w / 2, hit.y + hit.h / 2);
    assert_eq!(hits::recording().as_deref(), Some("terminal"));
    let recording = frame(&theme);
    assert!(
        recording.pixels() != image.pixels(),
        "recording prompt must be visible"
    );
    assert!(hits::record_key(59, true, false, true, false));
    assert!(hits::recording().is_none());
    assert_eq!(
        dc::load()
            .shortcuts
            .iter()
            .find(|s| s.action == "terminal")
            .unwrap()
            .key,
        59,
        "key recording must persist the real config"
    );
    let modified = frame(&theme);
    let hit = hits::all()
        .into_iter()
        .find(|h| matches!(&h.act,Act::RecordShortcut(id) if id=="terminal"))
        .unwrap();
    assert_eq!(label_occurrences(&modified, "Launch terminal", &theme), 1);
    assert_eq!(glyphs_in_band(&modified, "Ctrl+Alt+F1", &theme, hit.y), 1);
    assert_eq!(glyphs_in_band(&modified, "Super+T", &theme, hit.y), 1);
    let reset = hits::all()
        .into_iter()
        .find(|h| matches!(&h.act,Act::ResetShortcut(id) if id=="terminal"))
        .unwrap();
    state.handle_click(reset.x + reset.w / 2, reset.y + reset.h / 2);
    assert_eq!(dc::load().shortcuts, dc::default_shortcuts());
    let _ = frame(&theme);
    assert!(!hits::all()
        .iter()
        .any(|h| matches!(&h.act,Act::ResetShortcut(id) if id=="terminal")));
    assert!(dc::config_path_for_tests().is_file());
}
#[test]
fn bl1250_layout_picker_preserves_enabled_order_custom_codes_and_real_toggle_actions() {
    let _root = config();
    let mut cfg = dc::load();
    cfg.keyboard_layouts = vec!["br".into(), "us".into()];
    cfg.keyboard_layout = "br".into();
    dc::save(&cfg).unwrap();
    let theme = Theme::dark();
    let _ = frame(&theme);
    let choices = super::keyboard::layout_choices(&cfg);
    assert_eq!(
        choices
            .iter()
            .take(2)
            .map(|c| c.code.as_str())
            .collect::<Vec<_>>(),
        ["br", "us"]
    );
    assert!(choices[0].active && choices[0].enabled);
    assert_eq!(choices.iter().filter(|c| c.code == "us").count(), 1);
    // BL9899: the layout rows live in the Input Sources sheet; the focus items are read from a
    // frame with that sheet drawn (the main page only shows the current layout behind Edit…).
    let _ = frame_sources(&theme);
    let names = extra_focus_items(Panel::Keyboard);
    assert!(names
        .iter()
        .any(|n| n.key == "layout-br" && n.name.contains("active")));
    // BL4293: the chips are gone (BL4267); the toggle is the data layer behind Add Source and Remove
    dc::add_keyboard_layout("fr").unwrap();
    assert_eq!(dc::enabled_layouts(&dc::load()), ["br", "us", "fr"]);
    dc::remove_keyboard_layout("fr").unwrap();
    assert_eq!(dc::enabled_layouts(&dc::load()), ["br", "us"]);
    dc::remove_keyboard_layout("us").unwrap();
    assert_eq!(dc::enabled_layouts(&dc::load()), ["br"]);
    let _ = dc::remove_keyboard_layout("br");
    assert_eq!(dc::enabled_layouts(&dc::load()), ["br"], "the last enabled layout is retained");
}

#[test]
fn bl1250_controls_fit_narrow_and_wide_panes_in_both_themes_and_scales() {
    let _root = config();
    let directory = std::env::temp_dir().join("dev-bl1250");
    std::fs::create_dir_all(&directory).unwrap();
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        for width in [400, 700] {
            for scale in [1.0, 1.25, 2.0] {
                let mut image = Renderer::new_scaled_f(width + 300, 2800, scale);
                image.clear(theme.bg);
                hits::clear();
                // BL9899: the shortcut rows are in the Keyboard Shortcuts sheet, as the pane's button opens it.
                crate::panels::keyboard::set_sheet(1);
                draw_keyboard(
                    &mut image,
                    &theme,
                    &mut FontCache::new(13.0),
                    260,
                    20,
                    width,
                );
                crate::panels::keyboard::set_sheet(0);
                let all = hits::all();
                let shortcuts: Vec<_> = all
                    .iter()
                    .filter(|h| matches!(h.act, Act::RecordShortcut(_)))
                    .collect();
                assert!(!shortcuts.is_empty());
                for hit in &shortcuts {
                    assert!(
                        hit.x >= 260 && hit.x + hit.w as i32 <= 260 + width as i32,
                        "binding escapes pane: {name} width={width} scale={scale}"
                    );
                    assert!(hit.y + (hit.h as i32) < 2800);
                }
                KEYBOARD_CHIPS.with(|chips| {
                    // BL9899: the layout rows are the Input Sources sheet.
                    crate::panels::keyboard::set_sheet(2);
                    draw_keyboard(&mut image, &theme, &mut FontCache::new(13.0), 260, 20, width);
                    crate::panels::keyboard::set_sheet(0);
                    let chips = chips.borrow();
                    assert_eq!(chips.len(), dc::enabled_layouts(&dc::load()).len(), "BL4267: one row per enabled source");
                    for &(x, _, w, _, _, _) in chips.iter() {
                        assert!(x >= 260 && x + w as i32 <= 260 + width as i32);
                    }
                });
                if scale == 1.0 {
                    let (w, h) = image.size_px();
                    let rgb: Vec<_> = image
                        .pixels()
                        .iter()
                        .flat_map(|p| {
                            [
                                ((p >> 16) & 255) as u8,
                                ((p >> 8) & 255) as u8,
                                (p & 255) as u8,
                            ]
                        })
                        .collect();
                    image::save_buffer(
                        directory.join(format!("{name}-{width}.png")),
                        &rgb,
                        w,
                        h,
                        image::ColorType::Rgb8,
                    )
                    .unwrap();
                }
            }
        }
    }
}

#[path = "../../../tools/test-support/bl1347.rs"]
mod bl1347_support;
#[test]
fn bl1347_settings_keyboard_secondary_action_uses_selected_pixels() {
 let _root=config();let mut cfg=dc::load();cfg.shortcuts.iter_mut().find(|s| s.action=="terminal").unwrap().key=59;dc::save(&cfg).unwrap();
 // BL9899: Reset All lives in the Keyboard Shortcuts sheet.
 for t in [Theme::dark(),Theme::light()] {
  let _=frame_shortcuts(&t);
  let r=hits::all().into_iter().find(|h| matches!(h.act,hits::Act::ResetAllShortcuts)).unwrap();
  let mut font=FontCache::new(13.0);
  bl1347_support::exercise(if t.dark {"settings-dark"} else {"settings-light"},&t,(r.x,r.y,r.w,r.h),(1000,2800),
   // BL9899: the rect comes from the Keyboard Shortcuts sheet's frame, so the exercise's repaint
   // must draw that sheet open too — the main page has no Reset All button at that rect.
   |b| {hits::clear();crate::panels::keyboard::set_sheet(1);draw_keyboard(b,&t,&mut font,260,20,700);crate::panels::keyboard::set_sheet(0);});
 }
 crate::panels::keyboard::set_sheet(0);
}
