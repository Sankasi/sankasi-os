//! Offline equirectangular city picker. Coastlines: Natural Earth; city positions: IANA tzdata.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::{
    interact::{self, Hit},
    look,
    state::{InstallerState, TimezoneEntry},
};
use sankasi_toolkit::{
    render::Renderer,
    text::{draw_text_baseline, FontCache},
};
use sankasi_ui::theme::Theme;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug)]
pub struct MapRect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}
impl MapRect {
    pub fn project(self, lat: f32, lon: f32) -> (i32, i32) {
        (
            self.x + ((lon + 180.) / 360. * self.w as f32).round() as i32,
            self.y + ((90. - lat) / 180. * self.h as f32).round() as i32,
        )
    }
}

pub fn city_position(id: &str) -> Option<(f32, f32)> {
    include_str!("../assets/timezone-cities.tsv")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .find_map(|l| {
            let mut f = l.split('\t');
            if f.next()? != id {
                return None;
            }
            Some((f.next()?.parse().ok()?, f.next()?.parse().ok()?))
        })
}

/// Nearest *painted city* in screen space, including across the date line.
/// This selects an IANA city, rather than inventing timezone boundaries from longitude.
pub fn nearest_city(rect: MapRect, x: i32, y: i32) -> Option<String> {
    TimezoneEntry::all()
        .into_iter()
        .filter_map(|z| {
            let (lat, lon) = city_position(&z.id)?;
            let (px, py) = rect.project(lat, lon);
            let dx = (x - px).abs().min((rect.w as i32 - (x - px).abs()).abs()) as i64;
            let dy = (y - py) as i64;
            Some((dx * dx + dy * dy, z.id))
        })
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, id)| id)
}

pub fn matches_city(zone: &TimezoneEntry, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    q.is_empty()
        || zone.id.to_lowercase().contains(&q)
        || zone.label.to_lowercase().contains(&q)
        || (zone.id == "Asia/Kolkata" && "mumbai".contains(&q))
}

fn label(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    text: &str,
    muted: bool,
) {
    interact::record_label(text);
    draw_text_baseline(
        buf,
        font,
        x,
        y + font.ascent().round() as i32,
        text,
        if muted { theme.mut_ } else { theme.fg },
    );
}

/// Scan-convert the actual coastline vectors at physical pixel resolution.
fn draw_land(buf: &mut Renderer, rect: MapRect, color: [u8; 3]) {
    static LAND: OnceLock<Vec<Vec<[f32; 2]>>> = OnceLock::new();
    let rings = LAND.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/world-land.json"))
            .expect("bundled coastline vectors")
    });
    let (x, y, w, h) = (
        buf.px(rect.x),
        buf.px(rect.y),
        buf.px(rect.w as i32),
        buf.px(rect.h as i32),
    );
    for row in 0..h {
        let lat = 90. - (row as f32 + 0.5) / h as f32 * 180.;
        let mut intersections = Vec::new();
        for ring in rings {
            for edge in ring.windows(2) {
                let ([lon1, lat1], [lon2, lat2]) = (edge[0], edge[1]);
                if (lat1 > lat) != (lat2 > lat) {
                    intersections.push(lon1 + (lat - lat1) * (lon2 - lon1) / (lat2 - lat1));
                }
            }
        }
        intersections.sort_by(f32::total_cmp);
        for pair in intersections.chunks_exact(2) {
            let left = (((pair[0] + 180.) / 360. * w as f32 - 0.5).ceil() as i32).clamp(0, w);
            let right = (((pair[1] + 180.) / 360. * w as f32 - 0.5).ceil() as i32).clamp(0, w);
            buf.fill_rect_px(x + left, y + row, (right - left) as u32, 1, color);
        }
    }
}

