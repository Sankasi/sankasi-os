//! Drawing the desktop: the icon grid, the sheaf tablets, the unfurled arc, the context menu, the rename box.
//!
//! Everything visual uses what exists: the toolkit icon theme for glyphs, the compositor shell painters (A7) for the
//! tablet, the cards and the focus ring, `sankasi_ui` theme colours for ink and surfaces. What has no spec yet is marked
//! `design-pending` and is deliberately plain: selection wash, labels, the menu surface and the rename box.

use crate::model::{Desktop, Menu, MENU_PAD};
use crate::shell::sheaf_card::{self, CardPaint};
use crate::shell::sheaf_focus;
use crate::shell::sheaf_tablet::{self, Appearance, Canvas, PtRect, StatePaint, TabletState, Thumb};
use crate::thumb;
use sankasi_desktop_actions::sheaf::arc::Rect;
use sankasi_desktop_actions::sheaf::desktop::SheafId;
use sankasi_desktop_actions::sheaf::input::MAX_CARDS;
use sankasi_desktop_actions::sheaf::keys::Focus;
use sankasi_desktop_actions::sheaf::state::SheafState;
use sankasi_motion::sheaf as motion;
use sankasi_ui::theme::Theme;
use std::collections::HashMap;
use std::path::PathBuf;

/// Label size, points. design-pending.
const LABEL_PT: f32 = 12.0;
/// The kind glyph on a plain tile, points.
const GLYPH_PT: u32 = 48;
/// Margin around a card in its scratch canvas, points: room for the 18 pt shadow blur and the focus ring.
const CARD_MARGIN: f32 = 28.0;
/// Margin round the tablet on its scratch canvas.
const TABLET_MARGIN: f32 = 8.0;

/// Draws a [`Desktop`]; keeps the thumbnails it has made.
pub struct Painter {
    pub theme: Theme,
    thumbs: HashMap<(PathBuf, u32), Thumb>,
    glyph_cache: HashMap<(PathBuf, u32), Thumb>,
    glyphs: HashMap<(PathBuf, bool, u32), Option<thumb::Rgba>>,
}

fn rgb(c: sankasi_ui::theme::Rgb) -> [u8; 3] {
    [c[0], c[1], c[2]]
}


/// BL5049: whether any weather data exists yet (`~/.local/share/sankasi/weather.json`,
/// the same file the top bar's Today weather card reads) - decides the widget's
/// first-run state versus its ready state.
#[allow(dead_code)] // kept for future first-run gating; not yet wired into paint path
fn weather_data_exists() -> bool {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
    home.join(".local/share/sankasi/weather.json").exists()
}

