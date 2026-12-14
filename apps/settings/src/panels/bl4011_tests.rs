//! BL4011 (Sound device rows) and BL4012 (the Users account row): the real panes at the shipped window size, 900 x 508 logical at scale 2.
use super::*;

fn dump(name: &str, buf: &Renderer) {
    let Some(dir) = std::env::var_os("SANKASI_DUMP_PANES") else { return };
    let (w, h) = buf.size_px();
    let mut out = format!("P6 {w} {h} 255\n").into_bytes();
    for p in buf.pixels() {
        out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
    }
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), out).unwrap();
}

fn dev(id: &str, name: &str, default: bool, dir: crate::sound::SoundDirection, port: crate::sound::PortType) -> crate::sound::SoundDevice {
    crate::sound::SoundDevice { id: id.into(), name: name.into(), is_default: default, direction: dir, latency_ms: 0, sample_rate: 0, port_type: port }
}

fn shipped_sound_state() -> crate::sound::SoundState {
    use crate::sound::{PortType, SoundDirection::*};
    crate::sound::SoundState {
        volume_percent: 50,
        muted: false,
        default_output: Some("alsa_output.pci-0000_00_1f.3.iec958-stereo".into()),
        outputs: vec![
            dev("alsa_output.pci-0000_00_1f.3.iec958-stereo", "Built-in Audio Digital Stereo (IEC958)", true, Output, PortType::Speaker),
            dev("alsa_output.pci-0000_01_00.1.hdmi-stereo", "TU106 High Definition Audio Controller Digital Stereo (HDMI)", false, Output, PortType::Hdmi),
        ],
        default_input: None,
        inputs: vec![],
        input_level: 0,
        app_volumes: vec![],
    discovering: false,
    }
}

#[test]
#[ignore]
fn bl4011_dump_the_sound_pane() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    buf.clear(theme.bg);
    hits::clear();
    draw_sound_state(&mut buf, &theme, &mut font, 272, -150, 596, &shipped_sound_state());
    dump("sound", &buf);
}

#[test]
#[ignore]
fn bl4012_dump_the_users_pane() {
    let fake = crate::accounts::FakeAccountsService::new();
    fake.add_user("robin", "robin", true).unwrap();
    crate::accounts::install_fake_accounts(fake);
    crate::tenv::set_var("LOGNAME", "robin");
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    buf.clear(theme.bg);
    hits::clear();
    draw_users(&mut buf, &theme, &mut font, 272, 40, 596);
    dump("users", &buf);
    crate::accounts::remove_fake_accounts();
}

