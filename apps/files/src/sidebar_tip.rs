//! BL1816: names for the icon-only (collapsed) sidebar. A place icon shows its name in a tooltip after the pointer rests
//! on it for 600 ms and whenever it holds keyboard focus; a storage row (the thin capacity bar) names used and free
//! bytes. The tooltip look is design-pending: it reuses the popover and line tokens.

use super::Sidebar;
use crate::controls::Act;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::cell::RefCell;
use std::path::{Path, PathBuf};

/// How long the pointer rests on an icon before its name shows.
pub const DELAY_MS: u128 = 600;

#[derive(Clone, Debug, PartialEq)]
pub struct Tip {
    pub text: String,
    pub rect: sankasi_toolkit::Rect,
}

thread_local! {
    static TIP: RefCell<Option<Tip>> = const { RefCell::new(None) };
}

/// The tooltip currently shown (for tests and the painter).
pub fn current() -> Option<Tip> {
    TIP.with(|t| t.borrow().clone())
}

impl Sidebar {
    /// The tooltip text of a sidebar control: the place name, or for a storage row its used and free bytes.
    pub fn tip_text(&self, act: &Act) -> Option<String> {
        let Act::Place(path, label) = act else { return None };
        if path.starts_with("sankasi://") {
            return Some(label.clone());
        }
        let p = PathBuf::from(path);
        if let Some(q) = crate::cloud::quota_text(&p) {
            return Some(format!("{label}: {q}"));
        }
        let (total, free) = if p == Path::new("/") {
            self.system_space
        } else if let Some(d) = self.drives.iter().find(|d| d.mount_point == p) {
            (d.total_bytes, d.free_bytes)
        } else {
            return Some(label.clone());
        };
        if total == 0 {
            return Some(label.clone());
        }
        let h = crate::drives::format_human_bytes;
        Some(format!("{label}: {} used, {} free of {}", h(total.saturating_sub(free)), h(free), h(total)))
    }
}

/// Recompute the tooltip after a frame (`ffocus` already synced to it). Keyboard focus wins; otherwise the pointer must
/// have rested `hovered_ms` on an icon. Only the collapsed strip has one. Returns true when the tooltip changed.
pub fn update(sidebar: &Sidebar, ffocus: &crate::focusnav::FilesFocus, pointer: (i32, i32), hovered_ms: u128) -> bool {
    let next = if !crate::layout::collapsed() {
        None
    } else if let Some((act, rect)) = ffocus.focused_visible_act().filter(|(a, r)| matches!(a, Act::Place(..)) && (r.x as i32) < crate::layout::sidebar_w() as i32) {
        sidebar.tip_text(&act).map(|text| Tip { text, rect })
    } else if hovered_ms >= DELAY_MS && pointer.0 >= 0 && pointer.0 < crate::layout::sidebar_w() as i32 {
        crate::controls::all().into_iter().rev()
            .find(|h| matches!(h.act, Act::Place(..)) && h.visual.x <= pointer.0 as f32 && (pointer.0 as f32) < h.visual.x + h.visual.w
                && h.visual.y <= pointer.1 as f32 && (pointer.1 as f32) < h.visual.y + h.visual.h)
            .and_then(|h| sidebar.tip_text(&h.act).map(|text| Tip { text, rect: h.visual }))
    } else {
        None
    };
    TIP.with(|t| {
        let changed = *t.borrow() != next;
        *t.borrow_mut() = next;
        changed
    })
}