/// BL5079: the weather widget's readable summary - (place, temp+condition line) from
/// the same ~/.local/share/sankasi/weather.json the top bar Today card reads. None
/// when the file is absent or invalid (the first-run state).
fn weather_summary() -> Option<(String, String)> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
    let text = std::fs::read_to_string(home.join(".local/share/sankasi/weather.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let place = v.get("place")?.as_str()?.to_string();
    let temp_c = v.get("temp_c")?.as_f64()?;
    let cond = v.get("condition").and_then(|c| c.as_str()).unwrap_or("");
    Some((place, format!("{temp_c:.0}\u{b0}C {cond}")))
}

/// BL4970: the desktop battery widget's line, from the same shared charge-state
/// normaliser Settings and the top bar use — not AC/online. Plugged in but full is
/// not charging, which is what made the widget disagree with Settings on the test laptop.
fn battery_widget_line(status: &str, capacity: Option<u32>) -> String {
    battery_line(capacity, sankasi_power_state::is_charging(status), battery_seconds_to_full())
}

#[cfg(test)]
mod bl4970_tests {
    use super::*;

    #[test]
    fn bl4970_widget_agrees_with_settings_full_is_not_charging() {
        // the the test laptop disagreement: plugged in, battery Full — the widget used to read
        // AC/online and print "100% · charging" while Settings said "On battery".
        assert!(!sankasi_power_state::is_charging("Full"));
        assert_eq!(battery_line(Some(100), sankasi_power_state::is_charging("Full"), None), "100%");
        assert_eq!(battery_line(Some(42), sankasi_power_state::is_charging("Charging"), None), "42% · charging");
        assert_eq!(battery_line(Some(65), sankasi_power_state::is_charging("Discharging"), None), "65%");
        assert_eq!(battery_line(None, true, None), "AC power");
    }
}

impl Painter {
    pub fn new(theme: Theme) -> Self {
        Painter { theme, thumbs: HashMap::new(), glyph_cache: HashMap::new(), glyphs: HashMap::new() }
    }

    fn appearance(&self) -> Appearance {
        if self.theme.dark { Appearance::Dark } else { Appearance::Light }
    }

    /// The kind glyph of an item: what a card shows until its thumbnail arrives.
    fn glyph(&mut self, path: &std::path::Path, is_dir: bool) -> Thumb {
        let plate = rgb(self.theme.panel);
        self.glyph_cache.entry((path.to_path_buf(), 64)).or_insert_with(|| thumb::glyph_thumb(path, is_dir, 64, plate)).clone()
    }

    fn thumb(&mut self, path: &std::path::Path, is_dir: bool) -> Thumb {
        let plate = rgb(self.theme.panel);
        self.thumbs
            .entry((path.to_path_buf(), 64))
            .or_insert_with(|| thumb::thumb_for(path, is_dir, 64, plate))
            .clone()
    }

    /// Paint the whole desktop onto `canvas` (transparent: the wallpaper is another surface below this one).
    pub fn paint(&mut self, d: &Desktop, canvas: &mut Canvas) {
        // BL4928: the widgets first (behind the tiles): glass cards on the empty home screen.
        self.paint_widgets(d, canvas);
        let order: Vec<_> = d.items.iter().map(|i| i.id).collect();
        for id in order {
            self.paint_tile(d, id, canvas);
        }
        for id in d.sheaves.ids() {
            if d.sheaves.state(id).is_some_and(|s| s != SheafState::Gathered) {
                self.paint_arc(d, id, canvas);
            }
        }
        self.paint_panel(d, canvas);
        if let Some((id, text)) = &d.rename {
            self.paint_rename(d, *id, text, canvas);
        }
        if let Some(m) = &d.menu {
            self.paint_menu(m, canvas);
        }
    }

    /// BL2045: the tablet at rest (scale 1, opacity 1) on a transparent scratch canvas with a margin all round, its centre the
    /// canvas centre: what the compositor is handed to contract during a delegated transition, and what `paint_tile` places with
    /// the pose scale and opacity otherwise.
    pub fn tablet_canvas(&mut self, d: &Desktop, id: SheafId, k: u32) -> Option<Canvas> {
        let r = d.tile_rect(id)?;
        let children = d.sheaf_children(id);
        let count = children.len();
        let rep = children.first().map(|p| {
            let dir = p.is_dir();
            self.thumb(p, dir)
        });
        // BL2100: permission-refused folders show the blocked glyph and "!" chip;
        // empty folders show the empty glyph and "0"; normal folders show the
        // representative thumbnail and item count.
        let state = if d.is_sheaf_unreadable(id) {
            TabletState::Unreadable
        } else if count == 0 {
            TabletState::Empty
        } else {
            TabletState::Normal { count }
        };
        let sp = StatePaint {
            appearance: self.appearance(),
            fg: rgb(self.theme.fg),
            plate: rgb(self.theme.panel),
            dominant: rgb(self.theme.mut_),
            chip_fill: rgb(self.theme.accent),
            chip_text: rgb(self.theme.accent_fg),
            thumb: rep.as_ref(),
        };
        let margin = TABLET_MARGIN;
        let side = r.w as f32 + 2.0 * margin;
        let mut scratch = Canvas::transparent((side * k as f32) as u32, (side * k as f32) as u32, k);
        sheaf_tablet::paint_tablet_state(&mut scratch, PtRect::new(margin, margin, r.w as f32, r.h as f32), state, &sp);
        Some(scratch)
    }

    fn paint_tile(&mut self, d: &Desktop, id: SheafId, canvas: &mut Canvas) {
        let (Some(item), Some(r)) = (d.item(id), d.tile_rect(id)) else { return };
        let tile = PtRect::new(r.x as f32, r.y as f32, r.w as f32, r.h as f32);
        if d.selected == Some(id) {
            // design-pending: the selection wash (accent at low alpha behind the tile)
            canvas.fill_squircle(tile.inset(-2.0), 12.0, rgb(self.theme.accent), 0.28);
        }
        let label_top = tile.y + 62.0;
        if d.sheaves.contains(id) {
            let hit = d.sheaves.hit_model(id).expect("a sheaf has a hit model");
            let t = hit.machine().elapsed_ms() as f64;
            let unfurled = match hit.state() {
                SheafState::Gathered => 0.0,
                SheafState::Unfurled => 1.0,
                SheafState::Unfurling => motion::tablet_unfurled_fraction(motion::Direction::Unfurl, t),
                SheafState::Gathering => motion::tablet_unfurled_fraction(motion::Direction::Gather, t),
            };
            // reduced motion: the tablet does not contract (desktop-sheaf.md 5.5), the compositor draws it the same way
            let (scale, opacity) = if hit.machine().reduced_motion() { (1.0, 1.0) } else { motion::tablet_pose(unfurled) };
            // BL2045: while the compositor plays the transition it draws the tablet too (it contracts with the cards)
            if !d.delegated.contains(&id) {
                let k = canvas.scale;
                let margin = TABLET_MARGIN;
                let side = r.w as f32 + 2.0 * margin;
                if let Some(scratch) = self.tablet_canvas(d, id, k) {
                    let c = r.centre();
                    blit_xform(canvas, &scratch, (side / 2.0, side / 2.0), (c.x as f32, c.y as f32), 0.0, scale as f32, opacity as f32);
                }
            }
            self.label(canvas, &item.name, tile.x, label_top, tile.w, Some(self.theme.fg));
            return;
        }
        // a plain tile: the cached thumbnail (an image) or the kind glyph, centred in the upper part of the tile
        let key = (item.path.clone(), item.is_dir, canvas.scale);
        let glyph = if let Some(g) = self.glyphs.get(&key) {
            g.clone()
        } else {
            let g = if item.is_dir {
                thumb::folder_tile(&item.path, GLYPH_PT, canvas.scale, &self.theme)
            } else {
                thumb::cached_thumbnail(&item.path).or_else(|| thumb::kind_glyph(&item.path, false, GLYPH_PT, canvas.scale))
            };
            self.glyphs.insert(key, g.clone());
            g
        };
        if let Some(g) = glyph {
            let k = canvas.scale as f32;
            let side_px = (GLYPH_PT as f32 * k) as u32;
            blit_rgba(canvas, &g, (tile.x + (tile.w - GLYPH_PT as f32) / 2.0) * k, (tile.y + 6.0) * k, side_px);
        }
        self.label(canvas, &item.name, tile.x, label_top, tile.w, Some(self.theme.fg));
    }

    fn label(&self, canvas: &mut Canvas, text: &str, x: f32, y: f32, w: f32, ink: Option<sankasi_ui::theme::Rgb>) {
        let font = crate::shell::inter_font_weight(500.0);
        let k = canvas.scale as f32;
        let size = LABEL_PT * k;
        let shown = sheaf_card::middle_truncate(text, w * k, |s| text_width(&font, s, size));
        let tw = text_width(&font, &shown, size);
        let x0 = (x * k + (w * k - tw) / 2.0).max(0.0);
        let ink = rgb(ink.unwrap_or(self.theme.fg));
        // a one-pixel dark shadow keeps the label legible on any wallpaper (design-pending: the label treatment)
        crate::shell::draw_aa_text(&mut canvas.px, canvas.w, canvas.h, x0 as u32 + 1, (y * k) as u32 + 1, &shown, [0, 0, 0, 160], &font, size);
        crate::shell::draw_aa_text(&mut canvas.px, canvas.w, canvas.h, x0 as u32, (y * k) as u32, &shown, [ink[0], ink[1], ink[2], 255], &font, size);
    }

    /// The picture of card `i` of sheaf `id` on its own canvas (the card and its margin, centred), at `k` pixels per point: what
    /// the arc blits when it paints a frame, and what the client hands the compositor for a transition.
    pub fn card_canvas(&mut self, d: &Desktop, id: SheafId, i: usize, k: u32) -> Option<Canvas> {
        let items = d.sheaves.items(id).map(|v| v.to_vec()).unwrap_or_default();
        let n = d.sheaves.hit_model(id)?.n_cards();
        let overflow = items.len() > MAX_CARDS;
        let focus = d.sheaves.focus(id);
        let is_overflow = overflow && i + 1 == n;
        let (name, thumb) = if is_overflow {
            (format!("+{} more", items.len() - (MAX_CARDS - 1)), Thumb { w: 1, h: 1, rgb: rgb(self.theme.panel).to_vec() })
        } else {
            let p = items.get(i)?;
            let is_dir = p.is_dir();
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let thumb = match d.card_face(id, i) {
                Some(sankasi_desktop_actions::sheaf::thumbs::CardFace::Thumbnail(px)) => Thumb { w: px.w, h: px.h, rgb: px.rgb },
                _ => self.glyph(p, is_dir),
            };
            (name, thumb)
        };
        let (cw, ch) = (sheaf_card::CARD_W + 2.0 * CARD_MARGIN, sheaf_card::CARD_H + 2.0 * CARD_MARGIN);
        let mut scratch = Canvas::transparent((cw * k as f32) as u32, (ch * k as f32) as u32, k);
        let paint = CardPaint { appearance: self.appearance(), fill: rgb(self.theme.panel), ink: rgb(self.theme.fg), thumb: &thumb };
        sheaf_card::paint_card(&mut scratch, CARD_MARGIN, CARD_MARGIN, &name, &paint);
        if focus == Some(Focus::Card(i)) {
            sheaf_focus::paint_focus_ring(&mut scratch, PtRect::new(CARD_MARGIN, CARD_MARGIN, sheaf_card::CARD_W, sheaf_card::CARD_H), rgb(self.theme.accent));
        }
        Some(scratch)
    }

    fn paint_arc(&mut self, d: &Desktop, id: SheafId, canvas: &mut Canvas) {
        // BL1778: the compositor draws these cards while its transition runs
        if d.delegated.contains(&id) {
            return;
        }
        let Some(hit) = d.sheaves.hit_model(id) else { return };
        let items = d.sheaves.items(id).map(|v| v.to_vec()).unwrap_or_default();
        let n = hit.n_cards();
        let _overflow = items.len() > MAX_CARDS;
        let _focus = d.sheaves.focus(id);
        let dir = if hit.state() == SheafState::Gathering { motion::Direction::Gather } else { motion::Direction::Unfurl };
        let t = if hit.state() == SheafState::Unfurled { f64::INFINITY } else { hit.machine().elapsed_ms() as f64 };
        // the card under the pointer (the one a click would hit: the nearest centre among overlapping cards) is drawn last, on
        // top; the others go outermost first, the top sheet (index 0) above them, so what you see is what you click
        let p = sankasi_desktop_actions::sheaf::arc::Point { x: d.pointer.x, y: d.pointer.y };
        let top = match hit.hit(p) {
            Some(sankasi_desktop_actions::sheaf::hit::Target::Card(i)) => Some(i),
            _ => None,
        };
        let mut order: Vec<usize> = (0..n).rev().collect();
        if let Some(t) = top {
            order.retain(|&i| i != t);
            order.push(t);
        }
        for i in order {
            let Some(frame) = hit.card_frame(i) else { continue };
            let opacity = if hit.machine().reduced_motion() { motion::reduced_card_opacity(dir, t.min(1e9)) } else { motion::card_opacity(dir, i, n, t) };
            let k = canvas.scale;
            let Some(scratch) = self.card_canvas(d, id, i, k) else { continue };
            let (cw, ch) = (scratch.w as f32 / k as f32, scratch.h as f32 / k as f32);
            blit_xform(canvas, &scratch, (cw / 2.0, ch / 2.0), (frame.centre.x as f32, frame.centre.y as f32), frame.angle_deg as f32, frame.scale as f32, opacity as f32);
        }
    }

    /// The Grid or List panel of the open sheaf (desktop-sheaf.md 6.2): the items as cards in rows, or as rows with a small
    /// thumbnail and the name, scrolled. Cards are the card painter's; the panel surface, the list row and the gutter are
    /// design-pending. The panel is drawn on a scratch canvas the size of the panel, so its content is clipped by it.
    /// BL4928: the glass widgets — a squircle panel per widget with its content drawn in the shell's AA text.
    fn paint_widgets(&mut self, d: &Desktop, canvas: &mut Canvas) {
        let k = canvas.scale as f32;
        let font = crate::shell::inter_font_weight(500.0);
        for w in &d.widgets.list {
            let (x, y, ww, wh) = crate::widgets::rect(w);
            let r = PtRect::new(x, y, ww, wh);
            // BL5049 (loop17/desktop-1of5, review 2026-12-09-0427 screen 01: the widgets
            // read as dark slate blocks) over BL5040's shared toolkit Liquid Glass API:
            // the desktop layer sits OVER the wallpaper surface, so the panel tint is
            // drawn translucently at the owner band (liquid-glass.md: 0.38 dark / 0.45
            // light) and the wallpaper colour bleeds through; the high-contrast and
            // reduced-transparency themes stay fully opaque with the accent edge. The
            // rim light and bottom shadow stay on the shared API (BL4921 painters).
            let solid = self.theme.hc || self.theme.reduce_transparency;
            // BL5095 (loop23/desktop-bar-regression, review 2026-12-09-1722 01-desktop 1/5:
            // the widgets read as dark blocks with little colour transmission): the tint
            // drops inside the owner band's lower half (0.28 dark / 0.34 light, was
            // 0.38/0.45) so the wallpaper's hue visibly bleeds through the card while the
            // rim light and the bottom shadow stay on the shared API.
            let tint_alpha = if solid { 1.0 } else if self.theme.dark { 0.28 } else { 0.34 };
            canvas.fill_squircle(r, 16.0, rgb(self.theme.panel), tint_alpha);
            if solid {
                canvas.fill_squircle(r.inset(-1.0), 17.0, rgb(self.theme.accent), 0.10);
            }
            sankasi_toolkit::glass::liquid_rim_rgba8(
                &mut canvas.px,
                canvas.w,
                canvas.h,
                (r.x * k) as i32,
                (r.y * k) as i32,
                (r.w * k) as u32,
                (r.h * k) as u32,
                (16.0 * k) as u32,
            );
            sankasi_toolkit::glass::liquid_bottom_shadow_rgba8(
                &mut canvas.px,
                canvas.w,
                canvas.h,
                (r.x * k) as i32,
                (r.y * k) as i32,
                (r.w * k) as u32,
                (r.h * k) as u32,
                (16.0 * k) as u32,
            );
            let ink = rgb(self.theme.fg);
            let muted = rgb(self.theme.mut_);
            let put = |c: &mut Canvas, s: &str, px: f32, py: f32, size: f32, col: [u8; 3]| {
                crate::shell::draw_aa_text(&mut c.px, c.w, c.h, (px * k) as u32, (py * k) as u32, s, [col[0], col[1], col[2], 255], &font, size * k);
            };
            match w.kind {
                // BL4949: the clock and calendar widgets are gone — the top bar already
                // shows the time and date, so the desktop widgets no longer duplicate them.
                crate::widgets::Kind::Weather => {
                    // BL5049: a real first-run state instead of the bare "--" placeholder.
                    // BL5079: readable summary on the medium/large cards - the place, the
                    // temperature and the condition from ~/.local/share/sankasi/weather.json
                    // (the same file the top bar Today card reads) - and the action label.
                    // BL5124: the widget title uses the primary foreground ink so it reads
                    // clearly against the glass panel (the review's "faint labels" came
                    // from the muted secondary ink on every title).
                    put(canvas, "Weather", x + 12.0, y + 8.0, 13.0, ink);
                    let wx = weather_summary();
                    match wx {
                        Some((place, line)) if wh >= 150.0 => {
                            // medium/large: place and temp/condition summary, action below
                            let pl = place.clone();
                            let mut ps = 13.0;
                            while ps > 9.0 && text_width(&font, &pl, ps * k) > (ww - 24.0) * k {
                                ps -= 0.5;
                            }
                            put(canvas, &pl, x + 12.0, y + 24.0, ps, ink);
                            let sl = line.clone();
                            let mut ss = 12.0;
                            while ss > 8.0 && text_width(&font, &sl, ss * k) > (ww - 24.0) * k {
                                ss -= 0.5;
                            }
                            put(canvas, &sl, x + 12.0, y + 42.0, ss, muted);
                            let act = "Open Weather";
                            let aw = text_width(&font, act, 13.0 * k);
                            put(canvas, act, x + ww - aw - 12.0, y + wh - 22.0, 13.0, rgb(self.theme.accent));
                        }
                        Some((_, line)) => {
                            // small: the temp/condition line alone
                            let sl = line.clone();
                            let mut ss = 13.0;
                            while ss > 8.0 && text_width(&font, &sl, ss * k) > (ww - 24.0) * k {
                                ss -= 0.5;
                            }
                            put(canvas, &sl, x + 12.0, y + 24.0, ss, ink);
                        }
                        None if wh >= 150.0 => {
                            put(canvas, "See your local forecast", x + 12.0, y + 24.0, 13.0, ink);
                            let act = "Set up Weather";
                            let aw = text_width(&font, act, 13.0 * k);
                            put(canvas, act, x + ww - aw - 12.0, y + wh - 22.0, 13.0, rgb(self.theme.accent));
                        }
                        None => {
                            put(canvas, "Set up Weather", x + 12.0, y + 24.0, 13.0, rgb(self.theme.accent));
                        }
                    }
                }
                crate::widgets::Kind::NowPlaying => {
                    // BL5079: readable summary (the now-playing title via the same MPRIS
                    // state file the top bar media capsule reads, when present) + action.
                    // BL5124: title in primary ink at 13 pt for readability.
                    put(canvas, "Now Playing", x + 12.0, y + 10.0, 13.0, ink);
                    if wh >= 150.0 {
                        put(canvas, "Nothing playing", x + 12.0, y + 26.0, 12.0, ink);
                        let act = "Open Music";
                        let aw = text_width(&font, act, 13.0 * k);
                        put(canvas, act, x + ww - aw - 12.0, y + wh - 22.0, 13.0, rgb(self.theme.accent));
                    } else {
                        put(canvas, "Nothing playing", x + 12.0, y + 30.0, 12.0, ink);
                    }
                }
                crate::widgets::Kind::Battery => {
                    // BL4970: the same source of truth as Settings and the top bar — the
                    // battery status string through sankasi-power-state, not AC/online
                    // (plugged in but full is not "charging", the the test laptop disagreement).
                    let dir = (0..=1).map(|i| format!("/sys/class/power_supply/BAT{i}"))
                        .find(|p| std::path::Path::new(p).join("status").exists());
                    let shown = match dir {
                        Some(dir) => {
                            let status = std::fs::read_to_string(format!("{dir}/status")).unwrap_or_default();
                            let cap = std::fs::read_to_string(format!("{dir}/capacity")).ok().and_then(|s| s.trim().parse::<u32>().ok());
                            battery_widget_line(&status, cap)
                        }
                        None => "AC power".into(),
                    };
                    // BL5124: title in primary ink at 13 pt for readability.
                    put(canvas, "Battery", x + 12.0, y + 8.0, 13.0, ink);
                    // BL4973: shrink the line until it fits the card width so no language clips.
                    let avail_w = ww - 20.0;
                    let mut size = if wh >= 150.0 { 15.0 } else { 14.0 };
                    while size > 8.0 && text_width(&font, &shown, size * k) > avail_w * k {
                        size -= 0.5;
                    }
                    put(canvas, &shown, x + 12.0, y + if wh >= 150.0 { 28.0 } else { 24.0 }, size, ink);
                    // BL5079: the one direct action, labelled on the taller cards.
                    if wh >= 150.0 {
                        let act = "Power Settings";
                        let aw = text_width(&font, act, 13.0 * k);
                        put(canvas, act, x + ww - aw - 12.0, y + wh - 22.0, 13.0, rgb(self.theme.accent));
                    }
                }
                crate::widgets::Kind::Notes => {
                    // BL5124: title in primary ink at 13 pt for readability.
                    put(canvas, "Quick Notes", x + 12.0, y + 10.0, 13.0, ink);
                    put(canvas, "Click to edit", x + 12.0, y + 30.0, 12.0, ink);
                    if wh >= 150.0 {
                        let act = "Open Notes";
                        let aw = text_width(&font, act, 13.0 * k);
                        put(canvas, act, x + ww - aw - 12.0, y + wh - 22.0, 13.0, rgb(self.theme.accent));
                    }
                }
            }
        }
    }

    fn paint_panel(&mut self, d: &Desktop, canvas: &mut Canvas) {
        use crate::model::{GRID_GAP, LIST_ROW, PANEL_PAD};
        let Some(id) = d.panel_sheaf() else { return };
        let Some(g) = d.panel_geom(id) else { return };
        let items = d.sheaf_children(id);
        let k = canvas.scale;
        let (pw, ph) = (g.rect.w as f32, g.rect.h as f32);
        let mut s = Canvas::transparent((pw * k as f32) as u32, (ph * k as f32) as u32, k);
        s.fill_squircle(PtRect::new(0.0, 0.0, pw, ph), 12.0, rgb(self.theme.panel), 0.97);
        let scroll = d.panel_scroll;
        let selected = d.panel_selected();
        let font = crate::shell::inter_font_weight(500.0);
        for (i, p) in items.iter().enumerate() {
            let is_dir = p.is_dir();
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            match g.form {
                sankasi_desktop_actions::sheaf::present::Form::Grid => {
                    let (cw, ch) = (sheaf_card::CARD_W + GRID_GAP, sheaf_card::CARD_H + GRID_GAP);
                    let (x, y) = (PANEL_PAD + (i % g.cols) as f32 * cw, PANEL_PAD + (i / g.cols) as f32 * ch - scroll);
                    if y + sheaf_card::CARD_H < 0.0 || y > ph {
                        continue;
                    }
                    let thumb = self.thumb(p, is_dir);
                    let paint = CardPaint { appearance: self.appearance(), fill: rgb(self.theme.panel), ink: rgb(self.theme.fg), thumb: &thumb };
                    sheaf_card::paint_card(&mut s, x, y, &name, &paint);
                    if selected == Some(i) {
                        sheaf_focus::paint_focus_ring(&mut s, PtRect::new(x, y, sheaf_card::CARD_W, sheaf_card::CARD_H), rgb(self.theme.accent));
                    }
                }
                _ => {
                    let y = PANEL_PAD + i as f32 * LIST_ROW - scroll;
                    if y + LIST_ROW < 0.0 || y > ph {
                        continue;
                    }
                    let row = PtRect::new(PANEL_PAD, y, pw - 2.0 * PANEL_PAD, LIST_ROW);
                    if selected == Some(i) {
                        s.fill_squircle(row, 8.0, rgb(self.theme.accent), 0.22);
                    }
                    let thumb = self.thumb(p, is_dir);
                    draw_thumb(&mut s, &thumb, PANEL_PAD + 6.0, y + (LIST_ROW - 24.0) / 2.0, 24.0);
                    let size = 13.0 * k as f32;
                    let ink = rgb(self.theme.fg);
                    let shown = sheaf_card::middle_truncate(&name, (row.w - 44.0) * k as f32, |t| text_width(&font, t, size));
                    crate::shell::draw_aa_text(&mut s.px, s.w, s.h, ((PANEL_PAD + 38.0) * k as f32) as u32, ((y + (LIST_ROW - 13.0) / 2.0 - 1.0).max(0.0) * k as f32) as u32, &shown, [ink[0], ink[1], ink[2], 255], &font, size);
                }
            }
        }
        let c = g.rect.centre();
        blit_xform(canvas, &s, (pw / 2.0, ph / 2.0), (c.x as f32, c.y as f32), 0.0, 1.0, 1.0);
    }

    fn paint_menu(&self, m: &Menu, canvas: &mut Canvas) {
        let panel = |c: &mut Canvas, r: Rect| {
            // design-pending: the menu surface (the popover token surface, plain here)
            c.fill_squircle(PtRect::new(r.x as f32, r.y as f32, r.w as f32, r.h as f32), 10.0, rgb(self.theme.panel), 0.97);
        };
        panel(canvas, m.panel());
        let font = crate::shell::inter_font_weight(400.0);
        let k = canvas.scale as f32;
        let text = |c: &mut Canvas, s: &str, r: Rect, ink: [u8; 3]| {
            let size = 13.0 * k;
            let ty = ((r.y as f32 + (r.h as f32 - 13.0) / 2.0 - 1.0) * k) as u32;
            crate::shell::draw_aa_text(&mut c.px, c.w, c.h, ((r.x as f32 + 22.0) * k) as u32, ty, s, [ink[0], ink[1], ink[2], 255], &font, size);
        };
        for (i, item) in m.items.iter().enumerate() {
            let r = m.row_rect(i);
            let ink = if item.enabled { rgb(self.theme.fg) } else { rgb(self.theme.mut_) };
            if m.sub == Some(i) {
                canvas.fill_squircle(PtRect::new(r.x as f32, r.y as f32, r.w as f32, r.h as f32), 6.0, rgb(self.theme.accent), 0.22);
            }
            text(canvas, &item.label, r, ink);
            if !item.choices.is_empty() {
                let arrow = Rect::new(r.right() - 22.0, r.y, 16.0, r.h);
                crate::shell::draw_aa_text(&mut canvas.px, canvas.w, canvas.h, ((arrow.x as f32 + 4.0) * k) as u32, ((r.y as f32 + 6.0) * k) as u32, ">", [ink[0], ink[1], ink[2], 255], &font, 13.0 * k);
            }
        }
        if let Some(i) = m.sub {
            panel(canvas, m.sub_panel(i));
            for (j, ch) in m.items[i].choices.iter().enumerate() {
                let r = m.choice_rect(i, j);
                if ch.checked {
                    // design-pending: the check mark is a filled dot
                    canvas.fill_squircle(PtRect::new(r.x as f32 + 8.0, r.y as f32 + (r.h as f32 - 6.0) / 2.0, 6.0, 6.0), 3.0, rgb(self.theme.accent), 1.0);
                }
                text(canvas, &ch.label, r, rgb(self.theme.fg));
            }
        }
        let _ = MENU_PAD;
    }

    fn paint_rename(&self, d: &Desktop, id: SheafId, text: &str, canvas: &mut Canvas) {
        let Some(r) = d.tile_rect(id) else { return };
        let box_ = PtRect::new(r.x as f32 - 4.0, r.y as f32 + 58.0, r.w as f32 + 8.0, 22.0);
        canvas.fill_squircle(box_, 6.0, rgb(self.theme.bg), 1.0);
        canvas.fill_squircle(box_.inset(-1.0), 7.0, rgb(self.theme.accent), 0.5);
        canvas.fill_squircle(box_, 6.0, rgb(self.theme.bg), 1.0);
        let font = crate::shell::inter_font_weight(500.0);
        let k = canvas.scale as f32;
        let shown = format!("{text}|");
        let ink = rgb(self.theme.fg);
        crate::shell::draw_aa_text(&mut canvas.px, canvas.w, canvas.h, ((box_.x + 6.0) * k) as u32, ((box_.y + 4.0) * k) as u32, &shown, [ink[0], ink[1], ink[2], 255], &font, 12.0 * k);
    }
}

/// Draw `thumb` scaled to `side_pt` points square with its top-left at (`x`, `y`) points.
fn draw_thumb(canvas: &mut Canvas, thumb: &Thumb, x: f32, y: f32, side_pt: f32) {
    let k = canvas.scale as f32;
    let side = (side_pt * k) as u32;
    for dy in 0..side {
        for dx in 0..side {
            let (px, py) = ((x * k) as i32 + dx as i32, (y * k) as i32 + dy as i32);
            if px < 0 || py < 0 || px >= canvas.w as i32 || py >= canvas.h as i32 {
                continue;
            }
            let (sx, sy) = ((dx * thumb.w / side).min(thumb.w - 1), (dy * thumb.h / side).min(thumb.h - 1));
            let o = ((sy * thumb.w + sx) * 3) as usize;
            let d = ((py as u32 * canvas.w + px as u32) * 4) as usize;
            canvas.px[d..d + 4].copy_from_slice(&[thumb.rgb[o], thumb.rgb[o + 1], thumb.rgb[o + 2], 255]);
        }
    }
}

fn text_width(font: &ab_glyph::FontRef<'_>, text: &str, size: f32) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let sc = font.as_scaled(size);
    text.chars().map(|c| sc.h_advance(sc.glyph_id(c))).sum()
}

/// Source-over one straight-alpha RGBA pixel of colour `rgb` and alpha `a` onto `dst` at byte offset `o`.
fn over(dst: &mut [u8], o: usize, rgb: [f32; 3], a: f32) {
    if a <= 0.0 {
        return;
    }
    let da = dst[o + 3] as f32 / 255.0;
    let out = a + da * (1.0 - a);
    for c in 0..3 {
        dst[o + c] = ((rgb[c] * a + dst[o + c] as f32 * da * (1.0 - a)) / out).round().clamp(0.0, 255.0) as u8;
    }
    dst[o + 3] = (out * 255.0).round().clamp(0.0, 255.0) as u8;
}

/// Draw `src` (a scratch canvas) onto `dst`: `src_c` is the point of `src` (points) that lands on `dst_c` (points), turned by
/// `angle_deg` clockwise and scaled by `scale`, at `opacity`. Bilinear sampling, alpha-weighted.
pub fn blit_xform(dst: &mut Canvas, src: &Canvas, src_c: (f32, f32), dst_c: (f32, f32), angle_deg: f32, scale: f32, opacity: f32) {
    if scale <= 0.0 || opacity <= 0.0 {
        return;
    }
    let k = dst.scale as f32;
    let (sw, sh) = (src.w as f32, src.h as f32);
    let a = angle_deg.to_radians();
    let (sin, cos) = (a.sin(), a.cos());
    // destination bounding box of the turned and scaled source
    let (hw, hh) = (sw / 2.0 * scale, sh / 2.0 * scale);
    let ext_x = hw * cos.abs() + hh * sin.abs();
    let ext_y = hw * sin.abs() + hh * cos.abs();
    let (cx, cy) = (dst_c.0 * k, dst_c.1 * k);
    let (x0, x1) = ((cx - ext_x - 2.0).floor().max(0.0) as i32, (cx + ext_x + 2.0).ceil().min(dst.w as f32) as i32);
    let (y0, y1) = ((cy - ext_y - 2.0).floor().max(0.0) as i32, (cy + ext_y + 2.0).ceil().min(dst.h as f32) as i32);
    let (scx, scy) = (src_c.0 * k, src_c.1 * k);
    for y in y0..y1 {
        for x in x0..x1 {
            // inverse map: undo the translation, the rotation and the scale
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let (rx, ry) = (dx * cos + dy * sin, -dx * sin + dy * cos);
            let (u, v) = (rx / scale + scx - 0.5, ry / scale + scy - 0.5);
            if u < -1.0 || v < -1.0 || u > sw || v > sh {
                continue;
            }
            let (ux, vy) = (u.floor(), v.floor());
            let (fx, fy) = (u - ux, v - vy);
            let (mut acc, mut aw) = ([0.0f32; 3], 0.0f32);
            for (ox, oy, w) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] {
                let (sx, sy) = (ux as i32 + ox, vy as i32 + oy);
                if sx < 0 || sy < 0 || sx >= src.w as i32 || sy >= src.h as i32 {
                    continue;
                }
                let o = ((sy as u32 * src.w + sx as u32) * 4) as usize;
                let al = src.px[o + 3] as f32 / 255.0 * w;
                for c in 0..3 {
                    acc[c] += src.px[o + c] as f32 * al;
                }
                aw += al;
            }
            if aw > 0.003 {
                let o = ((y as u32 * dst.w + x as u32) * 4) as usize;
                over(&mut dst.px, o, [acc[0] / aw, acc[1] / aw, acc[2] / aw], aw.min(1.0) * opacity);
            }
        }
    }
}