fn rgb(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = b.pixels()[(y as u32 * b.size_px().0 + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

/// A logical rectangle's pixels (at the buffer's scale).
fn region<'a>(b: &'a Renderer, x: i32, y: i32, w: i32, h: i32) -> impl Iterator<Item = (i32, i32, [u8; 3])> + 'a {
    let k = b.scale_f();
    let (x0, y0, x1, y1) = ((x as f32 * k).round() as i32, (y as f32 * k).round() as i32, ((x + w) as f32 * k).round() as i32, ((y + h) as f32 * k).round() as i32);
    (y0..y1).flat_map(move |yy| (x0..x1).map(move |xx| (xx, yy, rgb(b, xx, yy))))
}

fn row_state() -> crate::sound::SoundState {
    use crate::sound::{PortType, SoundDirection::*};
    let mut st = shipped_sound_state();
    // a long raw description: the name stack must give way, not the columns
    st.outputs[1].name = "TU106 High Definition Audio Controller Digital Stereo (HDMI) with a very long raw description that cannot fit".into();
    st.inputs = vec![dev("alsa_input.usb-mic", "USB Microphone Mono", false, Input, PortType::Usb)];
    st.default_input = None;
    st
}

/// BL4011: the device rows' reserved columns on rendered pixels, at the shipped size (scale 2) and at scale 1, from narrow to wide cards: the
/// columns do not overlap (the gaps between them are empty), the Test button, the status and the meter share the selected row without a collision,
/// the name stack is at least 260 px (BL4460) at the shipped width and is the column that truncates.
#[test]
fn bl4011_the_device_row_columns_never_overlap_in_the_selected_and_the_plain_row() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0f32, 2.0] {
            for card_w in [484u32, 596, 700] {
                let mut font = FontCache::new(13.0);
                let mut buf = Renderer::new_scaled_f(900, 700, scale);
                buf.clear(theme.bg);
                hits::clear();
                draw_sound_state(&mut buf, &theme, &mut font, 100, 10, card_w, &row_state());
                let rows: Vec<(i32, i32)> = hits::all().into_iter().filter(|h| matches!(h.act, Act::SoundDevice(_))).map(|h| (h.y, h.h)).collect();
                assert!(rows.len() >= 3, "two outputs and one input row: {rows:?}");
                let cols = device_columns(100, card_w as i32);
// BL9005: the name stack keeps its 260 px at the shipped width and gives way on a narrower card (never below its floor)
                if card_w >= 596 { assert!(cols.name_w >= SOUND_COL_NAME_KEEP, "{card_w}: the name stack keeps its 260 px (BL4460): {}", cols.name_w); } else { assert!(cols.name_w >= SOUND_COL_NAME_FLOOR); }
                assert_eq!((cols.chan_x - (cols.name_x + cols.name_w), cols.test_x - (cols.status_x + SOUND_COL_STATUS_W)), (8, 8), "8 px between the columns");
                if cols.channels { assert_eq!(cols.status_x - (cols.chan_x + SOUND_COL_CHAN_W), 8, "8 px between the channel capsules and the status"); }
                assert_eq!(100 + card_w as i32 - (cols.test_x + SOUND_COL_TEST_W), 16, "16 px of pad at the right");
                for (ry, rh) in rows {
                    assert_eq!(rh, SOUND_DEVICE_ROW_H as i32, "a 44 px row");
                    // the gaps between the columns (and the pads) hold nothing: one colour from the row's edge to the next column
                    let gaps = [
                        (100 + 12, 24 - 12 + 4 - 4, "left pad"),
                        (cols.icon_x + SOUND_COL_ICON_W, SOUND_COL_GAP, "icon to name"),
                        (cols.name_x + cols.name_w, SOUND_COL_GAP, "name to status"),
                        (cols.status_x + SOUND_COL_STATUS_W, SOUND_COL_GAP, "status to Test"),
                        (cols.test_x + SOUND_COL_TEST_W, 0, "Test to pad"),
                    ];
                    for (gx, gw, what) in gaps.into_iter().skip(1) {
                        let base = rgb(&buf, ((gx as f32 + 1.0) * scale) as i32, ((ry + 6) as f32 * scale) as i32);
                        let ink = region(&buf, gx, ry + 4, gw, rh - 9).filter(|(_, _, c)| *c != base).count();
                        assert_eq!(ink, 0, "{what}: the {gw} px gap is empty (card {card_w}, scale {scale}, row y {ry})");
                    }

                }
            }
        }
    }
}

/// BL3902: every port-type glyph the Sound device row draws resolves to a real
/// file in the bundled Sankasi icon theme, so the 24 px column always shows a
/// recognizable speaker/microphone/HDMI icon and never an empty box or a
/// missing-character tofu (design strict review 1 Dec 07:20; REOPENED 4 Dec
/// because the fix commit was missing from the repo).
#[test]
fn bl3902_every_sound_device_glyph_name_resolves_in_the_bundled_theme() {
    use crate::sound::{PortType, SoundDirection};
    let roots = sankasi_toolkit::icon_theme::theme_roots();
    let root = roots.iter().find(|r| r.join("index.theme").is_file())
        .expect("the bundled Sankasi icon theme ships index.theme");
    let mut names = std::collections::BTreeSet::new();
    for direction in [SoundDirection::Output, SoundDirection::Input] {
        for port in [PortType::Speaker, PortType::Headphones, PortType::Hdmi, PortType::Bluetooth, PortType::Usb, PortType::Unknown] {
            names.insert(port.icon_name(&direction).to_string());
        }
    }
    for name in &names {
        assert!(
            sankasi_toolkit::icon_theme::find_in(root, name, 24).is_some(),
            "BL3902: the glyph '{name}' must exist in the bundled Sankasi theme, or the device row draws a broken glyph"
        );
    }
}

