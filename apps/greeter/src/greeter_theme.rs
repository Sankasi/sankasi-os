//! BL3199: the greeter is drawn in the theme of the person whose tile is chosen (their light or dark choice in Settings), and in the
//! system theme for anyone who has made none (a new user). The theme is settled before the first frame, and again in the same pass as a
//! change of the chosen tile, so there is no visible switch afterwards. Only the person's light / dark choice is read before they sign in
//! (`theme_mode` in their `~/.config/sankasi/desktop.json`, or the legacy look file): their accessibility switches stay out of the login
//! screen unless they asked for them there (BL1974, BL2111), and come from the system file as before.
use crate::login::LoginState;
use crate::system_config::{apply_theme, Flags};
use sankasi_ui::theme::Theme;
use std::path::Path;

/// `Some(true)` dark, `Some(false)` light, `None` when the person has chosen neither (the system theme then).
pub fn user_dark(home: &Path) -> Option<bool> {
    sankasi_ui::theme::platform_look_dark(home)
}

/// The theme for the greeter with the chosen tile, and the system's motion and transparency flags.
pub fn resolve(login: &LoginState, flags: Flags) -> Theme {
    let dark = login.homes.get(login.selected_username()).and_then(|h| user_dark(h));
    let mut t = match dark {
        Some(false) => Theme::light(),
        // a dark choice, or none: the system theme is Obsidian Black
        _ => Theme::dark(),
    };
    apply_theme(flags, &mut t);
    t
}

/// Every local account's home, from /etc/passwd (uid 1000 and up), for the look files.
pub fn homes_from_passwd(passwd: &str) -> std::collections::HashMap<String, std::path::PathBuf> {
    passwd
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            (f.len() >= 7 && f[2].parse::<u32>().is_ok_and(|u| u >= 1000)).then(|| (f[0].to_string(), std::path::PathBuf::from(f[5])))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::login::{GreeterUser, LoginState};
    use crate::ui::{GreeterUi, BODY_PX, HEADLINE_PX};
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;

    fn home(mode: Option<&str>) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        if let Some(m) = mode {
            std::fs::create_dir_all(d.path().join(".config/sankasi")).unwrap();
            std::fs::write(d.path().join(".config/sankasi/desktop.json"), format!("{{\"theme_mode\": \"{m}\"}}")).unwrap();
        }
        d
    }

    fn login(homes: &[(&str, &tempfile::TempDir)], selected: usize) -> LoginState {
        let users = homes.iter().enumerate().map(|(i, (n, _))| GreeterUser { name: n.to_string(), uid: 1000 + i as u32, avatar_path: None }).collect();
        LoginState { users, selected_user: selected, homes: homes.iter().map(|(n, d)| (n.to_string(), d.path().to_path_buf())).collect(), ..Default::default() }
    }

    fn is_dark(t: &Theme) -> bool {
        t.bg == Theme::dark().bg
    }

    #[test]
    fn each_tile_is_drawn_in_its_own_users_theme_and_a_new_user_gets_the_system_theme() {
        let (a, b, c) = (home(Some("dark")), home(Some("light")), home(None));
        let mut l = login(&[("alice", &a), ("bob", &b), ("carol", &c)], 0);
        let flags = Flags::default();
        assert!(is_dark(&resolve(&l, flags)), "A pre-selected: dark");
        l.selected_user = 1;
        assert!(!is_dark(&resolve(&l, flags)), "B: light");
        l.selected_user = 2;
        assert!(is_dark(&resolve(&l, flags)), "C has no override: the system theme");
        // a user with no home at all (nothing to read) is the system theme too
        let l2 = LoginState { users: vec![GreeterUser { name: "dave".into(), uid: 1003, avatar_path: None }], ..Default::default() };
        assert!(is_dark(&resolve(&l2, flags)));
    }

    #[test]
    fn the_system_flags_still_apply_and_a_users_accessibility_choices_are_not_read() {
        let a = home(None);
        std::fs::create_dir_all(a.path().join(".config/sankasi")).unwrap();
        std::fs::write(a.path().join(".config/sankasi/desktop.json"), r#"{"theme_mode": "light", "reduce_motion": true, "high_contrast": true}"#).unwrap();
        let l = login(&[("alice", &a)], 0);
        let t = resolve(&l, Flags { reduce_transparency: true, ..Default::default() });
        assert!(!is_dark(&t) && t.reduce_transparency, "light from her choice, transparency from the system file");
        assert!(!t.reduce_motion, "her own Reduce motion is not read before she signs in");
    }

    #[test]
    fn the_rendered_greeter_follows_the_chosen_tile_in_one_pass() {
        let (a, b) = (home(Some("dark")), home(Some("light")));
        let mut l = login(&[("alice", &a), ("bob", &b)], 0);
        let (w, h) = (1280, 720);
        let mut ui = GreeterUi::new(&l);
        ui.clock_text = "Monday 30 Nov 09:00".into();
        ui.status_text.clear();
        ui.layout(w, h, &l);
        let corner = |l: &LoginState| {
            let theme = resolve(l, Flags { reduce_transparency: true, ..Default::default() });
            ui.set_wallpaper(l.selected_username(), w, h, None);
            let mut r = Renderer::new_scaled(w, h, 1);
            ui.draw(&mut r, &theme, &mut FontCache::new(40.0), &mut FontCache::new(HEADLINE_PX), &mut FontCache::new(BODY_PX), &mut FontCache::new(12.0), l);
            (theme.bg, sankasi_toolkit::render::u32_to_rgb(r.pixels()[(h as usize - 2) * w as usize + 2]))
        };
        let (bg_a, px_a) = corner(&l);
        l.selected_user = 1;
        let (bg_b, px_b) = corner(&l);
        assert_ne!(bg_a, bg_b, "the two users' themes differ");
        // BL4367: the backdrop is the theme-independent matte gradient, so the corner pixel is
        // the same for both users; the chosen tile still changes the resolved theme in one pass.
        let mut grad = Renderer::new_scaled(w, h, 1);
        crate::ui::login_backdrop(&mut grad); sankasi_toolkit::login_mac::dim_argb(grad.pixels_mut());
        let grad_px = sankasi_toolkit::render::u32_to_rgb(grad.pixels()[(h as usize - 2) * w as usize + 2]);
        assert_eq!(px_a, grad_px, "alice's corner is the matte gradient");
        assert_eq!(px_b, grad_px, "bob's corner is the matte gradient");
        let lum = |c: [u8; 3]| c[0] as u32 + c[1] as u32 + c[2] as u32;
        assert!(lum(bg_b) > lum(bg_a), "bob's theme is the lighter one: {bg_a:?} then {bg_b:?}");
    }

    #[test]
    fn homes_come_from_passwd_for_ordinary_users_only() {
        let m = homes_from_passwd("root:x:0:0:root:/root:/bin/bash\nalice:x:1000:1000::/home/alice:/bin/bash\nbob:x:1001:1001::/home/bob:/bin/zsh\nbad\n");
        assert_eq!(m.len(), 2);
        assert_eq!(m["alice"], std::path::PathBuf::from("/home/alice"));
    }
}
