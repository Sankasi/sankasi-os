//! AS3 / BL3048 / BL10070: the uninstall confirmation, now the removal impact sheet: 520 px wide and solid (#F5F5F7 light,
//! #28282A dark; no glass), 20 px padding, the app and every package removed with it in 28 px rows, radius `xl` (20 px).
//! Buttons: Cancel (secondary, transparent) and Uninstall (destructive `error` fill).
//! Motion: enters at `slow` (360 ms) scale 0.96→1.0, exits at `instant` (80 ms) per
//! look-and-feel.md §9. Pure geometry plus a drawing function; the click/key routing
//! lives in main.rs and state.rs.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// BL3048: shared popover container width per permission-prompts.md §1.1.
/// BL10070: the removal impact sheet is 520 px wide and solid, with 20 px padding and the packages in 28 px rows (up to ROWS, then
/// "and N more"); its height is fixed so the hit test needs no preview.
pub const CARD_W: i32 = 520;
pub const ROWS: usize = 6;
pub const ROW_H: i32 = 28;
/// The tallest sheet (ROWS rows and "and N more"); a sheet is as tall as the rows it shows (`card_h`).
pub const CARD_H: i32 = PAD + 24 + 22 + (ROWS as i32 + 1) * ROW_H + 22 + 26 + 12 + 62 + 12 + BTN_H + PAD;

thread_local! {
    /// BL10070: the rows the sheet showed last (the app alone until a preview arrives), for its height and the hit test.
    static SHOWN: std::cell::Cell<usize> = const { std::cell::Cell::new(1) };
}

/// BL10070: the sheet's height for `rows` package rows (beyond ROWS, the "and N more" line takes one more).
pub fn card_h(rows: usize) -> i32 {
    let lines = if rows > ROWS { ROWS + 1 } else { rows.max(1) };
    PAD + 24 + 22 + lines as i32 * ROW_H + 22 + 26 + 12 + 62 + 12 + BTN_H + PAD
}
/// BL3048: radius `xl` = 20 px per permission-prompts.md §1.1 and look-and-feel.md §7.
const RADIUS_XL: u32 = 20;
const PAD: i32 = 20;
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
    let ch = card_h(SHOWN.with(|s| s.get()));
    let cx = (w as i32 - CARD_W) / 2;
    let cy = (h as i32 - ch) / 2;
    let by = cy + ch - PAD - BTN_H;
    let right = cx + CARD_W - PAD;
    Geometry {
        card: (cx, cy, CARD_W, ch),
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
pub const PURGE_EXPLANATION: [&str; 2] = ["Uninstall keeps your settings and data for when you install it again.", "Deleting them cannot be undone: ~/.config and ~/.local/share folders go."];

/// Darken everything already drawn (the scrim), then draw the card on it.
/// BL10070: OS components a removal from the Store never takes (the Sankasi system packages, the kernel and what the system cannot
/// start or update without).
pub fn protected(pkg: &str) -> bool {
    const CORE: [&str; 28] = [
        "libc6", "libc-bin", "dpkg", "apt", "base-files", "base-passwd", "bash", "coreutils", "util-linux", "mount", "login", "passwd",
        "sudo", "systemd", "systemd-sysv", "init", "dbus", "dbus-daemon", "libpam0g", "libpam-modules", "polkitd", "network-manager",
        "greetd", "packagekit", "flatpak", "grub-pc", "grub-efi-amd64", "shim-signed",
    ];
    pkg.starts_with("sankasi-") || pkg.starts_with("linux-image-") || CORE.contains(&pkg)
}

/// BL10070: what a row of the sheet is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    /// the app the person chose
    App,
    /// a dependency nothing else needs, removed with it
    Dependency,
    /// an OS component: the removal is blocked
    Protected,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub bytes: u64,
    pub why: &'static str,
    pub kind: RowKind,
}

/// BL10070: the packages the removal takes, in the preview's order (the app first): each with why it goes. Without a preview, the app alone.
pub fn rows(pkg: &str, view: &View) -> Vec<Row> {
    let removed: Vec<(String, u64)> = match view.preview {
        Some(p) if !p.removed.is_empty() => p.removed.clone(),
        _ => vec![(pkg.to_string(), 0)],
    };
    removed
        .into_iter()
        .map(|(name, bytes)| {
            let kind = if protected(&name) { RowKind::Protected } else if name == pkg { RowKind::App } else { RowKind::Dependency };
            let why = match kind {
                RowKind::Protected => "Part of the system: protected",
                RowKind::App => "The app you chose",
                RowKind::Dependency => "Nothing else uses it",
            };
            Row { name, bytes, why, kind }
        })
        .collect()
}