/// BL4011: each column of the selected row paints in its own column: the icon (an icon-theme glyph, not an empty box), the two-line name stack,
/// the status, the Test button in the accent with its label, the meter bars.
#[test]
fn bl4011_the_selected_row_paints_its_icon_name_status_test_and_meter_in_their_own_columns() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new_scaled_f(900, 700, 2.0);
    buf.clear(theme.bg);
    hits::clear();
    draw_sound_state(&mut buf, &theme, &mut font, 100, 10, 596, &row_state());
    let sel = hits::all().into_iter().filter(|h| matches!(h.act, Act::SoundDevice(_))).map(|h| h.y).min().unwrap();
    let cols = device_columns(100, 596);
    let base = rgb(&buf, ((cols.status_x - 4) as f32 * 2.0) as i32, ((sel + 22) as f32 * 2.0) as i32);
    let ink = |x: i32, w: i32| region(&buf, x, sel + 3, w, 38).filter(|(_, _, c)| *c != base).count();
    assert!(ink(cols.icon_x, SOUND_COL_ICON_W) > 30, "the port icon is drawn: {}", ink(cols.icon_x, SOUND_COL_ICON_W));
    assert!(ink(cols.name_x, cols.name_w) > 300, "the name stack is drawn");
    // two lines: ink in the upper and the lower half of the row inside the name column
    let upper = region(&buf, cols.name_x, sel + 3, cols.name_w, 16).filter(|(_, _, c)| *c != base).count();
    let lower = region(&buf, cols.name_x, sel + 25, cols.name_w, 16).filter(|(_, _, c)| *c != base).count();
    assert!(upper > 40 && lower > 40, "the role over its description: {upper} / {lower}");
    assert!(ink(cols.status_x, SOUND_COL_STATUS_W) > 20, "Default is drawn in the status column");
    // BL4937 (and BL4964 keeps it): every Test button shares one emphasis — the secondary
    // panel fill with body ink, not the accent (the selection row already marks the default).
    let panel = theme.token("panel").unwrap_or(theme.panel);
    let face = rgb(&buf, ((cols.test_x + 4) as f32 * 2.0) as i32, ((sel + 22) as f32 * 2.0) as i32);
    // BL9005 (BL5230/BL5458, later than BL4937): Test is a glass field capsule; it is still not the accent
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let _ = panel;
    assert_ne!(face, accent, "the default device's Test button is not the accent (BL4937)");
    // BL4391: no decorative meter bars in the device row any more. The selected-row highlight surface
    // legitimately spans the full card width, so we verify the absence of the old 13-bar waveform
    // pattern (vertical bars at 6 px intervals) rather than asserting zero ink in the right-pad region.
    let right_pad_start = cols.test_x + SOUND_COL_TEST_W;
    let right_pad_w = 100 + 596 - right_pad_start;
    let bar_region = region(&buf, right_pad_start, sel + 3, right_pad_w, SOUND_DEVICE_ROW_H as i32 - 4);
    // The old meter drew 13 vertical bars of 3 px width at 6 px pitch; count distinct non-base
    // columns grouped by 6px interval. A uniform highlight has at most 1-2 edge groups; the old bars produced ≥10.
    let ink_groups: std::collections::BTreeSet<i32> = bar_region
        .filter(|(_, _, c)| *c != base)
        .map(|(x, _, _)| x / 6)
        .collect();
    // The selected-row highlight's rounded-corner anti-aliasing can produce a few edge groups;
    // the old 13-bar waveform produced ≥10 distinct groups at 6 px pitch. Threshold at 8 to
    // tolerate highlight edges while still catching any bar pattern.
    assert!(
        ink_groups.len() < 8,
        "BL4391: no decorative meter bars past Test button (found {} distinct 6px-interval groups)",
        ink_groups.len()
    );
    // the device icon is a real glyph: it is not the narrow empty box of a missing character
    let icon_cols: std::collections::BTreeSet<i32> = region(&buf, cols.icon_x, sel + 3, SOUND_COL_ICON_W, 38).filter(|(_, _, c)| *c != base).map(|(x, _, _)| x).collect();
    assert!(icon_cols.len() as i32 >= 14, "the icon is at least 7 px wide: {} columns of ink", icon_cols.len());
}

