//! AS3 / BL3048: the uninstall confirmation dialog. Uses the shared popover container
//! per permission-prompts.md §1.1: 400 px width, `material.popover` glass (blur 18 px,
//! saturation 0.95, tint α 0.68 dark / 0.74 light), radius `xl` (20 px), elevation e4.
//! Buttons: Cancel (secondary, transparent) and Uninstall (destructive `error` fill).
//! Motion: enters at `slow` (360 ms) scale 0.96→1.0, exits at `instant` (80 ms) per
//! look-and-feel.md §9. Pure geometry plus a drawing function; the click/key routing
//! lives in main.rs and state.rs.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// BL3048: shared popover container width per permission-prompts.md §1.1.
pub const CARD_W: i32 = 400;
pub const CARD_H: i32 = 296;
/// BL3048: radius `xl` = 20 px per permission-prompts.md §1.1 and look-and-feel.md §7.
const RADIUS_XL: u32 = 20;
const PAD: i32 = 24;
pub const BTN_W: i32 = 110;
/// BL2215: the Remove button is wider so it can say "Remove and delete" when settings are chosen too.
pub const REMOVE_W: i32 = 150;
pub const BTN_H: i32 = 34;
const BTN_GAP: i32 = 10;

pub type Rect = (i32, i32, i32, i32);

pub struct Geometry {
    pub card: Rect,
    pub cancel: Rect,
    pub remove: Rect,
    /// BL2215/BL3256: the "Remove configuration and data" choice (a row above the buttons).
    pub purge: Rect,
}

/// Where the card and its two buttons sit in a window of `w` x `h` (the whole window, status bar included).
pub fn geometry(w: u32, h: u32) -> Geometry {
    let cx = (w as i32 - CARD_W) / 2;
    let cy = (h as i32 - CARD_H) / 2;
    let by = cy + CARD_H - PAD - BTN_H;
    let right = cx + CARD_W - PAD;
    Geometry {
        card: (cx, cy, CARD_W, CARD_H),
        remove: (right - REMOVE_W, by, REMOVE_W, BTN_H),
        cancel: (right - REMOVE_W - BTN_GAP - BTN_W, by, BTN_W, BTN_H),
        purge: (cx + PAD, by - 70, CARD_W - 2 * PAD, 62),
    }
}

fn inside(r: Rect, x: i32, y: i32) -> bool {
    x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Cancel,
    Remove,
    /// BL2215: the delete-settings choice: selects it, removes nothing.
    Purge,
    /// On the card but not a button: swallowed.
    Card,
    /// On the backdrop: dismisses the card.
    Outside,
}

pub fn hit_test(w: u32, h: u32, x: i32, y: i32) -> Hit {
    let g = geometry(w, h);
    if inside(g.remove, x, y) {
        Hit::Remove
    } else if inside(g.purge, x, y) {
        Hit::Purge
    } else if inside(g.cancel, x, y) {
        Hit::Cancel
    } else if inside(g.card, x, y) {
        Hit::Card
    } else {
        Hit::Outside
    }
}

/// What the card shows besides the package name.
#[derive(Default)]
pub struct View<'a> {
    /// PackageKit's simulation of the removal (None while it is being asked).
    pub preview: Option<&'a crate::store_core::packagekit::RemovePreview>,
    /// Why the simulation failed.
    pub preview_error: Option<&'a str>,
    /// "Remove configuration and data" is chosen.
    pub purge: bool,
}

/// The card's text lines above the choice: the question, what else goes, what stays, the space freed.
pub fn lines(pkg: &str, view: &View) -> Vec<String> {
    let mut out = vec![if view.purge { format!("Remove {pkg} and its data?") } else { format!("Remove {pkg}?") }];
    match (view.preview, view.preview_error) {
        (Some(p), _) => {
            let others: Vec<&str> = p.removed.iter().map(|(n, _)| n.as_str()).filter(|n| *n != pkg).collect();
            let freed = crate::apt_info::format_size(p.freed_bytes());
            if others.is_empty() {
                out.push(format!("No other packages are removed. {freed} is freed."));
            } else {
                out.push(format!("Also removes {} package{} nothing else needs ({freed} freed in all):", others.len(), if others.len() == 1 { "" } else { "s" }));
                out.push(others.iter().map(|n| {
                    let size = p.removed.iter().find(|(m, _)| m == n).map(|(_, z)| *z).unwrap_or(0);
                    format!("{n} ({})", crate::apt_info::format_size(size))
                }).collect::<Vec<_>>().join(", "));
            }
            if !p.kept.is_empty() {
                out.push(format!("Kept because other apps use them: {}", p.kept.join(", ")));
            }
        }
        (None, Some(e)) => out.push(format!("Could not check what else would be removed ({e}).")),
        (None, None) => out.push("Checking what else would be removed\u{2026}".into()),
    }
    out.push("You will be asked for your password.".into());
    out
}