/// BL10070: why Uninstall is off (a protected OS component would go), or None.
pub fn blocked(pkg: &str, view: &View) -> Option<String> {
    let names: Vec<String> = rows(pkg, view).into_iter().filter(|r| r.kind == RowKind::Protected).map(|r| r.name).collect();
    (!names.is_empty()).then(|| format!("Not removed: {} {} part of the system.", names.join(", "), if names.len() == 1 { "is" } else { "are" }))
}

/// BL10070: the sheet's status line under the rows: what stays because other apps use it, or what the preview could not tell.
fn status_line(view: &View) -> Option<String> {
    match (view.preview, view.preview_error) {
        (Some(p), _) if !p.kept.is_empty() => Some(format!("Kept because other apps use them: {}", p.kept.join(", "))),
        (Some(p), _) => Some(format!("{} freed in all.", crate::apt_info::format_size(p.freed_bytes()))),
        (None, Some(e)) => Some(format!("Could not check what else would be removed ({e}).")),
        (None, None) => Some("Checking what else would be removed\u{2026}".into()),
    }
}

/// BL10070: the removal impact sheet: the app and every package that goes with it in 28 px rows (13 px names, 11 px reasons, the size at
/// the right), what stays, whether the person's own files and settings stay, and Cancel / Uninstall (off when an OS component would go).
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, pkg: &str, view: &View) {
    let (w, h) = buf.size();
    for p in buf.pixels_mut().iter_mut() {
        let (r, g, b) = ((*p >> 16) & 0xFF, (*p >> 8) & 0xFF, *p & 0xFF);
        *p = ((r * 45 / 100) << 16) | ((g * 45 / 100) << 8) | (b * 45 / 100);
    }
    let sheet = if theme.dark { [0x28, 0x28, 0x2A] } else { [0xF5, 0xF5, 0xF7] };
    let border = theme.token("border").unwrap_or(theme.line);
    let danger = theme.token("danger").unwrap_or([0xCC, 0x44, 0x44]);
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let success = if theme.dark { [0x30, 0xD1, 0x58] } else { [0x24, 0x8A, 0x3D] };
    let fg = theme.fg;
    let rows = rows(pkg, view);
    SHOWN.with(|s| s.set(rows.len()));
    let g = geometry(w, h);
    let (cx, cy, cw, ch) = g.card;
    buf.fill_rounded_rect(cx, cy, cw as u32, ch as u32, RADIUS_XL, border);
    buf.fill_rounded_rect(cx + 1, cy + 1, (cw - 2) as u32, (ch - 2) as u32, RADIUS_XL - 1, sheet);
    let mut small = FontCache::new(11.0 * font.role_scale());
    let text = |buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, s: &str, c: [u8; 3]| {
        let base = y + font.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, font, x, base, s, c);
    };
    let fit = |font: &mut FontCache, s: &str, max: i32| -> String {
        if font.measure(s) as i32 <= max {
            return s.to_string();
        }
        let mut t: String = s.to_string();
        while !t.is_empty() && font.measure(&format!("{t}\u{2026}")) as i32 > max {
            t.pop();
        }
        format!("{t}\u{2026}")
    };
    let inner = CARD_W - 2 * PAD;
    let mut y = cy + PAD;
    let title = if view.purge { format!("Remove {pkg} and its data?") } else { format!("Remove {pkg}?") };
    let t = fit(font, &title, inner);
    text(buf, font, cx + PAD, y, &t, fg);
    y += 24;
    let lead = if rows.len() == 1 { "Only this package is removed.".to_string() } else { format!("These {} packages are removed together:", rows.len()) };
    text(buf, &mut small, cx + PAD, y, &lead, muted);
    y += 22;
    let name_w = inner * 45 / 100;
    for r in rows.iter().take(ROWS) {
        let protected = r.kind == RowKind::Protected;
        if protected {
            buf.fill_rounded_rect(cx + PAD - 6, y + 1, (inner + 12) as u32, (ROW_H - 2) as u32, 6, sankasi_toolkit::anim::mix(sheet, danger, 0.14));
        }
        let lh = font.line_height().ceil() as i32;
        let n = fit(font, &r.name, name_w - 8);
        text(buf, font, cx + PAD, y + (ROW_H - lh) / 2, &n, if protected { danger } else { fg });
        let slh = small.line_height().ceil() as i32;
        text(buf, &mut small, cx + PAD + name_w, y + (ROW_H - slh) / 2 + 1, r.why, if protected { danger } else { muted });
        if r.bytes > 0 {
            let sz = crate::apt_info::format_size(r.bytes);
            let sw = small.measure(&sz) as i32;
            text(buf, &mut small, cx + CARD_W - PAD - sw, y + (ROW_H - slh) / 2 + 1, &sz, muted);
        }
        buf.fill_rect(cx + PAD, y + ROW_H - 1, inner as u32, 1, sankasi_toolkit::anim::mix(sheet, border, 0.6));
        y += ROW_H;
    }
    if rows.len() > ROWS {
        text(buf, &mut small, cx + PAD, y + 6, &format!("and {} more", rows.len() - ROWS), muted);
        y += ROW_H;
    }
    // why Uninstall is off, else what stays or what the preview could not tell
    let why_not = blocked(pkg, view);
    if let Some(l) = why_not.clone().or_else(|| status_line(view)) {
        let l = fit(&mut small, &l, inner);
        text(buf, &mut small, cx + PAD, y + 4, &l, if why_not.is_some() { danger } else { muted });
    }
    y += 22;
    // the person's own files: kept unless they chose to delete them
    let (mark, data, ink) = if view.purge {
        ("\u{2715}", "Your settings and data for this app are deleted", danger)
    } else {
        ("\u{2713}", "Your documents, settings and app data are kept", success)
    };
    text(buf, font, cx + PAD, y + 4, mark, ink);
    text(buf, &mut small, cx + PAD + 20, y + 6, data, if view.purge { danger } else { fg });
    let (px, py, _, _) = g.purge;
    buf.fill_rounded_rect(px, py + 1, 16, 16, 4, if view.purge { danger } else { border });
    if !view.purge {
        buf.fill_rounded_rect(px + 1, py + 2, 14, 14, 3, sheet);
    }
    text(buf, font, px + 26, py, PURGE_LABEL, fg);
    for (i, l) in PURGE_EXPLANATION.iter().enumerate() {
        let l = fit(&mut small, l, inner - 26);
        text(buf, &mut small, px + 26, py + 20 + i as i32 * 16, &l, muted);
    }
    let (x, by, bw, bh) = g.cancel;
    buf.fill_rounded_rect(x, by, bw as u32, bh as u32, 10, border);
    buf.fill_rounded_rect(x + 1, by + 1, (bw - 2) as u32, (bh - 2) as u32, 9, sheet);
    let tw = font.measure("Cancel") as i32;
    text(buf, font, x + (bw - tw) / 2, by + (bh - 16) / 2, "Cancel", fg);
    let error = theme.token("error").unwrap_or(danger);
    let (x, by, bw, bh) = g.remove;
    let fill = if why_not.is_some() { sankasi_toolkit::anim::mix(sheet, error, 0.35) } else { error };
    buf.fill_rounded_rect(x, by, bw as u32, bh as u32, 10, fill);
    let label = if view.purge { "Uninstall and delete" } else { "Uninstall" };
    let tw = font.measure(label) as i32;
    text(buf, font, x + (bw - tw) / 2, by + (bh - 16) / 2, label, [0xFF, 0xFF, 0xFF]);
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
        // BL10070: the removal impact sheet is 520 px (it was BL3048's 400 px popover).
        assert_eq!(CARD_W, 520, "BL10070: sheet width must be 520 px");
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
        // BL10070: the interior is the solid sheet colour (no popover glass); sampled inside the 20 px left padding, past the corner arc
        let sheet = [0x28, 0x28, 0x2A];
        let (cx, cy, _, _) = g.card;
        let interior = buf.pixels()[((cy + 40) as u32 * 1200 + (cx + 10) as u32) as usize];
        assert_eq!(
            interior,
            sankasi_toolkit::render::rgb_to_u32(sheet),
            "BL10070: the sheet interior is solid"
        );
    }
}