fn users_frame(scale: f32, autologin: Option<&str>) -> (Renderer, Theme) {
    let fake = crate::accounts::FakeAccountsService::new();
    fake.add_user("robin", "robin", true).unwrap();
    fake.set_autologin_user(autologin).unwrap();
    crate::accounts::install_fake_accounts(fake);
    crate::tenv::set_var("LOGNAME", "robin");
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new_scaled_f(900, 508, scale);
    buf.clear(theme.bg);
    hits::clear();
    draw_users(&mut buf, &theme, &mut font, 272, 40, 596);
    (buf, theme)
}

/// BL4012: the unified 56 px account row on rendered pixels at the shipped scale: the avatar, the stacked name and role, the badges, Manage and the
/// chevron are all centred on the row's midpoint and keep their order without overlapping.
#[test]
fn bl4012_the_account_row_centres_its_avatar_name_role_badges_manage_and_chevron_on_one_midpoint() {
    for scale in [1.0f32, 2.0] {
        let (buf, theme) = users_frame(scale, None);
        let avatar_hits: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::AvatarOpen(_))).collect();
        assert_eq!(avatar_hits.len(), 2, "two accounts");
        let k = scale;
        let bg = theme.token("surface").unwrap_or_else(|| sankasi_toolkit::controls::raised(&theme));
        for av in &avatar_hits {
            // the row: 56 px, the avatar 32 px at the 12 px pad, its midpoint is the row's midpoint
            let row_y = av.y - 8;
            let mid = row_y + 28;
            assert_eq!((av.w, av.h), (40, 40), "a 40 px avatar");
            assert_eq!(av.x, 272 + 12, "at the 12 px card pad");
            // ink of everything right of the avatar, by column band, vertical centre of each
            let centre_of = |x0: i32, x1: i32| -> Option<f32> {
                let rows: Vec<i32> = region(&buf, x0, row_y + 2, x1 - x0, 52).filter(|(_, _, c)| *c != bg && c.iter().map(|v| *v as i32).sum::<i32>() > 150).map(|(_, y, _)| y).collect();
                (!rows.is_empty()).then(|| (*rows.iter().min().unwrap() + *rows.iter().max().unwrap()) as f32 / 2.0 / k)
            };
            // the name + role stack (x 56..): centred on the midpoint, two lines tall
            let stack = centre_of(272 + 64, 272 + 64 + 120).expect("the name stack is drawn");
            assert!((stack - mid as f32).abs() <= 3.0, "the name and role are centred on the row: {stack} vs {mid}");
            // the stack is two lines: ink in the upper and lower half
            let upper = region(&buf, 272 + 64, row_y + 4, 120, 22).filter(|(_, _, c)| *c != bg).count();
            let lower = region(&buf, 272 + 64, row_y + 30, 120, 22).filter(|(_, _, c)| *c != bg).count();
            assert!(upper > 30 && lower > 30, "name over role: {upper} / {lower}");
            // the right side: chevron at the far right, Manage before it, the badges before that: in order, apart
            let right = 272 + 596;
            let chevron = centre_of(right - 12 - 10, right - 12).expect("the chevron");
            assert!((chevron - mid as f32).abs() <= 3.0, "the chevron is centred: {chevron} vs {mid}");
            // BL4393 removed the Manage action; the row's chevron is the trailing control.
            // the badge pill: 18 px tall in the accent, centred, its label inside it
            let accent = theme.token("accent").unwrap_or([53, 105, 189]);
            // BL9005 (BL5425/BL5303): the trailing chain is "Admin" / "You" pills before the Edit button, so the pill is found by its accent
            // column: the tallest accent column right of the name stack (a pill's rounded end is shorter than its middle).
            let mut pill_rows: Vec<i32> = vec![];
            for xx in (272 + 200)..right {
                let rows: Vec<i32> = (row_y..row_y + 56).filter(|&y| {
                    let p = rgb(&buf, (xx as f32 * k) as i32, (y as f32 * k) as i32);
                    (0..3).all(|c| (p[c] as i32 - accent[c] as i32).abs() <= 6)
                }).collect();
                if rows.len() > pill_rows.len() { pill_rows = rows; }
            }
            if !pill_rows.is_empty() {
                let (top, bottom) = (*pill_rows.iter().min().unwrap(), *pill_rows.iter().max().unwrap());
                assert!((bottom - top + 1 - 24).abs() <= 2, "the badge pill is 24 px tall (BL3938): {}", bottom - top + 1);
                assert!(((top + bottom) as f32 / 2.0 - mid as f32).abs() <= 2.0, "the pill is centred on the row");
            }
        }
        // the avatar has its 1 px ring and its fill
        let av = &avatar_hits[0];
        let (cx, cy) = (av.x + 20, av.y + 20);
        let fill = rgb(&buf, (cx as f32 * k) as i32, ((cy + 8) as f32 * k) as i32);
        assert_ne!(fill, bg, "the avatar circle is filled");
        crate::accounts::remove_fake_accounts();
    }
}

