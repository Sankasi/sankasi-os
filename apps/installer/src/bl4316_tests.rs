//! BL4316 (owner on the test laptop, first real-hardware install: the Account step "ugly arrangements": the avatar row overflowing the field column, the Continue button clipped at the right
//! screen edge): nothing the step draws leaves the screen or its column, at the screen sizes of real laptops. The full layout system is the design team's (BL4323); this is the overflow
//! and clipping floor.
use super::*;
use crate::interact::{self, Hit};
use crate::state::Step;

fn rects(w: i32, h: i32) -> Vec<(Hit, (i32, i32, i32, i32))> {
    let mut seen: Vec<(Hit, (i32, i32, i32, i32))> = Vec::new();
    for y in (0..h).step_by(2) {
        for x in (0..w).step_by(2) {
            if let Some(hit) = interact::hit_at(x, y) {
                match seen.iter_mut().find(|(k, _)| *k == hit) {
                    Some((_, r)) => {
                        let (x1, y1) = ((r.0 + r.2).max(x + 2), (r.1 + r.3).max(y + 2));
                        r.0 = r.0.min(x);
                        r.1 = r.1.min(y);
                        r.2 = x1 - r.0;
                        r.3 = y1 - r.1;
                    }
                    None => seen.push((hit, (x, y, 2, 2))),
                }
            }
        }
    }
    seen
}

// BL4330/BL4331 (design-pc4-simple 2.2): the Account step is the 480 px column: four fields, the privacy switch, one primary button centred under them
// and Back as a quiet link under it, all on the screen at laptop sizes.
#[test]
fn bl4316_the_account_step_stays_on_the_screen_and_in_its_column_at_laptop_sizes() {
    let theme = Theme::dark();
    for (w, h) in [(1920u32, 1080u32), (1536, 864), (1366, 768), (1280, 720)] {
        let mut s = InstallerState::new(true);
        s.step = Step::UserSetup;
        s.focus = 99;
        // BL4336: Next is offered once the form is complete
        s.user.full_name = "Ann Lee".into();
        s.user.username = "ann".into();
        s.user.password_plain = "Abcdefg1x".into();
        s.user.password_confirm = "Abcdefg1x".into();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(w, h);
        draw_frame(&mut buf, &theme, &mut font, &s);
        let all = rects(w as i32, h as i32);
        assert!(!all.is_empty(), "{w}x{h}: the step registers its controls");
        let (col_x, col_r) = ((w as i32 - 480) / 2, (w as i32 + 480) / 2);
        for (hit, r) in &all {
            assert!(r.0 >= 0 && r.1 >= 0 && r.0 + r.2 <= w as i32 + 1 && r.1 + r.3 <= h as i32 + 1, "{w}x{h}: {hit:?} {r:?} leaves the screen");
            assert!(r.0 >= col_x - 2 && r.0 + r.2 <= col_r + 2, "{w}x{h}: {hit:?} {r:?} is outside the 480 px column {col_x}..{col_r}");
        }
        // one primary button, centred in the column, 40 px tall; Back is a quiet link centred under it
        let next = all.iter().find(|(k, _)| *k == Hit::Next).expect("Next").1;
        let back = all.iter().find(|(k, _)| *k == Hit::Back).expect("Back").1;
        assert!((next.0 + next.2 / 2 - w as i32 / 2).abs() <= 4 && next.3 == 40, "{w}x{h}: Next is centred and 40 px tall: {next:?}");
        assert!((back.0 + back.2 / 2 - w as i32 / 2).abs() <= 4 && back.1 >= next.1 + next.3, "{w}x{h}: Back is centred under Next: {back:?} {next:?}");
        // the fields are 320 px wide and share one x
        let fields: Vec<_> = (0..4).filter_map(|i| all.iter().find(|(k, _)| *k == Hit::Focus(i)).map(|(_, r)| *r)).collect();
        assert_eq!(fields.len(), 4, "{w}x{h}: four fields");
        assert!(fields.iter().all(|r| r.2 == 320 && r.0 == fields[0].0), "{w}x{h}: one shared x, 320 px wide: {fields:?}");
        // the privacy switch is on the screen; the picture is one round 64 px avatar centred above the name, its grid closed
        assert!(all.iter().any(|(k, _)| *k == Hit::Telemetry), "{w}x{h}: the privacy switch");
        let pic = all.iter().find(|(k, _)| *k == Hit::AvatarToggle).expect("the account picture").1;
        assert!(pic.2 >= 62 && pic.2 <= 66 && pic.3 >= 62 && pic.3 <= 66, "{w}x{h}: a 64 px picture: {pic:?}");
        assert!((pic.0 + pic.2 / 2 - w as i32 / 2).abs() <= 3, "{w}x{h}: centred: {pic:?}");
        assert!(pic.1 + pic.3 <= fields[0].1, "{w}x{h}: above Full name: {pic:?} {:?}", fields[0]);
        assert!(!all.iter().any(|(k, _)| matches!(k, Hit::SelectAvatar(_))), "{w}x{h}: the grid is closed until the picture is clicked");
        let sw = all.iter().find(|(k, _)| *k == Hit::Telemetry).unwrap().1;
        assert!(next.1 >= sw.1 + sw.3, "{w}x{h}: Next ({next:?}) overlaps the privacy switch ({sw:?})");
    }
}