/// Paint the current tooltip beside its icon, over everything else.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
    let Some(tip) = current() else { return };
    let (bw, bh) = buf.size();
    let tw = font.measure(&tip.text).ceil() as i32;
    let (w, h) = (tw + 20, 28);
    let x = ((tip.rect.x + tip.rect.w) as i32 + 6).min(bw as i32 - w - 4).max(0);
    let y = ((tip.rect.y + tip.rect.h / 2.0) as i32 - h / 2).clamp(0, bh as i32 - h);
    let bg = theme.token("popover").or_else(|| theme.token("surface")).unwrap_or(theme.panel);
    let edge = theme.token("line_strong").unwrap_or(theme.line);
    buf.fill_rounded_rect(x, y, w as u32, h as u32, 8, edge);
    buf.fill_rounded_rect(x + 1, y + 1, (w - 2) as u32, (h - 2) as u32, 7, bg);
    let base = sankasi_toolkit::text::baseline_for_row(font, y, h as u32);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + 10, base, &tip.text, theme.fg);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::focusnav::{FilesFocus, Outcome};
    use sankasi_toolkit::focus::KEY_TAB;

    fn frame(sb: &Sidebar, ff: &mut FilesFocus, theme: &Theme) -> Renderer {
        frame_w(sb, ff, theme, 700)
    }

    fn frame_w(sb: &Sidebar, ff: &mut FilesFocus, theme: &Theme, w: u32) -> Renderer {
        let mut buf = Renderer::new(w, 900);
        let mut font = FontCache::new(13.0);
        crate::draw_frame(&mut buf, theme, &mut font, &mut sankasi_toolkit::icons::IconCache::new(), &crate::model::FileModel::new(), sb, &crate::toolbar::Toolbar::new(), &crate::view::ContentView::new());
        ff.sync();
        buf
    }

    fn fixture() -> Sidebar {
        let mut sb = Sidebar::new();
        sb.system_space = (500_000_000_000, 200_000_000_000);
        sb.drives = vec![crate::drives::Drive {
            label: "Backup".into(),
            mount_point: "/mnt/backup".into(),
            total_bytes: 1_000_000_000,
            free_bytes: 250_000_000,
            is_removable: true,
            object_path: "/o/backup".into(),
            is_mounted: true,
            device_path: "/dev/sdz1".into(),
        }];
        sb
    }

    #[test]
    fn bl1816_collapsed_icons_name_themselves_on_keyboard_focus_and_storage_names_used_and_free() {
        crate::layout::set_window_w(700);
        assert!(crate::layout::collapsed(), "a 700 px tiled window collapses the sidebar");
        let theme = Theme::dark();
        let sb = fixture();
        let mut ff = FilesFocus::new();
        let _ = frame(&sb, &mut ff, &theme);
        let mods = sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false };
        let h = crate::drives::format_human_bytes;
        let (mut places, mut system, mut backup) = (0, false, false);
        for _ in 0..120 {
            assert!(matches!(ff.key(KEY_TAB, &mods), Outcome::Redraw));
            let Some((act, rect)) = ff.focused_visible_act() else { break };
            if rect.x as u32 >= crate::layout::sidebar_w() { continue; }
            let Act::Place(_, label) = &act else { continue };
            assert!(update(&sb, &ff, (-1, -1), 0), "focus shows a tip with no pointer wait");
            let tip = current().expect("a tooltip for the focused icon");
            assert!(tip.text.contains(label.as_str()), "{} names {label}", tip.text);
            // it is painted: pixels differ from a frame without it
            let mut with = frame(&sb, &mut ff, &theme);
            draw(&mut with, &theme, &mut FontCache::new(13.0));
            assert!(tip.rect.x + tip.rect.w <= crate::layout::sidebar_w() as f32 + 1.0);
            let probe = (tip.rect.x as u32 + tip.rect.w as u32 + 12, (tip.rect.y + tip.rect.h / 2.0) as u32);
            assert_ne!(with.pixels()[(probe.1 * 700 + probe.0) as usize], theme.token("window").map(sankasi_toolkit::render::rgb_to_u32).unwrap_or(0), "the tip is drawn beside the icon");
            places += 1;
            if label == "System" { system = true; assert!(tip.text.contains(&format!("{} used", h(300_000_000_000))) && tip.text.contains(&format!("{} free", h(200_000_000_000))), "{}", tip.text); }
            if label == "Backup" { backup = true; assert!(tip.text.contains(&format!("{} used", h(750_000_000))) && tip.text.contains(&format!("{} free", h(250_000_000))), "{}", tip.text); }
        }
        assert!(places >= 5, "every icon was reached by keyboard: {places}");
        assert!(system && backup, "both storage rows were reached: system {system} backup {backup}");
    }

    #[test]
    fn bl1816_pointer_tip_waits_600_ms_and_only_the_collapsed_strip_has_one() {
        crate::layout::set_window_w(700);
        let theme = Theme::dark();
        let sb = fixture();
        let mut ff = FilesFocus::new();
        let _ = frame(&sb, &mut ff, &theme);
        let hit = crate::controls::all().into_iter().find(|h| matches!(&h.act, Act::Place(_, l) if l == "Backup")).expect("storage icon");
        let at = ((hit.visual.x + hit.visual.w / 2.0) as i32, (hit.visual.y + hit.visual.h / 2.0) as i32);
        update(&sb, &ff, at, 599);
        assert!(current().is_none(), "no tip before 600 ms");
        update(&sb, &ff, at, 600);
        assert!(current().unwrap().text.contains("used") && current().unwrap().text.contains("free"));
        update(&sb, &ff, (400, at.1), 900);
        assert!(current().is_none(), "no tip off the strip");
        let _ = frame_w(&sb, &mut ff, &theme, 1200);
        update(&sb, &ff, at, 900);
        assert!(current().is_none(), "the full sidebar shows its labels instead");
        crate::layout::set_window_w(0);
    }
}