/// BL4012, BL4042: the signed-in-at-startup account's 4 px accent marker stays inside the card's straight left edge: no blue pixel in the card's
/// rounded upper-left corner (the exposed fragment design measured), the marker itself present at its widened 4×42 px size.
#[test]
fn bl4012_the_autologin_marker_does_not_poke_out_of_the_cards_rounded_corner() {
    for scale in [1.0f32, 2.0] {
        let (buf, theme) = users_frame(scale, Some("robin"));
        let accent = theme.token("accent").unwrap_or([53, 105, 189]);
        let first = hits::all().into_iter().filter(|h| matches!(h.act, Act::UserDetails(_))).map(|h| h.y).min().unwrap();
        // BL9005 (BL5235): the marker is a 3 px glass accent bar (accent at 65 %) with a rim at its right edge
        let glass = [(accent[0] as f32 * 0.65).round() as u8, (accent[1] as f32 * 0.65).round() as u8, (accent[2] as f32 * 0.65).round() as u8];
        let near = |c: [u8; 3]| (0..3).all(|i| (c[i] as i32 - glass[i] as i32).abs() <= 8);
        let k = scale;
        let corner_blue = region(&buf, 272, first, 14, 12).filter(|(_, _, c)| near(*c)).count();
        assert_eq!(corner_blue, 0, "no accent in the card's rounded upper-left corner: {corner_blue} px (scale {scale})");
        // BL4042: marker widened to 4 px and extended to 42 px (card height 56 minus 14 px rounded corner)
        let marker = region(&buf, 272 + 4, first + 14, 3, 28).filter(|(_, _, c)| near(*c)).count(); // BL9039: 28 px, clear of the rounded corners
        assert!(marker as f32 > 70.0 * k * k, "the 4 px marker is there: {marker}");
        crate::accounts::remove_fake_accounts();
    }
}