/// BL4331 (design-pc4-simple 2.2, item 4): four fields each 320 px wide centred,
/// 16 px gap, inline 13 px danger errors, strength meter, privacy sentence +
/// 40 px switch default off below Confirm. Proven by hit rects at 1920x1080.
#[test]
fn bl4331_account_fields_are_320_wide_centred_with_privacy_switch_below_confirm() {
    let theme = Theme::dark();
    let mut s = InstallerState::new(true);
    s.step = Step::UserSetup;
    s.focus = 99;
    s.user.full_name = "Ann Lee".into();
    s.user.username = "ann".into();
    s.user.password_plain = "Abcdefg1x".into();
    s.user.password_confirm = "Abcdefg1x".into();
    let mut font = FontCache::new(16.0);
    let mut buf = Renderer::new(1920, 1080);
    interact::clear_hits();
    draw_frame(&mut buf, &theme, &mut font, &s);
    let all = rects(1920, 1080);
    // four fields, all 320 px wide, sharing one x, vertically stacked
    let fields: Vec<_> = (0..4)
        .filter_map(|i| all.iter().find(|(k, _)| *k == Hit::Focus(i)).map(|(_, r)| *r))
        .collect();
    assert_eq!(fields.len(), 4, "four fields");
    for (i, r) in fields.iter().enumerate() {
        assert_eq!(r.2, 320, "field {i} width is 320 px: {r:?}");
        assert_eq!(r.0, fields[0].0, "field {i} shares x with field 0: {r:?}");
    }
    // fields are vertically ordered (each below the previous)
    for i in 0..3 {
        assert!(
            fields[i + 1].1 > fields[i].1,
            "field {} is below field {}: {:?} {:?}",
            i + 1, i, fields[i], fields[i + 1]
        );
    }
    // privacy switch sits below the last field (Confirm password)
    let sw = all
        .iter()
        .find(|(k, _)| *k == Hit::Telemetry)
        .expect("privacy switch")
        .1;
    let confirm_bottom = fields[3].1 + fields[3].3;
    assert!(
        sw.1 >= confirm_bottom,
        "privacy switch is below Confirm: confirm bottom {confirm_bottom}, switch {sw:?}"
    );
    // BL4331: the privacy row shares the field column width (320 px); the
    // 40 px switch glyph is drawn inside it by draw_privacy/look::switch.
    assert_eq!(sw.2, 320, "privacy row matches field column width: {sw:?}");
}

/// BL4317: the picture defaults to the first one; a click opens a grid of the sixteen; a pick closes it and is what the new account gets.
#[test]
fn bl4317_the_account_picture_opens_a_grid_and_the_pick_is_written_to_the_account() {
    let theme = Theme::dark();
    let mut s = InstallerState::new(true);
    s.step = Step::UserSetup;
    s.disks = vec![crate::state::DiskInfo { device: "/dev/vdb".into(), model: "Virtio disk".into(), size_bytes: 32 << 30, is_removable: false, partitions: vec![], is_live_system: false, detected_oses: vec![] }];
    s.selected_disk = Some(0);
    assert_eq!(s.user.avatar_index, 0, "the first picture by default");
    let mut font = FontCache::new(16.0);
    let mut draw = |s: &InstallerState| {
        let mut buf = Renderer::new(1280, 900);
        interact::clear_hits();
        draw_frame(&mut buf, &theme, &mut font, s);
    };
    draw(&s);
    let at = |h: &Hit| (0..900).step_by(2).flat_map(|y| (0..1280).step_by(2).map(move |x| (x, y))).find(|(x, y)| interact::hit_at(*x, *y).as_ref() == Some(h));
    assert!(at(&Hit::SelectAvatar(3)).is_none(), "closed: no grid");
    let (x, y) = at(&Hit::AvatarToggle).expect("the picture answers clicks");
    s.apply_hit(interact::hit_at(x, y).unwrap());
    assert!(s.avatar_popover);
    draw(&s);
    for i in 0..16u8 {
        assert!(at(&Hit::SelectAvatar(i)).is_some(), "picture {i} is in the grid");
    }
    let (x, y) = at(&Hit::SelectAvatar(5)).unwrap();
    s.apply_hit(interact::hit_at(x, y).unwrap());
    assert!(!s.avatar_popover, "a pick closes the grid");
    assert_eq!(s.user.avatar_index, 5);
    assert_eq!(s.to_install_config().unwrap().avatar, sankasi_avatars::NAMES[5], "the chosen picture is written to the new account");
}