pub fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    state: &InstallerState,
) {
    let gap = 16;
    let lw = (w * 54 / 100).max(260) as u32;
    let rw = (w - lw as i32 - gap).max(200) as u32;
    let (cx, cy, cw, ch) = look::glass_card(buf, theme, font, x, y, lw, h.max(1) as u32, None);
    let mh = (cw / 2).min(ch.saturating_sub(96)).max(40);
    let mw = mh * 2;
    let rect = MapRect {
        x: cx + (cw - mw) as i32 / 2,
        y: cy,
        w: mw,
        h: mh,
    };
    buf.fill_rect(rect.x, rect.y, rect.w, rect.h, theme.bg);
    for lon in (-150..180).step_by(30) {
        let (px, _) = rect.project(0., lon as f32);
        buf.fill_rect(px, rect.y, 1, rect.h, theme.line);
    }
    for lat in (-60..90).step_by(30) {
        let (_, py) = rect.project(lat as f32, 0.);
        buf.fill_rect(rect.x, py, rect.w, 1, theme.line);
    }
    draw_land(buf, rect, look::mix_rgb(theme.panel, theme.fg, 0.32));
    // One hit region avoids overlapping European marker hitboxes. The pointer
    // handler chooses the nearest visible city; search/arrow keys select exactly.
    interact::add_hit(
        (rect.x, rect.y, rect.w, rect.h),
        Hit::TimezoneMap {
            left: rect.x,
            top: rect.y,
            width: rect.w,
            height: rect.h,
        },
    );
    let zones = TimezoneEntry::all();
    for z in &zones {
        if let Some((lat, lon)) = city_position(&z.id) {
            let (px, py) = rect.project(lat, lon);
            buf.fill_circle(px, py, 3, theme.mut_);
        }
    }
    if let Some((lat, lon)) = city_position(&state.user.timezone) {
        let (px, py) = rect.project(lat, lon);
        buf.fill_circle(px, py, 9, theme.accent);
        buf.fill_circle(px, py, 6, theme.panel);
        buf.fill_circle(px, py, 3, theme.accent);
    }
    let selected = zones.iter().find(|z| z.id == state.user.timezone);
    let title = selected
        .map(|z| format!("{} · {}", z.label, z.utc_offset))
        .unwrap_or_else(|| state.user.timezone.clone());
    let bottom = rect.y + rect.h as i32 + 12;
    label(buf, theme, font, cx, bottom, &title, false);
    label(
        buf,
        theme,
        font,
        cx,
        bottom + 22,
        &state.user.timezone,
        true,
    );
    for (i, line) in look::wrap_text(font, "Click near a city, or search by name.", cw as f32)
        .iter()
        .enumerate()
    {
        label(
            buf,
            theme,
            font,
            cx,
            bottom + 46 + i as i32 * 18,
            line,
            true,
        );
    }

    let rx = x + lw as i32 + gap;
    let (cx, cy, cw, ch) = look::glass_card(buf, theme, font, rx, y, rw, h.max(1) as u32, None);
    let after = look::Field::new("Search cities", cx, cy, cw)
        .with_value(&state.timezone_search)
        .with_placeholder("City or IANA time zone")
        .with_focus(true)
        .with_index(0)
        .draw(buf, theme, font);
    let list: Vec<_> = zones
        .iter()
        .filter(|z| matches_city(z, &state.timezone_search))
        .collect();
    let row_h = 36;
    let visible = ((cy + ch as i32 - after) / row_h).max(0) as usize;
    let sel = list
        .iter()
        .position(|z| z.id == state.user.timezone)
        .unwrap_or(0);
    let start = sel
        .saturating_sub(visible.saturating_sub(1))
        .min(list.len().saturating_sub(visible));
    for (i, z) in list.iter().skip(start).take(visible).enumerate() {
        let ry = after + i as i32 * row_h;
        let on = z.id == state.user.timezone;
        let (bg, fg) = if on {
            (theme.accent, theme.accent_fg)
        } else {
            (look::surface(theme), theme.fg)
        };
        look::blend_rounded(buf, cx - 8, ry, cw + 16, 32, 8, bg, 1.);
        interact::add_hit((cx - 8, ry, cw + 16, 32), Hit::Timezone(z.id.clone()));
        draw_text_baseline(
            buf,
            font,
            cx + 4,
            ry + 7 + font.ascent().round() as i32,
            &z.label,
            fg,
        );
        interact::record_label(&z.label);
    }
    if list.is_empty() {
        for (i, line) in look::wrap_text(
            font,
            "No cities match. Try a city or region name.",
            cw as f32,
        )
        .iter()
        .enumerate()
        {
            label(buf, theme, font, cx, after + 8 + i as i32 * 18, line, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl1157_every_city_has_real_coordinates_and_round_trips_through_map_selection() {
        let rect = MapRect {
            x: 17,
            y: 29,
            w: 360,
            h: 180,
        };
        for zone in TimezoneEntry::all() {
            if zone.id == "UTC" {
                assert!(
                    city_position(&zone.id).is_none(),
                    "UTC is not a geographic city"
                );
                continue;
            }
            let (lat, lon) = city_position(&zone.id).expect("every displayed city needs a marker");
            assert!((-90. ..=90.).contains(&lat) && (-180. ..=180.).contains(&lon));
            let (x, y) = rect.project(lat, lon);
            assert_eq!(
                nearest_city(rect, x, y).as_deref(),
                Some(zone.id.as_str()),
                "city markers must be selectable, including close European cities"
            );
        }
        let (_, y) = rect.project(-37., 180.);
        assert_eq!(
            nearest_city(rect, rect.x, y).as_deref(),
            Some("Pacific/Auckland"),
            "date-line adjacency must wrap"
        );
    }
}