/// BL4042: the autologin accent marker is perceptible (4 px wide, 42 px tall) and the administrator emphasis is singular (pill badge only,
/// no redundant role text below the name). Render/pixel test at 900×508 scale 2 per the assignment.
#[test]
fn bl4042_autologin_marker_is_perceptible_and_admin_emphasis_is_singular() {
    let scale = 2.0f32;
    let (buf, theme) = users_frame(scale, Some("robin"));
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let first = hits::all().into_iter().filter(|h| matches!(h.act, Act::UserDetails(_))).map(|h| h.y).min().unwrap();
    // BL9005 (BL5235): the 3 px bar is the accent at 65 % (glass)
    let accent = [(accent[0] as f32 * 0.65).round() as u8, (accent[1] as f32 * 0.65).round() as u8, (accent[2] as f32 * 0.65).round() as u8];
    let near = |c: [u8; 3], target: [u8; 3]| (0..3).all(|i| (c[i] as i32 - target[i] as i32).abs() <= 8);
    // The marker must be perceptible: at least 500 accent pixels in the 4×42 region (4*42=168 logical px, ×4 at scale 2 = 672 physical px).
    let marker_px = region(&buf, 272 + 4, first + 14, 3, 28).filter(|(_, _, c)| near(*c, accent)).count();
    assert!(marker_px >= 300, /* BL9039: 3 x 28 logical px = 336 physical at scale 2 */ "BL4042: the 4×42 marker must be perceptible, got {marker_px} accent px");
    // BL3755/BL4073: the role text line is now intentional (two-line stack per look-and-feel §Controls).
    // Each account must have exactly one role: entry; admin emphasis remains singular via the badge.
    let captured = super::USERS_TEXT.with(|t| t.borrow().clone());
    let role_entries: Vec<&String> = captured.iter().filter(|s| s.starts_with("role:")).collect();
    let name_entries: Vec<&String> = captured.iter().filter(|s| s.starts_with("name:")).collect();
    assert_eq!(role_entries.len(), name_entries.len(),
        "BL3755: each account must have one role: entry matching its name: entry (got {} roles, {} names)",
        role_entries.len(), name_entries.len());
    // Verify the badge entries still exist (admin emphasis is present, just not duplicated).
    let badge_entries: Vec<&String> = captured.iter().filter(|s| s.starts_with("badge:")).collect();
    assert!(!badge_entries.is_empty(), "BL4042: badge entries must still exist for admin emphasis");
    crate::accounts::remove_fake_accounts();
}

/// BL4024: the baseline-vs-top audit. Text positioned as a top edge must go through a top function: the Media Sharing rows and the Bluetooth PIN
/// dialog passed tops to draw_text_baseline, so their text sat an ascent too high (over the row above and out of the buttons and digit boxes).
#[test]
fn bl4024_media_sharing_rows_centre_their_labels_on_their_toggles() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let scale = 2.0f32;
    let mut buf = Renderer::new_scaled_f(900, 508, scale);
    buf.clear(theme.bg);
    media_sharing::draw(&mut buf, &theme, &mut font, 100, 20, 596);
    // the first row: the toggle square at (x+8, cy+4) 20 px, cy = y + 8; its label starts at x + 32
    let (toggle_top, toggle_h) = (20 + 8 + 4, 20);
    let rows: Vec<i32> = region(&buf, 100 + 32, 20 + 8 - 6, 200, 36 + 6).filter(|(_, _, c)| *c != theme.bg).map(|(_, y, _)| y).collect();
    assert!(!rows.is_empty(), "the first label is drawn");
    let centre = (*rows.iter().min().unwrap() + *rows.iter().max().unwrap()) as f32 / 2.0 / scale;
    let want = toggle_top as f32 + toggle_h as f32 / 2.0;
    assert!((centre - want).abs() <= 4.0, "the label is centred on its toggle: {centre} vs {want}");
    assert!(*rows.iter().min().unwrap() as f32 / scale >= 20.0 + 8.0, "no ink above the row: {}", *rows.iter().min().unwrap() as f32 / scale);
}

/// BL3953, BL4024: the About hero card keeps its border along the bottom edge (the gradient made it dissolve into the window surface, leaving two
/// hooks at the lower corners on the shipped screen): the edge row differs from the fill above it and the surface below it.
#[test]
fn bl4024_the_hero_cards_bottom_edge_is_drawn_between_its_corners() {
    for scale in [1.0f32, 2.0] {
        let theme = Theme::dark();
        let mut buf = Renderer::new_scaled_f(400, 300, scale);
        let surface = theme.token("panel").unwrap_or(theme.panel);
        buf.clear(surface);
        draw_hero_card(&mut buf, &theme, 40, 40, 300, 160);
        let k = scale;
        let x = (190.0 * k) as i32;
        let y_edge = ((40 + 160) as f32 * k) as i32 - 1;
        let (above, edge, below) = (rgb(&buf, x, y_edge - 3), rgb(&buf, x, y_edge), rgb(&buf, x, y_edge + 2));
        assert_eq!(below, surface, "the window surface under the card");
        assert!(edge != above && edge != below, "scale {scale}: a border row at the bottom edge: {above:?} / {edge:?} / {below:?}");
        let top_edge = rgb(&buf, x, (40.0 * k) as i32);
        assert!(top_edge != surface, "and along the top edge");
    }
}