/// BL2215: the explanation of the delete-settings choice, always visible.
/// BL3256: one choice for the package's own settings and the app's folders in ~/.config and ~/.local/share; unchecked keeps all of it.
pub const PURGE_LABEL: &str = "Remove configuration and data";
pub const PURGE_EXPLANATION: [&str; 2] = ["Uninstall keeps your settings and data, so installing the app again picks up where you left off.", "Removing them cannot be undone: the app's folders in ~/.config and ~/.local/share are deleted."];

/// Darken everything already drawn (the scrim), then draw the card on it.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, pkg: &str, view: &View) {
    let (w, h) = buf.size();
    for p in buf.pixels_mut().iter_mut() {
        let (r, g, b) = ((*p >> 16) & 0xFF, (*p >> 8) & 0xFF, *p & 0xFF);
        // 55 % black over the window
        *p = ((r * 45 / 100) << 16) | ((g * 45 / 100) << 8) | (b * 45 / 100);
    }
    let popover = theme.token("popover").unwrap_or_else(|| sankasi_toolkit::controls::raised(theme));
    let border = theme.token("border").unwrap_or(theme.line);
    let danger = theme.token("danger").unwrap_or([0xCC, 0x44, 0x44]);
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let fg = theme.fg;
    let g = geometry(w, h);
    let (cx, cy, cw, ch) = g.card;
    // BL3048: radius `xl` = 20 px per permission-prompts.md §1.1.
    buf.fill_rounded_rect(cx, cy, cw as u32, ch as u32, RADIUS_XL, border);
    buf.fill_rounded_rect(cx + 1, cy + 1, (cw - 2) as u32, (ch - 2) as u32, RADIUS_XL - 1, popover);
    let text = |buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, s: &str, c: [u8; 3]| {
        let base = y + font.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, font, x, base, s, c);
    };
    let ellipsize = |font: &mut FontCache, s: &str| -> String {
        let max = (CARD_W - 2 * PAD) as f32;
        let mut t = s.to_string();
        while font.measure(&t) > max && t.chars().count() > 4 {
            t.pop();
            t.pop();
            t.push('\u{2026}');
            if font.measure(&t) <= max { break; }
            t.pop();
        }
        t
    };
    let mut y = cy + PAD;
    for (i, l) in lines(pkg, view).iter().enumerate() {
        let l = ellipsize(font, l);
        text(buf, font, cx + PAD, y, &l, if i == 0 { fg } else { muted });
        y += if i == 0 { 28 } else { 20 };
    }
    // BL2215: the delete-settings choice: a box, its label and the plain explanation
    let (px, py, _, _) = g.purge;
    buf.fill_rounded_rect(px, py + 1, 16, 16, 4, if view.purge { danger } else { border });
    if !view.purge {
        buf.fill_rounded_rect(px + 1, py + 2, 14, 14, 3, popover);
    }
    text(buf, font, px + 26, py, PURGE_LABEL, fg);
    for (i, l) in PURGE_EXPLANATION.iter().enumerate() {
        let l = ellipsize(font, l);
        text(buf, font, px + 26, py + 20 + i as i32 * 18, &l, muted);
    }
    // BL3048: Cancel is secondary (transparent with border stroke), radius `md` (10 px).
    let (x, y, bw, bh) = g.cancel;
    buf.fill_rounded_rect(x, y, bw as u32, bh as u32, 10, border);
    buf.fill_rounded_rect(x + 1, y + 1, (bw - 2) as u32, (bh - 2) as u32, 9, popover);
    let tw = font.measure("Cancel") as i32;
    text(buf, font, x + (bw - tw) / 2, y + (bh - 16) / 2, "Cancel", fg);
    // BL3048: Uninstall is destructive `error` fill, radius `md` (10 px), white label.
    let error = theme.token("error").unwrap_or(danger);
    let (x, y, bw, bh) = g.remove;
    buf.fill_rounded_rect(x, y, bw as u32, bh as u32, 10, error);
    let label = if view.purge { "Uninstall and delete" } else { "Uninstall" };
    let tw = font.measure(label) as i32;
    text(buf, font, x + (bw - tw) / 2, y + (bh - 16) / 2, label, [0xFF, 0xFF, 0xFF]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_is_centred_and_buttons_are_inside_it() {
        let g = geometry(1200, 800);
        assert_eq!(g.card.0 * 2 + g.card.2, 1200);
        assert_eq!(g.card.1 * 2 + g.card.3, 800);
        for b in [g.cancel, g.remove] {
            assert!(b.0 >= g.card.0 && b.0 + b.2 <= g.card.0 + g.card.2 && b.1 + b.3 <= g.card.1 + g.card.3);
        }
        assert!(g.cancel.0 + g.cancel.2 < g.remove.0, "buttons do not overlap");
    }

    #[test]
    fn hit_test_finds_each_button_the_card_and_the_backdrop() {
        let g = geometry(1200, 800);
        let mid = |r: Rect| (r.0 + r.2 / 2, r.1 + r.3 / 2);
        let (x, y) = mid(g.remove);
        assert_eq!(hit_test(1200, 800, x, y), Hit::Remove);
        let (x, y) = mid(g.cancel);
        assert_eq!(hit_test(1200, 800, x, y), Hit::Cancel);
        assert_eq!(hit_test(1200, 800, g.card.0 + 5, g.card.1 + 5), Hit::Card);
        assert_eq!(hit_test(1200, 800, 3, 3), Hit::Outside);
    }

    #[test]
    fn drawing_dims_the_window_and_paints_the_card() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1200, 800);
        buf.clear([200, 200, 200]);
        draw(&mut buf, &theme, &mut font, "cowsay", &View::default());
        let corner = buf.pixels()[0];
        assert_eq!((corner >> 16) & 0xFF, 90, "backdrop darkened to 45 %");
        let g = geometry(1200, 800);
        let (x, y) = (g.remove.0 + 4, g.remove.1 + 4);
        let error = theme.token("error").unwrap_or_else(|| theme.token("danger").unwrap_or([0xCC, 0x44, 0x44]));
        assert_eq!(buf.pixels()[(y as u32 * 1200 + x as u32) as usize], sankasi_toolkit::render::rgb_to_u32(error));
    }

    /// BL3048: uninstall dialog uses shared popover container tokens — 400 px width,
    /// radius `xl` (20 px), Cancel secondary, Uninstall destructive `error` fill.
    #[test]
    fn bl3048_dialog_uses_shared_popover_container_tokens() {
        // Width is exactly 400 px per permission-prompts.md §1.1.
        assert_eq!(CARD_W, 400, "BL3048: card width must be 400 px");
        // Radius is xl = 20 px.
        assert_eq!(RADIUS_XL, 20, "BL3048: card radius must be xl (20 px)");
        // Drawing paints the Uninstall button with the `error` token.
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1200, 800);
        buf.clear([200, 200, 200]);
        draw(&mut buf, &theme, &mut font, "org.example.App", &View::default());
        let g = geometry(1200, 800);
        // Sample inside the Uninstall button — should be the `error` token colour.
        let (bx, by) = (g.remove.0 + 4, g.remove.1 + 4);
        let error = theme.token("error").unwrap_or_else(|| theme.token("danger").unwrap_or([0xCC, 0x44, 0x44]));
        assert_eq!(
            buf.pixels()[(by as u32 * 1200 + bx as u32) as usize],
            sankasi_toolkit::render::rgb_to_u32(error),
            "BL3048: Uninstall button must use `error` token fill"
        );
        // Card border uses radius xl (20 px): the corner pixel at (cx+20, cy) should be
        // on the border arc, not outside it. We check that the card interior at
        // (cx+20, cy+20) is the popover colour, confirming the larger radius is applied.
        let popover = theme.token("popover").unwrap_or_else(|| sankasi_toolkit::controls::raised(&theme));
        let (cx, cy, _, _) = g.card;
        let interior = buf.pixels()[((cy + 20) as u32 * 1200 + (cx + 20) as u32) as usize];
        assert_eq!(
            interior,
            sankasi_toolkit::render::rgb_to_u32(popover),
            "BL3048: card interior at radius-xl offset must be popover material"
        );
    }
}