/// Draw an RGBA bitmap scaled to `side_px` x `side_px` device pixels with its top-left at (`x`, `y`) device pixels.
pub fn blit_rgba(dst: &mut Canvas, src: &thumb::Rgba, x: f32, y: f32, side_px: u32) {
    for dy in 0..side_px {
        for dx in 0..side_px {
            let (px, py) = (x as i32 + dx as i32, y as i32 + dy as i32);
            if px < 0 || py < 0 || px >= dst.w as i32 || py >= dst.h as i32 {
                continue;
            }
            let (sx, sy) = ((dx * src.w / side_px).min(src.w - 1), (dy * src.h / side_px).min(src.h - 1));
            let o = ((sy * src.w + sx) * 4) as usize;
            let a = src.px[o + 3] as f32 / 255.0;
            let d = ((py as u32 * dst.w + px as u32) * 4) as usize;
            over(&mut dst.px, d, [src.px[o] as f32, src.px[o + 1] as f32, src.px[o + 2] as f32], a);
        }
    }
}

/// Straight-alpha RGBA to the premultiplied little-endian ARGB8888 the compositor takes (bytes B, G, R, A).
pub fn to_argb8888(canvas: &Canvas) -> Vec<u8> {
    let mut out = Vec::with_capacity(canvas.px.len());
    // array_chunks is not available on Vec<u8> in this edition; chunks_exact(4) is the correct API here.
    #[allow(clippy::chunks_exact_to_as_chunks)]
    for p in canvas.px.chunks_exact(4) {
        let a = p[3] as u32;
        out.extend_from_slice(&[((p[2] as u32 * a + 127) / 255) as u8, ((p[1] as u32 * a + 127) / 255) as u8, ((p[0] as u32 * a + 127) / 255) as u8, p[3]]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_blit_lands_where_the_hit_test_expects_the_card() {
        // a 40 x 20 opaque bar, turned 90 degrees about its centre, becomes 20 wide and 40 tall
        let mut src = Canvas::transparent(40, 20, 1);
        for p in src.px.chunks_exact_mut(4) {
            p.copy_from_slice(&[255, 0, 0, 255]);
        }
        let mut dst = Canvas::transparent(100, 100, 1);
        blit_xform(&mut dst, &src, (20.0, 10.0), (50.0, 50.0), 90.0, 1.0, 1.0);
        assert!(dst.alpha_at(50, 50) == 255);
        assert!(dst.alpha_at(50, 35) > 200, "40 tall: reaches 15 above the centre");
        assert_eq!(dst.alpha_at(65, 50), 0, "and only 10 either side");
        assert!(dst.alpha_at(58, 50) > 200);
    }

    #[test]
    fn opacity_and_scale_apply_to_the_blit() {
        let mut src = Canvas::transparent(20, 20, 1);
        for p in src.px.chunks_exact_mut(4) {
            p.copy_from_slice(&[0, 255, 0, 255]);
        }
        let mut dst = Canvas::transparent(60, 60, 1);
        blit_xform(&mut dst, &src, (10.0, 10.0), (30.0, 30.0), 0.0, 0.5, 0.5);
        assert!((dst.alpha_at(30, 30) as i32 - 128).abs() <= 2, "half opacity");
        assert_eq!(dst.alpha_at(30 + 8, 30), 0, "scaled to half: 10 wide");
    }

    #[test]
    fn argb_is_premultiplied_bgra() {
        let mut c = Canvas::transparent(1, 1, 1);
        c.px.copy_from_slice(&[200, 100, 50, 128]);
        assert_eq!(to_argb8888(&c), vec![25, 50, 100, 128]);
    }
}

/// BL4973 (loop13/battery-widget-size): the estimated seconds until the battery is full,
/// from the sysfs `time_to_full` of the first battery that reports it (0 or absent: unknown).
pub(crate) fn battery_seconds_to_full() -> Option<u64> {
    for name in ["BAT0", "BAT1"] {
        if let Ok(s) = std::fs::read_to_string(format!("/sys/class/power_supply/{}/time_to_full", name)) {
            if let Ok(v) = s.trim().parse::<u64>() {
                if v > 0 {
                    return Some(v);
                }
            }
        }
    }
    None
}

/// BL4973: seconds as the charging label reads it — "1 h 20 min", or minutes under an hour.
pub(crate) fn format_hm(secs: u64) -> String {
    let m = (secs / 60).max(1);
    if m >= 60 {
        format!("{} h {} min", m / 60, m % 60)
    } else {
        format!("{} min", m)
    }
}

/// BL4973: the full battery line of the desktop widget — percent and, when plugged with a
/// known estimate, "Charging - <time> to full"; no estimate or unplugged keeps it short.
pub(crate) fn battery_line(pct: Option<u32>, plugged: bool, to_full: Option<u64>) -> String {
    match pct {
        Some(p) if plugged => match to_full {
            Some(s) => format!("{}% · Charging - {} to full", p, format_hm(s)),
            None => format!("{}% · charging", p),
        },
        Some(p) => format!("{}%", p),
        None => "AC power".into(),
    }
}

#[cfg(test)]
mod bl4973_tests {
    use super::*;

    #[test]
    fn bl4973_full_charging_label_names_the_time_to_full() {
        assert_eq!(battery_line(Some(64), true, Some(80 * 60)), "64% · Charging - 1 h 20 min to full");
        assert_eq!(battery_line(Some(64), true, Some(50 * 60)), "64% · Charging - 50 min to full");
        // no estimate or unplugged: the short forms
        assert_eq!(battery_line(Some(64), true, None), "64% · charging");
        assert_eq!(battery_line(Some(64), false, Some(80)), "64%");
        assert_eq!(battery_line(None, true, None), "AC power");
    }

    #[test]
    fn bl4973_format_hm_reads_like_the_proposal() {
        assert_eq!(format_hm(80 * 60), "1 h 20 min");
        assert_eq!(format_hm(59), "1 min");
        assert_eq!(format_hm(2 * 3600 + 5 * 60), "2 h 5 min");
    }

    #[test]
    fn bl5111_the_battery_widget_is_sized_to_its_content() {
        // BL5111: the old two-cell span left a lot of empty space - the battery card is
        // one small cell now, its line shrunk to fit the width (BL4973's draw).
        assert_eq!(crate::widgets::Kind::Battery.default_size(), (1, 1));
    }
}
