//! BL9774 (owner, 14 Dec 4:50 AM, "why icons are showing beyond top bar?"): on PC5 the app tiles filled the whole 28 px
//! bar and stood outside the island glass (a 30 px island 6 px down a 28 px bar), the running dot sat on the bar's bottom
//! edge, and a hovered icon was drawn at 1.6x the render scale, so 1.6x further right and down, over the windows. And the
//! clock kept the date with "Show date in top bar" off.
use super::*;
use crate::app_icons::IconCache;

const ACCENT: Rgb = [0x3A, 0x7B, 0xD5];
const WARN: Rgb = [0xE0, 0xA0, 0x20];
const BAR_H: f32 = crate::bar::BAR_HEIGHT as f32;

fn art() -> String {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let p = std::env::temp_dir().join(format!("bl9774-{}-{n}.svg", std::process::id()));
    std::fs::write(&p, r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64"><rect x="0" y="0" width="64" height="64" rx="10" fill="#c62828"/></svg>"##).unwrap();
    p.to_str().unwrap().to_string()
}

/// The lowest and highest device rows with any ink, painting one slot (40 px wide, the bar's height) at `slot_x` into a
/// canvas twice the bar's height and wide enough that nothing is clipped.
fn ink_rows(icon_logical: f32, scale: f32, active: bool, running: bool, attention: bool) -> (u32, u32, u32, u32) {
    let mut icons = IconCache::default();
    let mut text = crate::text::TextRenderer::new(13.0);
    let (cw, ch) = ((200.0 * scale).ceil() as u32, (2.0 * BAR_H * scale).ceil() as u32);
    let mut pm = Pixmap::new(cw, ch).unwrap();
    paint_app_icon_sized(&mut icons, &mut text, ACCENT, WARN, &mut pm, 40.0, 0.0, 40.0, BAR_H, "bl9774-app", "", &art(), active, running, attention, scale, icon_logical);
    let (mut top, mut bottom, mut left, mut right) = (u32::MAX, 0, u32::MAX, 0);
    for y in 0..ch {
        for x in 0..cw {
            if pm.pixels()[(y * cw + x) as usize].alpha() > 0 {
                top = top.min(y);
                bottom = bottom.max(y);
                left = left.min(x);
                right = right.max(x);
            }
        }
    }
    (top, bottom, left, right)
}

#[test]
fn bl9774_the_islands_sit_inside_the_bar() {
    let h = island_height(BAR_H);
    assert!(ISLAND_INSET_Y >= 0.0 && ISLAND_INSET_Y + h <= BAR_H, "island {ISLAND_INSET_Y}+{h} inside the {BAR_H} px bar");
    assert_eq!(app_tile_rect(0.0, BAR_H, BAR_APP_ICON_LOGICAL), (APP_TILE_INSET_Y, BAR_H - 2.0 * APP_TILE_INSET_Y), "4 px inset");
    assert!(BAR_APP_ICON_LOGICAL <= BAR_H - 8.0, "icon <= bar height - 8 px");
}

/// At rest and hovered, running, focused or asking for attention, no pixel of an app icon leaves the island: nothing above
/// its top edge, nothing below its bottom edge, nothing outside the icon's own slot.
#[test]
fn bl9774_no_icon_pixel_leaves_the_island_at_rest_or_hovered() {
    for scale in [1.0f32, 1.5, 2.0] {
        let island_top = (ISLAND_INSET_Y * scale).floor() as u32;
        let island_bottom = ((ISLAND_INSET_Y + island_height(BAR_H)) * scale).ceil() as u32;
        let (slot_l, slot_r) = ((40.0 * scale).floor() as u32, (80.0 * scale).ceil() as u32);
        for hover in [1.0f32, DOCK_HOVER_MAGNIFICATION] {
            let icon = magnified_icon_logical(BAR_APP_ICON_LOGICAL, hover, BAR_H);
            for (active, running, attention) in [(false, false, false), (false, true, false), (true, true, false), (false, true, true)] {
                let (top, bottom, left, right) = ink_rows(icon, scale, active, running, attention);
                let what = format!("@{scale}x hover {hover} active {active} running {running} attention {attention}");
                assert!(top >= island_top, "{what}: ink at row {top} above the island top {island_top}");
                assert!(bottom < island_bottom, "{what}: ink at row {bottom} below the island bottom {island_bottom}");
                assert!(left >= slot_l && right < slot_r, "{what}: ink at columns {left}..{right} outside the slot {slot_l}..{slot_r}");
            }
        }
    }
    // the hover still magnifies: the hovered icon is bigger than at rest, within the island
    let rest = magnified_icon_logical(BAR_APP_ICON_LOGICAL, 1.0, BAR_H);
    let hovered = magnified_icon_logical(BAR_APP_ICON_LOGICAL, DOCK_HOVER_MAGNIFICATION, BAR_H);
    assert_eq!(rest, BAR_APP_ICON_LOGICAL);
    assert!(hovered > rest && hovered <= island_height(BAR_H) - 2.0, "{hovered}");
}

/// The running dot is under the tile and inside the island.
#[test]
fn bl9774_the_running_dot_is_inside_the_island_under_the_icon() {
    let scale = 2.0;
    let (_, with_dot, ..) = ink_rows(BAR_APP_ICON_LOGICAL, scale, true, true, false);
    let (_, without, ..) = ink_rows(BAR_APP_ICON_LOGICAL, scale, false, false, false);
    assert!(with_dot > without, "the dot is drawn below the tile ({with_dot} vs {without})");
    assert!((with_dot as f32) < (ISLAND_INSET_Y + island_height(BAR_H)) * scale, "and above the island's bottom edge");
}

/// The owner's desktop.json (show_date_in_bar false) gives time only, the toggle adds the date, and the bar re-reads the
/// file when it changes (the poll cycle calls reload_clock_mode_if_changed): BL9772's default with BL9774's live reload.
#[test]
fn bl9774_show_date_in_bar_is_followed_and_the_owner_clock_is_time_only() {
    use crate::bar::TopBarClockMode as M;
    use crate::state::clock_mode_from_desktop_json as mode;
    assert_eq!(mode(r#"{ "show_date_in_bar": false }"#), M::TimeOnly, "the owner's PC5 desktop.json");
    assert_eq!(mode(r#"{ "show_date_in_bar": true }"#), M::TimeAndDate);
    assert_eq!(mode(r#"{ "top_bar_clock_mode": "time_date", "show_date_in_bar": false }"#), M::TimeAndDate, "an explicit mode survives (BL9772)");
    assert_eq!(mode(r#"{ "top_bar_clock_mode": "icon", "show_date_in_bar": true }"#), M::IconOnly);
    assert_eq!(mode("{}"), M::TimeOnly);
}
