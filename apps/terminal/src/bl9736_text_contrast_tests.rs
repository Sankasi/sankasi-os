//! BL9736 (pc5audit/terminal-text-contrast, P1): terminal.png showed a tiny low-contrast prompt on a
//! wallpaper-tinted body. The shipped default monospace size is raised and the default foreground is
//! chosen by contrast against the frosted canvas wash (Term::readable_default_fg, used by draw_at).
//! These tests render normal text, ANSI colours and a long command through the shipped Term::draw_at
//! and assert the default text keeps >=4.5:1 on the body, ANSI colours stay present/distinct, and a
//! long command renders readable ink across the window width.

#[cfg(test)]
mod tests {
    use crate::config::TermConfig;
    use crate::term::TerminalState as Term;
    use sankasi_toolkit::render::{u32_to_rgb, Renderer};
    use sankasi_ui::theme::Theme;

    fn wash(theme: &Theme) -> [u8; 3] {
        sankasi_toolkit::window_focus::glass_tint(theme, crate::BACKING_TERMINAL_CANVAS)
            .unwrap_or_else(|| theme.token("bg").unwrap_or(theme.bg))
    }

    #[test]
    fn bl9736_default_monospace_size_raised_and_foreground_readable_on_the_body() {
        assert!(TermConfig::default().font_size >= 16.0, "default monospace size raised for readability");
        for dark in [true, false] {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let fg = Term::readable_default_fg(&theme);
            let k = sankasi_ui::theme::contrast(fg, wash(&theme));
            assert!(k >= 4.5, "default foreground contrast {k} < 4.5 on the frosted body (dark={dark})");
        }
    }

    #[test]
    fn bl9736_normal_text_ansi_colours_and_long_command_remain_readable() {
        let theme = Theme::dark();
        let body = wash(&theme);
        let mut t = Term::new(80, 24, 1000);
        t.feed_line("user@host:~$ ls -la");
        t.feed_bytes(b"\x1b[31mred-error\x1b[0m \x1b[32mgreen-ok\x1b[0m normal\n");
        let long = format!("user@host:~$ {}", "echo averylongcommandargument ".repeat(4));
        t.feed_line(&long);
        let (w, h) = (t.cell_w as usize * 80, t.cell_h as usize * 24);
        let mut buf = Renderer::new(w as u32, h as u32);
        buf.clear(body);
        let mut font = crate::FontCache::new(16.0);
        t.draw_at(&mut buf, &theme, &mut font, 0, 0);
        let (pw, _) = buf.size_px();
        let pw = pw as usize;
        let at = |x: usize, y: usize| u32_to_rgb(buf.pixels()[y * pw + x]);
        let fg = Term::readable_default_fg(&theme);
        let near = |c: [u8; 3], t: [u8; 3]| (0..3).all(|k| (c[k] as i32 - t[k] as i32).abs() <= 24);

        // normal text (row 0) carries the readable default foreground
        let mut normal_px = 0;
        for y in 0..t.cell_h as usize {
            for x in 0..pw {
                if near(at(x, y), fg) {
                    normal_px += 1;
                }
            }
        }
        assert!(normal_px > 20, "normal text must render in the readable default foreground");

        // ANSI red and green both present and distinct on row 1
        let (mut red, mut green) = (0, 0);
        for y in t.cell_h as usize..(t.cell_h as usize * 2) {
            for x in 0..pw {
                let c = at(x, y);
                if c[0] as i32 > c[1] as i32 + 12 && c[0] as i32 > c[2] as i32 + 12 {
                    red += 1;
                }
                if c[1] as i32 > c[0] as i32 + 12 && c[1] as i32 > c[2] as i32 + 12 {
                    green += 1;
                }
            }
        }
        assert!(red > 0, "ANSI red must remain visible");
        assert!(green > 0, "ANSI green must remain visible");

        // the long command (row 2) renders ink across most of the window width
        let mut ink_cols = 0;
        for cx in 0..80 {
            let x0 = cx * t.cell_w as usize;
            let mut ink = false;
            for y in (t.cell_h as usize * 2)..(t.cell_h as usize * 3) {
                for x in x0..(x0 + t.cell_w as usize).min(pw) {
                    if at(x, y) != body {
                        ink = true;
                        break;
                    }
                }
                if ink {
                    break;
                }
            }
            if ink {
                ink_cols += 1;
            }
        }
        assert!(ink_cols >= 48, "a long command must render readable ink across the window, got {ink_cols}/80 columns");
    }
}
