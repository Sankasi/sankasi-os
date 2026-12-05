//! BL1842: the avatar picker: built-in avatars, Choose picture from Files (square crop, 512 px), Remove; ~/.face and the
//! accountsservice icon are written and the Users row, the greeter and the top bar's user menu read them.
use super::*;
use super::users_flow::{self, DEFAULT_AVATARS};
use crate::accounts::FakeAccountsService;
use crate::pane_clicks::{click, open, redraw};

fn acts() -> Vec<Act> {
    hits::all().into_iter().map(|h| h.act).collect()
}

const GREEN: [u8; 3] = [20, 180, 60];

/// 800 x 600: red at the left edge, blue at the right edge, green between: the centred 600 px square is all green.
fn fixture_png(dir: &std::path::Path) -> std::path::PathBuf {
    let p = dir.join("photo.png");
    image::RgbImage::from_fn(800, 600, |x, _| {
        if x < 100 {
            image::Rgb([220, 20, 20])
        } else if x >= 700 {
            image::Rgb([20, 20, 220])
        } else {
            image::Rgb(GREEN)
        }
    })
    .save(&p)
    .unwrap();
    p
}

fn pixel_at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(buf.px(y) as u32 * w + buf.px(x) as u32) as usize])
}

#[test]
fn bl1842_picking_a_photo_writes_a_512_square_to_face_and_accountsservice_and_the_row_shows_it() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    crate::tenv::set_var("HOME", &home);
    let me = crate::system_info::current_user();
    let fake = FakeAccountsService::new();
    fake.add_user(&me, "Me Myself", true).unwrap();
    crate::accounts::install_fake_accounts(fake.clone());
    users_flow::reset();
    let photo = fixture_png(root.path());

    let mut s = open("Users");
    // the avatar circle opens the picker: built-in avatars, Choose picture from Files, Remove
    assert!(click(&mut s, &Act::AvatarOpen(me.clone())));
    redraw(&s);
    let a = acts();
    for i in 0..DEFAULT_AVATARS {
        assert!(a.contains(&Act::AvatarPick(i)), "built-in avatar {i}");
    }
    assert!(a.contains(&Act::AvatarChoose) && a.contains(&Act::AvatarRemove));

    // Choose picture from Files: a fixture PNG
    users_flow::CHOSEN.with(|c| *c.borrow_mut() = Some(photo.clone()));
    assert!(click(&mut s, &Act::AvatarChoose));
    let face = home.join(".face");
    let written = users_flow::open_picture(&face).expect("~/.face is a picture").to_rgba8();
    assert_eq!(written.dimensions(), (512, 512), "a 512 px square");
    assert_eq!(written.get_pixel(0, 0).0[..3], GREEN, "the centred square was taken: no red or blue edge");
    assert_eq!(written.get_pixel(511, 300).0[..3], GREEN);
    assert_eq!(fake.calls().last().unwrap(), &format!("SetIconFile {me} {}", face.display()), "accountsservice got the icon");
    let listed = crate::accounts::list_users().into_iter().find(|u| u.username == me).unwrap();
    assert_eq!(listed.avatar_path.as_deref(), face.to_str(), "the account's icon is the new picture");
    // the greeter reads it: the same path its resolution gives (~/.face)
    assert_eq!(listed.avatar_path.unwrap(), format!("{}/.face", home.display()));
    // the Users row shows the picture in its circle (no initials over it)
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1040, 900);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    hits::clear();
    s.draw_active_panel(&mut buf, &theme, &mut font, 272, 16, 700);
    let avatar = hits::all().into_iter().find(|h| h.act == Act::AvatarOpen(me.clone())).expect("the row's avatar");
    assert_eq!(pixel_at(&buf, avatar.x + avatar.w / 2, avatar.y + avatar.h / 2), GREEN, "the picture is drawn in the circle");
    assert!(!acts().contains(&Act::AvatarChoose), "the picker closed after the pick");

    // a built-in avatar
    assert!(click(&mut s, &Act::AvatarOpen(me.clone())) || { redraw(&s); click(&mut s, &Act::AvatarOpen(me.clone())) });
    redraw(&s);
    assert!(click(&mut s, &Act::AvatarPick(2)));
    let built = users_flow::open_picture(&face).unwrap().to_rgba8();
    assert_eq!(built.dimensions(), (512, 512));
    assert_eq!(built.get_pixel(256, 256).0[..3], users_flow::builtin_avatar(2).get_pixel(256, 256).0[..3], "the chosen default avatar (the third of the set)");

    // Remove: ~/.face is gone and accountsservice is told to clear the icon
    redraw(&s);
    assert!(click(&mut s, &Act::AvatarOpen(me.clone())));
    redraw(&s);
    assert!(click(&mut s, &Act::AvatarRemove));
    assert!(!face.exists());
    assert_eq!(fake.calls().last().unwrap(), &format!("SetIconFile {me} "));
    assert!(crate::accounts::list_users().into_iter().find(|u| u.username == me).unwrap().avatar_path.is_none());
    crate::accounts::remove_fake_accounts();
    crate::tenv::remove_var("HOME");
}