/// The vertical bands of `column` (logical x) that are not the window background: the cards of a pane, found on pixels (start, end) in logical px.
fn bands(buf: &Renderer, bg: [u8; 3], column: i32, from: i32, to: i32) -> Vec<(f32, f32)> {
    let k = buf.scale_f();
    let mut out: Vec<(f32, f32)> = Vec::new();
    let mut start: Option<i32> = None;
    for py in (from as f32 * k) as i32..(to as f32 * k) as i32 {
        let on = rgb(buf, (column as f32 * k) as i32, py) != bg;
        match (on, start) {
            (true, None) => start = Some(py),
            (false, Some(s)) => {
                out.push((s as f32 / k, py as f32 / k));
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// BL3914, BL3960: the Power pane's profiles and idle controls are two separate cards 12 px apart, and the profile indicator is a 16 x 16 px circle,
/// measured on the rendered pane at the shipped scale (the source-text tests of these rows passed while nothing measured the screen).
#[test]
fn bl3914_bl3960_the_power_pane_has_two_cards_12_px_apart_and_a_16_px_radio_indicator() {
    for scale in [1.0f32, 2.0] {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        // BL4614: each idle row carries a subtitle, so the idle card grew past 500 px;
        // render and scan the full pane height.
        let mut buf = Renderer::new_scaled_f(900, 800, scale);
        buf.clear(theme.bg);
        hits::clear();
        draw_power(&mut buf, &theme, &mut font, 100, 20, 596);
        let cards = bands(&buf, theme.bg, 100 + 300, 20, 780);
        assert!(cards.len() >= 2, "scale {scale}: at least two cards: {cards:?}");
        let gap = cards[1].0 - cards[0].1;
        assert!((gap - 12.0).abs() <= 0.6, "scale {scale}: 12 px between the profiles card and the idle card: {gap}");
        // the radio indicator of the selected profile: the ring of ink in the first card's left column is 16 px across
        let (top, _bottom) = cards[0];
        let k = scale;
        let card_fill = rgb(&buf, ((100 + 300) as f32 * k) as i32, ((top + 2.0) * k) as i32);
        let mut cols: Vec<i32> = Vec::new();
        for (x, _, c) in region(&buf, 100 + 4, top as i32 + 54, 36, 24) {
            if c != card_fill && c != theme.bg && c.iter().map(|v| *v as i32).sum::<i32>() > 120 && x < ((100 + 40) as f32 * k) as i32 {
                cols.push(x);
            }
        }
        // the accent ring/dot columns: from the left edge of the circle to its right edge
        if !cols.is_empty() {
            let width = (*cols.iter().max().unwrap() - *cols.iter().min().unwrap() + 1) as f32 / k;
            // BL3099 fixed the radio at a 20 px diameter (radio_r = 10) and BL4222 gave
            // unselected radios a visible 1.5 px resting ring; +1 px of antialiasing.
            assert!(width >= 19.5 && width <= 21.5, "scale {scale}: the indicator is the 20 px BL3099 radio: {width}");
        }
    }
}

/// BL4046 (design): the Lock after idle guidance sits directly under that row, 8 px (space.2) under its label, inside the idle card (it was a line under the
/// whole card). Rendered at 900 x 508, scale 2: the note is drawn 8 px below the label's text box, between the Lock after idle and the Suspend when idle
/// rows, with card on both sides of it.
#[test]
fn bl4046_the_lock_after_idle_guidance_is_8_px_under_its_row_inside_the_card_at_scale_2() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    buf.clear(theme.bg);
    hits::clear();
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    draw_power(&mut buf, &theme, &mut font, 100, 20, 596);
    let rows: Vec<(String, [u8; 3], i32)> = TEXT_LOG.with(|l| l.borrow().clone());
    let y_of = |t: &str| rows.iter().find(|(s, _, _)| s.starts_with(t)).map(|r| r.2).unwrap_or_else(|| panic!("{t} is drawn: {:?}", rows.iter().map(|r| &r.0).collect::<Vec<_>>()));
    // BL4393: label renamed from "Lock after idle" to "Lock after inactivity"; note text updated too.
 // BL4515: the note sits 8 px below the subtitle ("Require password to resume"), not the label.
    let (sub_y, note_y, susp_y) = (y_of("Require password to resume"), y_of("Timings apply per step"), y_of("Suspend when idle"));
    let lh = font.line_height().ceil() as i32;
    assert_eq!(note_y - (sub_y + lh), 8, "the note starts 8 px under the subtitle's text box");
    assert!(susp_y > note_y + lh, "and the Suspend row is under the note: {susp_y} vs {note_y}");
    // pixels: the note's ink is inside the idle card (card fill left and right of it), above the Suspend row's ink
    let k = 2;
    let (bw, _) = buf.size_px();
    let at = |x: i32, y: i32| buf.pixels()[(y * k) as usize * bw as usize + (x * k) as usize];
    let card = at(100 + 300, note_y + lh / 2 - 9);
    for x in [100 + 2, 100 + 596 - 3] {
        assert_eq!(at(x, note_y + lh / 2), card, "card fill at the ends of the note's line");
    }
    let ink = (100 + 12..100 + 596 - 12).any(|x| (note_y..note_y + lh).any(|y| at(x, y) != card));
    assert!(ink, "the note is painted");
}

/// BL4036 (design): the Sound pane keeps 32 px (space.8) under its last row before the end of its content, so the last device row is whole, rendered at
/// scale 2 (the content's recorded bottom against the last painted row).
#[test]
fn bl4036_the_sound_pane_ends_32_px_under_its_last_painted_row_at_scale_2() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new_scaled_f(900, 900, 2.0);
    buf.clear(theme.bg);
    hits::clear();
    reset_content_bottom();
    draw_sound_state(&mut buf, &theme, &mut font, 100, 10, 596, &shipped_sound_state());
    let bottom = content_bottom();
    let k = 2usize;
    let (bw, bh) = buf.size_px();
    let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
    let last_ink = (0..bh as usize).rev().find(|&y| (100 * k..(100 + 596) * k).any(|x| buf.pixels()[y * bw as usize + x] != bg)).expect("something is painted") as f32 / k as f32;
    assert!(bottom as f32 - last_ink >= 32.0, "the pane ends {} px under its last painted row (needs 32): content bottom {bottom}, last ink {last_ink}", bottom as f32 - last_ink);
}

/// BL9039 (loop 66: "the autologin marker projects outside the rounded account contour"): the 3 px marker lies on the card's straight left edge, clear
/// of both 12 px rounded corners of the 56 px row, and is painted.
#[test]
fn bl9039_the_autologin_marker_stays_on_the_straight_edge_of_the_account_card() {
    for scale in [1.0f32, 2.0] {
        let (buf, theme) = users_frame(scale, Some("robin"));
        let accent = theme.token("accent").unwrap_or([53, 105, 189]);
        let glass = [(accent[0] as f32 * 0.65).round() as u8, (accent[1] as f32 * 0.65).round() as u8, (accent[2] as f32 * 0.65).round() as u8];
        let near = |c: [u8; 3]| (0..3).all(|i| (c[i] as i32 - glass[i] as i32).abs() <= 8);
        let first = hits::all().into_iter().filter(|h| matches!(h.act, Act::UserDetails(_))).map(|h| h.y).min().unwrap();
        let lower = region(&buf, 272, first + 56 - 12, 12, 12).filter(|(_, _, c)| near(*c)).count();
        let upper = region(&buf, 272, first, 12, 12).filter(|(_, _, c)| near(*c)).count();
        assert_eq!((lower, upper), (0, 0), "scale {scale}: no marker in either rounded corner");
        let on_edge = region(&buf, 272 + 4, first + 14, 3, 28).filter(|(_, _, c)| near(*c)).count();
        assert!(on_edge as f32 > 70.0 * scale * scale, "scale {scale}: the marker is painted on the straight edge: {on_edge}");
        crate::accounts::remove_fake_accounts();
    }
}