#[test]
fn bl1842_an_unreadable_picture_is_refused_and_nothing_is_written() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    crate::tenv::set_var("HOME", &home);
    let me = crate::system_info::current_user();
    let fake = FakeAccountsService::new();
    fake.add_user(&me, "Me", true).unwrap();
    crate::accounts::install_fake_accounts(fake.clone());
    users_flow::reset();
    users_flow::begin_avatar(&me);
    let bad = root.path().join("notes.txt");
    std::fs::write(&bad, "not a picture").unwrap();
    users_flow::CHOSEN.with(|c| *c.borrow_mut() = Some(bad));
    let e = hits::perform(&Act::AvatarChoose).unwrap_err();
    assert!(e.contains("Could not read"), "{e}");
    assert!(!home.join(".face").exists());
    assert!(!fake.calls().iter().any(|c| c.starts_with("SetIconFile")));
    crate::accounts::remove_fake_accounts();
    crate::tenv::remove_var("HOME");
}

/// BL3711 (BL533): the picker has Take a photo; the Camera's centre square becomes ~/.face and the account's icon; closing the Camera
/// without a photo changes nothing.
#[test]
fn bl3711_take_a_photo_uses_the_cameras_picture_and_no_photo_changes_nothing() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    crate::tenv::set_var("HOME", &home);
    let me = crate::system_info::current_user();
    let fake = FakeAccountsService::new();
    fake.add_user(&me, "Me Myself", true).unwrap();
    crate::accounts::install_fake_accounts(fake.clone());
    users_flow::reset();
    let mut s = open("Users");
    assert!(click(&mut s, &Act::AvatarOpen(me.clone())));
    redraw(&s);
    assert!(acts().contains(&Act::AvatarTake), "the picker offers Take a photo");
    // the Camera is closed without a photo: an error, nothing written
    users_flow::CAMERA_SHOT.with(|c| *c.borrow_mut() = None);
    users_flow::CAMERA_RAN.with(|c| c.set(false));
    let e = hits::perform(&Act::AvatarTake).unwrap_err();
    assert!(users_flow::CAMERA_RAN.with(|c| c.get()), "the Camera was run");
    assert!(e.contains("No photo"), "{e}");
    assert!(!home.join(".face").exists());
    // a photo: its centre becomes the picture
    users_flow::CAMERA_SHOT.with(|c| *c.borrow_mut() = Some(fixture_png(root.path())));
    assert!(click(&mut s, &Act::AvatarTake));
    let written = users_flow::open_picture(&home.join(".face")).expect("~/.face is a picture").to_rgba8();
    assert_eq!(written.dimensions(), (512, 512));
    assert_eq!(written.get_pixel(0, 0).0[..3], GREEN, "the centre square of the photo");
    assert!(fake.calls().iter().any(|c| c.starts_with("SetIconFile")), "accountsservice got the icon");
    crate::accounts::remove_fake_accounts();
    crate::tenv::remove_var("HOME");
}
