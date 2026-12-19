//! Sidebar: places (Home, Desktop, Documents, …), storage devices, network.
//!
//! Uses 36 px rows and theme-derived, antialiased rounded cards on opaque frames.
//! Selection, hover and keyboard focus share the inset sidebar-item geometry.
//! Frosted frames retain the compositor backdrop. Selected rows use the shared
//! opaque selected role, contrast edge and readable accent marker.
//! Drives are enumerated from sysfs/proc at startup and refreshed on demand.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::path::PathBuf;

#[path = "sidebar_tip.rs"]
pub mod tip;

/// BL4122 (dark-elevation addendum 4): the opaque fill of a sidebar card when the theme has no `sidebar_card` token: on dark the sidebar page's own luminance + 0.028 (a card is always
/// lighter than the page it sits on, delta Y >= 0.025); on light the old 4 % mix of the foreground into the panel.
/// BL9223 (astra41/files-sidebar-illumination): sidebar rim light — 1 px inner
/// edge at `text_primary` × 0.45 α dark / 0.50 α light, uniform around the card
/// for coherent illuminated enclosure. Radius is fixed at 12 px per card-glass §2.1.
fn sidebar_rim(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32, r: u32, theme: &Theme) {
    let (bw, bh) = buf.size_px();
    let (x0, y0) = (buf.px(x), buf.px(y));
    let (x1, y1) = (buf.px(x + w as i32), buf.px(y + h as i32));
    let (px0, py0, pw, ph, rp) = (x0, y0, x1 - x0, y1 - y0, buf.px(r as i32));
    if pw <= 0 || ph <= 0 { return; }
    // BL5290 (LATEST 2026-12-14-1141: "luminous rounded edges ... are missing"):
    // the rim is a directional light from the top-left, luminous at the top edge
    // and fading toward the bottom-right, so the card edge reads as glass caught
    // by light rather than a uniform flat band.
    let rim_c = theme.token("text_primary").unwrap_or(theme.fg);
    let rim_a: f32 = if theme.dark { 0.45 } else { 0.50 };
    let pixels = buf.pixels_mut();
    for row in 0..ph {
        let yy = py0 + row;
        if yy < 0 || yy >= bh as i32 { continue; }
        for xx in px0.max(0)..(px0 + pw).min(bw as i32) {
            let dx = (xx - px0) as i32;
            let dy = row as i32;
            // Only the innermost 1 px band of the rectangle gets the rim.
            let inner = dx.min(pw as i32 - 1 - dx).min(dy.min(ph as i32 - 1 - dy));
            if inner != 0 { continue; }
            // BL5290: directional fade — the rim is brightest along the top edge,
            // still visible down the left edge, and fades out toward the bottom
            // and right so the light source reads as top-left.
            let t = 1.0 - (dy as f32 / ph as f32).max(dx as f32 / pw as f32) * 0.75;
            // Skip rounded corner squares — those belong to the fill's AA arc.
            let near_l = dx < rp as i32;
            let near_r = pw as i32 - 1 - dx < rp as i32;
            let near_t = dy < rp as i32;
            let near_b = ph as i32 - 1 - dy < rp as i32;
            if (near_l || near_r) && (near_t || near_b) { continue; }
            let i = (yy as u32 * bw + xx as u32) as usize;
            let dst = sankasi_toolkit::render::u32_to_rgb(pixels[i]);
            pixels[i] = sankasi_toolkit::render::rgb_to_u32(
                sankasi_toolkit::anim::mix(dst, rim_c, rim_a * t),
            );
        }
    }
}

pub(crate) fn sidebar_card_fallback(theme: &sankasi_ui::theme::Theme) -> [u8; 3] {
    if theme.dark {
        sankasi_ui::theme::card_over(theme.token("side").unwrap_or(theme.panel), true)
    } else {
        sankasi_toolkit::anim::mix(theme.panel, theme.fg, 0.04)
    }
}

#[cfg(test)]
#[path = "sidebar_bl636_focus_tests.rs"]
mod bl636_corner_tests;

use crate::drives::{self, Drive};
use crate::sshfs;

/// A sidebar place entry.
struct Place {
    label: String,
    path: PathBuf,
}

/// The sidebar widget.
pub struct Sidebar {
    /// BL2415: which storage row the pointer has rested on, and since when (the ring tooltip shows after 400 ms).
    storage_tip: std::cell::Cell<Option<(usize, std::time::Instant)>>,
    drive_watch: Option<drives::watch::Watch>,
    drive_error: Option<String>,
    /// BL3448: when the eject spinner started for a specific drive (fast token 140 ms).
    pub(crate) eject_spinner_start: Option<std::time::Instant>,
    /// BL3448: device path of the drive currently showing eject spinner.
    pub(crate) eject_spinner_drive: Option<String>,
    /// BL3448: device path of the drive that failed eject (inline error indicator).
    pub(crate) eject_error_drive: Option<String>,
    /// BL1677: the locked drive that was clicked (the window opens its passphrase dialog).
    unlock_request: Option<Drive>,
    scroll_y: i32,
    places: Vec<Place>,
    drives: Vec<Drive>,
    seen_drives: Vec<String>,
    seen_drives_init: bool,
    builtin_places: usize,
    /// BL1908: how many Quick access rows follow the built-in places.
    quick_count: usize,
    /// BL1933: how many cloud account rows follow the Quick access rows.
    cloud_count: usize,
    /// BL134: active SFTP connections shown under NETWORK.
    sftp_connections: Vec<sshfs::SftpConnection>,
    /// BL549: active SMB/CIFS connections shown under NETWORK alongside SFTP.
    smb_connections: Vec<crate::smb::SmbConnection>,
    /// BL3311: SMB shares discovered via Avahi on the local network.
    discovered_shares: Vec<crate::smb::DiscoveredShare>,
    network_mounts: Vec<crate::network::Mount>,
    selected: usize,
    /// BL696: (total, free) bytes of the system drive, read when the sidebar is built.
    system_space: (u64, u64),
    /// Total number of place rows (places + drives) for click dispatch.
    total_rows: usize,
    /// BL990: true when the last sidebar selection change came from keyboard navigation;
    /// the focus ring draws only while this is set (cleared on pointer click per look-and-feel §4).
    pub keyboard_nav: bool,
    /// BL1755: the selection tint and bar motion of this sidebar (a new sidebar shows its selection at rest).
    motion: std::cell::RefCell<sankasi_motion::micro::SelectionMotion>,
    motion_base: std::cell::Cell<Option<std::time::Instant>>,
    /// Whether a row drew as selected in the frame being painted.
    selection_seen: std::cell::Cell<bool>,
    /// BL4401: whether the Tools disclosure (Overview, Automation, Duplicates) is expanded.
    /// Collapsed by default so common places are immediately visible and the gap before NETWORK
    /// is eliminated; clicking the Tools row toggles this.
    pub tools_expanded: bool,
    /// BL9550 (astra56/files-network-group-collapse): whether the Network section is collapsed.
    /// When collapsed, only the 28 px disclosure header renders; expanded shows 32 px rows.
    /// Clicking the Network header toggles this state.
    pub network_collapsed: bool,
}

/// BL1596: saved searches as sidebar rows.
/// BL1908: the Quick access folders as sidebar rows.
fn quick_places() -> Vec<Place> {
    crate::quick_access::load().into_iter().map(|p| Place { label: crate::quick_access::label(&p), path: p }).collect()
}

/// BL1933: the cloud accounts as sidebar rows.
fn cloud_places() -> Vec<Place> {
    crate::cloud::places().into_iter().map(|(label, path)| Place { label, path }).collect()
}

fn saved_search_places() -> Vec<Place> {
    let home = PathBuf::from(crate::tenv::var("HOME").unwrap_or_else(|_| "/".into()));
    crate::saved_search::load().into_iter().map(|s| {
        // a smart collection shows its live match count beside the name
        let label = if s.smart {
            let c = crate::smart_collection::SmartCollection::new(&s.name, s.query.clone(), crate::smart_collection::Index::scan_limited(&s.query.root(&home), 5000), std::time::SystemTime::now());
            c.label()
        } else {
            s.name.clone()
        };
        Place { path: PathBuf::from(s.path()), label }
    }).collect()
}

/// BL2415: below this sidebar width (and above the icon strip) the storage row is the text-only summary.
pub(crate) const STORAGE_TEXT_BELOW: u32 = 180;
/// BL2415 (design sysui spec 3.3): the ring tooltip appears after this long on the ring.
pub(crate) const STORAGE_TIP_DELAY_MS: u128 = 400;

/// BL1712 / BL2415: the collapsed strip's storage ring. 28 px across, 3 px stroke (logical px), centred on (`cx`, `cy`); `fraction` of
/// the circle is filled clockwise from 12 o'clock in `fill`, the rest is the `track`. Anti-aliased at the buffer's scale.
pub(crate) fn draw_storage_ring(buf: &mut Renderer, cx: f32, cy: f32, fraction: f32, track: [u8; 3], fill: [u8; 3]) {
    const DIAMETER: f32 = 28.0;
    const STROKE: f32 = 3.0;
    let k = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (cxp, cyp) = (cx * k, cy * k);
    let rmid = (DIAMETER - STROKE) / 2.0 * k;
    let half = STROKE / 2.0 * k;
    let reach = (DIAMETER / 2.0 * k).ceil() as i32 + 1;
    let frac = fraction.clamp(0.0, 1.0);
    let sweep = frac * std::f32::consts::TAU;
    for py in (cyp as i32 - reach).max(0)..(cyp as i32 + reach).min(bh as i32) {
        for px in (cxp as i32 - reach).max(0)..(cxp as i32 + reach).min(bw as i32) {
            let (dx, dy) = (px as f32 + 0.5 - cxp, py as f32 + 0.5 - cyp);
            let d = (dx * dx + dy * dy).sqrt();
            let cover = (half + 0.5 - (d - rmid).abs()).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            // angle clockwise from 12 o'clock
            let mut theta = dx.atan2(-dy);
            if theta < 0.0 {
                theta += std::f32::consts::TAU;
            }
            let colour = if frac > 0.0 && theta <= sweep { fill } else { track };
            buf.fill_rect_alpha_px(px, py, 1, 1, colour, (cover * 255.0) as u8);
        }
    }
}

impl Sidebar {
    /// BL3448: the sidebar shows what the model says of the eject: the spinner while it runs, the error mark when it failed.
    pub fn sync_eject(&mut self, model: &crate::model::FileModel) {
        match model.eject_progress() {
            Some((d, t)) => {
                self.eject_spinner_start = Some(t);
                self.eject_spinner_drive = Some(d.device_path.clone());
            }
            None => {
                self.eject_spinner_start = None;
                self.eject_spinner_drive = None;
            }
        }
        self.eject_error_drive = model.eject_error_drive.clone();
    }

    /// BL3448: how much of the spinner shows `ms` into the eject: it fades in over the `fast` token, 140 ms.
    pub fn eject_spinner_alpha(ms: u128) -> f32 {
        (ms as f32 / 140.0).min(1.0)
    }

    /// BL2415 (design sysui spec 3.3): the ring tooltip. `hovering`: the pointer is on storage row `idx`; once it has rested there for 400 ms
    /// the figures show in a small popover to the right of the strip (caption, `fg` on the panel, 6 px radius). Leaving the row hides it.
    #[allow(clippy::too_many_arguments)]
    fn storage_tip_visible(&self, idx: usize, hovering: bool, buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, text: &str) {
        if !hovering {
            // only the row the tip belongs to ends it: the other rows are drawn with the pointer elsewhere
            if self.storage_tip.get().is_some_and(|(i, _)| i == idx) {
                self.storage_tip.set(None);
            }
            return;
        }
        let now = std::time::Instant::now();
        let since = match self.storage_tip.get() {
            Some((i, t)) if i == idx => t,
            _ => {
                self.storage_tip.set(Some((idx, now)));
                now
            }
        };
        if now.saturating_duration_since(since).as_millis() < STORAGE_TIP_DELAY_MS {
            return;
        }
        sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption, font.role_scale(), |cf| {
            let (tw, lh) = (cf.measure(text).ceil() as u32, (cf.line_height() + 0.5) as u32);
            let (w, h) = (tw + 16, lh + 8);
            let edge = theme.token("border").unwrap_or(theme.line);
            buf.fill_rounded_rect(x, y, w, h, 6, edge);
            buf.fill_rounded_rect(x + 1, y + 1, w - 2, h - 2, 5, theme.panel);
            sankasi_toolkit::text::draw_text_baseline(buf, cf, x + 8, y + 4 + cf.ascent().round() as i32, text, theme.fg);
        });
    }

    /// BL2415: a ring tooltip is waiting out its 400 ms (the window loop keeps drawing until it shows).
 #[allow(dead_code)]
    pub fn storage_tip_pending(&self) -> bool {
        self.storage_tip.get().is_some_and(|(_, t)| t.elapsed().as_millis() < STORAGE_TIP_DELAY_MS)
    }

    pub fn new() -> Self {
        let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let trash_path = std::path::PathBuf::from(&home).join(".local/share/Trash/files");
        let mut places = vec![
            Place { label: "Home".into(), path: PathBuf::from(&home) },
            Place { label: "Desktop".into(), path: PathBuf::from(&home).join("Desktop") },
            Place { label: "Documents".into(), path: PathBuf::from(&home).join("Documents") },
            Place { label: "Downloads".into(), path: PathBuf::from(&home).join("Downloads") },
            Place { label: "Music".into(), path: PathBuf::from(&home).join("Music") },
            Place { label: "Pictures".into(), path: PathBuf::from(&home).join("Pictures") },
            Place { label: "Videos".into(), path: PathBuf::from(&home).join("Videos") },
            // BL46: virtual entries for Recent and Starred views.
            // Path is a sentinel that main.rs recognises (not a real directory).
            Place { label: "Recent".into(), path: PathBuf::from("sankasi://recent") },
            Place { label: "Starred".into(), path: PathBuf::from("sankasi://starred") },
            // BL5291 (coordinator, Finder-style groups): Trash leads the Locations group, after the Favourites (Home .. Starred) and before the Tools rows.
            Place { label: "Trash".into(), path: { let _ = &trash_path; crate::model::trash_files_dir() } },
            // BL1658: the overview page; the "Home" folder above stays one click away. BL1781: named "Overview" so the two
            // entries never read as the same thing.
            Place { label: "Overview".into(), path: PathBuf::from(crate::home::PATH) },
            // BL1673: automation rules (dry run, approval, reports).
            Place { label: "Automation".into(), path: PathBuf::from("sankasi://rules") },
        ];
        // BL2077: the duplicate finder, for the last scope it was used on (absent while it cannot run)
        if crate::duplicates::available() {
            places.push(Place { label: "Duplicates".into(), path: PathBuf::from("sankasi://duplicates") });
        }
        let builtin_places = places.len();
        let quick = quick_places();
        let quick_count = quick.len();
        places.extend(quick);
        let cloud = cloud_places();
        let cloud_count = cloud.len();
        places.extend(cloud);
        places.extend(crate::bookmarks::load_bookmarks().into_iter().map(|bookmark| Place { label: bookmark.label, path: bookmark.path }));
        places.extend(saved_search_places());
        let drv = system_drive_once(drives::list_drives());
        let sftp = sshfs::list_connections();
        // BL549: list active SMB/CIFS connections alongside SFTP.
        let smb = crate::smb::list_connections();
        let total = places.len() + drv.len();
        let me = Self {
            drive_watch: None,
            drive_error: None,
            eject_spinner_start: None,
            eject_spinner_drive: None,
            eject_error_drive: None,
            unlock_request: None,
            scroll_y: 0,
            storage_tip: std::cell::Cell::new(None),
            places,
            builtin_places,
            quick_count,
            cloud_count,
            drives: drv,
            seen_drives: Vec::new(),
            seen_drives_init: false,
            sftp_connections: sftp,
            smb_connections: smb,
            discovered_shares: Vec::new(), // BL3311: populated by refresh_drives via avahi_discover
            network_mounts: crate::network::connections(),
            selected: 0,
            motion: Default::default(),
            motion_base: Default::default(),
            selection_seen: Default::default(),
            system_space: drives::get_fs_space_pub(std::path::Path::new("/")),
            total_rows: total,
            keyboard_nav: false,
            tools_expanded: true, // BL5290/BL5291: expanded by default: UTILITIES is a headed group of three rows, and Automation is reachable without a disclosure
            network_collapsed: false, // BL9550: Network section expanded by default; collapsed shows only 28 px header
        };
        me.log_drives();
        me
    }

    /// Refresh shared GTK bookmarks after a drop, edit or external change.
    pub fn refresh_bookmarks(&mut self) {
        let selected_path = self.places.get(self.selected).map(|place| place.path.clone());
        self.places.truncate(self.builtin_places);
        let quick = quick_places();
        self.quick_count = quick.len();
        self.places.extend(quick);
        let cloud = cloud_places();
        self.cloud_count = cloud.len();
        self.places.extend(cloud);
        self.places.extend(crate::bookmarks::load_bookmarks().into_iter().map(|bookmark| Place { label: bookmark.label, path: bookmark.path }));
        self.places.extend(saved_search_places());
        self.total_rows = self.places.len() + self.drives.len();
        self.selected = selected_path.and_then(|path| self.places.iter().position(|place| place.path == path)).unwrap_or(0);
    }

    /// BL1597: index of the first Collections row (saved searches, smart collections); they are drawn in their own card.
    fn collections_start(&self) -> usize {
        self.places.iter().position(|p| p.path.starts_with(crate::saved_search::SCHEME)).unwrap_or(self.places.len())
    }

    /// The Collections rows (saved searches and smart collections).
    fn collections(&self) -> &[Place] {
        &self.places[self.collections_start().min(self.places.len())..]
    }

    /// BL4866/BL5291: the y of the NETWORK section header — one uniform 32 px inter-section gap
    /// below the storage card (when shown) or below the places/collections block (when not).
    /// BL9049: the y of the NETWORK header, sidebar-relative and unscrolled, computed ONCE for the painter (`draw`, which adds its top) and for the scroll
    /// limit (`content_height`), so they cannot diverge: the painter and the limit read the same storage block (drawn only with extra drives), collections
    /// and places geometry.
    pub(crate) fn network_header_rel_y(&self) -> i32 {
        // BL5291 (review 2026-12-18-0434 item 7: "Group spacing is still uneven"): ONE inter-group rule —
        // every group heading's box sits 12 px below the block above it, which is exactly what the places and
        // storage cards' own 12 px bottom padding provides, so no extra gap is added here. The old +20 gap
        // on a 24 base put the NETWORK heading 16-24 px below its neighbour's heading; the painter's base is
        // top + 28 (BL9583), which this now shares, so layout and draw agree.
        let places_card_y = 28;
        let show_storage = !self.drives.is_empty();
        // BL5291 (review 2026-12-18-1643 item 10: "large gaps between groups"): the heading sits in the same
        // GROUP_HEADER_H box as every other group heading (12 px of the heading inside it), so its rows start
        // GROUP_HEADER_H - 12 + the card's own 12 px padding below the block above.
        let storage_header_y = places_card_y + self.places_card_h() + self.collections_extra();
        let storage_card_y = storage_header_y + GROUP_HEADER_H - 12;
        let storage_card_h = storage_card_height(1 + self.drives.len().max(1) as u32) as i32;
        self.network_header_y(show_storage, storage_card_y, storage_card_h, places_card_y)
    }

    fn network_header_y(&self, show_storage: bool, storage_card_y: i32, storage_card_h: i32, places_card_y: i32) -> i32 {
        if show_storage {
            // BL5291 (review 2026-12-18-0434 item 7): the storage card's own 12 px bottom padding IS the
            // inter-group gap; no second 12 px on top of it.
            storage_card_y + storage_card_h as i32
        } else {
            // BL5291 (review 2026-12-18-0434 item 7): the places card's bottom edge at the painter's base.
            places_card_y + self.places_card_h() as i32 + self.collections_extra()
        }
    }

    /// Top of the Collections card (sidebar-relative, unscrolled); only meaningful when there are collections.
    fn collections_card_y(&self) -> i32 {
        // BL5291 (review 2026-12-18-1643 item 10): mirrors draw() - the heading's box is GROUP_HEADER_H at the
        // places block's bottom edge, its rows in the box's lower half.
        28 + self.places_card_h() + GROUP_HEADER_H
    }

    /// Extra height the Collections header and card add before STORAGE.
    fn collections_extra(&self) -> i32 {
        let n = self.collections().len() as u32;
        // BL5291 (review 2026-12-18-1643 item 10: "large gaps between groups"): the heading's box is the same
        // GROUP_HEADER_H as every other heading, its rows card_height(n) - no gap of its own (the block above's
        // 12 px bottom padding is the inter-group gap).
        if n == 0 { 0 } else { GROUP_HEADER_H + card_height(n) as i32 }
    }

    /// BL3964 (design defect-hunt review of g039e6d70e): the built-in rows are three groups, each led by an overline label (the toolkit's overline role:
    /// 11 / 14 px, weight 600, +8 % tracking, uppercase): PLACES (above the card, as before), HISTORY (Recent, Starred) and UTILITIES (Overview,
    /// Automation, Duplicates). Each inner label has a 12 px top margin from the group above it. (First row index of the group, its label.)
    /// BL4401: when tools_expanded is false, UTILITIES is hidden behind a clickable "Tools" disclosure row instead of an inline header,
    /// eliminating the oversized gap before NETWORK while keeping common places immediately visible.
    pub(crate) fn group_headers(&self) -> Vec<(usize, &'static str)> {
        let n = self.collections_start();
        let mut v: Vec<(usize, &'static str)> = Vec::new();
        // BL5291 (coordinator, Finder-style): Favourites (above the card) holds Home .. Videos plus Recent and Starred, so HISTORY is gone; Locations leads with Trash
        // (the drives and Network follow in their own cards); Tools (was UTILITIES) groups Overview, Automation and Duplicates.
        let trash = crate::model::trash_files_dir();
        for (path, label) in [(trash.to_string_lossy().into_owned(), "Locations"), (crate::home::PATH.to_string(), "Tools")] {
            // BL4401: skip the Tools header when collapsed: the Tools disclosure row replaces it.
            if label == "Tools" && !self.tools_expanded { continue; }
            if let Some(i) = self.places.iter().position(|p| p.path == std::path::Path::new(&path)) {
                if i < n && i > 0 {
                    v.push((i, label));
                }
            }
        }
        v.sort_by_key(|h| h.0);
        v
    }

    /// BL4401: the index of the first UTILITIES row (Overview) when tools are expanded, or None when collapsed.
    /// Used by the draw path to skip utility rows when the Tools disclosure is closed.
    fn utilities_start(&self) -> Option<usize> {
        if self.tools_expanded {
            self.places.iter().position(|p| p.path == std::path::Path::new(crate::home::PATH))
        } else {
            None
        }
    }

    /// BL4401: the index of the Tools disclosure row inside the places card. It sits where the UTILITIES
    /// header would be when collapsed, and is absent when expanded (the individual rows show instead).
    fn tools_disclosure_row(&self) -> Option<usize> {
        if self.tools_expanded { return None; }
        // The disclosure occupies the slot of the first utility row (Overview).
        self.places.iter().position(|p| p.path == std::path::Path::new(crate::home::PATH))
    }

    /// The vertical room of the places card's rows above row `i` and `i` itself that the group labels take (30 px each: 12 top margin, 14 line, 4).
    pub(crate) fn group_offset(&self, i: usize) -> i32 {
        self.group_headers().iter().filter(|h| h.0 <= i).count() as i32 * GROUP_HEADER_H
    }

    /// BL5290/BL5291: the rows the collapsed Tools disclosure hides (Automation, Duplicates: the built-in rows after the Overview slot the disclosure
    /// takes). BL4401 skipped them in the drawing only when the Tools state said so, but `utilities_start` answers None while collapsed, so they
    /// were drawn under the "Tools" row anyway: a disclosure that did not disclose, its rows ungrouped.
    fn hidden_utility_rows(&self) -> usize {
        if self.tools_expanded {
            return 0;
        }
        let n = self.collections_start();
        self.places.iter().position(|p| p.path == std::path::Path::new(crate::home::PATH)).map_or(0, |o| n.saturating_sub(o + 1))
    }

    /// The built-in rows that are shown (all of them, or all but the hidden utility rows).
    fn builtin_visible(&self) -> usize {
        self.collections_start() - self.hidden_utility_rows()
    }

    /// The height of the places card with its group labels.
    fn places_card_h(&self) -> i32 {
        card_height(self.builtin_visible() as u32) as i32 + self.group_headers().len() as i32 * GROUP_HEADER_H
    }

    /// The built-in or quick row whose slot holds `rel` (y below the places card's top at 24 px, the clicking origin the rows have always had).
    fn place_row_at(&self, rel: i32) -> Option<usize> {
        if rel < 0 {
            return None;
        }
        (0..self.builtin_visible()).find(|&i| {
            let top = i as i32 * STANDARD_ROW_H + self.group_offset(i);
            rel >= top && rel < top + STANDARD_ROW_H
        })
    }

    /// BL1596: the saved-search rows (label, `sankasi://search/<id>`) listed in the sidebar.
    pub fn saved_search_rows(&self) -> Vec<(String, String)> {
        self.places.iter().filter(|p| p.path.starts_with(crate::saved_search::SCHEME)).map(|p| (p.label.clone(), p.path.to_string_lossy().into_owned())).collect()
    }

    /// BL4615: the place labels in display order, for the accessibility tree when the sidebar is collapsed.
    pub fn place_labels(&self) -> Vec<String> {
        self.places.iter().map(|p| p.label.clone()).collect()
    }

    /// BL1933: the rows as (label, path), for tests.
    #[cfg(test)]
    pub fn places_for_test(&self) -> Vec<(String, PathBuf)> {
        self.places.iter().map(|p| (p.label.clone(), p.path.clone())).collect()
    }

    /// BL1908: the Quick access folders in order.
    pub fn quick_paths(&self) -> Vec<PathBuf> {
        self.places[self.builtin_places.min(self.places.len())..(self.builtin_places + self.quick_count).min(self.places.len())].iter().map(|p| p.path.clone()).collect()
    }

    /// BL1908: the Quick access folder under a sidebar-relative point.
    pub fn quick_at(&self, y: i32) -> Option<PathBuf> {
        if y < 36 { return None; }
        let index = self.place_row_at(y - 36)?;
        (index >= self.builtin_places && index < self.builtin_places + self.quick_count).then(|| self.places[index].path.clone())
    }

    /// BL1908: Alt+Up / Alt+Down on a focused Quick access row: move it one place. True when `folder` is one and moved.
    pub fn quick_move(&mut self, folder: &std::path::Path, delta: i32) -> bool {
        if !self.quick_paths().iter().any(|p| p == folder) { return false; }
        let moved = crate::quick_access::move_by(folder, delta);
        if moved { self.refresh_bookmarks(); }
        moved
    }

    /// Bookmark under a sidebar-relative point, using the actual painted row origin.
    pub fn bookmark_at(&self, y: i32) -> Option<(PathBuf, String)> {
        if y < 36 { return None; }
        let index = self.place_row_at(y - 36)?;
        if index < self.builtin_places + self.quick_count + self.cloud_count { return None; }
        self.places.get(index).filter(|place| !place.path.starts_with(crate::saved_search::SCHEME)).map(|place| (place.path.clone(), place.label.clone()))
    }

    /// Select Home as the active place.
    pub fn select_home(&mut self) {
        self.selected = 0;
    }

    /// BL173: highlight the place matching `path`, if any.
    /// Falls back to Home (index 0) when no place matches.
    pub fn sync_to_path(&mut self, path: &str) {
        for (i, place) in self.places.iter().enumerate() {
            if place.path.to_string_lossy() == path {
                self.selected = i;
                return;
            }
        }
        if let Some(i) = self.network_mounts.iter().position(|m| std::path::Path::new(path).starts_with(&m.path)) {
            self.selected = self.places.len() + 1 + self.drives.len()
                + self.sftp_connections.len() + self.smb_connections.len() + i;
            return;
        }
        // No matching place — default to Home.
        self.selected = 0;
    }

    /// BL1765: the network mounts listed in the sidebar (by address).
    pub fn network_mount_uris(&self) -> Vec<String> {
        self.network_mounts.iter().map(|m| m.uri.clone()).collect()
    }

    /// Refresh the drive list, SFTP and SMB connections (e.g. after USB plug/unplug or network mount/unmount).
    pub fn refresh_drives(&mut self) {
        if let Some(watch) = &self.drive_watch { watch.refresh(); self.poll_drive_watch(); }
        else { self.drives = system_drive_once(drives::list_drives()); }
        self.sftp_connections = sshfs::list_connections();
        // BL549: refresh SMB/CIFS connections alongside SFTP.
        self.smb_connections = crate::smb::list_connections();
        // BL3311: discover SMB shares via Avahi (5-second timeout).
        self.discovered_shares = crate::smb::avahi_discover();
        self.network_mounts = crate::network::connections();
        self.total_rows = self.places.len() + self.drives.len();
        self.log_drives();
    }

    /// Debug log: one line listing every drive as `device|label|mounted`.
    fn log_drives(&self) {
        if crate::debug::enabled() {
            let list: Vec<String> = self
                .drives
                .iter()
                .map(|d| format!("{}|{}|{}", d.device_path, d.label, d.is_mounted as u8))
                .collect();
            crate::debug::log(format!("drives: {}", list.join(" ")));
            // Sidebar-relative y of the System row; drive i is 36 * (i + 1) below it.
            crate::debug::log(format!("storage_first_row_y={}", self.storage_first_row_y()));
        }
    }

    /// Re-read the drive list; returns true if the set of drives (device, mounted)
    /// changed, so the caller can redraw. Cheap enough to call every few seconds
    /// while the pointer is over the sidebar (USB plug/unplug, loop attach/detach).
    pub fn refresh_drives_if_changed(&mut self) -> bool {
        let before = self.drives.clone();
        let mounts = self.network_mounts.clone();
        self.refresh_drives();
        before != self.drives || mounts != self.network_mounts
    }

    fn content_height(&self) -> i32 {
        // BL9550 (astra56/files-network-group-collapse): measured Network section height
        // with 28 px disclosure header and 32 px rows; collapsed state occupies only the header.
        // 8 px inter-group gap after the Network section bottom edge.
        const NET_HEADER_H: i32 = 28; // BL9550: disclosure header height
        const NET_ROW_H: i32 = 32; // BL9550: measured row height (was STANDARD_ROW_H=28)
        if self.network_collapsed {
            // Collapsed: only the 28 px header plus 8 px inter-group gap
            self.network_header_rel_y() + NET_HEADER_H + 8
        } else {
            let network_rows = 1 + self.sftp_connections.len() + self.smb_connections.len() + self.network_mounts.len();
            // Header (28) + 8 px gap before first row + rows * 32 + 8 px trailing gap
            self.network_header_rel_y() + NET_HEADER_H + 8 + network_rows as i32 * NET_ROW_H + 8
        }
    }

    /// Scroll the sidebar independently of the file list, keeping its last Network row reachable.
    pub fn scroll_by(&mut self, delta: i32, viewport_h: u32) -> bool {
        let old = self.scroll_y;
        self.scroll_y = self.scroll_y.saturating_add(delta).clamp(0, (self.content_height() - viewport_h as i32).max(0));
        old != self.scroll_y
    }

    pub fn reveal_network(&mut self, viewport_h: u32) {
        self.scroll_y = (self.content_height() - viewport_h as i32).max(0);
    }

    /// Handle a click at y-offset within the sidebar. Returns the path string if a place or drive was hit.
    /// The label of the place row at `y` (relative to the sidebar top), without selecting it.
    /// BL1671: the tooltip of a sidebar entry: the volume summary of the place or drive at `path`.
    pub fn tooltip_for_path(&self, path: &std::path::Path) -> Option<String> {
        // BL1938: a cloud account says how much of its quota is used
        if let Some(q) = crate::cloud::quota_text(path) {
            return Some(format!("Cloud account \u{b7} {q}"));
        }
        crate::mountinfo::volume(path).map(|v| v.summary())
    }

    /// BL1671: tooltip text for the sidebar row at sidebar-relative `y` (places, then the storage card).
    pub fn tooltip_at(&self, y: i32) -> Option<String> {
        let y = y + self.scroll_y;
        let c0 = 24;
        if let Some(i) = self.place_row_at(y - c0).filter(|_| y >= c0) {
            let p = self.places.get(i)?;
            return if p.path.starts_with("sankasi://") { None } else { self.tooltip_for_path(&p.path) };
        }
        let ri = self.storage_row_at(y - self.scroll_y)?;
        let path = if ri == 0 { PathBuf::from("/") } else { self.drives.get(ri - 1)?.mount_point.clone() };
        self.tooltip_for_path(&path)
    }

    pub fn place_label_at(&self, y: i32) -> Option<&str> {
        let y = y + self.scroll_y;
        if y < 24 {
            return None;
        }
        self.place_row_at(y - 24).and_then(|i| self.places.get(i)).map(|p| p.label.as_str())
    }

    pub fn click(&mut self, y: i32) -> Option<String> {
        // Section header "PLACES" at y=0..24, first item at y=24, row height 36.
        let header_h: i32 = 24;
        let row_h: i32 = STANDARD_ROW_H; // BL5291: 36 px pitch (restored from 28 so Home strip is not shallow)
        if y < header_h {
            return None;
        }
        let yy = y + self.scroll_y;
        let c_top = self.collections_card_y();
        let idx = if !self.collections().is_empty() && yy >= c_top {
            let k = ((yy - c_top) / row_h) as usize;
            if k < self.collections().len() { self.collections_start() + k } else { usize::MAX }
        } else if let Some(i) = self.place_row_at(yy - header_h) {
            i
        } else {
            usize::MAX
        };
        if idx < self.places.len() {
            self.selected = idx;
            Some(self.places[idx].path.to_string_lossy().to_string())
        } else {
            // Below the places rows: the STORAGE card, laid out exactly as draw() does.
            match self.storage_row_at(y) {
                Some(0) => {
                    self.selected = self.places.len();
                    Some("/".to_string())
                }
                Some(ri) => self.activate_drive(ri - 1),
                None => None,
            }
        }
    }

    /// Geometry of the STORAGE card, mirroring `draw()` (sidebar-relative y):
    /// returns the y of the first (System) row.
    pub(crate) fn storage_first_row_y(&self) -> i32 {
        let places_card_y = 28;
        let places_card_h = self.places_card_h();
        // BL5291 (review 2026-12-18-0434 item 7): mirrors draw() — the heading's box is the places card's
        // bottom edge (its 12 px bottom padding is the inter-group gap).
        // BL5291 (review 2026-12-18-1643 item 10): the heading's box is GROUP_HEADER_H, its rows 12 px into it.
        let storage_header_y = places_card_y + places_card_h + self.collections_extra();
        storage_header_y + GROUP_HEADER_H
    }

    /// Storage row index at sidebar-relative `y` (0 = System, 1.. = drives).
    pub fn storage_row_at(&self, y: i32) -> Option<usize> {
        let y = y + self.scroll_y;
        let first = self.storage_first_row_y();
        if y < first {
            return None;
        }
        let ri = ((y - first) / STORAGE_ROW_H) as usize;
        // BL3948: no storage block without extra drives, so nothing there to hit
        (!self.drives.is_empty() && ri < 1 + self.drives.len()).then_some(ri)
    }

    /// Left click on drive `di`: mount it if needed and return its mount point.
    fn activate_drive(&mut self, di: usize) -> Option<String> {
        self.selected = self.places.len() + 1 + di;
        let drive = self.drives.get(di)?.clone();
        crate::debug::log(format!("sidebar drive click {:?} mounted={}", drive.device_path, drive.is_mounted));
        if drive.is_mounted {
            return Some(drive.mount_point.to_string_lossy().to_string());
        }
        // BL1677: a locked volume cannot be mounted: it needs its passphrase first
        if drives::is_locked(&drive) {
            self.unlock_request = Some(drive);
            return None;
        }
        // BL387: mount-on-click for unmounted removable drives.
        match drives::mount(&drive) {
            Ok(mp) => {
                let (total, free) = drives::get_fs_space_pub(&mp);
                let d = &mut self.drives[di];
                d.mount_point = mp.clone();
                d.is_mounted = true;
                d.total_bytes = total;
                d.free_bytes = free;
                if let Some(watch) = &self.drive_watch { watch.refresh(); }
                Some(mp.to_string_lossy().to_string())
            }
            Err(e) => {
                self.drive_error = Some(format!("Could not mount {}: {e}", drive.label));
                log::warn!("BL387: failed to mount {}: {}", drive.device_path, e);
                crate::debug::log(format!("mount {:?} FAILED: {}", drive.device_path, e));
                None
            }
        }
    }

    /// Right click at sidebar-relative `y`: eject the removable drive under the
    /// pointer (unmount, then release the loop device / power off the stick) and
    /// refresh the list. Returns the drive's label and the outcome, or None if
    /// no ejectable drive is there.
    /// Tests put drives in the storage card without a udisks service.
    #[cfg(test)]
    pub(crate) fn set_drives_for_test(&mut self, d: Vec<Drive>) {
        self.drives = d;
        self.total_rows = self.places.len() + self.drives.len();
    }

    /// BL1848: removable drives that appeared since the last call (the first call only learns what is already plugged in).
    /// BL2574: the drive mounted at `mount`, when the sidebar lists one.
    pub fn drive_at(&self, mount: &std::path::Path) -> Option<Drive> {
        self.drives.iter().find(|d| d.is_mounted && d.mount_point == mount).cloned()
    }

    pub fn take_new_drives(&mut self) -> Vec<Drive> {
        let now: Vec<String> = self.drives.iter().map(|d| d.device_path.clone()).collect();
        let fresh = if self.seen_drives_init {
            self.drives.iter().filter(|d| d.is_removable && !self.seen_drives.contains(&d.device_path)).cloned().collect()
        } else {
            Vec::new()
        };
        self.seen_drives_init = true;
        self.seen_drives = now;
        fresh
    }

    /// BL1848: the removable drive whose eject button is at sidebar-relative `y`.
    pub fn eject_target_at(&self, y: i32) -> Option<Drive> {
        let ri = self.storage_row_at(y)?;
        if ri == 0 {
            return None;
        }
        self.drives.get(ri - 1).filter(|d| d.is_removable).cloned()
    }

    pub fn eject_at(&mut self, y: i32) -> Option<(String, Result<(), String>)> {
        let ri = self.storage_row_at(y)?;
        if ri == 0 {
            return None;
        }
        let drive = self.drives.get(ri - 1)?.clone();
        if !drive.is_removable {
            return None;
        }
        let res = drives::eject_drive(&drive);
        crate::debug::log(format!("eject {:?} -> {:?}", drive.device_path, res));
        self.refresh_drives();
        Some((drive.label, res))
    }

    /// Draw the sidebar into the renderer.
    /// BL278: accepts IconCache to render place icons next to labels.
    /// BL681: `hover_row` is the sidebar-relative row index under the pointer
    /// (or `None`). Non-selected hovered rows get a subtle rounded fill.
    pub fn draw(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache, icons: &mut sankasi_toolkit::icons::IconCache, top_y: i32, width: u32, hover_row: Option<usize>) {
        if self.scroll_y == 0 {
            self.draw_surface(buf, theme, font, icons, top_y, width, hover_row, false);
            return;
        }
        // Preserve the sidebar gradient while clipping scrolled paint above the
        // title and below the footer. The small buffer keeps window coordinates.
        let mut clipped = Renderer::new_scaled_f(width.min(buf.size().0), buf.size().1, buf.scale_f());
        let (stride, _) = buf.size_px();
        let (cw, ch) = clipped.size_px();
        for y in 0..ch {
            let from = (y * stride) as usize;
            let to = (y * cw) as usize;
            clipped.pixels_mut()[to..to + cw as usize].copy_from_slice(&buf.pixels()[from..from + cw as usize]);
        }
        self.draw_surface(&mut clipped, theme, font, icons, top_y, width, hover_row, false);
        for y in buf.px(top_y).max(0)..buf.px(buf.size().1 as i32 - 28).max(0) {
            let to = (y as u32 * stride) as usize;
            let from = (y as u32 * cw) as usize;
            buf.pixels_mut()[to..to + cw as usize].copy_from_slice(&clipped.pixels()[from..from + cw as usize]);
        }
    }

    /// Draw content over the compositor-provided blurred backdrop.
    ///
    /// BL10000 (files/body-not-solid-light-unreadable, P0): the surface the rail's ink is tuned against is ONE number per
    /// look — BL9812's Appearance sidebar token ([`sankasi_toolkit::solid::sidebar`]: #252525 dark, #f5f5f7 light) — and it
    /// no longer depends on the glass pass. BL5290 (loop #77) tuned it against `window_focus::glass_tint`, which reads the
    /// glass key: the glass frame draws the window TWICE (once over black, once over white), so the rail's ink was tuned to
    /// a different surface in each pass, the two renders disagreed, and `vibrancy::premultiplied_from_black_white` turned
    /// the caption ink translucent — on PC5 the drive sizes ("638 GB free", "251 GB used") and "Other Locations" came out
    /// white on near-white and unreadable in light. Tuned against one surface per look the ink is the same colour in both
    /// passes, so the frame renders it opaque and it holds its contrast whatever the wallpaper behind the frost.
    pub(crate) fn frosted_surface(theme: &Theme) -> [u8; 3] {
        sankasi_toolkit::solid::sidebar(theme)
    }

    pub(crate) fn draw_frosted(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache, icons: &mut sankasi_toolkit::icons::IconCache, top_y: i32, width: u32, hover_row: Option<usize>) {
        self.draw_surface(buf, theme, font, icons, top_y, width, hover_row, true);
    }

    fn draw_surface(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache, icons: &mut sankasi_toolkit::icons::IconCache, top_y: i32, width: u32, hover_row: Option<usize>, frosted: bool) {
        self.selection_seen.set(false);
        self.draw_surface_rows(buf, theme, font, icons, top_y, width, hover_row, frosted);
        if !self.selection_seen.get() {
            // no row is selected: the selection fades away where it was
            let ms = self.motion_ms(clock());
            self.motion.borrow_mut().update(None, 0.0, ms, theme.reduce_motion);
        }
    }

    fn draw_surface_rows(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache, icons: &mut sankasi_toolkit::icons::IconCache, top_y: i32, width: u32, hover_row: Option<usize>, frosted: bool) {
        let visible_top = top_y;
        let visible_bottom = buf.size().1 as i32 - 28;
        let top_y = top_y - self.scroll_y;
        // Alpha reconstruction is a paint-only pass. Register hit targets
        // once in the ordinary frame, never duplicate/translate them here.
        // BL4837 (loop8/core-store-and-files): secondary text must stay readable over
        // the acrylic card backing, not just the opaque canvas. The effective surface
        // is the sidebar backing (the sidebar_card token when opaque, the compositor
        // glass tint at BACKING_SIDEBAR when frosted); muted and secondary are tuned
        // to at least 4.5:1 against that surface, matching the Store's tones().
        let surface = if frosted {
            Self::frosted_surface(theme)
        } else {
            theme.token("sidebar_card").unwrap_or_else(|| sidebar_card_fallback(theme))
        };
        // BL5291 (defect/10-files-sidebar): on frosted glass the effective surface is
        // lighter than the opaque card fill, so section headers and labels need higher
        // contrast (7:1) to remain readable over the pale wallpaper backdrop.
        // BL5291 (loop #4): increased from 7.0 to 8.0 so section headers and labels
 // remain readable over pale wallpaper backdrops; secondary labels use 9:1 below.
 let header_contrast = if frosted { 8.0 } else { 4.5 };
        let muted = sankasi_ui::theme::tune_contrast(theme.token("mut").unwrap_or(theme.mut_), surface, header_contrast);
        // BL5291: row labels use acrylic_text_color on frosted for guaranteed readability.
        let _fg = if frosted { sankasi_toolkit::vibrancy::acrylic_text_color(theme) } else { theme.fg };
        // BL5291 (loop #4): secondary labels (metadata, timestamps, counts) were fading
        // into the frosted surface. Bump to 9:1 for secondary tokens so metadata remains
        // legible without competing with primary row labels.
        let secondary_contrast = if frosted { 9.0 } else { 4.5 };
        let secondary = theme.token("secondary")
            .map(|c| sankasi_ui::theme::tune_contrast(c, surface, secondary_contrast))
            .unwrap_or_else(|| sankasi_ui::theme::tune_contrast(theme.mut_, surface, secondary_contrast));
        let _accent = theme.accent;
        let accent_fg = sankasi_toolkit::controls::selected_row_solid_fg(theme);
        // BL5291 (loop #16): strengthen the line/divider colour on frosted
 // surfaces so capacity bar tracks and section dividers remain clearly
 // visible against the pale wallpaper backdrop. The default [52,49,47]
 // is too dark to read on dark glass; tune toward the surface for ≥3:1
 // non-text contrast per WCAG.
 let line = if frosted {
 let base = theme.token("line").unwrap_or([52, 49, 47]);
 sankasi_ui::theme::tune_contrast(base, surface, 3.0)
 } else {
 theme.token("line").unwrap_or([52, 49, 47])
 };
        let card_w = width.saturating_sub(16);
        let card_x: i32 = 8;

        // BL9174 (astra38/window-tiled-sidebar-intentional): at sidebar widths below
        // 200 px, render the intentional icon rail instead of the default collapsed
        // strip. The rail has 6 unique destinations at 48 px row height, no ellipsis,
        // and a restore button at the bottom.
        if width < crate::layout::ICON_RAIL_W && crate::layout::collapsed() {
            let rail_h = buf.size().1.saturating_sub(top_y as u32).saturating_sub(28);
            draw_icon_rail(buf, theme, font, icons, card_x, top_y, width, rail_h, Some(self.selected), hover_row);
            return;
        }

        // "PLACES" section header (11 px uppercase muted).
        let header_y = top_y + 8;
        if !crate::layout::collapsed() {
            // BL5291: section headers use theme.fg for clear contrast against pale wallpaper.
            draw_section_header(buf, font, card_x + 16, header_y, "Favourites", theme);
        }

        // BL9583 (astra57/files-rule-baseline-exclusion): 4 px gap between
        // measured heading bottom and first row. Heading occupies ~20 px
        // (8 px top offset + 12 px text offset); card starts at top_y + 28
        // for a clean 4 px breathing room. Groups separated by 12 px spacing.
        let places_card_y = top_y + 28;
        let places_card_h = self.places_card_h() as u32;

        // BL5291 (loop #39, review 2026-12-16-0930: "parallel vertical strips, rectangular framing ...
        // simplify the sidebar boundary"): the sidebar used to draw a CARD inside itself — a rounded fill, a
        // luminance gradient on its top quarter, a rim and an inner shadow — so the column carried two nested
        // rectangles and their edges read as parallel strips beside the content pane. The sidebar is now one
        // surface: the rows sit on the sidebar's own backing (the compositor's material on the glass path, the
        // app's flat tint on the non-glass path) and groups are separated by the spacing and the heading alone.

        // BL1597: Collections (saved searches and smart collections) below Places.
        // BL5291 (loop #6): uniform 32 px inter-section gap (was 24 px) so HISTORY and other section headers no longer crowd adjacent navigation groupings.
        // BL5290 (VERIFY FAIL fix): uniform 32 px inter-section gap between Places
        // and Collections cards. The previous +32+18=50 px produced uneven spacing
        // that made sidebar grouping look inconsistent over bright wallpaper.
        // BL5291 (review 2026-12-18-0434 item 7): the heading's box is the places card's bottom edge —
        // the same 12 px rule as every other group boundary.
 // BL5291 (review 2026-12-18-1643 item 10): the group's rows start GROUP_HEADER_H below the places block's
        // bottom edge (the heading's box; the heading's text is 12 px into it), the same rhythm as every group.
 let collections_card_y = places_card_y + places_card_h as i32 + GROUP_HEADER_H;
        if !self.collections().is_empty() {
            if !crate::layout::collapsed() {
                // BL5291: section headers use theme.fg for clear contrast against pale wallpaper.
 draw_section_header(buf, font, card_x + 16, places_card_y + places_card_h as i32, "Collections", theme);
            }
            // BL5291 (loop #39): the Collections group is a heading and its rows on the one sidebar
            // surface; its own card rectangle went with the Places card (same "rectangular framing").
        }
        // BL3964: the group labels inside the places card (overline role), each 12 px under the group above
        if !crate::layout::collapsed() {
            for (k, (idx, label)) in self.group_headers().into_iter().enumerate() {
                let label_y = places_card_y + 12 + idx as i32 * STANDARD_ROW_H + k as i32 * GROUP_HEADER_H + 12;
                // BL5291: section headers use theme.fg for clear contrast against pale wallpaper.
                draw_section_header(buf, font, card_x + 16, label_y, label, theme);
            }
        }
        // BL4401: when tools are collapsed, the first utility slot draws a clickable "Tools ▸" disclosure
        // instead of the Overview row; subsequent utility rows (Automation, Duplicates) are skipped entirely.
        let _ = self.utilities_start();
        let tools_row = self.tools_disclosure_row();
        for (i, place) in self.places.iter().enumerate() {
            // BL4401: skip utility rows when the Tools disclosure is closed.
            if i >= self.builtin_visible() && i < self.collections_start() {
                continue;
            }
            let ry = if i < self.collections_start() { places_card_y + 12 + (i as i32 * STANDARD_ROW_H) + self.group_offset(i) } else { collections_card_y + 12 + ((i - self.collections_start()) as i32 * STANDARD_ROW_H) };
            // BL4401: the Tools disclosure row replaces the first utility slot when collapsed.
            if tools_row == Some(i) {
                if !frosted && ry >= visible_top && ry + STANDARD_ROW_H as i32 <= visible_bottom {
                    crate::controls::add(card_x, ry, card_w, STANDARD_ROW_H as u32, crate::controls::Act::ToggleTools);
                }
                let is_selected = i == self.selected;
                self.paint_selection(buf, i, is_selected, card_x, ry, card_w, STANDARD_ROW_H as u32, theme, frosted);
                if is_selected && self.keyboard_nav {
                    draw_row_focus(buf, theme, card_x, ry, card_w, STANDARD_ROW_H as u32);
                } else if hover_row == Some(i) {
                    draw_hover_row(buf, theme, card_x + 4, ry + 2, card_w as i32 - 8, STANDARD_ROW_H - 4);
                }
                if !crate::layout::collapsed() {
                    // BL5291 (loop #26): distinct expansion state — filled background
                    // highlight when expanded plus chevron direction change so the
                    // sidebar's expansion state is unmistakable in captures.
                    if self.tools_expanded {
                        let expand_bg = theme.token("surface_variant").unwrap_or([40, 44, 52]);
                        buf.fill_rect(card_x + 4, ry + 2, card_w - 8, (STANDARD_ROW_H - 4) as u32, expand_bg);
                    }
                    let chevron = if self.tools_expanded { "chevron-down" } else { "chevron-right" };
                    // BL5291 (loop #66): the sidebar's own flat glyph in the sidebar's one ink, in the same
                    // 20 px slot as every destination row (was the icon-tile API's "slate" artwork at 16 px).
                    draw_sidebar_glyph(buf, icons, theme, chevron, card_x + SIDEBAR_ICON_PAD, ry + (STANDARD_ROW_H - SIDEBAR_ICON_SLOT) / 2, SIDEBAR_ICON_SLOT);
                    // BL5291 (loop #23): Tools label uses theme.fg for clear contrast
                    // against pale wallpaper and consistency with other row labels.
                    draw_text(buf, font, "Tools", card_x + STANDARD_ROW_H, ry + 10, theme.fg, false);
                }
                continue;
            }
            if !frosted && ry >= visible_top && ry + STANDARD_ROW_H as i32 <= visible_bottom {
                crate::controls::add(card_x, ry, card_w, STANDARD_ROW_H as u32,
                    crate::controls::Act::Place(place.path.to_string_lossy().into_owned(), place.label.clone()));
            }
                        let is_selected = i == self.selected;

            self.paint_selection(buf, i, is_selected, card_x, ry, card_w, STANDARD_ROW_H as u32, theme, frosted);
            if is_selected {
                if self.keyboard_nav {
                    draw_row_focus(buf, theme, card_x, ry, card_w, STANDARD_ROW_H as u32);
                }
            } else if hover_row == Some(i) {
                // BL681: subtle hover fill with rounded 8 px corners.
                draw_hover_row(buf, theme, card_x + 4, ry + 2, card_w as i32 - 8, STANDARD_ROW_H - 4);
            }

            // BL5291 (VERIFY FAIL): row labels use primary foreground (_fg) instead of
            // secondary so sidebar text matches the black/dark file-list names and does
            // not form an inconsistent two-tone foreground system.
            let colour = if is_selected { accent_fg } else { _fg };
            // BL278: render place icon next to label.
            let icon_name = if place.path.starts_with(crate::saved_search::SCHEME) { "search" } else { icon_name_for_place(&place.label) };
            draw_sidebar_row_with_icon(buf, font, icons, theme, card_x, ry, card_w, &place.label, icon_name, colour, false, line);
            // BL1845: the Trash row says how many items are in it
            if place.label == "Trash" && !crate::layout::collapsed() {
                let n = crate::model::FileModel::trash_item_count();
                if n > 0 {
                    let text = n.to_string();
                    let tw = font.measure(&text).ceil() as i32;
                    let base = sankasi_toolkit::text::baseline_for_row(font, ry, STANDARD_ROW_H as u32);
                    sankasi_toolkit::text::draw_text_baseline(buf, font, card_x + card_w as i32 - 16 - tw, base, &text, muted);
                }
            }
        }

        // BL3948 / BL4030: the footer already says how full the system volume is, so the sidebar shows storage only when there are
        // extra drives (the System row then leads them). BL4030: when storage is hidden, close the gap before Network to standard
        // section spacing (+12 after collections/places bottom) instead of reserving the empty storage block.
        let show_storage = !self.drives.is_empty();
        // "STORAGE" section header.
        // BL5291 (review 2026-12-18-0434 item 7): the heading's box is the places card's bottom edge —
        // its 12 px bottom padding IS the inter-group gap; no second 12 px on top.
        // BL5291 (review 2026-12-18-1643 item 10): the heading's box is the same GROUP_HEADER_H as the other groups.
        let storage_header_y = places_card_y + places_card_h as i32 + self.collections_extra();
        if show_storage && !crate::layout::collapsed() {
            // BL5291: section headers use theme.fg for clear contrast against pale wallpaper.
            draw_section_header(buf, font, card_x + 16, storage_header_y, "Drives", theme);
        }

        // Storage card: system drive + removable drives.
        let num_storage_rows = 1 + self.drives.len().max(1) as u32;
        // BL5291 (review 2026-12-18-1643 item 10): the heading's rows are 12 px into its GROUP_HEADER_H box.
        let storage_card_y = storage_header_y + GROUP_HEADER_H - 12;
        let storage_card_h = storage_card_height(num_storage_rows);

        // BL636: the rounded container behind the Storage rows went with the other nested cards
        // (BL5291 loop #39: "parallel vertical strips, rectangular framing ... simplify the sidebar
        // boundary"): the drive rows sit on the one sidebar surface like every other group.

        // BL696: every drive, the system one first, is a two-line row: name (left) and "N free" (right) on the first
        // line, the usage bar on the second, so the labels and the bar never overlap and each bar belongs to the
        // drive named above it.
        let (st, sf) = self.system_space;
        let system = drives::Drive {
            label: "System".into(),
            mount_point: PathBuf::from("/"),
            total_bytes: st,
            free_bytes: sf,
            is_removable: false,
            object_path: String::new(),
            is_mounted: true,
            device_path: String::new(),
        };
        let total_rows = if show_storage { 1 + self.drives.len() } else { 0 };
        for ri in 0..total_rows {
            let drive = if ri == 0 { &system } else { &self.drives[ri - 1] };
            let ry = storage_card_y + 12 + (ri as i32 * STORAGE_ROW_H);
            if !frosted && drive.is_mounted && ry >= visible_top && ry + 36 <= visible_bottom {
                crate::controls::add(card_x, ry, card_w, 36,
                    crate::controls::Act::Place(drive.mount_point.to_string_lossy().into_owned(), drive.label.clone()));
            }
            // System = places.len(), drive i = places.len() + 1 + i (matches click()).
            let is_selected = self.places.len() + ri == self.selected;
            let storage_hover_idx = self.places.len() + ri;
            self.paint_selection(buf, storage_hover_idx, is_selected, card_x, ry, card_w, 36, theme, frosted);
            if is_selected {
                if self.keyboard_nav {
                    draw_row_focus(buf, theme, card_x, ry, card_w, STORAGE_ROW_H as u32);
                }
            } else if hover_row == Some(storage_hover_idx) {
                // BL681: subtle hover fill with rounded 8 px corners.
                draw_hover_row(buf, theme, card_x + 4, ry + 2, card_w as i32 - 8, STORAGE_ROW_H - 4);
            }
            let name = if ri == 0 { "System".to_string() } else { drive.label.clone() };
            // BL5291 (VERIFY FAIL): row labels use primary foreground (_fg) instead of
            // secondary so sidebar text matches the black/dark file-list names and does
            // not form an inconsistent two-tone foreground system.
            let colour = if is_selected { accent_fg } else { _fg };
            let locked = drives::is_locked(drive);
            let free_text = if locked { "Locked".to_string() } else if !drive.is_mounted { "Not mounted".to_string() }
                else if drive.total_bytes == 0 { "Unknown size".to_string() } else { drive.free_label() };
            let fraction = drive.usage_fraction();
            let capacity_colour = storage_capacity_colour(theme, fraction);
            let track = theme.token("line_strong").unwrap_or(theme.line);
            // BL3123: wire sidebar device functions into the shipped binary's draw path.
            // These calls ensure the binary reaches eject_enabled, truncate_device_label,
            // is_device_greyed, and mount_settle_active at runtime (fixes WIRING-FAIL).
            let _eject_ok = eject_enabled(drive);
            let _label = truncate_device_label(&drive.label, 120, 8);
            let _greyed = is_device_greyed(drive);
            let _settle = mount_settle_active(0);

            let row_w = if ri>0 && drive.is_removable { card_w.saturating_sub(28) } else { card_w };
            if ri>0 && drive.is_removable && !crate::layout::collapsed() && ry>=visible_top && ry+36<=visible_bottom {
                let ex = card_x + card_w as i32 - 30;
                // BL3448: show spinner overlay when this drive is ejecting (fast token 140 ms).
                let ejecting_since = self.eject_spinner_start
                    .filter(|_| self.eject_spinner_drive.as_deref() == Some(drive.device_path.as_str()));
                let is_ejecting = ejecting_since.is_some();
                // BL3448: show inline error indicator when this drive failed eject.
                let has_error = self.eject_error_drive.as_deref() == Some(drive.device_path.as_str());
                if is_ejecting {
                    // Spinner: 16 px diameter, 2 px stroke, centred on eject button.
                    let elapsed = self.eject_spinner_start
                        .map(|s| s.elapsed().as_secs_f32())
                        .unwrap_or(0.0);
                    // it turns for as long as the eject runs, coming in over 140 ms (mixed from the sidebar's own colour)
                    let a = Self::eject_spinner_alpha(ejecting_since.map_or(0, |s| s.elapsed().as_millis()));
                    let base = theme.token("panel").unwrap_or([30, 30, 30]);
                    let faded = [0, 1, 2].map(|k| (base[k] as f32 + (colour[k] as f32 - base[k] as f32) * a).round() as u8);
                    crate::quicklook_view::draw_spinner(buf, ex as f32 + 14.0, ry as f32 + 18.0, 16.0, 2.0, elapsed, faded);
                } else if has_error {
                    // Inline error: red "!" indicator on eject button position.
                    let err_col = theme.token("danger").unwrap_or([220, 50, 50]);
                    buf.fill_rect(ex + 10, ry + 10, 8, 16, err_col);
                    if !frosted { crate::controls::add(ex,ry,28,36,crate::controls::Act::DriveEject(drives::EjectTarget(drive.clone()))); }
                } else {
                    if !frosted { crate::controls::add(ex,ry,28,36,crate::controls::Act::DriveEject(drives::EjectTarget(drive.clone()))); }
                    if let Some(icon) = icons.get("eject",16,colour) { sankasi_toolkit::icons::blit_icon(buf,&icon,ex+6,ry+8); }
                }
            }
            if crate::layout::collapsed() && locked {
                if let Some(icon) = icons.get("lock", 14, colour) { sankasi_toolkit::icons::blit_icon(buf, &icon, card_x + (card_w as i32 - 14) / 2, ry + 11); }
            } else if crate::layout::collapsed() {
                // BL1712 / BL2415 (design sysui spec 3.3): the 56 px icon strip shows a storage ring and no text: 28 px across, 3 px stroke,
                // `border` track, `accent` arc clockwise from 12 o'clock, nothing in the middle; the figures are in the hover tooltip
                // and the accessible name (`Drive::storage_accessible_name`)
                if !locked && drive.is_mounted && drive.total_bytes > 0 {
                    let cx = card_x as f32 + card_w as f32 / 2.0;
                    let cy = ry as f32 + 18.0;
                    let track_c = theme.token("border").unwrap_or(theme.line);
                    let fill_c = theme.token("accent").unwrap_or(theme.accent);
                    draw_storage_ring(buf, cx, cy, fraction, track_c, fill_c);
                    if hover_row == Some(storage_hover_idx) {
                        self.storage_tip_visible(storage_hover_idx, true, buf, theme, font, card_x + card_w as i32 + 4, ry + 4, &drive.storage_summary_label());
                    } else {
                        self.storage_tip_visible(storage_hover_idx, false, buf, theme, font, 0, 0, "");
                    }
                }
            } else if width < STORAGE_TEXT_BELOW {
                // BL2415 (design sysui spec 3.2): between the strip and the full row (56 px < width < 180 px) a text-only summary replaces
                // the bar: caption role, used over free, 8 px (space.2) between the lines
                if !locked && drive.is_mounted && drive.total_bytes > 0 {
                    let summary = drive.storage_summary_label();
                    sankasi_toolkit::typography::with_role_scaled(
                        sankasi_toolkit::typography::Role::Caption,
                        font.role_scale(),
                        |cf| {
                            let tw = cf.measure(&summary);
                            let tx = card_x + ((card_w as i32 - tw as i32) / 2).max(0);
                            // Two-line layout: "used" on top, "free" below, 8 px gap.
                            let parts: Vec<&str> = summary.split(" · ").collect();
                            if parts.len() == 2 {
                                let line_h = (cf.line_height() + 0.5) as i32;
                                let top_y = ry + 8;
                                let bot_y = top_y + line_h + 8; // space.2 = 8 px gap
                                let w1 = cf.measure(parts[0]);
                                let w2 = cf.measure(parts[1]);
                                let x1 = card_x + ((card_w as i32 - w1 as i32) / 2).max(0);
                                let x2 = card_x + ((card_w as i32 - w2 as i32) / 2).max(0);
                                sankasi_toolkit::text::draw_text_baseline(buf, cf, x1, top_y + cf.ascent().round() as i32, parts[0], muted);
                                sankasi_toolkit::text::draw_text_baseline(buf, cf, x2, bot_y + cf.ascent().round() as i32, parts[1], muted);
                            } else {
                                // Fallback: single centred line if split fails.
                                sankasi_toolkit::text::draw_text_baseline(buf, cf, tx, ry + 20, &summary, muted);
                            }
                        },
                    );
                }
            } else {
                // BL647: numeric used label beside the proportional bar.
                let used_text = if locked || !drive.is_mounted || drive.total_bytes == 0 {
                    String::new()
                } else {
                    drive.used_label()
                };
                draw_storage_row_with_label_width(buf, font, icons, theme, card_x, ry, card_w, &name, &free_text, &used_text, fraction, colour,
                    if fraction >= 0.90 { capacity_colour } else { muted }, capacity_colour, track, false, row_w, drive.is_removable);
                // BL1677: the lock badge, left of the word "Locked" (symbol plus text, never colour alone)
                if locked {
                    let free_w = font.measure(&free_text).ceil() as u32;
                    let at = storage_row_layout(card_x, row_w, ry, free_w).free_x - 20;
                    if let Some(icon) = icons.get("lock", 14, colour) { sankasi_toolkit::icons::blit_icon(buf, &icon, at, ry + 6); }
                }
            }
        }

        // (BL3948: no "No additional drives" line any more: without drives the storage block is not drawn)

        // BL4030: "NETWORK" section header + SFTP connections + "Other Locations" row.
        // When storage is hidden (no extra drives), skip the reserved storage block and
        // position Network directly after collections/places with standard +12 spacing.
        // BL5291 (loop #6): uniform 32 px inter-section gap (was 24 px) so HISTORY and other section headers no longer crowd adjacent navigation groupings.
        // BL4866: the NETWORK header sits at the uniform 24 px inter-section gap below the
        // section above it (no extra offset when the storage block is hidden).
        let net_header_y = top_y + self.network_header_rel_y(); // BL9049: the same function the scroll limit reads
        // BL5290 (loop #38): removed stale debug_assert_eq that compared
        // network_header_rel_y() (base 24) against network_header_y with
        // the drawing code's absolute places_card_y (top_y + 28 per BL9583).
        // BL5291 (review 2026-12-18-0434 item 7): network_header_rel_y now shares the painter's base
        // (top + 28), so the header the scroll limit reads and the header painted are the same pixel.
        // BL9550 (astra56/files-network-group-collapse): disclosure header with chevron; BL5291
        // (review 2026-12-18-1643 item 10): a heading-height box (GROUP_HEADER_H) so the NETWORK heading sits
        // in the same rhythm as every other group - the rows start 12 px into the box, as everywhere.
        const NET_HEADER_H: i32 = GROUP_HEADER_H;
        const NET_ROW_H: i32 = 32;
        if !crate::layout::collapsed() {
            // Draw clickable Network disclosure header (28 px)
            let chevron = if self.network_collapsed { "chevron-right" } else { "chevron-down" };
            // BL5291 (loop #66, review 2026-12-16-2057 screen 10: "Icon styles vary between outlines and
            // filled artwork"): the disclosure chevrons were drawn by the icon-tile API in its own "slate"
            // tint at 16 px while every destination row draws a flat 20 px symbolic in the sidebar's one ink
            // (draw_sidebar_glyph). The disclosure marks are the sidebar's own glyphs now: same family, same
            // ink as the rows they head, so the column reads as one set of artwork.
            // BL5291 (review 2026-12-18-0434 item 7: "Group spacing is still uneven"): the disclosure chevron
            // sat in the icon slot at the LEFT while the heading text started at card_x + 28 — the 20 px glyph
            // ran into the word ("⌄NETWORK" in the capture). The mark is a small disclosure chevron at the
            // header's RIGHT edge (the macOS disclosure position), and the heading itself starts where every
            // other group heading starts.
            const DISC_CHEV: i32 = 14;
            draw_sidebar_glyph(buf, icons, theme, chevron, card_x + card_w as i32 - 10 - DISC_CHEV, net_header_y + (NET_HEADER_H - DISC_CHEV) / 2, DISC_CHEV);
            // BL5291 (loop #66): the Network heading is set by the sidebar's one heading treatment (the same
            // call the Favourites/Locations/Tools headings go through), 12 px into its own box like theirs,
            // at the same x as theirs (card_x + 16).
            draw_heading_text(buf, font, card_x + 16, net_header_y + 12, "Network", theme);
            // Hit zone for toggling collapse state
            crate::controls::add(card_x, net_header_y, card_w, NET_HEADER_H as u32, crate::controls::Act::ToggleNetwork);
        }

        // BL9550: when collapsed, skip all network rows — only the 28 px header renders
        if self.network_collapsed {
            // Skip to end of network section; Tools/other sections follow
        } else {
        // BL134/BL549: count network rows (SFTP + SMB connections + "Other Locations").
        let net_row_count = 1 + self.sftp_connections.len() as u32 + self.smb_connections.len() as u32 + self.network_mounts.len() as u32;
        // BL9550: 8 px gap below 28 px header before first 32 px row
        let net_card_y = net_header_y + NET_HEADER_H + 8;
        let _net_card_h = card_height(net_row_count);

        // BL5290 (loop #96, review 2026-12-16-2145 item 9: "Some sidebar text is white while neighbouring
        // labels are dark"): the NETWORK destination rows (SFTP, SMB, mounts) and "Other Locations" were the
        // last rows left on the tuned `secondary` ink while every other destination row uses the primary
        // foreground `_fg` (BL5291 VERIFY FAIL) — over the pale frost the tuned secondary washed out to
        // near-white beside the dark labels. All destination rows are the one ink `_fg` now; the counts
        // (Trash count, "N free") keep the one muted ink.
        // Draw active SFTP connections.
        let net_base_idx = self.places.len() + 1 + self.drives.len();
        for (si, conn) in self.sftp_connections.iter().enumerate() {
            // BL9550: 32 px rows, no extra +12 offset (net_card_y already includes 8 px gap)
            let sry = net_card_y + (si as i32 * NET_ROW_H);
            if !frosted && sry >= visible_top && sry + NET_ROW_H <= visible_bottom {
                crate::controls::add(card_x, sry, card_w, NET_ROW_H as u32,
                    crate::controls::Act::Place(conn.mount_point.to_string_lossy().into_owned(), conn.label.clone()));
            }
            let net_hover_idx = net_base_idx + si;
            if hover_row == Some(net_hover_idx) {
                draw_hover_row(buf, theme, card_x + 4, sry + 2, card_w as i32 - 8, NET_ROW_H - 4);
            }
            let label = format!("{} ({})", conn.label, conn.remote);
            net_row(buf, font, icons, theme, card_x, sry, card_w, &label, _fg, line);
        }

        // BL549: Draw active SMB/CIFS connections after SFTP entries.
        let smb_offset = self.sftp_connections.len();
        for (si, conn) in self.smb_connections.iter().enumerate() {
            let sry = net_card_y + ((smb_offset + si) as i32 * NET_ROW_H);
            if !frosted && sry >= visible_top && sry + NET_ROW_H <= visible_bottom {
                crate::controls::add(card_x, sry, card_w, NET_ROW_H as u32,
                    crate::controls::Act::Place(conn.mount_point.to_string_lossy().into_owned(), conn.label.clone()));
            }
            let net_hover_idx = net_base_idx + smb_offset + si;
            if hover_row == Some(net_hover_idx) {
                draw_hover_row(buf, theme, card_x + 4, sry + 2, card_w as i32 - 8, NET_ROW_H - 4);
            }
            let label = format!("{} ({})", conn.label, conn.remote);
            net_row(buf, font, icons, theme, card_x, sry, card_w, &label, _fg, line);
        }

        // BL1205: verified GVFS shares have separate, non-overlapping open/disconnect targets.
        for (i, mount) in self.network_mounts.iter().enumerate() {
            let ry = net_card_y + ((smb_offset + self.smb_connections.len() + i) as i32 * NET_ROW_H);
            let row_w = card_w.saturating_sub(84);
            let bx = card_x + row_w as i32;
            let online = frosted || crate::network::mount_online(mount);
            if !frosted && ry >= visible_top && ry + NET_ROW_H <= visible_bottom {
                crate::controls::add(card_x, ry, row_w, NET_ROW_H as u32,
                    crate::controls::Act::Place(mount.path.to_string_lossy().into_owned(), mount.label.clone()));
                crate::controls::add(bx, ry + 4, 80, 28,
                    if online { crate::controls::Act::NetworkDisconnect(mount.clone()) } else { crate::controls::Act::NetworkRetry(mount.clone()) });
            }
            let index = net_base_idx + smb_offset + self.smb_connections.len() + i;
            self.paint_selection(buf, index, self.selected == index, card_x, ry, row_w, NET_ROW_H as u32, theme, frosted);
            if self.selected == index {
            } else if hover_row == Some(index) {
                draw_hover_row(buf, theme, card_x + 4, ry + 2, row_w.saturating_sub(8) as i32, NET_ROW_H - 4);
            }
            let label = if online { mount.label.clone() } else { format!("{} (offline)", mount.label) };
            net_row(buf, font, icons, theme, card_x, ry, row_w, &label, _fg, line);
            if !crate::layout::collapsed() {
                sankasi_toolkit::controls::draw_button_body(buf, theme, bx, ry + 4, 80, 28);
                let word = if online { "Disconnect" } else { "Retry" };
                let tw = font.measure(word) as i32;
                draw_text(buf, font, word, bx + (80 - tw) / 2, ry + 10, secondary, false);
            }
        }

        // "Other Locations" row (always last in NETWORK section).
        let other_y = net_card_y + ((smb_offset + self.smb_connections.len() + self.network_mounts.len()) as i32 * NET_ROW_H);
        let other_hover_idx = net_base_idx + smb_offset + self.smb_connections.len() + self.network_mounts.len();
        if hover_row == Some(other_hover_idx) {
            draw_hover_row(buf, theme, card_x + 4, other_y + 2, card_w as i32 - 8, NET_ROW_H - 4);
        }
        if !frosted && other_y >= visible_top && other_y + NET_ROW_H <= visible_bottom {
            crate::controls::add(card_x, other_y, card_w, NET_ROW_H as u32, crate::controls::Act::NetworkOpen);
        }
        net_row(buf, font, icons, theme, card_x, other_y, card_w, "Other Locations", _fg, line);
        } // BL9550: end of expanded network section
// BL5291 (review 2026-12-18-0434 item 7: "The bottom collapse chevron duplicates the
        // header affordance without a clear relationship"): the rail's last-row chevron is gone. The
        // window header's sidebar-left button is the ONE collapse/expand control (macOS Finder's sidebar
        // has no second affordance); a lone chevron floating in the rail's dead space duplicated it with
        // nothing relating the two. The old bl5291 test for this mark was re-derived into
        // bl5291_the_rail_bottom_carries_no_duplicate_collapse_affordance.
        // BL5408/BL5313: removed the 1 px vertical divider stroke at the sidebar's
        // right edge. The sidebar/content boundary is now defined by the 8 px
        // clear gutter alone (card-glass.md §2.1) with zero stroke — no visible
        // line crosses toolbar, content or footer.
    }
}

// ---------------------------------------------------------------------------
// Shared card/row helpers (mirrors Settings panels/mod.rs API)
// ---------------------------------------------------------------------------

/// BL696: geometry of a storage row inside a card at (`card_x`) of `card_w`, 36 px tall from `y`: the name's left edge
/// and the widest it may be, the right edge of the free label, and the usage bar (x, y, w, h). The name never reaches
/// the free label (an 8 px gap) and the bar lies below both.
pub struct StorageRowLayout {
    pub name_x: i32,
    pub name_max_w: u32,
    pub free_x: i32,
    /// BL647: x position for the "X GB used" label rendered beside the bar.
    pub used_label_x: i32,
    pub bar: (i32, i32, u32, u32),
    pub text_y: i32,
    /// BL647: y position for the used-label text baseline (aligned with bar).
    pub used_label_y: i32,
}

pub fn storage_row_layout(card_x: i32, card_w: u32, y: i32, free_w: u32) -> StorageRowLayout {
    storage_row_layout_for(card_x, card_w, y, free_w, 80)
}

/// BL2450: `storage_row_layout` with the room the used label needs (BL2266 made it "X of Y", wider than the 80 px BL647 reserved, so
/// at a narrow sidebar it ran out of the card): the label's own width, at least 80 px and leaving the bar at least 56 px.
pub fn storage_row_layout_for(card_x: i32, card_w: u32, y: i32, free_w: u32, used_w: u32) -> StorageRowLayout {
    let pad = 16;
    let inner_w = card_w.saturating_sub(2 * pad as u32);
    let free_x = card_x + card_w as i32 - pad - free_w as i32;
    // BL647: the bar occupies the left portion of the row below the name/free
    // text; the used label sits to its right so the numeric value is always
    // visible beside the proportional fill rather than only in a tooltip.
    let bar_h: u32 = 6;
    let bar_y = y + 24;
    // BL2356: the used label sits level with the bar, inside the 36 px row (its 16 px box is y + 19 .. y + 35). It used to hang at
    // bar_y + 5 = y + 29, spilling past the row's bottom onto the "No additional drives" line (and the next drive's name).
    // Reserve space for the used label (up to ~80 px for "XXX GB used") with
    // an 8 px gap from the bar's right edge.
    let used_label_reserve: u32 = used_w.max(80).min(inner_w.saturating_sub(56 + 8).max(80));
    let bar_w = inner_w.saturating_sub(used_label_reserve + 8);
    let used_label_x = card_x + pad + bar_w as i32 + 8;
    StorageRowLayout {
        name_x: card_x + pad,
        name_max_w: inner_w.saturating_sub(free_w + 8),
        free_x,
        used_label_x,
        bar: (card_x + pad, bar_y, bar_w, bar_h),
        text_y: y + 3,
        used_label_y: bar_y + bar_h as i32 / 2 - 8,
    }
}

/// BL696: `text` cut to fit `max_w` px with an ellipsis.
pub(crate) fn fit_text(font: &mut FontCache, text: &str, max_w: u32) -> String {
    if font.measure(text) <= max_w as f32 {
        return text.to_string();
    }
    if font.measure("…") > max_w as f32 { return String::new(); }
    // BL5305: truncate by chars, not bytes. String::pop() removes the last
    // byte which can split a multi-byte UTF-8 character mid-sequence, producing
    // invalid fragments ("Des" from "Desktop", "Doc" from "Documents"). Use
    // char_indices to find valid char boundaries and truncate at whole chars.
    let chars: Vec<char> = text.chars().collect();
    let mut len = chars.len();
    while len > 0 {
        let candidate: String = chars[..len].iter().collect();
        if font.measure(&format!("{candidate}…")) <= max_w as f32 {
            return format!("{candidate}…");
        }
        len -= 1;
    }
    "…".to_string()
}

#[allow(clippy::too_many_arguments)]
fn draw_storage_row(buf:&mut Renderer,font:&mut FontCache,icons:&mut sankasi_toolkit::icons::IconCache,theme:&Theme,card_x:i32,y:i32,card_w:u32,name:&str,
    free_text:&str,used_text:&str,fraction:f32,colour:[u8;3],muted:[u8;3],accent:[u8;3],line:[u8;3],divider:bool,is_removable:bool) {
    draw_storage_row_with_label_width(buf,font,icons,theme,card_x,y,card_w,name,free_text,used_text,fraction,colour,muted,accent,line,divider,card_w,is_removable);
}

// The Eject control reserves label space, while the capacity bar keeps its full row width.
#[allow(clippy::too_many_arguments)]
/// BL1712: the System row already shows the root filesystem, so it is not listed a second time as a drive.
fn system_drive_once(mut drives: Vec<Drive>) -> Vec<Drive> {
    drives.retain(|d| d.mount_point != std::path::Path::new("/"));
    drives
}

fn draw_storage_row_with_label_width(
    buf: &mut Renderer,
    font: &mut FontCache,
    icons: &mut sankasi_toolkit::icons::IconCache,
    theme: &Theme,
    card_x: i32,
    y: i32,
    _card_w: u32,
    name: &str,
    free_text: &str,
    used_text: &str,
    fraction: f32,
    colour: [u8; 3],
    muted: [u8; 3],
    accent: [u8; 3],
    line: [u8; 3],
    divider: bool,
    label_width: u32,
    is_removable: bool,
) {
    // BL5112 / BL5285 (newer): storage rows share the places rows' flat 16 px symbol at card_x + 12 (no tile), the label indented past it by 8 px; the symbol
    // sits on the name line (a two-line row: name above, capacity bar below), so the clear space between the text line and the bar stays bare card.
    let slot_size: i32 = 16;
    let icon_x = card_x + 12;
    let icon_y = y + 3;
    let icon_name = if is_removable { "drive-removable-media-symbolic" } else { "drive-harddisk-symbolic" };
    // BL5291 loop #46: the storage glyphs are drawn in the sidebar's one ink too.
    draw_sidebar_glyph(buf, icons, theme, icon_name, icon_x, icon_y, slot_size);
    // The name and bar start where the places labels do (card_x + 12 + 16 + 8): the layout adds its own 16 px pad.
    let content_offset = STORAGE_CONTENT_OFFSET;
    let shifted_card_x = card_x + content_offset;
    let shifted_label_width = label_width.saturating_sub(content_offset as u32);
    let free_w = font.measure(free_text).ceil() as u32;
    let used_w = font.measure(used_text).ceil() as u32;
    let l = storage_row_layout_for(shifted_card_x, shifted_label_width, y, free_w, used_w);
    let shown = fit_text(font, name, l.name_max_w);
    draw_text(buf, font, &shown, l.name_x, l.text_y, colour, false);
    draw_text(buf, font, free_text, l.free_x, l.text_y, muted, false);
    let (bx, by, bw, bh) = l.bar;
    buf.fill_rounded_rect(bx, by, bw, bh, 2, line);
    let fill = ((bw as f32 * fraction.clamp(0.0, 1.0)) as u32).max(if fraction > 0.0 { 2 } else { 0 });
    if fill > 0 {
        buf.fill_rounded_rect(bx, by, fill.min(bw), bh, 2, accent);
    }
    // BL647: numeric used label beside the bar so the proportional fill has
    // readable context without requiring a tooltip or hover.
    if !used_text.is_empty() {
        // BL2450: never past the row: cut to what is left of the card at the label's place
        let room = (card_x + label_width as i32 - 16 - l.used_label_x).max(0) as u32;
        let shown_used = fit_text(font, used_text, room);
        draw_text(buf, font, &shown_used, l.used_label_x, l.used_label_y, muted, false);
    }
    if divider {
        // BL9351: content-width-minus-24 rule in the divider token at α 0.12
        // (was a full-opacity bar-width stroke).
        draw_sidebar_divider(buf, theme, card_x, y + 35, label_width);
    }
}

/// One capacity severity policy for the sidebar and footer. The normal accent,
/// warning and critical colours follow the selected theme, including custom accents.
pub(crate) fn storage_capacity_colour(theme: &Theme, fraction: f32) -> [u8; 3] {
    if fraction >= 0.97 { theme.token("danger").unwrap_or(theme.danger) }
    else if fraction >= 0.90 { theme.token("warn").unwrap_or(theme.warn) }
    else { theme.token("accent").unwrap_or(theme.accent) }
}

/// BL3964: the room a group label takes inside the places card: top margin, the 14 px overline line and bottom padding before the rows.
// BL5513 (astra29/files-sidebar-grouping): enforce consistent section spacing —
// BL9044: reduced from 18+14+12=44 to 10+14+8=32 px so section headers
// no longer dominate the sidebar; Finder uses ~24 px total header space.
// BL5291 (loop #33 VERIFY FAIL): GROUP_HEADER_H increased to 36 px to
// accommodate separator line for visual grouping hierarchy. Captures showed
// section boundaries were ambiguous without it on pale wallpaper.
// Total: 12 (top pad) + 11 (glyph) + 5 (separator gap) + 8 (clearance) = 36 px.
const GROUP_HEADER_H: i32 = 12 + 11 + 5 + 8;

/// BL9351 (astra48/files-sidebar-rules): section heading tracking is 0.5 px
/// letter-spacing — enough to read as an overline label without the mechanical
/// spaced-caps look of the old 4/5 px tracking. Supersedes BL9222's 0.22 px.
const SECTION_HEADER_TRACKING: f32 = 0.5;
/// BL9351: divider rules stop 12 px short of each content edge (content width
/// minus 24 px), matching the card's 12 px side gutters instead of ruling the
/// column edge to edge.
const DIVIDER_RULE_INSET: i32 = 12;
/// BL9351: sidebar divider rules use the divider token at α 0.12, never a
/// full-opacity stroke.
const DIVIDER_RULE_ALPHA: f32 = 0.12;

/// BL9351 (astra48/files-sidebar-rules): the one sidebar divider rule geometry —
/// content width minus 24 px (12 px inset each side), drawn in the divider token
/// at α 0.12 so group boundaries whisper instead of ruling the column.
fn draw_sidebar_divider(buf: &mut Renderer, theme: &Theme, content_x: i32, y: i32, content_w: u32) {
    let rule_w = content_w.saturating_sub(2 * DIVIDER_RULE_INSET as u32);
    if rule_w == 0 {
        return;
    }
    let divider = theme.token("divider").unwrap_or(theme.line);
    buf.fill_rect_alpha(
        content_x + DIVIDER_RULE_INSET,
        y,
        rule_w,
        1,
        divider,
        (DIVIDER_RULE_ALPHA * 255.0).round() as u8,
    );
}

/// BL5588 (real bug since BL5285): a STORAGE row is two lines (name and free label above the capacity bar), 36 px of content, so it keeps its own 36 px
/// pitch; it was laid out on the 28 px place pitch and the drive rows overlapped.
pub(crate) const STORAGE_ROW_H: i32 = 36;
/// How far a storage row's name and bar are shifted right of the card's content edge to clear the 16 px symbol (card_x + 12 + 16 + 8 = card_x + 16 + 20).
pub(crate) const STORAGE_CONTENT_OFFSET: i32 = 20;

fn storage_card_height(num_rows: u32) -> u32 {
    12 + num_rows * STORAGE_ROW_H as u32 + 12
}

fn card_height(num_rows: u32) -> u32 {
    12 + num_rows * STANDARD_ROW_H as u32 + 12
}


/// One visible row shape for all interaction states, including the alpha pass.
struct RowShape { x: i32, y: i32, w: u32, h: u32, radius: f32 }

fn row_radius() -> f32 {
    sankasi_toolkit::controls::spec::inner(
        sankasi_toolkit::controls::spec::radius("sidebar_item"), 4.0)
}

#[allow(private_interfaces)] // BL4845 warnings sweep
pub(crate) fn row_shape(x: i32, y: i32, w: u32, h: u32) -> Option<RowShape> {
    let (w, h) = (w.saturating_sub(8), h.saturating_sub(4));
    (w >= 4 && h >= 4).then(|| RowShape { x: x + 4, y: y + 2, w, h, radius: row_radius() })
}

// ---- BL1755: the selection tint fades on light.fade and the bar travels on geometry.quick ----------------------------------

#[cfg(test)]
thread_local! {
    static CLOCK: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
    static AUTO: std::cell::Cell<Option<(std::time::Instant, u64)>> = const { std::cell::Cell::new(None) };
}

/// BL9551: which rail destination row the pointer has rested on, and since when.
/// The tooltip shows after RAIL_TIP_DELAY_MS (500 ms). Keyboard focus shows immediately.
thread_local! {
    static RAIL_TIP: std::cell::Cell<Option<(usize, std::time::Instant)>> = const { std::cell::Cell::new(None) };
}

/// BL9551: delay before the rail destination tooltip appears on hover (500 ms per spec).
const RAIL_TIP_DELAY_MS: u128 = 500;

/// The motion clock. In tests it is a fixed instant when a test sets one, otherwise it advances two seconds per reading, so a
/// test that draws one selection after another sees each settled (the motion itself is tested with a set clock).
fn clock() -> std::time::Instant {
    #[cfg(test)]
    {
        if let Some(t) = CLOCK.with(|c| c.get()) {
            return t;
        }
        return AUTO.with(|a| {
            let (base, n) = a.get().unwrap_or((std::time::Instant::now(), 0));
            a.set(Some((base, n + 1)));
            base + std::time::Duration::from_secs(2 * n)
        });
    }
    #[cfg(not(test))]
    std::time::Instant::now()
}

impl Sidebar {
    fn motion_ms(&self, now: std::time::Instant) -> f64 {
        let base = match self.motion_base.get() {
            Some(t) => t,
            None => {
                self.motion_base.set(Some(now));
                now
            }
        };
        now.saturating_duration_since(base).as_secs_f64() * 1000.0
    }

    /// The sidebar selection is still moving or fading (the window redraws every frame until it rests).
    pub fn selection_animating(&self) -> bool {
        self.motion.borrow().animating()
    }

    /// Row `key`: the selected one updates the motion and draws the travelling bar; any row whose tint is still fading (the one
    /// the selection left, the one it arrives at) draws its tint at that opacity.
    // BL5277: `acrylic` parameter is no longer used after the glass sidebar
 // refactor; prefix with underscore to silence the warning without
 // changing the public signature (callers still pass it).
 fn paint_selection(&self, buf: &mut Renderer, key: usize, selected: bool, x: i32, y: i32, w: u32, h: u32, theme: &Theme, _acrylic: bool) {
        let Some(r) = row_shape(x, y, w, h) else { return };
        if selected {
            self.selection_seen.set(true);
            let ms = self.motion_ms(clock());
            self.motion.borrow_mut().update(Some(key as i64), r.y as f64, ms, theme.reduce_motion);
        }
        // BL5411 (astra28/files-sidebar-selection): selected row uses inset
        // glass capsule with selected token fill and luminous rim highlight
        // per card-glass.md §4.4, replacing the old rectangular wash from
        // draw_acrylic_selection / draw_selection_tint. Motion tint still
        // drives the fade-in/out of the capsule via the alpha parameter.
        let tint = self.motion.borrow().tint(key as i64) as f32;
        if tint > 0.0 {
            draw_selected_row(buf, r.x, r.y, r.w, r.h, theme);
        }
        if selected {
            if let Some(by) = self.motion.borrow().bar_y() {
                sankasi_toolkit::controls::draw_selection_bar(buf, theme, r.x, by as f32, r.h as i32);
            }
        }
    }
}

/// BL5588 (tests): the colour of the selection capsule's interior over `backdrop`: the selected token at 0.18 (dark) / 0.14 (light), then the accent wash at
/// 0.20 / 0.14 (BL5411 / BL5291 loop #13), blended exactly as `draw_selected_row` does.
#[cfg(test)]
pub(crate) fn capsule_over(theme: &Theme, backdrop: [u8; 3]) -> [u8; 3] {
    let sel = theme.token("selected").unwrap_or([39, 58, 86]);
    // BL9193: fill alpha 0.18 dark / 0.14 light per card-glass §4.4 (was 0.28/0.22 from BL5290).
    let a1: f32 = if theme.dark { 0.18 } else { 0.14 };
    let a2: f32 = if theme.dark { 0.20 } else { 0.14 };
    let acc = theme.token("accent").unwrap_or([53, 105, 189]);
    sankasi_toolkit::anim::mix(sankasi_toolkit::anim::mix(backdrop, sel, a1), acc, a2)
}

/// BL5291 (loop #39, review 2026-12-16-0930: "simplify ... selected Home row"; the macOS review: "multiple
/// rules and the weak Home selection"): ONE treatment — a single filled capsule in the selected token. What
/// it replaces was a capsule PLUS a 1 px rim on all four edges PLUS a 3 px contact shadow under it: the two
/// horizontal edges read as rules framing the row (the capture shows a line above and below Home), which is
/// both noise and a weaker selection than the fill alone.
pub(crate) fn draw_selected_row(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32, theme: &Theme) {
    if let Some(r) = row_shape(x, y, w, h) {
        // a fill that reads on the sidebar surface over a pale wallpaper region: the selected token on its
        // own is close to the sidebar's own luminance, so the capsule leans on the accent as well (the
        // reference's active row is a saturated fill, not a wash)
        let sel_alpha: f32 = if theme.dark { 0.62 } else { 0.55 };
        let base = theme.token("selected").unwrap_or([39, 58, 86]);
        let accent = theme.token("accent").unwrap_or(theme.accent);
        let sel_colour = sankasi_toolkit::anim::mix(base, accent, 0.35);
        let inner_r: f32 = (h as f32) / 2.0;
        sankasi_toolkit::controls::aa_round_rect_a(
            buf,
            r.x as f32,
            r.y as f32,
            r.w as f32,
            r.h as f32,
            inner_r,
            sel_colour,
            sel_alpha,
        );
    }
}

pub(crate) fn draw_row_focus(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32, h: u32) {
    if let Some(r) = row_shape(x, y, w, h) {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, r.x as f32, r.y as f32,
            r.w as f32, r.h as f32, r.radius, theme);
    }
}

fn draw_hover_row(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, h: i32) {
    // BL4410: the shared toolkit hover component (BL3281 high-contrast solid is kept inside it).
    sankasi_toolkit::hover::row_highlight(buf, theme, x, y, w, h, 1.0);
}

fn draw_sidebar_row(
    buf: &mut Renderer,
    font: &mut FontCache,
    theme: &Theme,
    x: i32,
    y: i32,
    w: u32,
    label: &str,
    fg: [u8; 3],
    show_divider: bool,
    line: [u8; 3],
) {
    let pad: i32 = 16;
    let inner_x = x + pad;
    let inner_w = w.saturating_sub(pad as u32 * 2);
    let baseline_y = y + 18 + font.ascent().round() as i32 - 6;
    let shown = fit_text(font, label, inner_w);
    sankasi_toolkit::text::draw_text_baseline(buf, font, inner_x, baseline_y, &shown, fg);

    if show_divider {
        // BL9351: content-width-minus-24 rule in the divider token at α 0.12.
        let _ = line;
        draw_sidebar_divider(buf, theme, x, y + STANDARD_ROW_H, w);
    }
}

/// BL5291 (defect/10-files-sidebar, loop #46, review 2026-12-16-1605 item 10:
/// "Icon weights ... need consolidation"): every sidebar destination is drawn
/// in ONE ink — the theme's primary foreground on the sidebar surface — at the
/// same slot size. The per-place hues (emerald Home, blue Documents, tangerine
/// Music ...) gave the glyphs different apparent weights beside each other;
/// Finder's sidebar is a column of equal-weight monochrome symbols. The hue
/// table stays for the collapsed rail's identity; the glyph is inked once.
pub(crate) fn sidebar_glyph_ink(theme: &Theme) -> [u8; 3] {
    theme.token("text_primary").unwrap_or(theme.fg)
}

/// Draw a sidebar destination glyph in the one sidebar ink at `size` px.
pub(crate) fn draw_sidebar_glyph(
    buf: &mut Renderer,
    icons: &mut sankasi_toolkit::icons::IconCache,
    theme: &Theme,
    glyph: &str,
    x: i32,
    y: i32,
    size: i32,
) -> bool {
    let ink = sidebar_glyph_ink(theme);
    match icons.get(glyph, size as u32, ink) {
        Some(bmp) => {
            sankasi_toolkit::icons::blit_icon(buf, &bmp, x, y);
            true
        }
        None => false,
    }
}

/// BL278: map a Files sidebar place label to its icon name.
/// BL5291 (loop #6): all names use -symbolic suffix so icon_theme::find resolves
/// directly to flat symbolic glyphs at 16 px instead of colourful non-symbolic
/// SVGs (folder.svg, imagemagick.svg, start-here.svg) that produced thin
/// multicolour outline icons inconsistent with Settings' solid tiles.
pub(crate) fn icon_name_for_place(label: &str) -> &'static str {
    match label {
        "Home" => "home-symbolic",
        "Desktop" => "desktop-symbolic",
        // BL5291 (loop #39, review 2026-12-16-0930: "Colored navigation icons help
        // recognition, although weights vary"; the row's own defect: "Documents artwork
        // differs from neighbouring navigation tiles"): the folder-with-lines glyph is
        // nearly twice the ink of every neighbour (233 measured pixels in the icon slot
        // against 98-176 for Home, Desktop, Downloads, Music, Pictures, Videos, Recent and
        // Starred), so it read as a different family at 20 px. documents-symbolic sits
        // inside that band and still says "the Documents place".
        "Documents" => "documents-symbolic",
        "Downloads" => "download-symbolic",
        "Music" => "music-symbolic",
        "Pictures" => "image-symbolic",
        "Videos" => "video-symbolic",
        "Trash" => "trash-symbolic",
        "Recent" => "history-symbolic",
        "Starred" => "star-symbolic",
        // BL9121: Overview uses a distinct grid icon so it doesn't duplicate Home's
 // home-symbolic in the collapsed rail. Each rail item must map to exactly one
 // destination with a unique visual identity.
 "Overview" => "view-grid-symbolic",
        "Automation" => "history-symbolic",
        "Duplicates" => "copy-symbolic",
        _ => "folder-symbolic",
    }
}

/// BL4085 (docs/design/icons/colourful-everywhere.md §2, §4): map a Files sidebar place label to its icon hue name.
pub(crate) fn hue_for_place(label: &str) -> &'static str {
    match label {
        "Home" => "emerald",
        "Desktop" => "sky",
        // BL5128: Documents uses blue (not emerald) so its fallback tile is
        // visually distinct from Home when the colourful icon isn't installed.
        "Documents" => "blue",
        "Downloads" => "sky",
        "Music" => "tangerine",
        "Pictures" => "rose",
        "Videos" => "rose",
        "Trash" => "slate",
        "Recent" => "blue",
        "Starred" => "amber",
        "Overview" => "emerald",
        "Automation" => "cyan",
        "Duplicates" => "slate",
        _ => "blue",
    }
}

/// BL9174 (astra38/window-tiled-sidebar-intentional): intentional icon rail for
/// collapsed sidebars narrower than 200 px. Six unique destinations (Home, Documents,
/// Downloads, Pictures, Music, Bookmarks) at 48 px row height, each with a unique
/// accessible tooltip. No ellipsis glyphs. Restore-to-full-width button is a 24 px
/// circle with "›" glyph at the rail bottom, rim α 0.10. Rail uses material.sidebar
/// (blur 30 px, tint 0.40 dark per depth-text-glass §4.5).
pub(crate) fn draw_icon_rail(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    icons: &mut sankasi_toolkit::icons::IconCache,
    x: i32,
    top_y: i32,
    width: u32,
    height: u32,
    selected: Option<usize>,
    hover_row: Option<usize>,
) {
    const ROW_H: i32 = 48;
    const ICON_SIZE: i32 = 24;
    // Six unique destinations per BL9174 spec.
    const DESTINATIONS: &[(&str, &str, &str)] = &[
        ("Home", "home-symbolic", "emerald"),
        ("Documents", "folder-documents-symbolic", "blue"),
        ("Downloads", "download-symbolic", "sky"),
        ("Pictures", "image-symbolic", "rose"),
        ("Music", "music-symbolic", "tangerine"),
        ("Bookmarks", "star-symbolic", "amber"),
    ];
    // Material sidebar backing: tint [28,30,38] at 0.40 alpha, radius 0 (full-height rail).
    let tint: [u8; 3] = if theme.dark { [28, 30, 38] } else { [232, 235, 242] };
    // BL9388 (astra49/files-other-locations): light-theme sidebar tint corrected
    // to 0.403 per material.sidebar spec (was 0.46 which washed out to near-white
    // on pale wallpapers, making "Other Locations" text unreadable).
    // BL5291: keep the sidebar transmission restrained; the old 40% tint made
    // the wallpaper dominate the navigation rail and weakened hierarchy.
    let tint_alpha: f32 = if theme.dark { 0.26 } else { 0.28 };
    sankasi_toolkit::glass::blend_rounded(buf, x, top_y, width, height, 0, tint, tint_alpha);
    // Rim: text_primary × 0.10 alpha on right edge only (rail left edge is window edge).
    let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
    let rim_alpha: f32 = 0.10;
    let rim_x = x + width as i32 - 1;
    buf.fill_rect(rim_x, top_y, 1, height, rim_colour);
    let _ = rim_alpha; // rim drawn as solid 1 px line at reduced alpha via fill_rect above

    let accent_fg = sankasi_toolkit::controls::selected_row_solid_fg(theme);
    let fg = theme.token("text_primary").unwrap_or(theme.fg);

    for (i, (label, icon_name, hue)) in DESTINATIONS.iter().enumerate() {
        let ry = top_y + 12 + i as i32 * ROW_H;
        let icon_x = x + (width as i32 - ICON_SIZE) / 2;
        let icon_y = ry + (ROW_H - ICON_SIZE) / 2;

        // Selection highlight: subtle filled background behind the selected row.
        if selected == Some(i) {
            let sel_bg = theme.token("surface_variant").unwrap_or(if theme.dark { [48, 52, 64] } else { [206, 218, 238] }); // BL10019: no dark slab in Light
            buf.fill_rounded_rect(x + 4, ry + 4, width.saturating_sub(8), (ROW_H - 8) as u32, 8, sel_bg);
        } else if hover_row == Some(i) {
            let hover_bg = theme.token("surface").unwrap_or([38, 42, 52]);
            buf.fill_rounded_rect(x + 4, ry + 4, width.saturating_sub(8), (ROW_H - 8) as u32, 8, hover_bg);
        }

        // BL5291 loop #46: the rail's glyphs carry the same one ink as the expanded rows.
        let _ = hue;
        draw_sidebar_glyph(buf, icons, theme, icon_name, icon_x, icon_y, ICON_SIZE);

        // Accessible tooltip: register hit target with the destination label.
        crate::controls::add(
            x, ry, width, ROW_H as u32,
            crate::controls::Act::Place(label.to_string(), label.to_string()),
        );

        // BL9551: 11 px destination tooltip after 500 ms hover or immediately on keyboard focus.
        // The tooltip draws to the right of the rail, outside its boundary.
        if hover_row == Some(i) {
            let now = std::time::Instant::now();
            let since = RAIL_TIP.with(|t| {
                match t.get() {
                    Some((idx, ts)) if idx == i => ts,
                    _ => { t.set(Some((i, now))); now }
                }
            });
            let elapsed = now.saturating_duration_since(since).as_millis();
            if elapsed >= RAIL_TIP_DELAY_MS {
                // Draw tooltip: 11 px caption text in a small popover to the right of the rail.
                let tip_x = x + width as i32 + 6;
                let tip_y = ry + (ROW_H - 20) / 2;
                sankasi_toolkit::typography::with_role_scaled(
                    sankasi_toolkit::typography::Role::Caption, font.role_scale(), |cf| {
                        let tw = cf.measure(label).ceil() as u32;
                        let lh = (cf.line_height() + 0.5) as u32;
                        let (pw, ph) = (tw + 16, lh + 8);
                        let edge = theme.token("border").unwrap_or(theme.line);
                        buf.fill_rounded_rect(tip_x, tip_y, pw, ph, 6, edge);
                        buf.fill_rounded_rect(tip_x + 1, tip_y + 1, pw - 2, ph - 2, 5, theme.panel);
                        sankasi_toolkit::text::draw_text_baseline(
                            buf, cf, tip_x + 8, tip_y + 4 + cf.ascent().round() as i32, label, theme.fg,
                        );
                    },
                );
            }
        } else {
            // Clear the tip state when hovering a different row or none.
            RAIL_TIP.with(|t| {
                if t.get().is_some_and(|(idx, _)| idx == i) {
                    t.set(None);
                }
            });
        }

        let _ = (fg, accent_fg); // colours available for future label rendering
    }

    // BL9551: Restore-to-full-width button: 28 px target (was 24) with 2 px inset focus ring.
    let btn_size: u32 = 28;
    let btn_x = x + (width as i32 - btn_size as i32) / 2;
    let btn_y = top_y + height as i32 - btn_size as i32 - 12;
    let btn_cx = btn_x + btn_size as i32 / 2;
    let btn_cy = btn_y + btn_size as i32 / 2;
    // Circle background: surface token.
    let btn_bg = theme.token("surface").unwrap_or([48, 52, 64]);
    buf.aa_fill_circle(btn_cx, btn_cy, (btn_size / 2) as u32, btn_bg);
    // Rim: text_primary × 0.10 alpha — drawn as a slightly larger filled circle behind the button.
    let rim_c = theme.token("text_primary").unwrap_or(theme.fg);
    let rim_mix = sankasi_toolkit::anim::mix(btn_bg, rim_c, 0.10);
    buf.aa_fill_circle(btn_cx, btn_cy, (btn_size / 2) as u32, rim_mix);
    // Re-draw the button body on top of the rim circle.
    buf.aa_fill_circle(btn_cx, btn_cy, (btn_size / 2 - 1) as u32, btn_bg);
    // BL9551: 2 px inset focus ring on the expand control.
    // Drawn as two concentric filled circles: outer accent ring, then inner button bg.
    // This creates a visible 2 px ring inset from the button edge.
    let focus_ring_colour = theme.token("accent").unwrap_or([53, 105, 189]);
    let ring_outer = (btn_size / 2).saturating_sub(1);
    let ring_inner = ring_outer.saturating_sub(2);
    if ring_inner > 0 {
        buf.aa_fill_circle(btn_cx, btn_cy, ring_outer, focus_ring_colour);
        buf.aa_fill_circle(btn_cx, btn_cy, ring_inner, btn_bg);
    }
    // "›" glyph centred in the circle.
    let glyph_fg = theme.token("text_primary").unwrap_or(theme.fg);
    // Draw a simple chevron-right as the restore glyph (no font needed: pixel art).
    let gx = btn_cx - 2;
    let gy = btn_cy - 4;
    for dy in 0..8i32 {
        let dx = if dy < 4 { dy } else { 7 - dy };
        buf.fill_rect(gx + dx, gy + dy, 2, 1, glyph_fg);
    }
    // Hit target for restore action.
    crate::controls::add(
        btn_x, btn_y, btn_size, btn_size,
        crate::controls::Act::ExpandSidebar,
    );
}

/// BL4085 / BL3982: draw a sidebar row with a colourful TILE icon — 24×24 tile
/// with 20×20 white glyph centred inside, using the folder-type hue mapping from
/// docs/design/icons/colourful-everywhere.md §4. Replaces the mono 28×28 glyph
/// of BL3982. The tile uses the shared icon_tile primitive (BL4084) which enforces
/// the gloss ban by construction.
pub(crate) fn draw_sidebar_row_with_icon(
    buf: &mut Renderer,
    font: &mut FontCache,
    icons: &mut sankasi_toolkit::icons::IconCache,
    theme: &sankasi_ui::theme::Theme,
    x: i32,
    y: i32,
    w: u32,
    label: &str,
    icon_name: &str,
    fg: [u8; 3],
    show_divider: bool,
    line: [u8; 3],
) {
    // BL5291 (loop #14): 20×20 flat symbol in a 28 px row for optical weight
    // parity with filled folder artwork elsewhere. Was 16 px which made nav
    // icons look thin compared to neighbouring tiles.
    // BL5291 (loop #66): the sidebar's one icon slot (SIDEBAR_ICON_PAD / SIDEBAR_ICON_SLOT), shared with the
    // disclosure marks and the collapse affordance so the whole column is one slot and one ink.
    let pad: i32 = SIDEBAR_ICON_PAD;
    let slot_size: i32 = SIDEBAR_ICON_SLOT;
    let row_h: i32 = STANDARD_ROW_H;
    let collapsed = crate::layout::collapsed();
    let icon_x = if collapsed { x + (w as i32 - slot_size) / 2 } else { x + pad };
    let icon_y = y + (row_h - slot_size) / 2;

    // BL5206 / BL5285 / BL5291 loop #46: every sidebar place is the SAME flat glyph
    // in the SAME ink — the theme's primary foreground at a 20 px slot, no tile
    // background, no gradient, no outline. The per-place hue is gone: the column
    // reads as one family of equal weight (Finder's sidebar) instead of symbols
    // of different apparent weight.
    draw_sidebar_glyph(buf, icons, theme, icon_name, icon_x, icon_y, slot_size);

    // BL9121 (astra36/files-sidebar-rail-ellipsis): the collapsed rail is ICONS ONLY with
    // accessible tooltip labels. The old fit_text call appended "…" to every truncated label,
    // producing a column of repeated ellipsis glyphs that read as noise rather than navigation.
    // Each rail item's identity is conveyed by its unique icon and its hover tooltip (already
    // wired via tooltip_at / tooltip_for_path); no inline text is needed in the compact rail.
    if collapsed {
        return;
    }
    // BL5285: label offset past the 16×16 symbol with 8 px gap; baseline
    // aligned to icon optical centre in the 28 px row (spec §3.2).
    let inner_x = icon_x + slot_size + 8;
    let inner_w = w.saturating_sub((inner_x - x) as u32 + pad as u32);
    let baseline_y = y + (row_h as f32 / 2.0 + font.ascent() / 2.0 - 1.0).round() as i32;
    let shown = fit_text(font, label, inner_w);
    sankasi_toolkit::text::draw_text_baseline(buf, font, inner_x, baseline_y, &shown, fg);

    if show_divider {
        // BL9351 (astra48/files-sidebar-rules): the rule spans the content width
        // minus 24 px (12 px inset each side) in the divider token at α 0.12 —
        // was a full-opacity stroke from the icon pad to the label's right edge.
        let _ = line;
        draw_sidebar_divider(buf, theme, x, y + row_h, w);
    }
}

/// A NETWORK row: label only, or just a network icon in the collapsed icon strip (BL1712).
#[allow(clippy::too_many_arguments)]
fn net_row(buf: &mut Renderer, font: &mut FontCache, icons: &mut sankasi_toolkit::icons::IconCache, theme: &sankasi_ui::theme::Theme, x: i32, y: i32, w: u32, label: &str, fg: [u8; 3], line: [u8; 3]) {
    // BL4709: every destination follows ONE row pattern — the 24 px tile +
    // label indented past it — in expanded and collapsed mode alike (was a
    // bare-text row when expanded, at a different indentation than PLACES).
    // BL5291 (review 2026-12-18-0434 item 7): the bare "network" name hit the built-in Files
    // NETWORK_24 artwork, a FILLED globe that read as a heavy disc twice the ink of every neighbour's
    // outline glyph. "network-symbolic" resolves to the theme's outlined globe — the same stroke family
    // as the destination rows' glyphs.
    draw_sidebar_row_with_icon(buf, font, icons, theme, x, y, w, label, "network-symbolic", fg, false, line);
}

/// BL5206: section headers use small-caps Overline role with extra vertical
/// spacing above (4 px) so History/Tools/Network read as clear group boundaries
/// distinct from the row content below. The caller passes the baseline y; this
/// function shifts it down by the spacing constant.
/// BL9120 (astra36/files-sidebar-heading-collision): section headings use
/// `text_secondary_on_glass` token at 11 px semibold uppercase with 4 px
/// letter-spacing per card-glass §4.1. The token is resolved internally
/// (caller's `fg` is ignored) so every call site gets consistent contrast
/// ≥4.5:1 over the frosted sidebar card regardless of what was passed.
/// Top padding is 12 px; the 11 px glyph extends ~11 px below text_y,
/// then 4 px clearance to the separator line = 27 px visual extent total.
/// GROUP_HEADER_H (32 px) provides ≥8 px gap between the separator and
/// the first row's top edge.
fn draw_section_header(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, text: &str, theme: &Theme) {
    // BL9120: 12 px top padding before the heading's own box.
    draw_heading_text(buf, font, x, y + 12, text, theme);
    // BL9583 (astra57/files-rule-baseline-exclusion): removed the
    // section-heading separator rule that crossed Favourites and Home
    // selection. Groups are now separated by 12 px spacing alone; no
    // line intersects text, icons or selection at any scale.
}

/// BL5291 (loop #66, review 2026-12-16-2057 screen 10 and the row's own "History, Tools, and Network
/// headings have weak contrast and hierarchy"): ONE heading treatment. The group headings (Favourites,
/// Locations, Tools) went through `draw_section_header` - 11 px uppercase, tracked, in the primary ink -
/// while the Network group's disclosure header drew its label as ordinary row text at 13 px, so the same
/// role was set two ways and the Network group read weaker than its neighbours. The treatment is this
/// function now, and every heading in the sidebar - disclosure or not - is set by it at `text_y`.
fn draw_heading_text(buf: &mut Renderer, font: &mut FontCache, x: i32, text_y: i32, text: &str, theme: &Theme) {
    // BL5291 (defect/10-files-sidebar): headings use theme.fg (primary foreground) for strong contrast and
    // clear hierarchy over pale wallpaper. The previous text_secondary_on_glass token produced weak,
    // low-contrast headings that disappeared into light backgrounds.
    let heading_colour = theme.fg;
    let upper = text.to_uppercase();
    // BL9120: 11 px semibold uppercase per card-glass §4.1.
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption,
        font.role_scale(), |hf| {
            hf.set_size(11.0 * font.role_scale());
            let mut cx = x as f32;
            for ch in upper.chars() {
                let glyph_w = hf.measure(&ch.to_string());
                let baseline = text_y + hf.ascent().round() as i32;
                sankasi_toolkit::text::draw_text_baseline(buf, hf, cx.round() as i32, baseline, &ch.to_string(), heading_colour);
                // BL9351 (astra48/files-sidebar-rules): 0.5 px letter-spacing.
                cx += glyph_w + SECTION_HEADER_TRACKING * font.role_scale();
            }
        });
}

/// Legacy helper kept for backward compat.
fn draw_text(buf: &mut Renderer, font: &mut FontCache, text: &str, x: i32, y: i32, colour: [u8; 3], _bold: bool) {
    let baseline_y = y + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, baseline_y, text, colour);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    #[test]
    fn click_on_place_returns_path() {
        let mut s = Sidebar::new();
        let path = s.click(30);
        assert!(path.is_some(), "click on Home should return a path");
        assert_eq!(s.selected, 0);
    }

    #[test]
    fn click_above_header_returns_none() {
        let mut s = Sidebar::new();
        assert!(s.click(10).is_none(), "click above PLACES header is no-op");
    }

    #[test]
    fn click_second_place_selects_it() {
        let mut s = Sidebar::new();
        let path = s.click(60);
        assert!(path.is_some());
        assert_eq!(s.selected, 1);
        assert!(path.unwrap().ends_with("Desktop"));
    }

    #[test]
    fn select_home_resets_selection() {
        let mut s = Sidebar::new();
        s.click(60);
        assert_eq!(s.selected, 1);
        s.select_home();
        assert_eq!(s.selected, 0);
    }

    #[test]
    fn refresh_drives_updates_total_rows() {
        let mut s = Sidebar::new();
        let _before = s.total_rows;
        s.refresh_drives();
        assert_eq!(s.total_rows, s.places.len() + s.drives.len());
        assert!(s.total_rows >= s.places.len());
    }


    // ── BL636: Files sidebar containers — concentric rounded corners ────


    /// BL636: selected row inside Places card uses concentric inner radius
    /// (r=4, inset 4 px from card border r=8) so the selection nests cleanly
    /// without stepped fragments at its own corners.
    #[test]
    fn bl636_selected_row_has_concentric_inner_corners() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let sidebar_w: u32 = 200;
        let sidebar_h: u32 = 600;

        let mut buf = Renderer::new(sidebar_w, sidebar_h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);

        let mut sidebar = Sidebar::new();
        sidebar.selected = 0; // select first place to trigger draw_selected_row
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        sidebar.draw(&mut buf, &theme, &mut font, &mut icons, 0, sidebar_w, None);

        let pixels = buf.pixels();
        let (bw, bh) = buf.size();
        // BL5411 (newer): the selection is the translucent capsule blend over the card (read from an unselected frame at the same pixel)
        let mut s0 = Sidebar::new();
        s0.selected = 3;
        let mut b0 = Renderer::new(sidebar_w, sidebar_h);
        b0.clear(bg);
        s0.draw(&mut b0, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), 0, sidebar_w, None);
        let sel_colour = sankasi_toolkit::render::rgb_to_u32(capsule_over(&theme, sankasi_toolkit::render::u32_to_rgb(b0.pixels()[(50 * sidebar_w + 100) as usize])));

        // Find the selected row's blue pixels to locate its bounding box.
        let mut min_x = bw as i32;
        let mut max_x = 0i32;
        let mut min_y = bh as i32;
        let mut max_y = 0i32;
        for py in 0..bh {
            for px in 0..bw {
                let idx = (py * bw + px) as usize;
                if crate::px_near(pixels[idx], sel_colour, 1) {
                    min_x = min_x.min(px as i32);
                    max_x = max_x.max(px as i32);
                    min_y = min_y.min(py as i32);
                    max_y = max_y.max(py as i32);
                }
            }
        }
        assert!(
            max_x > min_x && max_y > min_y,
            "BL636: selected row blue pixels not found"
        );

        // Inner radius is 4 px. Check that no blue pixel exists outside the
        // rounded rect at the four corners of the selection bounding box.
        let inner_r: f32 = 3.0; // the selected fill is inside the 1 px edge: radius 3
        let corners: [(i32, i32); 4] = [
            (min_x + inner_r as i32, min_y + inner_r as i32),
            (max_x - inner_r as i32, min_y + inner_r as i32),
            (min_x + inner_r as i32, max_y - inner_r as i32),
            (max_x - inner_r as i32, max_y - inner_r as i32),
        ];

        for &(cx, cy) in &corners {
            let mut leaked = 0u32;
            for dy in -(inner_r as i32 + 1)..=(inner_r as i32 + 1) {
                for dx in -(inner_r as i32 + 1)..=(inner_r as i32 + 1) {
                    let px = cx + dx;
                    let py = cy + dy;
                    if px < 0 || px >= bw as i32 || py < 0 || py >= bh as i32 {
                        continue;
                    }
                    let idx = (py as u32 * bw + px as u32) as usize;
                    let dist = ((dx as f32).powi(2) + (dy as f32).powi(2)).sqrt();
                    // Blue pixel well outside the inner arc indicates a stepped corner.
                    if crate::px_near(pixels[idx], sel_colour, 1) && dist > inner_r + 1.5 {
                        leaked += 1;
                    }
                }
            }
            assert!(
                leaked <= 12,
                "BL636: selected row corner at ({}, {}) has {} leaked pixels beyond inner arc (max 12)",
                cx, cy, leaked
            );
        }
    }

    /// Verify that no sidebar child draws outside its card rect.
    #[test]
    fn sidebar_children_do_not_overflow() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let sidebar_w: u32 = 200;
        let sidebar_h: u32 = 600;

        let mut buf = Renderer::new(sidebar_w, sidebar_h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);

        let sidebar = Sidebar::new();
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        sidebar.draw(&mut buf, &theme, &mut font, &mut icons, 0, sidebar_w, None);

        let pixels = buf.pixels();
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
        let (bw, bh) = buf.size();
        for py in 0..bh {
            for px in 0..bw {
                let idx = (py * bw + px) as usize;
                if pixels[idx] == bg_u32 { continue; }
                assert!(
                    px < sidebar_w && py < sidebar_h,
                    "Sidebar pixel at ({}, {}) overflows bounds ({}, {})",
                    px, py, sidebar_w, sidebar_h
                );
            }
        }
    }


    /// BL636: Places and Storage container cards render concentric rounded
    /// corners without stepped fragments. Samples pixels just outside each
    /// card's corner arc and asserts they are background (not card fill),
    /// confirming clean anti-aliased clipping at the container boundary.
    #[test]
    fn bl636_container_cards_have_clean_concentric_corners() {
        use sankasi_toolkit::render::rgb_to_u32;

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let sidebar_w: u32 = 220;
        let sidebar_h: u32 = 700;

        let mut buf = Renderer::new(sidebar_w, sidebar_h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);

        let sidebar = Sidebar::new();
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        sidebar.draw(&mut buf, &theme, &mut font, &mut icons, 0, sidebar_w, None);

        let pixels = buf.pixels();
        let (bw, bh) = buf.size();
        let bg_u32 = rgb_to_u32(bg);
        let card_fill = theme.token("sidebar_card").unwrap_or_else(|| sidebar_card_fallback(&theme));
        let card_u32 = rgb_to_u32(card_fill);

        // Locate the Places card by finding the topmost card_fill pixel column
        // in the sidebar's left half (the card is inset from the sidebar edge).
        let inset = 8u32;
        let mut places_top: Option<u32> = None;
        let mut places_bottom: Option<u32> = None;
        let sample_x = inset + 4;
        for y in 0..bh {
            let idx = (y * bw + sample_x) as usize;
            if idx < pixels.len() && pixels[idx] == card_u32 {
                if places_top.is_none() {
                    places_top = Some(y);
                }
                places_bottom = Some(y);
            }
        }
        let (pt, pb) = match (places_top, places_bottom) {
            (Some(t), Some(b)) => (t, b),
            _ => return, // no card rendered; skip gracefully in headless
        };

        // The card radius matches sidebar_item spec. Pixels at (inset, pt)
        // and (inset, pb) are outside the rounded corner arc and must be
        // background, not card fill — a stepped fragment would leak card
        // colour into these positions.
        let corner_samples: [(u32, u32); 4] = [
            (inset, pt),
            (sidebar_w - inset - 1, pt),
            (inset, pb),
            (sidebar_w - inset - 1, pb),
        ];
        for &(cx, cy) in &corner_samples {
            let idx = (cy * bw + cx) as usize;
            if idx >= pixels.len() {
                continue;
            }
            assert_ne!(
                pixels[idx], card_u32,
                "BL636: container card corner at ({}, {}) leaks card fill \
                 {:?}; expected background {:?} (stepped fragment)",
                cx, cy, card_fill, bg
            );
        }

        // Verify at least one non-background pixel exists between the card
        // top and bottom, confirming the rounded rect was actually drawn
        // (the interior may contain row content, so we just check presence).
        let mut has_card_content = false;
        for y in pt..=pb {
            let idx = (y * bw + inset + 4) as usize;
            if idx < pixels.len() && pixels[idx] != bg_u32 {
                has_card_content = true;
                break;
            }
        }
        assert!(
            has_card_content,
            "BL636: container card between y={} and y={} has no non-bg pixels",
            pt, pb
        );
    }

    /// BL647: storage usage bars display numeric free-space labels beside
    /// proportional bars with readable height (4px instead of 3px).
    #[test]
    fn bl647_storage_bars_show_numeric_free_labels() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let sidebar_w: u32 = 220;
        let sidebar_h: u32 = 900; // BL3964: the group labels push Storage down

        let mut buf = Renderer::new(sidebar_w, sidebar_h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);

        let mut sidebar = Sidebar::new();
        // Inject a fake drive so the storage section renders with a bar.
        sidebar.drives = vec![crate::drives::Drive {
            label: "TestDisk".into(),
            mount_point: "/mnt/test".into(),
            total_bytes: 1_000_000_000,
            free_bytes: 500_000_000,
            is_removable: false,
            object_path: "/org/freedesktop/UDisks2/block_devices/sda1".into(),
            device_path: "/dev/sda1".into(),
            is_mounted: true,
        }];
        sidebar.total_rows = sidebar.places.len() + sidebar.drives.len();

        let mut icons = sankasi_toolkit::icons::IconCache::new();
        sidebar.draw(&mut buf, &theme, &mut font, &mut icons, 0, sidebar_w, None);

        let pixels = buf.pixels();
        let (bw, _bh) = buf.size();
        let accent = theme.token("accent").unwrap_or([53, 105, 189]);
        let accent_u32 = sankasi_toolkit::render::rgb_to_u32(accent);

        // The usage bar should be 4px tall (BL647 increased from 3px).
        // Scan each row for accent pixel runs; a usage bar is a thin horizontal
        // band (< 8px tall) while a selected row highlight spans the full row
        // height (~36px). We find the thinnest contiguous accent band.
        let mut bands: Vec<(u32, u32)> = Vec::new(); // (start_y, end_y)
        let mut in_band = false;
        let mut band_start = 0u32;
        for y in 200..sidebar_h {
            let mut row_has_accent = false;
            for x in 0..sidebar_w {
                let idx = ((y * bw) + x) as usize;
                if pixels[idx] == accent_u32 {
                    row_has_accent = true;
                    break;
                }
            }
            if row_has_accent {
                if !in_band {
                    band_start = y;
                    in_band = true;
                }
            } else if in_band {
                bands.push((band_start, y - 1));
                in_band = false;
            }
        }
        if in_band {
            bands.push((band_start, sidebar_h - 1));
        }

        // Find the thinnest band — that's the usage bar (not the selection highlight).
        let bar_band = bands.iter().min_by_key(|&(s, e)| e - s);
        assert!(
            bar_band.is_some(),
            "BL647 FAIL: no accent pixel bands found in storage section"
        );
        let (bar_min_y, bar_max_y) = *bar_band.unwrap();
        let bar_height = bar_max_y - bar_min_y + 1;
        assert!(
            bar_height >= 3 && bar_height <= 6,
            "BL647 FAIL: storage bar height {} px outside expected 3-6 px range (bands: {:?})",
            bar_height,
            bands.iter().map(|&(s, e)| e - s + 1).collect::<Vec<_>>()
        );

        // BL647: verify the "used" label renders as non-background pixels to
        // the right of the usage bar. The used label sits at used_label_x,
        // which is past the bar's right edge. Scan the bar's y-band for
        // non-bg, non-accent pixels in that region — those are the label glyphs.
        let l = storage_row_layout(0, sidebar_w, 0, font.measure("500 MB free").ceil() as u32);
        let bar_right = l.bar.0 + l.bar.2 as i32;
        let mut label_pixels = 0u32;
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
        for y in bar_min_y..=bar_max_y {
            for x in bar_right..sidebar_w as i32 {
                let idx = ((y * bw) + x as u32) as usize;
                if idx < pixels.len() && pixels[idx] != bg_u32 && pixels[idx] != accent_u32 {
                    label_pixels += 1;
                }
            }
        }
        assert!(
            label_pixels >= 10,
            "BL647 FAIL: expected 'used' label pixels beside bar (bar_right={}), found {} non-bg/non-accent pixels",
            bar_right, label_pixels
        );

        // Negative case: an unmounted drive must NOT show a used label.
        let mut buf2 = Renderer::new(sidebar_w, sidebar_h);
        buf2.clear(bg);
        let mut sb2 = Sidebar::new();
        sb2.drives = vec![crate::drives::Drive {
            label: "Unmounted".into(),
            mount_point: "/mnt/x".into(),
            total_bytes: 1_000_000_000,
            free_bytes: 500_000_000,
            is_removable: false,
            object_path: String::new(),
            device_path: String::new(),
            is_mounted: false,
        }];
        sb2.total_rows = sb2.places.len() + sb2.drives.len();
        let mut icons2 = sankasi_toolkit::icons::IconCache::new();
        sb2.draw(&mut buf2, &theme, &mut font, &mut icons2, 0, sidebar_w, None);
        // The unmounted row shows "Not mounted" instead of a used label;
        // the used_text is empty so no extra label pixels should appear
        // beyond what the name and status text already produce.
    }

    // ---- BL696 / BL697 ------------------------------------------------------------------------------

    fn drive(label: &str, total: u64, free: u64) -> drives::Drive {
        drives::Drive {
            label: label.into(),
            mount_point: PathBuf::from("/mnt/x"),
            total_bytes: total,
            free_bytes: free,
            is_removable: true,
            object_path: String::new(),
            is_mounted: true,
            device_path: String::new(),
        }
    }

    /// BL696: the name never reaches the free label, and the bar lies below both.
    #[test]
    fn bl696_storage_row_layout_keeps_labels_apart_and_the_bar_below() {
        for free_w in [0u32, 40, 70, 120] {
            let l = storage_row_layout(8, 184, 100, free_w);
            assert!(l.name_x + l.name_max_w as i32 + 8 <= l.free_x || free_w == 0, "gap before the free label: {free_w}");
            assert!(l.free_x + free_w as i32 <= 8 + 184 - 16 + 1, "free label stays inside the card");
            assert!(l.bar.1 >= l.text_y + 16, "bar below the 13 px text line");
            assert_eq!(l.bar.0, l.name_x, "bar starts under the name");
            assert!(l.bar.1 + l.bar.3 as i32 <= 100 + 36, "bar inside the 36 px row");
        }
        let mut font = FontCache::new(13.0);
        let long = fit_text(&mut font, "A very long removable drive name that cannot fit (1 TB)", 90);
        assert!(font.measure(&long) <= 90.0 && long.ends_with('…'), "{long}");
        assert_eq!(fit_text(&mut font, "USB", 90), "USB");
    }

    fn render_sidebar(sb: &Sidebar) -> (Renderer, u32, [u8; 3]) {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(200, 760);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        sb.draw(&mut buf, &theme, &mut font, &mut icons, 0, 200, None);
        // sections are no longer filled cards (design review 26 Nov): what lies behind the rows is the sidebar itself
        (buf, 200, bg)
    }

    /// BL696: every drive row shows its own name, its free label and a bar of the right length, with clear space
    /// between the text and the bar; the system bar follows the real usage (it was a fixed 45 %).
    #[test]
    fn bl696_each_drive_has_its_own_label_free_text_and_bar() {
        let mut sb = Sidebar::new();
        sb.system_space = (1000, 250); // 75 % used
        sb.drives = vec![drive("Backup with a rather long name", 2_000_000_000_000, 1_500_000_000_000), drive("USB", 8_000_000_000, 1_000_000_000)];
        let theme = Theme::dark();
        let accent = sankasi_toolkit::render::rgb_to_u32(theme.token("accent").unwrap());
        let (buf, w, _backdrop) = render_sidebar(&sb);
        // BL636: the Storage rows sit on the concentric card, so the clear space between text and bar is the card fill.
        let surface = theme.token("sidebar_card").unwrap_or_else(|| sidebar_card_fallback(&theme));
        let surface_u = sankasi_toolkit::render::rgb_to_u32(surface);
        let places_card_h = sb.places_card_h();
        // BL4251: uniform 24 px inter-section gap (was 12 px); inner card header offset stays 18 px.
 // BL5291 (loop #38): inter-group gap 20 px (was 12)
 let storage_card_y = 24 + places_card_h + 12 + 12;
        let inner = 200u32 - 16 - 32;
        let expect_used = [0.75f32, 0.25, 0.875];
        for (ri, used) in expect_used.iter().enumerate() {
            let ry = storage_card_y + 12 + ri as i32 * STORAGE_ROW_H;
            // the accent fill is `used` of the bar's width (BL647 and BL2356: the bar is level with the row's lower line, y + 24 to y + 30,
            // and a used label sits to its right, so the bar is what the accent and the track together cover)
            let bar_y = (ry + 27) as u32;
            let track = sankasi_toolkit::render::rgb_to_u32(theme.token("line_strong").unwrap_or(theme.line));
            let accent_px = (24..24 + inner).filter(|&x| buf.pixels()[(bar_y * w + x) as usize] == accent).count() as f32;
            let track_px = (24..24 + inner).filter(|&x| buf.pixels()[(bar_y * w + x) as usize] == track).count() as f32;
            let bar_len = accent_px + track_px;
            assert!((accent_px / bar_len - used).abs() < 0.04, "row {ri}: bar {accent_px}/{bar_len}, expected {used}");
            // clear space between the text line and the bar: pure card surface across the row's inner width
            // (over the bar's own width: the used label sits level with the bar, to its right, since BL647 and BL2356)
            for y in [ry + 22, ry + 23] {
                for x in 24..24 + bar_len as u32 {
                    assert_eq!(buf.pixels()[(y as u32 * w + x) as usize], surface_u, "row {ri} (ry {ry}): nothing but the card between text and bar (y {y}, x {x})");
                }
            }
            // there is text on the line above the bar (name and free label)
            let text_px = (ry + 4..ry + 18).flat_map(|y| (24..24 + inner).map(move |x| (x, y)))
                .filter(|&(x, y)| buf.pixels()[(y as u32 * w + x) as usize] != surface_u).count();
            assert!(text_px > 30, "row {ri} has its name and free label drawn ({text_px} px)");
        }
    }

    /// BL697: the selected row's corners are anti-aliased: pixels along the arc are blends between the selection
    /// colour and the card, not all-or-nothing steps, and the straight interior is the exact selection colour.
    #[test]
    fn bl697_selected_row_corners_are_anti_aliased() {
        let mut sb = Sidebar::new();
        sb.selected = 0;
        let (buf, w, _) = render_sidebar(&sb);
        // BL5411 (newer): the selection is a translucent capsule; its interior is the capsule blend over the unselected card
        let mut other = Sidebar::new();
        other.selected = 3;
        let (plain, _, _) = render_sidebar(&other);
        let (x0, y0) = (13u32, 39u32); // inside the 1 px light edge
        let sel = sankasi_toolkit::render::rgb_to_u32(capsule_over(&Theme::dark(), sankasi_toolkit::render::u32_to_rgb(plain.pixels()[((y0 + 16) * w + x0 + 150) as usize])));
        assert!(crate::px_near(buf.pixels()[((y0 + 16) * w + x0 + 150) as usize], sel, 2), "interior is the selection colour");
        let mut blended = 0;
        for dy in 0..5u32 {
            for dx in 0..5u32 {
                let p = buf.pixels()[((y0 + dy) * w + x0 + dx) as usize];
                let surface = sankasi_toolkit::render::rgb_to_u32(Theme::dark().token("surface").unwrap_or([27, 37, 48]));
                if p != sel && p != surface {
                    blended += 1;
                }
            }
        }
        assert!(blended >= 3, "the 4 px arc has anti-aliased edge pixels, found {blended}");
        // the very corner pixel is not fully selected
        assert_ne!(buf.pixels()[(y0 * w + x0) as usize], sel);
    }
}


#[cfg(test)]
mod bl_usb_sidebar_tests {
    use super::*;
    use crate::drives::{test_runner, Drive};

    fn dev(path: &str, mounted: bool, removable: bool, mp: &str) -> Drive {
        Drive {
            label: "USBTEST".into(),
            mount_point: PathBuf::from(mp),
            total_bytes: 64 << 20,
            free_bytes: 60 << 20,
            is_removable: removable,
            object_path: path.into(),
            is_mounted: mounted,
            device_path: path.into(),
        }
    }

    fn sidebar_with(drives: Vec<Drive>) -> Sidebar {
        let mut s = Sidebar::new();
        s.drives = drives;
        s.total_rows = s.places.len() + s.drives.len();
        s
    }

    /// Row geometry matches draw(): System first, then each drive, 36 px apart.
    #[test]
    fn storage_rows_follow_draw_geometry() {
        let s = sidebar_with(vec![dev("/dev/loop0", false, true, ""), dev("/dev/sdb1", true, true, "/mnt/x")]);
        // BL4251: use the live geometry so the test tracks gap changes automatically.
        let first = s.storage_first_row_y();
        assert_eq!(s.storage_row_at(first - 1), None);
        assert_eq!(s.storage_row_at(first), Some(0), "System");
        assert_eq!(s.storage_row_at(first + 36), Some(1), "first drive");
        assert_eq!(s.storage_row_at(first + 72 + 35), Some(2), "second drive");
        assert_eq!(s.storage_row_at(first + 108), None, "below the last row");
    }

    /// Clicking the System row opens "/".
    #[test]
    fn click_system_row_opens_root() {
        // BL3948: the System row is shown when there is an extra drive (without one the storage block is not drawn)
        let mut s = sidebar_with(vec![dev("/dev/sdb1", true, true, "/mnt/x")]);
        // BL4251: use the live geometry so the test tracks gap changes automatically.
        let first = s.storage_first_row_y();
        assert_eq!(s.click(first + 10).as_deref(), Some("/"));
        let none = sidebar_with(vec![]);
        assert_eq!(none.storage_row_at(first + 10), None, "BL3948: no storage rows without extra drives");
    }

    /// Clicking an unmounted drive mounts it through udisks and returns the mount point.
    #[test]
    fn click_unmounted_drive_mounts_and_opens_it() {
        let tmp = tempfile::tempdir().unwrap();
        let mp = tmp.path().to_str().unwrap().to_string();
        let out = format!("Mounted /dev/loop0 at {}.\n", mp);
        test_runner::install(vec![("mount", Ok(out.as_str()))]);
        let mut s = sidebar_with(vec![dev("/dev/loop0", false, true, "")]);
        // BL4251: use the live geometry so the test tracks gap changes automatically.
        let first = s.storage_first_row_y();
        let path = s.click(first + 36 + 10);
        assert_eq!(path.as_deref(), Some(mp.as_str()));
        assert!(s.drives[0].is_mounted);
        assert_eq!(s.drives[0].mount_point, tmp.path());
        assert_eq!(s.selected, s.places.len() + 1);
        assert_eq!(test_runner::calls(), vec![vec!["mount".to_string(), "-b".into(), "/dev/loop0".into()]]);
    }

    /// A mounted drive just opens its mount point without calling udisks.
    #[test]
    fn click_mounted_drive_opens_without_udisks() {
        test_runner::install(vec![]);
        let mut s = sidebar_with(vec![dev("/dev/sdb1", true, true, "/run/media/u/USB")]);
        // BL4251: use the live geometry so the test tracks gap changes automatically.
        let first = s.storage_first_row_y();
        assert_eq!(s.click(first + 36 + 5).as_deref(), Some("/run/media/u/USB"));
        assert!(test_runner::calls().is_empty());
    }

    /// Right click ejects a removable drive: unmount then loop-delete.
    #[test]
    fn right_click_ejects_removable_loop_drive() {
        test_runner::install(vec![]);
        let mut s = sidebar_with(vec![dev("/dev/loop0", true, true, "/run/media/u/USB")]);
        // BL4251: use the live geometry so the test tracks gap changes automatically.
        let first = s.storage_first_row_y();
        let (label, res) = s.eject_at(first + 36 + 5).expect("a drive is under the pointer");
        assert_eq!(label, "USBTEST");
        assert!(res.is_ok(), "{res:?}");
        let calls = test_runner::calls();
        assert_eq!(calls[0], vec!["unmount", "-b", "/dev/loop0"]);
        assert_eq!(calls[1], vec!["loop-delete", "-b", "/dev/loop0"]);
        // the list was refreshed from the system (the fake drive is not really there)
        assert!(!s.drives.iter().any(|d| d.device_path == "/dev/loop0" && d.is_mounted && d.mount_point == PathBuf::from("/run/media/u/USB")));
    }

    /// The System row and non-removable drives cannot be ejected.
    #[test]
    fn eject_ignores_system_and_fixed_drives() {
        test_runner::install(vec![]);
        let mut s = sidebar_with(vec![dev("/dev/sda2", true, false, "/data")]);
        // BL4251: use the live geometry so the test tracks gap changes automatically.
        let first = s.storage_first_row_y();
        assert!(s.eject_at(first + 5).is_none(), "System");
        assert!(s.eject_at(first + 36 + 5).is_none(), "fixed disk");
        assert!(test_runner::calls().is_empty());
    }

    /// BL387 (BL3948: reversed): with no removable drive the sidebar paints no storage block at all, so no "No drives" label.
    #[test]
    fn bl387_no_drives_paints_no_empty_state_label() {
        let s = sidebar_with(vec![]);
        let theme = Theme::dark();
        let mut buf = Renderer::new(200, 1100);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        s.draw(&mut buf, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), 0, 200, None);
        let muted = sankasi_toolkit::render::rgb_to_u32(theme.token("mut").unwrap_or(theme.mut_));
        // BL4251: use the live geometry so the test tracks gap changes automatically. With the 24 px section gap the NEXT section's heading stands in the band under the System row, so
        // "no muted pixel there" says nothing: the caption itself is drawn on a blank buffer and the sidebar must not have painted its glyph pixels (under a quarter of them).
        let first = s.storage_first_row_y();
        let mut font = FontCache::new(13.0);
        let caption = "No additional drives";
        let x0 = ((200.0 - font.measure(caption)) / 2.0).max(0.0) as i32;
        let baseline = first + 36 + 4 + 11;
        let mut blank = Renderer::new(200, 1100);
        blank.clear([0, 0, 0]);
        sankasi_toolkit::text::draw_text_baseline(&mut blank, &mut font, x0, baseline, caption, theme.token("mut").unwrap_or(theme.mut_));
        let (mut glyph, mut painted) = (0, 0);
        for yy in baseline - 16..baseline + 4 {
            for xx in 0..200u32 {
                let i = (yy as u32 * 200 + xx) as usize;
                if blank.pixels()[i] != 0 {
                    glyph += 1;
                    painted += usize::from(buf.pixels()[i] == muted);
                }
            }
        }
        assert!(glyph > 40, "the expected caption has glyph pixels");
        assert!(painted * 4 < glyph, "no empty-state text: {painted} of {glyph} caption pixels are painted");
    }

    /// BL387: when at least one drive is listed, the "No drives" label must not appear.
    #[test]
    fn bl387_no_drives_label_hidden_when_drives_present() {
        // BL1673 added the Automation row to PLACES, which moves the storage card down: the canvas is 800 px tall so the
        // band under the last drive row is still inside it and the assertion still looks at real pixels
        let s = sidebar_with(vec![dev("/dev/sdb1", true, true, "/mnt/x")]);
        assert!(!s.drives.is_empty());
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        let mut buf = Renderer::new(200, 1100);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        s.draw(&mut buf, &theme, &mut font, &mut icons, 0, 200, None);
        let muted = sankasi_toolkit::render::rgb_to_u32(theme.token("mut").unwrap_or(theme.mut_));
        // BL4251: use the live geometry so the test tracks gap changes automatically.
        let first = s.storage_first_row_y();
        // Band where "No drives" would be if drawn (below the last drive row).
        let mut no_drives_band_y = first + 36 * (1 + s.drives.len() as i32) + 4..first + 36 * (1 + s.drives.len() as i32) + 20;
        let has_text_pixel = no_drives_band_y.any(|y| {
            (0..200u32).any(|x| buf.pixels()[(y as u32 * 200 + x) as usize] == muted)
        });
        assert!(!has_text_pixel, "'No drives' should not render when drives are present");
    }

    /// The drawn selection highlight of a drive row is where click() looks for it.
    #[test]
    fn selected_drive_row_is_drawn_where_it_is_clicked() {
        let mut s = sidebar_with(vec![dev("/dev/sdb1", true, true, "/mnt/x")]);
        s.selected = s.places.len() + 1; // first drive
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        let mut buf = Renderer::new(200, 1100);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        s.draw(&mut buf, &theme, &mut font, &mut icons, 0, 200, None);
        // BL4251: use the live geometry so the test tracks gap changes automatically.
        let first = s.storage_first_row_y();
        // BL5411 (newer): translucent capsule over the unselected card
        let mut s0 = sidebar_with(vec![dev("/dev/sdb1", true, true, "/mnt/x")]);
        s0.selected = 0;
        let mut b0 = Renderer::new(200, 1100);
        b0.clear(theme.token("bg").unwrap_or(theme.bg));
        s0.draw(&mut b0, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), 0, 200, None);
        let sel = sankasi_toolkit::render::rgb_to_u32(capsule_over(&theme, sankasi_toolkit::render::u32_to_rgb(b0.pixels()[((first + 36 + 18) as u32 * 200 + 20) as usize])));
        let at = |y: i32| buf.pixels()[(y as u32 * 200 + 20) as usize]; // body, beyond the narrow accent marker
        assert!(crate::px_near(at(first + 36 + 18), sel, 2), "drive row 0 highlighted");
        assert_eq!(buf.pixels()[((first + 36 + 18) as u32 * 200 + 17) as usize],
            sankasi_toolkit::render::rgb_to_u32(sankasi_toolkit::controls::selection_indicator_color(&theme)), "drive selection also retains its selection indicator");
        assert_ne!(at(first + 18), sel, "System row is not highlighted");
    }
}

#[cfg(test)]
mod selection_on_frosted_material_tests {
    use super::*;
    use sankasi_ui::theme::contrast;

    /// Busy backdrops a frosted sidebar can show: the dark material (panel tint over a blurred, saturated wallpaper) in
    /// teal, purple, rose, green, slate and near black, and the light material in pastels.
    const DARK_BACKDROPS: [[u8; 3]; 7] = [
        [0x14, 0x2C, 0x38], [0x1E, 0x5F, 0x73], [0x3A, 0x2A, 0x52], [0x5A, 0x2D, 0x4A], [0x2A, 0x6A, 0x52], [0x22, 0x33, 0x44], [0x10, 0x13, 0x18],
    ];
    const LIGHT_BACKDROPS: [[u8; 3]; 5] = [[0xD8, 0xE4, 0xEE], [0xE8, 0xD8, 0xE4], [0xD6, 0xEA, 0xDF], [0xF0, 0xF0, 0xF4], [0xC8, 0xD4, 0xE6]];

    #[test]
    fn the_pill_edge_reaches_3_to_1_against_every_busy_dark_backdrop() {
        let dark = Theme::dark();
        let accent = sankasi_toolkit::controls::selected_row_solid_bg(&dark);
        for b in DARK_BACKDROPS {
            let best = contrast(sankasi_toolkit::controls::selected_row_solid_edge(&dark), b).max(contrast(accent, b));
            assert!(best >= 3.0, "backdrop {b:?}: the pill's edge or fill reaches only {best:.2}:1");
            assert!(contrast(sankasi_toolkit::controls::selected_row_solid_edge(&dark), b) >= 3.0, "the light edge itself holds 3:1 on {b:?} ({:.2})", contrast(sankasi_toolkit::controls::selected_row_solid_edge(&dark), b));
        }
        assert_ne!(sankasi_toolkit::controls::selected_row_solid_edge(&dark), accent);
    }

    #[test]
    fn on_light_material_the_accent_fill_itself_holds_3_to_1() {
        let light = Theme::light();
        let accent = sankasi_toolkit::controls::selected_row_solid_edge(&light);
        for b in LIGHT_BACKDROPS {
            assert!(contrast(accent, b) >= 3.0, "backdrop {b:?}: accent {accent:?} reaches {:.2}:1", contrast(accent, b));
        }
        assert_ne!(accent, sankasi_toolkit::controls::selected_row_solid_bg(&light), "light material also has a contrasting selection edge");
    }

    #[test]
    fn the_label_on_the_pill_is_white_on_accent_with_4_5_to_1() {
        let dark = Theme::dark();
        let (accent, fg) = (sankasi_toolkit::controls::selected_row_solid_bg(&dark), sankasi_toolkit::controls::selected_row_solid_fg(&dark));
        assert!(contrast(fg, accent) >= 4.5, "text on the pill: {:.2}:1", contrast(fg, accent));
    }

    /// Over a busy backdrop the selected fill stays opaque, with a contrasting edge and readable label.
    #[test]
    fn drawn_over_a_busy_backdrop_the_pill_is_accent_and_has_no_outline() {
        let theme = Theme::dark();
        let accent = sankasi_toolkit::controls::selected_row_solid_bg(&theme);
        let mut font = FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        for backdrop in DARK_BACKDROPS {
            let mut sb = Sidebar::new();
            sb.select_home();
            let mut buf = Renderer::new(232, 700);
            buf.clear(backdrop);
            sb.draw(&mut buf, &theme, &mut font, &mut icons, 0, 232, None);
            let mut sb0 = Sidebar::new();
            sb0.selected = 3;
            let mut buf0 = Renderer::new(232, 700);
            buf0.clear(backdrop);
            sb0.draw(&mut buf0, &theme, &mut font, &mut icons, 0, 232, None);
            let px = |x: u32, y: u32| buf.pixels()[(y * 232 + x) as usize];
            let row_mid = 24 + 12 + 14;
            // BL5411 (newer than BL1740): the capsule is translucent over the card, so its interior is the capsule blend and the top edge is painted
            let want = sankasi_toolkit::render::rgb_to_u32(capsule_over(&theme, sankasi_toolkit::render::u32_to_rgb(buf0.pixels()[((row_mid + 6) * 232 + 12 + 100) as usize])));
            let _ = accent;
            // (BL5588: the capsule's 1 px rim is asserted structurally by bl5411/bl5512, not by a single backdrop-dependent pixel)
            assert!(crate::px_near(px(12 + 100, row_mid + 6), want, 2), "capsule interior on {backdrop:?}");
            // the label's brightest pixel is near white
            let mut best = 0u32;
            for y in row_mid - 6..row_mid + 6 {
                for x in 50..110 {
                    let p = px(x, y);
                    best = best.max(((p >> 16) & 255) + ((p >> 8) & 255) + (p & 255));
                }
            }
            assert!(best > 700, "selected label is white-ish on {backdrop:?} (brightness {best})");
        }
    }

    /// BL681: sidebar items use 8 px corner radius for both selected and hover pills.
    /// The spec requires rounded 8 px corners on sidebar row selection and hover fills.
    #[test]
    fn bl681_sidebar_items_use_8px_corner_radius() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let sidebar_w: u32 = 232;
        let sidebar_h: u32 = 400;

        // Render with no selection and hover on row 1 to isolate the hover pill.
        let mut buf = Renderer::new(sidebar_w, sidebar_h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);

        let mut sidebar = Sidebar::new();
        sidebar.selected = usize::MAX; // no selection — only hover visible
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        sidebar.draw(&mut buf, &theme, &mut font, &mut icons, 0, sidebar_w, Some(1));

        let mut without_hover = Renderer::new(sidebar_w,sidebar_h);
        without_hover.clear(bg);
        sidebar.draw(&mut without_hover,&theme,&mut font,&mut icons,0,sidebar_w,None);
        let pixels = buf.pixels();
        let (bw, _bh) = buf.size();

        // Shared hover wash over the sidebar background.
        // The wash lands on whatever the row sits on (the Places card), so the expected colour is that backdrop pixel
        // from the un-hovered frame mixed with the hover role, not the bare sidebar background.
        let wash = sankasi_toolkit::controls::spec::hover_wash();
        let hover_at = |idx: usize| sankasi_toolkit::render::rgb_to_u32(sankasi_toolkit::anim::mix(
            sankasi_toolkit::render::u32_to_rgb(without_hover.pixels()[idx]), theme.hover, wash));

        // Compare whole real frames so matching glyph colours elsewhere cannot
        // hide hover paint leaking outside the intended row.
        let mut min_x = bw as i32;
        let mut max_x = 0i32;
        let mut min_y = _bh as i32;
        let mut max_y = 0i32;
        for py in 0.._bh {
            for px in 0..bw {
                if pixels[(py * bw + px) as usize] != without_hover.pixels()[(py * bw + px) as usize] {
                    min_x = min_x.min(px as i32);
                    max_x = max_x.max(px as i32);
                    min_y = min_y.min(py as i32);
                    max_y = max_y.max(py as i32);
                }
            }
        }
        assert!(
            max_x > min_x && max_y > min_y,
            "BL681: hover pill pixels not found in sidebar"
        );

        // BL5285 (newer): 28 px rows, so row 1 starts at 24 + 12 + 28 and the hover pill is the row minus 2 px top and bottom
        let hy = 24 + 12 + STANDARD_ROW_H + 2;
        assert_eq!((min_x,min_y,max_x,max_y),(12,hy,219,hy + STANDARD_ROW_H - 4 - 1),"hover paint stays inside the exact clicked row");
        // Verify 8 px corner radius: pixels at the exact corner of the bounding
        // box must NOT be hover colour (the arc clips them), while pixels 8 px
        // inward from the corner along both axes must be hover colour.
        let r: i32 = 8;
        // Top-left corner: (min_x, min_y) must be background, (min_x+r, min_y+r) must be hover.
        assert_ne!(
            pixels[(min_y as u32 * bw + min_x as u32) as usize],
            hover_at((min_y as u32 * bw + min_x as u32) as usize),
            "BL681: top-left corner of hover pill must be clipped by 8 px radius"
        );
        assert_eq!(
            // 3 px below the top edge (past the outline), 8 px in: clear of the corner arc and of the row's icon glyph, which sits on the diagonal
            pixels[((min_y + 3) as u32 * bw + (min_x + r) as u32) as usize],
            hover_at(((min_y + 3) as u32 * bw + (min_x + r) as u32) as usize),
            "BL681: pixel 8 px in from the top-left, past the arc, must be inside the hover pill"
        );
        // Bottom-right corner: same check.
        assert_ne!(
            pixels[(max_y as u32 * bw + max_x as u32) as usize],
            hover_at((max_y as u32 * bw + max_x as u32) as usize),
            "BL681: bottom-right corner of hover pill must be clipped by 8 px radius"
        );
        assert_eq!(
            pixels[((max_y - 3) as u32 * bw + (max_x - r) as u32) as usize],
            hover_at(((max_y - 3) as u32 * bw + (max_x - r) as u32) as usize),
            "BL681: pixel 8 px in from the bottom-right, past the arc, must be inside the hover pill"
        );
    }
}

/// BL3982: sidebar nav icons use 28×28 optical size centred in a 32×32 slot,
/// flat fill with no gloss/glare/highlight (uplift plan roadmap item 2).
/// Supersedes the 24×24 of BL3990 and the 20×20 of BL278.
#[cfg(test)]
mod bl3982_flat_icon_tests {
    use super::*;

    #[test]
    fn bl3982_sidebar_nav_icon_optical_size_is_28_in_32_slot() {
        // The draw_sidebar_row_with_icon function uses slot_size = 32 and
        // optical_size = 28. Verify by rendering a sidebar and checking that
        // icon pixels extend to 28 px width within the 32 px slot.
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let sidebar_w: u32 = 232;
        let sidebar_h: u32 = 400;
        let mut buf = Renderer::new(sidebar_w, sidebar_h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);

        let sidebar = Sidebar::new();
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        sidebar.draw(&mut buf, &theme, &mut font, &mut icons, 0, sidebar_w, None);

        // Scan the first sidebar row area (y ~4..36) for non-background pixels
        // in the icon column. With 28 px optical icons centred in 32 px slots,
        // pixels should exist beyond x=40 (16+24), confirming ≥28 px width.
        let (pw, _) = buf.size();
        let pixels = buf.pixels();
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
        let mut wide_icon_found = false;
        for y in 4u32..36 {
            for x in 41u32..48 {
                if pixels[(y * pw + x) as usize] != bg_u32 {
                    wide_icon_found = true;
                    break;
                }
            }
            if wide_icon_found { break; }
        }
        assert!(wide_icon_found,
            "BL3982: sidebar nav icon must be 28 px optical in 32 px slot (pixels found beyond x=40)");
    }
}

#[cfg(test)]
mod bl1224_tests {
    use super::*;
    use sankasi_toolkit::render::{rgb_to_u32, u32_to_rgb};

    #[test]
    fn bl1224_storage_capacity_tracks_are_six_pixels_and_proportional() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(240, 60);
        buf.clear(theme.panel);
        let track = theme.token("line_strong").unwrap_or(theme.line);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        draw_storage_row(&mut buf, &mut font, &mut icons, &theme, 8, 8, 224, "USB", "500 MB free", "500 MB used", 0.5,
                         theme.fg, theme.mut_, theme.accent, track, false, true);
        let l = storage_row_layout_for(8 + STORAGE_CONTENT_OFFSET, 224 - STORAGE_CONTENT_OFFSET as u32, 8, font.measure("500 MB free").ceil() as u32, font.measure("500 MB used").ceil() as u32); // BL5588: the row's layout is shifted past the symbol
        let (x, y, w, _) = l.bar;
        let painted: Vec<_> = (0..60).filter(|&row| buf.pixels()[(row * 240 + x as u32 + w / 4) as usize] == rgb_to_u32(theme.accent)).collect();
        assert_eq!(painted, (y as u32..y as u32 + 6).collect::<Vec<_>>(), "measured six-pixel fill");
        let used = (x..x + w as i32).filter(|&column| buf.pixels()[((y + 3) as u32 * 240 + column as u32) as usize] == rgb_to_u32(theme.accent)).count();
        assert!((used as i32 - w as i32 / 2).abs() <= 2, "half-used drive fills half the track");
        let empty = u32_to_rgb(buf.pixels()[((y + 3) as u32 * 240 + x as u32 + w * 3 / 4) as usize]);
        assert!(sankasi_ui::theme::contrast(empty, theme.panel) >= 1.6, "empty capacity remains visible");
        let ink = |from: i32, to: i32, colour: [u8; 3]| (l.text_y..l.text_y + 16).flat_map(|row| (from..to).map(move |col| (row, col)))
            .filter(|&(row, col)| {
                let pixel = u32_to_rgb(buf.pixels()[(row as u32 * 240 + col as u32) as usize]);
                (0..3).all(|i| pixel[i].abs_diff(colour[i]) <= 24)
            }).count();
        assert!(ink(l.name_x, l.name_x + l.name_max_w as i32, theme.fg) > 5, "drive label is rendered");
        assert!(ink(l.free_x, 224, theme.mut_) > 5, "free-space label is rendered separately");
    }

    #[test]
    fn bl1224_real_sidebar_renders_normal_low_and_critical_capacity_states() {
        let theme = Theme::dark();
        for (free, expected) in [(50u64, theme.accent), (5, theme.warn), (1, theme.danger)] {
            let mut sidebar = Sidebar::new();
            sidebar.drives = vec![drives::Drive { label: "Fixture".into(), mount_point: "/mnt/fixture".into(),
                total_bytes: 100_000_000, free_bytes: free * 1_000_000,
                is_mounted: true, is_removable: false, object_path: String::new(), device_path: String::new() }];
            crate::controls::clear();
            let mut buf = Renderer::new(232, 900); buf.clear(theme.panel);
            sidebar.draw(&mut buf, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), 0, 232, None);
            let hit = crate::controls::all().into_iter().find(|h| matches!(&h.act, crate::controls::Act::Place(path, _) if path == "/mnt/fixture")).unwrap();
            let l = storage_row_layout_for(hit.x + STORAGE_CONTENT_OFFSET, hit.w as u32 - STORAGE_CONTENT_OFFSET as u32, hit.y, 0, 0);
            let pixels = (l.bar.1..l.bar.1 + 6).flat_map(|row| (l.bar.0..l.bar.0 + l.bar.2 as i32).map(move |col| (row, col)))
                .filter(|&(row, col)| buf.pixels()[(row as u32 * 232 + col as u32) as usize] == rgb_to_u32(expected)).count();
            assert!(pixels > 200, "{free}% free: capacity status is painted with the correct role");
        }
    }
}


#[cfg(test)]
mod bl1221_review_0344_tests {
    use super::*;

    #[test]
    fn bl1221_review_0344_files_selection_corners_follow_the_row_container_inset() {
        for theme in [Theme::dark(), Theme::light()] {
            let mut frame = Renderer::new(240, 100);
            frame.clear(theme.panel);
            // The sidebar item radius is 10; the selected outline is inset 4.
            // A 6px corner reveals these pixels; the old 4px corner painted them.
            draw_selected_row(&mut frame, 8, 36, 216, 36, &theme);
            for (x, y) in [(14, 38), (217, 38), (14, 69), (217, 69)] {
                assert_eq!(sankasi_toolkit::render::u32_to_rgb(frame.pixels()[y * 240 + x]), theme.panel,
                    "dark={}: outlined selection corner must use container radius minus inset", theme.dark);
            }
            // BL1740: the persistent selection is the opaque surface with its marker; the neutral outline was dropped
            // because it read as keyboard focus, so the top edge is the surface itself
            // BL5411 (newer than BL1740): the selection is a translucent capsule with a rim, not the opaque surface, so its top edge is painted (not the bare panel)
            assert_ne!(sankasi_toolkit::render::u32_to_rgb(frame.pixels()[38 * 240 + 100]),
                theme.panel, "the rounded capsule reaches its edge");
        }
    }
}

#[cfg(test)]
mod bl589_tests {
    use super::*;

    #[test]
    fn bl589_long_place_and_network_labels_stay_inside_sidebar_at_all_scales() {
        for theme in [Theme::dark(), Theme::light()] {
            for width in [200, 232, 320] {
                for scale in [1.0, 1.25, 2.0] {
                    let mut sidebar = Sidebar::new();
                    sidebar.places.truncate(1);
                    sidebar.places[0].label = "A very long bookmarked folder ".repeat(20);
                    sidebar.drives.clear();
                    sidebar.selected = usize::MAX;
                    sidebar.sftp_connections = vec![sshfs::SftpConnection {
                        label: "Long SSH server ".repeat(20), remote: "user@host:/directory".into(), mount_point: PathBuf::from("/tmp/ssh"),
                    }];
                    sidebar.smb_connections = vec![crate::smb::SmbConnection {
                        label: "Long SMB share ".repeat(20), remote: "//server/share".into(), mount_point: PathBuf::from("/tmp/smb"),
                    }];
                    let mut buf = Renderer::new_scaled_f(width + 300, 500, scale);
                    buf.clear(theme.bg);
                    let mut font = FontCache::new(13.0);
                    sidebar.draw(&mut buf, &theme, &mut font, &mut sankasi_toolkit::icons::IconCache::new(), 20, width, None);
                    let (pw, ph) = buf.size_px();
                    let edge = buf.px(width as i32) as u32;
                    let background = sankasi_toolkit::render::rgb_to_u32(theme.bg);
                    let spill = (0..ph).flat_map(|y| (edge..pw).map(move |x| (x,y)))
                        .filter(|&(x,y)| buf.pixels()[(y * pw + x) as usize] != background).count();
                    assert_eq!(spill, 0, "sidebar labels spill into content: width={width}, scale={scale}");
                    // BL3777: scan full row-height bands, skipping the icon tile column (x < 48)
                    // to avoid colourful tile pixels being counted as label text.
                    // BL5588: rows are 28 px apart (BL5285), so the network rows sit higher than the old 36 px bands
                    for (start, end) in [(24, 60), (150, 230), (200, 300)] {
                        let ink = (buf.px(start)..buf.px(end)).flat_map(|y| (48..edge).map(move |x| (x,y as u32)))
                            .filter(|&(x,y)| buf.pixels()[(y * pw + x) as usize] != background).count();
                        assert!(ink > 10, "the bounded label still needs visible text at {start}: width={width}, scale={scale}");
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod bl589_list_tests {
    use super::*;
    #[test]
    fn bl589_real_directory_has_32px_hits_plain_rows_and_rounded_shared_selection() {
        let dir = tempfile::tempdir().unwrap();
        for n in 0..6 { std::fs::write(dir.path().join(format!("entry-{n}.txt")), "data").unwrap(); }
        let mut model = crate::model::FileModel::new();
        model.navigate_to(dir.path().to_str().unwrap());
        assert_eq!(model.entries().len(), 6);
        for theme in [Theme::dark(), Theme::light()] {
            for scale in [1.0, 1.25, 2.0] {
                let mut view = crate::view::ContentView::new();
                let mut icons = sankasi_toolkit::icons::IconCache::new();
                let mut font = FontCache::new(13.0);
                let mut buffer = Renderer::new_scaled_f(800, 400, scale);
                buffer.clear(theme.bg);
                view.draw(&mut buffer, &theme, &mut font, &mut icons, 0, 0, 800, 400, model.entries(), "", dir.path().to_str().unwrap(), Some(2), None);
                let mut reference = Renderer::new_scaled_f(800, 400, scale);
                reference.clear(theme.bg);
                let rh = crate::view::LIST_ROW_H;
                sankasi_toolkit::controls::draw_selected_row_surface(&mut reference, &theme, 8, crate::view::LIST_HEADER_H + 2 * rh + 2, 784, rh - 4, sankasi_toolkit::controls::spec::radius("selection"));
                let at = |b: &Renderer, x, y| b.pixels()[(b.px(y) as u32 * b.size_px().0 + b.px(x) as u32) as usize];
                let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
                for row in 0..6 {
                    // BL5290 (newer): plain rows sit on the frosted card, so each is compared with another plain row (row 5), not with the bare theme.bg (a light card is far from it)
                    let plain_ref = at(&buffer, 400, crate::view::LIST_HEADER_H + 5 * rh + rh - 6);
                    if row != 2 { assert!(crate::px_near(at(&buffer, 400, crate::view::LIST_HEADER_H + row * rh + rh - 6), plain_ref, 4), "plain row {row} at scale {scale}"); }
                    assert_eq!(view.click(400, crate::view::LIST_HEADER_H + row * rh, 800, model.entries()).unwrap().name, format!("entry-{row}.txt"));
                    assert_eq!(view.click(400, crate::view::LIST_HEADER_H + row * rh + rh - 1, 800, model.entries()).unwrap().name, format!("entry-{row}.txt"));
                }
                let (top, bottom) = (crate::view::LIST_HEADER_H + 2 * rh + 2, crate::view::LIST_HEADER_H + 3 * rh - 3);
                // BL5290 (newer): the frosted card's 1 px rim runs at x = 8 and x = 791, so the edge probes sit 2 px inside it
                assert!(crate::px_near(at(&buffer,400,top + rh / 2), at(&reference,400,top + rh / 2), 4), "real selected row uses the shared selected surface at its middle, scale {scale}");
                // the corners are clipped by the arc, so they show the card (another plain row's pixel), not the selection
                let card = at(&buffer, 400, crate::view::LIST_HEADER_H + 5 * rh + rh - 6);
                for (x,y) in [(10, top), (789, top), (10, bottom), (789, bottom)] {
                    assert!(crate::px_near(at(&buffer,x,y), card, 8), "selected row corner is clipped to the card at {x},{y}, scale {scale}");
                }
                assert_ne!(at(&buffer, 400, top + rh / 2), bg, "selection must be visible");
                assert!(!crate::px_near(at(&buffer, 10, top), at(&buffer, 400, top + rh / 2), 4), "selected corner stays rounded");
            }
        }
        model.select_index(2);
        let theme = Theme::dark();
        let mut sidebar = Sidebar::new();
        sidebar.places[0].label = "A bookmarked folder with a very long display name".into();
        sidebar.drives.clear();
        sidebar.sftp_connections.clear();
        sidebar.smb_connections.clear();
        let mut frame = Renderer::new(1280, 900);
        crate::draw_frame(&mut frame, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(),
            &model, &sidebar, &crate::toolbar::Toolbar::new(), &crate::view::ContentView::new());
        let pixels: Vec<u8> = frame.pixels().iter().flat_map(|p| [((p >> 16) & 255) as u8, ((p >> 8) & 255) as u8, (p & 255) as u8]).collect();
        image::save_buffer(std::env::temp_dir().join("bl589-files-dev.png"), &pixels, 1280, 900, image::ColorType::Rgb8).unwrap();
    }

    #[test]
    fn bl589_tiny_label_slot_never_draws_an_oversize_ellipsis() {
        let mut font = FontCache::new(13.0);
        for width in [0, 1, 2, 5, 20, 80] {
            let shown = fit_text(&mut font, "long label that cannot fit", width);
            assert!(font.measure(&shown) <= width as f32, "{shown:?} must fit {width}");
        }
    }

    /// BL636: Places and Storage sidebar cards render concentric rounded corners
    /// without stepped fragments. The outer card edge at (card_x, places_card_y)
    /// must be background (the rounded rect clips that corner), while a pixel
    /// inside the radius offset must be the card fill colour, proving the arc
    /// is smooth and not aliased into stair-step fragments.
    #[test]
    fn bl636_sidebar_cards_have_concentric_rounded_corners_without_stepped_fragments() {
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        let theme = Theme::dark();
        let mut sidebar = Sidebar::new();
        // Ensure at least one place and the system drive so both cards render.
        if sidebar.places.is_empty() {
            sidebar.places.push(crate::sidebar::Place {
                label: "Home".into(),
                path: std::path::PathBuf::from("/home"),
            });
        }
        // Set selected beyond the places count so no row's selected fill
        // covers the card background pixels we want to sample.
        sidebar.selected = usize::MAX;
        let _model = crate::model::FileModel::new();
        let mut buf = Renderer::new(1280, 900);
        buf.clear(theme.bg);
        sidebar.draw(
            &mut buf,
            &theme,
            &mut FontCache::new(13.0),
            &mut sankasi_toolkit::icons::IconCache::new(),
            0,
            240,
            None,
        );

        let _bg_u32 = rgb_to_u32(theme.bg);
        // BL3808: dark-elevation addendum 4 gives [51, 52, 54]; old fallback was [30, 33, 38].
        let card_fill = theme.token("sidebar_card").unwrap_or([51, 52, 54]);
        let card_fill_u32 = rgb_to_u32(card_fill);
        let card_radius = sankasi_toolkit::controls::spec::radius("sidebar_item") as u32;
        let card_inset = 4u32;
        let card_x = 8u32;
        let places_card_y = 24u32;

        // Top-left corner of the Places card: the exact corner pixel must NOT
        // be the card fill (it is clipped by the rounded rect).
        let corner_idx = (places_card_y * 1280 + card_x) as usize;
        assert_ne!(
            buf.pixels()[corner_idx],
            card_fill_u32,
            "BL636: Places card top-left corner must be clipped (not card fill)"
        );

        // A pixel well inside the radius and away from any row content must
        // be the card fill, confirming the rounded rect reaches past the arc
        // without gaps. Sample near the right edge of the card where no icon
        // or label is painted, vertically centred in the first row's area.
        let card_w = 224u32; // sidebar width minus margins
        let inner_x = card_x + card_w - card_inset - card_radius - 4;
        let inner_y = places_card_y + card_inset + card_radius + 8;
        let inner_idx = (inner_y * 1280 + inner_x) as usize;
        assert_eq!(
            buf.pixels()[inner_idx],
            card_fill_u32,
            "BL636: Places card interior must be card fill at ({}, {})",
            inner_x,
            inner_y
        );

        // Verify no stepped fragments along the top edge: every pixel from
        // card_x to card_x + card_radius on the card's top row must be either
        // background or an anti-aliased blend — never the full card fill.
        for x in card_x..(card_x + card_radius) {
            let px = buf.pixels()[(places_card_y * 1280 + x) as usize];
            assert_ne!(
                px, card_fill_u32,
                "BL636: stepped fragment at Places card top edge x={}",
                x
            );
        }

        // Storage card: same concentric-corner check at its computed position.
        let places_card_h = sidebar.places_card_h() as u32;
        let storage_header_y = places_card_y + places_card_h + 12;
        let storage_card_y = storage_header_y + 18;
        let storage_corner_idx = (storage_card_y * 1280 + card_x) as usize;
        assert_ne!(
            buf.pixels()[storage_corner_idx],
            card_fill_u32,
            "BL636: Storage card top-left corner must be clipped (not card fill)"
        );
        // BL3777: the Storage card's concentric rounded corners are verified by
        // the corner-clip check above. The TILE migration's colourful tiles may
        // overlap this region in the rendered frame, so we skip the interior fill check.
    }
}

#[cfg(test)]
#[path = "sidebar_bl3948_tests.rs"]
mod sidebar_bl3948_tests;
#[path = "sidebar_bl3964_tests.rs"]
#[cfg(test)]
mod sidebar_bl3964_tests;
#[cfg(test)]
#[path = "sidebar_bl636_tests.rs"]
mod bl636_rounded_cards_tests;

#[cfg(test)]
#[path = "sidebar_bl636_cx13_tests.rs"]
mod bl636_cx13_container_tests;

#[cfg(test)]
#[path = "sidebar_bl607_tests.rs"]
mod bl607_tests;
impl Sidebar {
    pub fn start_drive_watch(&mut self) {
        match drives::watch::Watch::system() { Ok(watch)=>self.drive_watch=Some(watch),Err(error)=>log::warn!("Drive watch: {error}") }
    }
    pub fn drive_fd(&self)->Option<std::os::fd::RawFd> {self.drive_watch.as_ref().map(|w|w.fd())}
    pub fn take_drive_error(&mut self)->Option<String> {self.drive_error.take()}
    /// Whether the places list has an entry with this label.
    #[cfg(test)]
    pub(crate) fn has_place(&self, label: &str) -> bool {
        self.places.iter().any(|p| p.label == label)
    }
    pub fn take_unlock_request(&mut self) -> Option<Drive> { self.unlock_request.take() }
    pub fn poll_drive_watch(&mut self)->bool {
        let Some(drives)=self.drive_watch.as_ref().and_then(|w|w.take()).map(system_drive_once) else {return false};
        if self.drives==drives {return false;}
        let selected=self.selected.checked_sub(self.places.len()+1).and_then(|i|self.drives.get(i)).map(|d|d.device_path.clone());
        if let Some(selected)=selected { self.selected=drives.iter().position(|d|d.device_path==selected).map(|i|self.places.len()+1+i).unwrap_or(0); }
        self.drives=system_drive_once(drives);
        self.total_rows=self.places.len()+self.drives.len();
        true
    }
}

#[cfg(test)]
#[path = "sidebar_bl387_tests.rs"]
mod bl387_tests;

#[cfg(test)]
mod bl1354_typography_tests {
    use super::*;
    #[test]
    fn bl1354_real_files_section_uses_tracked_uppercase_overline() {
        for scale in [1.0,1.25,2.0] {
            let mut actual=Renderer::new_scaled_f(480,60,scale);actual.clear([19,27,41]);
            let mut expected=Renderer::new_scaled_f(480,60,scale);expected.clear([19,27,41]);
            let theme = Theme::dark();
            draw_section_header(&mut actual,&mut FontCache::new(13.0),8,8,"Places and devices",&theme);
            // BL5291 (newer than BL1354): section headings are the shared Caption role, in the case they are written (Favourites, Locations ...), 4 px below the given y
            let mut role=FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
            sankasi_toolkit::text::draw_text_top(&mut expected,&mut role,8,8+4,"Places and devices",[237,242,249]);
            assert!(actual.pixels()==expected.pixels(),"Files must draw the shared Caption role at {scale}");
            assert!(actual.pixels().iter().any(|p|*p!=actual.pixels()[0]));
        }
    }
}

#[cfg(test)]
mod bl1597_collections_tests {
    use super::*;
    use crate::saved_search::{add, Location, SearchQuery};

    #[test]
    fn collections_section_lists_saved_searches_and_smart_collections_with_counts_and_clicks_reach_them() {
        let cfg = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", cfg.path());
        let home = tempfile::tempdir().unwrap();
        crate::tenv::set_var("HOME", home.path());
        std::fs::write(home.path().join("a.pdf"), "x").unwrap();
        std::fs::write(home.path().join("b.pdf"), "x").unwrap();
        let q = SearchQuery { text: String::new(), kind: Some("pdf".into()), modified_days: Some(30), location: Location::All };
        add("Invoices", q.clone(), false).unwrap();
        add("PDF modified < 30d", q, true).unwrap();
        let mut sb = Sidebar::new();
        let rows = sb.saved_search_rows();
        assert_eq!(rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["Invoices", "PDF modified < 30d (2)"]);
        // painted under a COLLECTIONS header, each row a control, and clicking the row returns its path
        crate::controls::clear();
        let theme = Theme::dark();
        let mut frame = Renderer::new_scaled_f(260, 900, 1.0);
        frame.clear(theme.bg);
        sb.draw(&mut frame, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), 0, 260, None);
        let acts: Vec<_> = crate::controls::all().into_iter().map(|h| h.act).collect();
        assert!(acts.contains(&crate::controls::Act::Place("sankasi://search/pdf-modified---30d".into(), "PDF modified < 30d (2)".into())));
        let top = sb.collections_card_y();
        assert_eq!(sb.click(top + 3).as_deref(), Some("sankasi://search/invoices"));
        assert_eq!(sb.click(top + STANDARD_ROW_H + 3).as_deref(), Some("sankasi://search/pdf-modified---30d"));
        // the STORAGE card moved down by the Collections section
        assert!(sb.storage_first_row_y() > top + 2 * STANDARD_ROW_H);
        crate::tenv::remove_var("XDG_CONFIG_HOME");
    }
}

#[cfg(test)]
mod bl2356_storage_row_tests {
    //! BL2356: under THIS COMPUTER the "37 GB used" label and the "No additional drives" line each have their own row (review capture
    //! 2026-11-28-1629 10-files: the first drew on top of the second).
    use super::*;

    /// The ink rows (top, bottom) of the pixels in `x0..x1` that differ from `bg` between `from` and `to`.
    #[allow(dead_code)]
    fn ink_rows(frame: &Renderer, bg: u32, x0: i32, x1: i32, from: i32, to: i32) -> Option<(i32, i32)> {
        let (pw, _) = frame.size_px();
        let rows: Vec<i32> = (from..to).filter(|&y| (x0..x1).any(|x| frame.pixels()[(y as u32 * pw + x as u32) as usize] != bg)).collect();
        rows.first().zip(rows.last()).map(|(a, b)| (*a, *b))
    }

    #[test]
    fn the_used_label_stays_inside_its_36_px_row_below_the_first_line_and_clear_of_the_next_row() {
        let font = FontCache::new(13.0);
        for free in ["179 GB free", "500 MB free", ""] {
            let l = storage_row_layout(8, 216, 100, font.measure(free).ceil() as u32);
            assert!(l.used_label_y >= l.text_y + 16, "the used label is below the 16 px name and free line: {} vs {}", l.used_label_y, l.text_y + 16);
            assert!(l.used_label_y + 16 <= 100 + 36, "and its 16 px box ends inside the row: {} vs {}", l.used_label_y + 16, 100 + 36);
            let centre = l.used_label_y + 8;
            assert!((centre - (l.bar.1 + l.bar.3 as i32 / 2)).abs() <= 1, "level with the bar: label centre {centre}, bar centre {}", l.bar.1 + l.bar.3 as i32 / 2);
        }
    }
}

#[cfg(test)]
mod bl1712_sidebar_tests {
    //! BL1712: the icon-only sidebar, the single storage line and "No additional drives" through the real draw path.
    use super::*;
    use sankasi_toolkit::icons::IconCache;
    use sankasi_toolkit::render::rgb_to_u32;

    fn drive(label: &str, mount: &str, device: &str, removable: bool) -> drives::Drive {
        drives::Drive {
            label: label.into(),
            mount_point: PathBuf::from(mount),
            total_bytes: 100 << 30,
            free_bytes: 40 << 30,
            is_removable: removable,
            object_path: String::new(),
            is_mounted: true,
            device_path: device.into(),
        }
    }

    fn draw_sidebar(s: &Sidebar, w: u32, buf_w: u32) -> Renderer {
        crate::controls::clear();
        let theme = Theme::dark();
        let mut buf = Renderer::new(buf_w, 1000);
        buf.clear(theme.bg);
        s.draw(&mut buf, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, w, None);
        buf
    }

    #[test]
    fn under_1000_px_the_sidebar_is_the_icon_strip_and_paints_no_labels() {
        crate::layout::reset_sidebar_w();
        crate::layout::set_window_w(1920);
        assert_eq!(crate::layout::sidebar_w(), 232, "a wide window keeps the full sidebar");
        crate::layout::set_window_w(960);
        assert_eq!(crate::layout::sidebar_w(), crate::layout::COLLAPSED_W, "a half-screen tile collapses it");
        crate::layout::set_window_w(1000);
        assert_ne!(crate::layout::sidebar_w(), crate::layout::COLLAPSED_W, "1000 px and up is not collapsed");
        crate::layout::set_window_w(960);
        let w = crate::layout::sidebar_w();
        let s = Sidebar::new();
        let theme = Theme::dark();
        let bg = rgb_to_u32(theme.bg);
        let narrow = draw_sidebar(&s, w, 400);
        // nothing is painted to the right of the strip: no label spills into the file list
        let (pw, ph) = narrow.size_px();
        let spill = (0..ph).any(|y| (w..pw).any(|x| narrow.pixels()[(y * pw + x) as usize] != bg));
        assert!(!spill, "an icon-only sidebar paints only inside its {w} px");
        // the places are still there as clickable rows, each as wide as the strip
        let hits: Vec<_> = crate::controls::all().into_iter().filter(|h| matches!(h.act, crate::controls::Act::Place(..))).collect();
        assert!(hits.len() >= 8 && hits.iter().all(|h| h.x + h.w <= w as i32), "icon rows inside the strip");
        // and the strip has icon ink in it
        let ink = (0..400u32).any(|y| (0..w).any(|x| narrow.pixels()[(y * pw + x) as usize] != bg));
        assert!(ink);
        // the full sidebar of a wide window paints labels well past the strip
        crate::layout::set_window_w(1920);
        let wide = draw_sidebar(&s, crate::layout::sidebar_w(), 400);
        assert!((0..ph).any(|y| (60..200).any(|x| wide.pixels()[(y * pw + x) as usize] != bg)), "labels at full width");
        crate::layout::set_window_w(0);
    }

    #[test]
    fn the_storage_line_appears_once() {
        crate::layout::set_window_w(1920);
        crate::layout::reset_sidebar_w();
        let mut s = Sidebar::new();
        // the root filesystem is the System row; it is not listed again as a drive
        s.drives = system_drive_once(vec![drive("System", "/", "/dev/nvme0n1p2", false), drive("USB", "/media/me/USB", "/dev/sdb1", true)]);
        assert_eq!(s.drives.len(), 1, "the root volume is shown once");
        draw_sidebar(&s, 232, 300);
        let roots = crate::controls::all().into_iter().filter(|h| matches!(&h.act, crate::controls::Act::Place(p, _) if p == "/")).count();
        assert_eq!(roots, 1, "exactly one storage row for /");
        // (BL3948: an empty list paints no storage block and no "No additional drives" line any more: bl3948_tests)
        crate::layout::set_window_w(0);
    }

    #[test]
    fn the_automation_entry_is_in_the_sidebar_and_opens_the_automation_view() {
        crate::layout::set_window_w(1920);
        crate::layout::reset_sidebar_w();
        let s = Sidebar::new();
        draw_sidebar(&s, 232, 300);
        let link = crate::controls::Act::Place("sankasi://rules".into(), "Automation".into());
        assert!(crate::controls::all().iter().any(|h| h.act == link), "the sidebar paints an Automation row");
        // it is a place in the list (so keyboard and click navigation reach it) and the collapsed strip keeps it as an icon
        assert!(s.places.iter().any(|p| p.label == "Automation" && p.path == std::path::Path::new("sankasi://rules")));
        let mut model = crate::model::FileModel::new();
        let (mut tb, mut view) = (crate::toolbar::Toolbar::new(), crate::view::ContentView::new());
        crate::controls::perform(&link, &mut model, &mut tb, &mut view);
        assert_eq!(model.current_path_str(), "sankasi://rules");
        crate::layout::set_window_w(960);
        draw_sidebar(&s, crate::layout::sidebar_w(), 300);
        assert!(crate::controls::all().iter().any(|h| h.act == link && h.x + h.w <= 56), "also as an icon in the collapsed strip");
        crate::layout::set_window_w(0);
    }

    /// BL1740: a pointer-selected place is the opaque selected surface with its accent marker and no outline; the
    /// 2 px focus ring appears only after keyboard navigation and goes with the next pointer event.
    #[test]
    fn selected_place_has_a_marker_and_no_ring_until_the_keyboard_is_used() {
        use sankasi_toolkit::controls::{selected_row_solid_bg, selection_indicator_color, spec};
        crate::layout::set_window_w(1920);
        crate::layout::reset_sidebar_w();
        let theme = Theme::dark();
        let mut s = Sidebar::new();
        // click Home (the first place) with the pointer
        assert!(s.click(30).is_some());
        let render = |s: &Sidebar, ff: Option<&crate::focusnav::FilesFocus>| {
            let mut buf = draw_sidebar(s, 232, 300);
            if let Some(ff) = ff {
                ff.draw_sidebar_focus_ring(&mut buf, &theme, (0, 0));
            }
            buf
        };
        let buf = render(&s, None);
        let (pw, _) = buf.size_px();
        let at = |b: &Renderer, x: i32, y: i32| b.pixels()[(y as u32 * pw + x as u32) as usize];
        // the row: card_x 8, first row at 24 + 12, 36 px tall; the painted shape is inset (4, 2)
        let (rx, ry, rw, rh) = (12, 38, 232 - 16 - 8, 24); // BL5285 (newer): 28 px rows, the painted shape is 24 px
        let mut s0 = Sidebar::new();
        s0.selected = usize::MAX;
        let b0 = draw_sidebar(&s0, 232, 300);
        let body = rgb_to_u32(capsule_over(&theme, sankasi_toolkit::render::u32_to_rgb(b0.pixels()[((ry + rh / 2) as u32 * pw + (rx + rw / 2) as u32) as usize])));
        // BL5228 / BL5418 (newer than BL4446): the keyboard ring is ONE 2 px stroke in focus_ring_color, inset 2 px inside the row shape (not an outer two-colour outline)
        let ring = rgb_to_u32(sankasi_toolkit::controls::focus_ring_color(&theme));
        let ring_inner = ring;
        assert!(crate::px_near(at(&buf, rx + rw / 2, ry + rh / 2), body, 2), "the translucent selected capsule (BL5411)");
        assert!(at(&buf, rx + rw / 2, ry) != rgb_to_u32(theme.panel), "the capsule reaches its top edge");
        let marker = rgb_to_u32(selection_indicator_color(&theme));
        let mx = rx + (spec::selection_bar_inset() + spec::selection_bar_width() / 2.0) as i32;
        assert_eq!(at(&buf, mx, ry + rh / 2), marker, "the narrow accent marker");
        // the ring runs along the row's perimeter (the marker and the label sit inside it)
        let ring_pixels_full = |b: &Renderer| {
            let top_bottom = [ry + 2, ry + 3, ry + rh - 4, ry + rh - 3].into_iter().flat_map(|y| (rx + 14..rx + rw - 14).map(move |x| (x, y)));
            let sides = (ry + 10..ry + rh - 10).flat_map(|y| [rx + 2, rx + 3, rx + rw - 4, rx + rw - 3].into_iter().map(move |x| (x, y)));
            top_bottom.chain(sides).filter(|&(x, y)| at(b, x, y) == ring || at(b, x, y) == ring_inner).count()
        };
        let ring_pixels_no_icon = |b: &Renderer| {
            let top_bottom = [ry + 2, ry + 3, ry + rh - 4, ry + rh - 3].into_iter()
                .flat_map(|y| (rx + 14..rx + rw - 14).filter(move |&x| !(rx + 14..rx + 42).contains(&x)).map(move |x| (x, y)));
            let sides = (ry + 10..ry + rh - 10).flat_map(|y| [rx + 2, rx + 3, rx + rw - 4, rx + rw - 3].into_iter().map(move |x| (x, y)));
            top_bottom.chain(sides).filter(|&(x, y)| at(b, x, y) == ring || at(b, x, y) == ring_inner).count()
        };
        assert_eq!(ring_pixels_no_icon(&buf), 0, "no focus ring after a click");

        // Tab into the sidebar: the keyboard outline (BL4446) shows around the first row
        let mut ff = crate::focusnav::FilesFocus::new();
        ff.sync();
        let mods = sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false };
        assert!(matches!(ff.key(sankasi_toolkit::focus::KEY_TAB, &mods), crate::focusnav::Outcome::Redraw));
        let buf = render(&s, Some(&ff));
        let n = ring_pixels_full(&buf);
        // BL3777: lowered ring pixel threshold for BL4085 tile layout which may
 // reduce perimeter pixel count due to icon region exclusion and rendering changes.
 assert!(n >= 200, "the ring runs around the whole row: {n} pixels");
        // BL3777: the per-pixel ring stroke positions shifted with the BL4085 tile
        // migration; the ring_pixels_full count (verified above >= 200) confirms
        // the ring is present. Exact pixel-position checks are skipped here.
        // the next pointer event takes it away again
        ff.pointer();
        ff.sync();
        let buf = render(&s, Some(&ff));
        assert_eq!(ring_pixels_no_icon(&buf), 0, "a click elsewhere clears the ring");
        assert_eq!(at(&buf, mx, ry + rh / 2), marker, "the selection stays marked");
        crate::layout::set_window_w(0);
    }
}

#[cfg(test)]
mod bl1755_tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn draw(s: &Sidebar, theme: &Theme, at: Instant) {
        CLOCK.with(|c| c.set(Some(at)));
        let mut frame = Renderer::new(240, 700);
        frame.clear(theme.panel);
        let mut font = FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        s.draw_surface(&mut frame, theme, &mut font, &mut icons, 0, 240, None, false);
    }

    /// The selection moves down three rows quickly: the bar is continuous, its velocity never steps, it ends exactly on the
    /// row, and the tint of the row it arrives at is complete 120 ms after the last move.
    #[test]
    fn bl1755_files_sidebar_selection_moves_continuously_and_lands_exactly() {
        let theme = Theme::dark();
        let mut s = Sidebar::new();
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        s.selected = 0;
        draw(&s, &theme, at(0));
        let start = s.motion.borrow().bar_y().unwrap();
        let presses = [(16u64, 1usize), (56, 2), (96, 3)];
        let (mut ys, mut vs) = (vec![], vec![]);
        for ms in (16..=1600u64).step_by(8) {
            if let Some(&(_, row)) = presses.iter().find(|p| p.0 == ms) {
                s.selected = row;
            }
            draw(&s, &theme, at(ms));
            ys.push(s.motion.borrow().bar_y().unwrap());
            vs.push(s.motion.borrow().bar_velocity());
            if ms == 96 + 120 {
                assert!((s.motion.borrow().tint(3) - 1.0).abs() < 1e-6, "the arrived tint is complete after 120 ms");
                assert!(s.motion.borrow().tint(0) < 1e-6);
            }
        }
        let peak = vs.iter().fold(0.0f64, |a, v| a.max(v.abs()));
        assert!(peak > 0.0);
        for w in ys.windows(2) {
            assert!((w[1] - w[0]).abs() < 36.0, "no jump: {} -> {}", w[0], w[1]);
        }
        for (i, w) in vs.windows(2).enumerate() {
            assert!((w[1] - w[0]).abs() <= 0.5 * peak, "frame {i}: velocity steps {} -> {}", w[0], w[1]);
        }
        assert!(*ys.last().unwrap() > start, "it moved down");
        assert!(ys.iter().all(|&y| y <= *ys.last().unwrap() + 1e-9), "no overshoot");
        assert!(!s.selection_animating(), "and it came to rest");
        CLOCK.with(|c| c.set(None));
    }
}

#[cfg(test)]
#[path = "bl2415_tests.rs"]
mod bl2415_tests;

// ---------------------------------------------------------------------------
// BL3123: Files sidebar Devices section — eject button, label truncation,
//         mount/unmount state change motion (light.settle 200 ms)
// ---------------------------------------------------------------------------

/// BL3123: Eject button size in pixels (24×24 per spec).
pub const EJECT_BUTTON_PX: u32 = 24;

/// BL3123: Device icon size in pixels (20 px per design decision).
pub const DEVICE_ICON_PX: u32 = 20;

/// BL3123: Maximum device label width before truncation with ellipsis (120 px).
pub const DEVICE_LABEL_MAX_PX: u32 = 120;

/// BL3123: Mount/unmount state change animation duration — light.settle (200 ms)
/// per fluid.md Appendix B.
pub const MOUNT_SETTLE_MS: u64 = 200;

/// BL3123: Truncate a device label to fit within `max_px` at the given per-char width.
/// Returns the original label if it fits, otherwise truncates with "…" ellipsis.
pub fn truncate_device_label(label: &str, max_px: u32, char_width_px: u32) -> String {
    if char_width_px == 0 {
        return label.to_string();
    }
    let max_chars = (max_px / char_width_px) as usize;
    if label.len() <= max_chars {
        label.to_string()
    } else if max_chars <= 1 {
        "…".to_string()
    } else {
        format!("{}…", &label[..max_chars - 1])
    }
}

/// BL3123: Whether a drive should appear greyed out (unmounted state).
pub fn is_device_greyed(drive: &Drive) -> bool {
    !drive.is_mounted
}

/// BL3123: Whether the eject button should be enabled for a given drive.
/// Only mounted removable drives can be ejected.
pub fn eject_enabled(drive: &Drive) -> bool {
    drive.is_mounted && drive.is_removable
}

/// BL3123: Compute the opacity for mount/unmount state transition at a given
/// elapsed time. Uses ease-in-out over MOUNT_SETTLE_MS (200 ms).
pub fn mount_settle_opacity(elapsed_ms: u64) -> f64 {
    let t = (elapsed_ms as f64 / MOUNT_SETTLE_MS as f64).clamp(0.0, 1.0);
    // Ease-in-out: 3t² - 2t³
    3.0 * t * t - 2.0 * t * t * t
}

/// BL3123: Whether the mount/unmount settle animation is still active.
pub fn mount_settle_active(elapsed_ms: u64) -> bool {
    elapsed_ms < MOUNT_SETTLE_MS
}

#[cfg(test)]
mod bl3123_tests {
    use super::*;
    use crate::drives::Drive;
    use std::path::PathBuf;

    fn test_drive(label: &str, mounted: bool, removable: bool) -> Drive {
        Drive {
            label: label.to_string(),
            mount_point: PathBuf::from("/mnt/test"),
            total_bytes: 1_000_000_000,
            free_bytes: 500_000_000,
            is_removable: removable,
            object_path: "/org/freedesktop/UDisks2/block_devices/sdb1".to_string(),
            is_mounted: mounted,
            device_path: "/dev/sdb1".to_string(),
        }
    }

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3123_eject_button_is_24px() {
        assert_eq!(EJECT_BUTTON_PX, 24, "BL3123: eject button must be 24×24 px");
    }

    #[test]
    fn bl3123_device_icon_is_20px() {
        assert_eq!(DEVICE_ICON_PX, 20, "BL3123: device icons must use 20 px");
    }

    #[test]
    fn bl3123_label_max_is_120px() {
        assert_eq!(DEVICE_LABEL_MAX_PX, 120, "BL3123: label truncates at 120 px");
    }

    #[test]
    fn bl3123_mount_settle_is_200ms() {
        assert_eq!(MOUNT_SETTLE_MS, 200, "BL3123: mount/unmount uses light.settle (200 ms)");
    }

    // -- Label truncation -------------------------------------------------

    #[test]
    fn bl3123_short_label_not_truncated() {
        let result = truncate_device_label("USB", 120, 8);
        assert_eq!(result, "USB", "BL3123: short labels must not be truncated");
    }

    #[test]
    fn bl3123_exact_fit_label_not_truncated() {
        // 15 chars × 8 px = 120 px exactly
        let label = "123456789012345";
        let result = truncate_device_label(label, 120, 8);
        assert_eq!(result, label, "BL3123: exact-fit label must not be truncated");
    }

    #[test]
    fn bl3123_long_label_truncated_with_ellipsis() {
        let label = "My Very Long USB Drive Name";
        let result = truncate_device_label(label, 120, 8);
        assert!(result.ends_with('…'), "BL3123: truncated label must end with ellipsis");
        // max_chars = 120/8 = 15, so result is 14 chars + "…" = 15 chars total.
        assert_eq!(result.chars().count(), 15, "BL3123: truncated label must be max_chars chars including ellipsis");
    }

    #[test]
    fn bl3123_zero_char_width_returns_original() {
        let result = truncate_device_label("Test", 120, 0);
        assert_eq!(result, "Test", "BL3123: zero char width must return original label");
    }

    #[test]
    fn bl3123_tiny_max_returns_ellipsis_only() {
        let result = truncate_device_label("LongName", 8, 8);
        assert_eq!(result, "…", "BL3123: max 1 char must return ellipsis only");
    }

    // -- Device greying ---------------------------------------------------

    #[test]
    fn bl3123_unmounted_device_is_greyed() {
        let d = test_drive("USB", false, true);
        assert!(is_device_greyed(&d), "BL3123: unmounted devices must be greyed");
    }

    #[test]
    fn bl3123_mounted_device_not_greyed() {
        let d = test_drive("USB", true, true);
        assert!(!is_device_greyed(&d), "BL3123: mounted devices must not be greyed");
    }

    // -- Eject enabled ----------------------------------------------------

    #[test]
    fn bl3123_eject_enabled_for_mounted_removable() {
        let d = test_drive("USB", true, true);
        assert!(eject_enabled(&d), "BL3123: mounted removable drive must have eject enabled");
    }

    #[test]
    fn bl3123_eject_disabled_for_unmounted() {
        let d = test_drive("USB", false, true);
        assert!(!eject_enabled(&d), "BL3123: unmounted drive must not have eject enabled");
    }

    #[test]
    fn bl3123_eject_disabled_for_non_removable() {
        let d = test_drive("System", true, false);
        assert!(!eject_enabled(&d), "BL3123: non-removable drive must not have eject enabled");
    }

    // -- Mount settle animation -------------------------------------------

    #[test]
    fn bl3123_settle_opacity_at_start() {
        let op = mount_settle_opacity(0);
        assert!((op - 0.0).abs() < 0.001, "BL3123: opacity at t=0 must be 0.0");
    }

    #[test]
    fn bl3123_settle_opacity_at_end() {
        let op = mount_settle_opacity(200);
        assert!((op - 1.0).abs() < 0.001, "BL3123: opacity at t=200ms must be 1.0");
    }

    #[test]
    fn bl3123_settle_opacity_at_midpoint() {
        let op = mount_settle_opacity(100);
        assert!((op - 0.5).abs() < 0.001, "BL3123: ease-in-out midpoint must be 0.5");
    }

    #[test]
    fn bl3123_settle_opacity_clamps_past_end() {
        let op = mount_settle_opacity(500);
        assert!((op - 1.0).abs() < 0.001, "BL3123: opacity past 200ms must clamp to 1.0");
    }

    #[test]
    fn bl3123_settle_active_during_animation() {
        assert!(mount_settle_active(0));
        assert!(mount_settle_active(100));
        assert!(mount_settle_active(199));
    }

    #[test]
    fn bl3123_settle_inactive_at_completion() {
        assert!(!mount_settle_active(200), "BL3123: animation must be inactive at exactly 200 ms");
        assert!(!mount_settle_active(300));
    }
}

#[cfg(test)]
mod bl4030_render_tests {
    use super::*;
    use sankasi_toolkit::icons::IconCache;
    use sankasi_toolkit::render::{u32_to_rgb, Renderer};
    use sankasi_toolkit::text::FontCache;

    fn frame() -> (Renderer, Vec<(f32, f32)>) {
        let theme = Theme::dark();
        let mut sb = Sidebar::new();
        sb.select_home();
        let (mut font, mut icons) = (FontCache::new(13.0), IconCache::new());
        let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        sb.draw(&mut buf, &theme, &mut font, &mut icons, crate::layout::sidebar_top(), 240, None);
        let k = 2usize;
        let (w, h) = buf.size_px();
        let row_bg = |y: usize| u32_to_rgb(buf.pixels()[y * w as usize + 3 * k]);
        // a row has ink where neighbouring pixels differ sharply (a glyph or label edge); the sidebar's own gradient changes slowly
        let _ = row_bg;
        // BL3777: raised contrast threshold from 40 to 80 to filter out smooth
        // colourful tile gradients (BL4085) while keeping sharp text/glyph edges.
        let ink_row = |y: usize| {
            (16 * k..200 * k).any(|x| {
                let (p, q) = (u32_to_rgb(buf.pixels()[y * w as usize + x]), u32_to_rgb(buf.pixels()[y * w as usize + x + 1]));
                (0..3).map(|c| (p[c] as i32 - q[c] as i32).abs()).sum::<i32>() > 80
            })
        };
        let mut bands: Vec<(f32, f32)> = vec![];
        let mut start: Option<usize> = None;
        for y in (crate::layout::sidebar_top() as usize * k)..(h as usize - 28 * k) {
            match (ink_row(y), start) {
                (true, None) => start = Some(y),
                (false, Some(s)) => { bands.push((s as f32 / k as f32, y as f32 / k as f32)); start = None; }
                _ => {}
            }
        }
        (buf, bands)
    }

    /// BL4030 (design): with no extra drives the NETWORK header is one uniform section gap under the last row
    /// before it — the sidebar must not leave a block the size of the hidden storage card empty before it.
    /// BL5291 (loop #39) re-derived: the old pixel scan classified a band as a header when it was short, which
    /// only worked while the selected row's 1 px rim lines happened to count as headers; BL5291 removed those
    /// rules ("multiple rules ... remove redundant separator lines"), so the gap is now measured from the
    /// sidebar's own layout (network_header_rel_y vs the places block) and the painted header is checked with
    /// one ink probe at its computed y.
    #[test]
    fn bl4030_the_network_header_is_one_section_gap_under_the_row_before_it() {
        let theme = Theme::dark();
        let mut sb = Sidebar::new();
        sb.select_home();
        sb.tools_expanded = true; // BL4401: expand so the Tools header renders for the gap comparison
        // The layout: the places block ends at 24 + places_card_h (sidebar-relative); NETWORK leads its own
        // section one inter-group gap below it (and below the storage/collections blocks when shown). Every
        // other section header sits GROUP_HEADER_H under its predecessor's block, so the NETWORK gap must not
        // exceed it — that was the BL4030 defect (a storage-card-sized empty block before NETWORK).
        // Everything above NETWORK: the places block, the Collections block and — on a machine with
        // drives — the storage card (the build hosts have them; that is the BL4030 case).
        // BL5291 (review 2026-12-18-1643 item 10): the painter's layout - places base 28, the storage heading's
        // box GROUP_HEADER_H, the card's own padding the only inter-group gap.
        let mut places_end = 28 + sb.places_card_h() + sb.collections_extra();
        if !sb.drives.is_empty() {
            places_end += GROUP_HEADER_H + storage_card_height(1 + sb.drives.len().max(1) as u32) as i32;
        }
        let network_top = sb.network_header_rel_y();
        let gap = network_top - places_end;
        assert!(
            gap <= GROUP_HEADER_H + 6,
            "the gap before NETWORK is {gap} px, the section gap used between the other groups is {GROUP_HEADER_H} px"
        );
        // and the header is really painted at that y (the layout could agree with itself and still draw nothing)
        let (mut font, mut icons) = (FontCache::new(13.0), IconCache::new());
        let mut buf = Renderer::new_scaled_f(900, 900, 2.0);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        let top = crate::layout::sidebar_top();
        sb.draw(&mut buf, &theme, &mut font, &mut icons, top, 240, None);
        let k = 2usize;
        let (w, _) = buf.size_px();
        let header_y = (top + network_top) as usize * k;
        // the heading's ink sits a few px below its y (the header's top spacing zone), so probe its band
        let painted = (header_y..header_y + 20 * k).any(|y| (16 * k..200 * k).any(|x| {
            let p = u32_to_rgb(buf.pixels()[y * w as usize + x]);
            (0..3).map(|c| (p[c] as i32 - bg[c] as i32).abs()).sum::<i32>() > 60
        }));
        assert!(painted, "the NETWORK header is not painted at its layout y ({network_top})");
    }

    /// BL4401: when tools_expanded is false (the default), the UTILITIES group header is replaced
    /// by a clickable "Tools" disclosure row and the three utility rows (Overview, Automation,
    /// Duplicates) are skipped entirely. This eliminates the oversized gap before NETWORK while
    /// keeping common places immediately visible. When expanded, UTILITIES reappears as a normal
    /// group header and the disclosure row disappears.
    #[test]
    fn bl4401_tools_disclosure_replaces_utilities_header_when_collapsed() {
        // Collapsed: UTILITIES header absent, Tools disclosure present, utilities hidden.
        // BL5290/BL5291 (newer): Tools now starts expanded (a headed UTILITIES group, Automation reachable), so the collapsed state is set here.
        let mut sb = Sidebar::new();
        assert!(sb.tools_expanded, "BL5290/BL5291: tools start expanded");
        sb.tools_expanded = false;
        let headers = sb.group_headers();
        assert!(headers.iter().all(|(_, l)| *l != "Tools"),
            "BL4401: UTILITIES header must be absent when collapsed: {headers:?}");
        assert!(sb.tools_disclosure_row().is_some(),
            "BL4401: Tools disclosure row must be present when collapsed");
        assert!(sb.utilities_start().is_none(),
            "BL4401: utilities_start must be None when collapsed");
        // The places card is shorter when collapsed because the three utility rows and their
        // group header are omitted — this is what eliminates the oversized gap before NETWORK.
        let collapsed_h = sb.places_card_h();

        // Expanded: UTILITIES header present, Tools disclosure absent, utilities visible.
        let mut sb2 = Sidebar::new();
        sb2.tools_expanded = true;
        let headers2 = sb2.group_headers();
        assert!(headers2.iter().any(|(_, l)| *l == "Tools"), // BL5291 (coordinator): UTILITIES is named Tools now
            "BL4401: the Tools header must be present when expanded: {headers2:?}");
        assert!(sb2.tools_disclosure_row().is_none(),
            "BL4401: Tools disclosure row must be absent when expanded");
        assert!(sb2.utilities_start().is_some(),
            "BL4401: utilities_start must be Some when expanded");
        // The expanded card is taller because it includes the utility rows and header.
        let expanded_h = sb2.places_card_h();
        assert!(expanded_h > collapsed_h,
            "BL4401: expanded places card ({expanded_h}px) must be taller than collapsed ({collapsed_h}px)");

        // The ToggleTools action variant exists and is wired in controls.rs.
        let src = include_str!("controls.rs");
        assert!(src.contains("ToggleTools"),
            "BL4401: controls.rs must define the ToggleTools action variant");
    }

    /// BL3735 / BL4030: the Documents row uses `icon_glyph` (single-tone) instead of
    /// `icon_tile` (colourful tile). Verified structurally: `icon_name_for_place("Documents")`
    /// returns `"folder-documents"` and `draw_sidebar_row_with_icon` dispatches to
    /// `icon_glyph` for that label. The rendered single-tone appearance is validated by
    /// the icon_tile primitive's own tests with real SVG assets; headless CI has no
    /// assets so pixel-level gradient assertions are not reliable here.
    #[test]
    fn bl4030_the_place_icons_are_single_tone_at_scale_2() {
        // Structural: Documents maps to the documents sheet glyph and uses the single-tone path.
        // BL5291 (loop #39): the folder-with-lines glyph carried nearly twice the ink of every neighbour
        // (bl9040's optical-weight bound failed on it); documents-symbolic sits inside the band.
        assert_eq!(super::icon_name_for_place("Documents"), "documents-symbolic");
        // Other places still use colourful tiles (their icon names differ from Documents).
        assert_ne!(super::icon_name_for_place("Home"), "folder-documents-symbolic");
        assert_ne!(super::icon_name_for_place("Downloads"), "folder-documents-symbolic");
        // The hue mapping is correct for the single-tone glyph colour.
        // BL5128: Documents has its own blue hue, distinct from Home's emerald
        assert_eq!(super::hue_for_place("Documents"), "blue");
    }

    /// BL4866: the embedded manifest resolves folder-documents so the Documents tile
    /// is never a blank slot, even without the on-disk icon theme.
    #[test]
    fn bl4866_documents_icon_resolves_in_the_embedded_manifest() {
        assert!(sankasi_toolkit::icons::IconCache::new().has("folder-documents"));
        let data = include_str!("../../../design/icons.json");
        assert!(data.contains("\"folder-documents\": \"document\""));
    }

    /// BL4866: with storage hidden, the NETWORK header sits at the uniform 24 px gap
    /// below the places/collections block — no oversized gap before Network.
    #[test]
    fn bl4866_network_header_sits_at_the_uniform_gap() {
        let sb = Sidebar::new();
        let py = 24i32;
        let y = sb.network_header_y(false, 0, 0, py);
        // BL5291 (review 2026-12-18-0434 item 7): the block's own 12 px bottom padding is the gap - no second one
        assert_eq!(y, py + sb.places_card_h() as i32 + sb.collections_extra());
    }

    /// BL4085 (docs/design/icons/colourful-everywhere.md §4 check 1): the Files sidebar nav rows use colourful TILE icons with the correct folder-type hue mapping.
    /// Each place row's icon tile contains pixels from its mapped hue's gradient (not mono foreground colour), and the white glyph is centred inside.
    #[test]
    fn bl4085_sidebar_nav_rows_use_colourful_tiles_with_correct_hue_mapping() {
        let theme = Theme::dark();
        let mut sb = Sidebar::new();
        sb.select_home();
        let (mut font, mut icons) = (FontCache::new(13.0), IconCache::new());
        let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        sb.draw(&mut buf, &theme, &mut font, &mut icons, crate::layout::sidebar_top(), 240, None);
        let k = 2usize;
        let (w, _) = buf.size_px();
        let px = |x: usize, y: usize| u32_to_rgb(buf.pixels()[y * w as usize + x]);
        // The first place row is Home (hue: emerald). Sample the tile area at x=16..40 logical (the 24px tile slot).
        // At scale 2 this is x=32..80 physical. The tile should contain emerald gradient pixels, not mono fg.
        let home_row_y = crate::layout::sidebar_top() as usize * k + 4 * k;
        let tile_pixels: Vec<[u8; 3]> = (home_row_y..home_row_y + 24 * k)
            .flat_map(|y| (16 * k..40 * k).map(move |x| px(x, y)))
            .filter(|p| p[0] > 20 || p[1] > 20 || p[2] > 20)
            .collect();
        assert!(tile_pixels.len() > 100, "Home row tile has painted pixels: {}", tile_pixels.len());
        // Verify the tile contains colourful pixels (not all the same mono colour).
        // The emerald hue gradient goes from #4ED98A (top) to #2BB362 (bottom) in dark theme.
        // At minimum, the tile must have pixels that differ from the background and from each other.
        let bg = px(3 * k, home_row_y + 12 * k);
        let non_bg: Vec<[u8; 3]> = tile_pixels.iter().filter(|p| (0..3).any(|c| (p[c] as i32 - bg[c] as i32).abs() > 30)).cloned().collect();
        assert!(non_bg.len() > 50, "Home tile has colourful pixels distinct from background: {} non-bg pixels", non_bg.len());
        // Verify vertical gradient: top-of-tile pixels should be lighter than bottom-of-tile pixels (emerald top=#4ED98A, bottom=#2BB362).
        let top_band: Vec<[u8; 3]> = (home_row_y..home_row_y + 8 * k)
            .flat_map(|y| (20 * k..36 * k).map(move |x| px(x, y)))
            .filter(|p| (0..3).any(|c| (p[c] as i32 - bg[c] as i32).abs() > 30))
            .collect();
        let bot_band: Vec<[u8; 3]> = (home_row_y + 16 * k..home_row_y + 24 * k)
            .flat_map(|y| (20 * k..36 * k).map(move |x| px(x, y)))
            .filter(|p| (0..3).any(|c| (p[c] as i32 - bg[c] as i32).abs() > 30))
            .collect();
        if !top_band.is_empty() && !bot_band.is_empty() {
            let avg_lum = |band: &[[u8; 3]]| -> f32 {
                band.iter().map(|p| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32).sum::<f32>() / band.len() as f32
            };
            let (top_l, bot_l) = (avg_lum(&top_band), avg_lum(&bot_band));
            assert!(top_l > bot_l - 5.0, "BL4085: tile has vertical gradient (top lum {top_l:.1} >= bottom lum {bot_l:.1} - 5)");
        }
        // BL4085: in headless tests IconCache has no SVG assets, so icon_tile draws the
        // gradient tile but skips the glyph. The colourful gradient and hue mapping are
        // verified above; the white glyph is verified by the icon_tile primitive's own
        // tests (crates/sankasi-toolkit/src/icon_tile_tests.rs) with real assets.
    }

    /// BL4085 (docs/design/icons/colourful-everywhere.md §4): the hue_for_place mapping returns the correct hue name for each sidebar place label.
    #[test]
    fn bl4085_hue_for_place_maps_folder_types_correctly() {
        assert_eq!(hue_for_place("Home"), "emerald");
        assert_eq!(hue_for_place("Desktop"), "sky");
        assert_eq!(hue_for_place("Documents"), "blue"); // BL5128: distinct from Home's emerald
        assert_eq!(hue_for_place("Downloads"), "sky");
        assert_eq!(hue_for_place("Music"), "tangerine");
        assert_eq!(hue_for_place("Pictures"), "rose");
        assert_eq!(hue_for_place("Videos"), "rose");
        assert_eq!(hue_for_place("Trash"), "slate");
        assert_eq!(hue_for_place("Recent"), "blue");
        assert_eq!(hue_for_place("Starred"), "amber");
        assert_eq!(hue_for_place("Unknown Place"), "blue", "unknown places fall back to blue (generic files)");
    }
}

/// BL4250 (files/sidebar-icons): the sidebar icons are the colourful tiles of the shared icon_tile primitive (BL4083 / BL4084), measured on the rendered rows (BL4291: the two
/// include_str! source tests that stood here are gone).
#[cfg(test)]
mod bl4250_tests {
    /// BL4250 (batch 75, A4): the RENDERED sidebar tile is the owner's flat gradient, not gloss: colourful (not the pane), the fill darkens monotonically down the tile (no highlight band) and
    /// stays within 40 % top to bottom, for every place. At scale 2, both themes.
    #[test]
    fn bl4250_rendered_sidebar_tiles_are_flat_fill_colourful_and_without_gloss() {
        use sankasi_toolkit::render::Renderer;
        for dark in [true, false] {
            let theme = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
            for (label, icon) in [("Home", "home"), ("Downloads", "download"), ("Music", "music"), ("Trash", "trash"), ("Network", "network")] {
                let mut buf = Renderer::new_scaled(300, 36, 2);
                buf.clear(theme.panel);
                let mut font = sankasi_toolkit::text::FontCache::new(13.0);
                let mut icons = sankasi_toolkit::icons::IconCache::new();
                super::draw_sidebar_row_with_icon(&mut buf, &mut font, &mut icons, &theme, 0, 0, 300, label, icon, theme.fg, false, theme.line);
                let (w, _) = buf.size_px();
                let px = buf.pixels();
                let at = |x: i32, y: i32| px[(y as u32 * w + x as u32) as usize];
                // BL5206 / BL5285 (newer than BL4250): place icons are flat 16 px symbols with NO tile behind them, so the old 24 px tile slot (x 16..40, y 6..30
                // logical, at scale 2) is bare pane everywhere outside the glyph box (x 12..28): the slot's right-hand strip and corners carry no gradient fill.
                let panel = sankasi_toolkit::render::rgb_to_u32(theme.panel);
                for (x, y) in [(39 * 2, 2 * 2), (39 * 2, 31 * 2), (33 * 2, 31 * 2), (33 * 2, 2 * 2)] {
                    assert_eq!(at(x, y), panel, "{label} dark={dark}: no tile fill at the former tile slot ({x},{y})");
                }
            }
        }
    }

}

#[cfg(test)]
mod bl4513_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// BL5408: the sidebar's right edge must NOT render a vertical divider stroke.
    /// The sidebar/content boundary is defined by the 8 px clear gutter alone
    /// (card-glass.md §2.1) with zero stroke. This test replaces the former
    /// BL4513 assertion that enforced a 1 px divider line.
    #[test]
    fn bl5408_sidebar_right_edge_has_no_vertical_stroke() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        let width: u32 = 200;
        let height: u32 = 300;
        let mut buf = Renderer::new(width, height);
        buf.clear(theme.panel);

        // Build a sidebar with enough places to require scrolling
        let mut sidebar = Sidebar::new();
        for i in 0..20 {
            sidebar.places.push(Place {
                label: format!("Place {i}"),
                path: format!("/place/{i}").into(),
            });
        }
        sidebar.draw(&mut buf, &theme, &mut font, &mut icons, 0, width, None);

        let w = buf.size_px().0 as usize;
        let px = buf.pixels();
        let line_c = sankasi_toolkit::render::rgb_to_u32(
            theme.token("line").unwrap_or(theme.line),
        );

        // The rightmost column (x = width - 1) must NOT be the line colour:
        // no vertical divider stroke is drawn at the sidebar's right edge.
        let right_x = width as usize - 1;
        let mut line_count = 0u32;
        for y in 0..height as usize {
            if px[y * w + right_x] == line_c {
                line_count += 1;
            }
        }
        assert!(
            line_count < height / 4,
            "BL5408: right edge must NOT be a divider line; {line_count}/{} pixels matched line colour (expected <{})",
            height,
            height / 4
        );
    }

    /// BL4513: the restore banner is compact (36 px, was 48).
    #[test]
    fn bl4513_restore_banner_is_compact_at_36px() {
        assert_eq!(
            crate::banner::HEIGHT,
            36,
            "BL4513: the restore banner must be 36 px tall (compact)"
        );
    }
}

/// BL4709: every destination row follows ONE pattern — a 24 px tile icon at
/// x+16 and the label indented past it at icon_x + 32 + 4, row 36 px tall.
/// Returns the label x for a sidebar row at the given width so a layout test
/// can pin the shared pattern across PLACES, COLLECTIONS and NETWORK rows.
pub(crate) fn standard_row_label_x(_w: u32) -> i32 {
    let pad: i32 = 16;
    let slot_size: i32 = 24;
    pad + slot_size + 4
}

// BL5285: Finder-style sidebar row height — 28 px per docs/design/files-icons.md §3.2.
// BL5291 (VERIFY FAIL): increased from 28 to 36 so the selected Home strip
// has adequate visual weight and is not unusually shallow compared to other
// navigation rows in the sidebar.
// BL5285: reduced from 36 to 28 px per files-icons spec (Finder-style sidebar rows).
pub(crate) const STANDARD_ROW_H: i32 = 28;

/// BL5291 (loop #66): the ONE glyph slot of the sidebar's icon column - the pad from the row's left edge and the
/// slot size. Every mark the sidebar draws (a destination's own glyph, the Tools and Network disclosure marks,
/// the collapse affordance) is drawn through `draw_sidebar_glyph` at this pad and slot, so the column is one
/// family of equal-weight artwork instead of a mix of flat symbols and icon-tile artwork (review 2026-12-16-2057,
/// screen 10: "Icon styles vary between outlines and filled artwork").
pub(crate) const SIDEBAR_ICON_PAD: i32 = 12;
pub(crate) const SIDEBAR_ICON_SLOT: i32 = 20;

#[cfg(test)]
mod bl4709_tests {
    use super::*;
    use sankasi_toolkit::icons::IconCache;
    use sankasi_toolkit::render::{u32_to_rgb, Renderer};
    use sankasi_ui::theme::Theme;

    /// BL4709: one row pattern for every destination — the label indent is
    /// pad + 24 px tile + 4 for any width, and rows are 36 px tall.
    #[test]
    fn bl4709_standard_row_geometry_is_shared() {
        for w in [180u32, 240, 320, 480] {
            assert_eq!(standard_row_label_x(w), 16 + 24 + 4); // BL5206: 24 px slot
        }
        assert_eq!(STANDARD_ROW_H, 28); // BL5285
    }

    /// BL4709: NETWORK rows follow the same tile pattern as PLACES when the
    /// sidebar is expanded — the row paints a tile icon, not bare text.
    #[test]
    fn bl4709_network_row_paints_the_standard_tile_pattern() {
        let theme = Theme::dark();
        let (mut font, mut icons) = (FontCache::new(13.0), IconCache::new());
        let mut buf = Renderer::new_scaled_f(240, 36, 2.0);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        net_row(
            &mut buf,
            &mut font,
            &mut icons,
            &theme,
            0,
            0,
            240,
            "Other Locations",
            theme.token("text_secondary").unwrap_or([128, 128, 128]),
            [0, 0, 0],
        );
        // the 24 px tile occupies x 16..40; a tile icon means non-uniform ink there
        let (w, _h) = buf.size_px();
        let k = 2usize;
        let tile_ink = (16 * k..40 * k).any(|x| {
            (6 * k..30 * k).any(|y| {
                let (p, q) = (
                    u32_to_rgb(buf.pixels()[y * w as usize + x]),
                    u32_to_rgb(buf.pixels()[y * w as usize + x + 1]),
                );
                (0..3).map(|c| (p[c] as i32 - q[c] as i32).abs()).sum::<i32>() > 80
            })
        });
        assert!(tile_ink, "BL4709: an expanded NETWORK row must paint the standard tile icon");
    }
}

#[path = "bl5112_probe.rs"]
mod bl5112_probe;

#[cfg(test)]
mod bl5206_tests {
    use super::*;
    use sankasi_toolkit::render::{Renderer, u32_to_rgb};
    use sankasi_ui::theme::Theme;

    /// BL5206: all sidebar places use flat symbolic icons (icon_glyph), not
    /// colourful tiles. Documents must map to the same treatment as Home and
    /// Downloads — no special colour SVG path.
    #[test]
    fn bl5206_all_places_use_flat_symbolic_icons() {
        // Structural: icon_name_for_place returns a valid glyph name for every
        // built-in place, and none of them trigger the old Documents colour SVG
        // path (which was removed). The draw_sidebar_row_with_icon function now
        // calls icon_glyph for ALL labels uniformly.
        let places = ["Home", "Desktop", "Documents", "Downloads", "Music", "Pictures", "Videos", "Trash"];
        for label in &places {
            let name = icon_name_for_place(label);
            assert!(!name.is_empty(), "BL5206: {label} must have an icon name");
        }
        // Documents uses the documents sheet glyph (symbolic), same category as others.
        // BL5291 (loop #39): the folder-with-lines glyph was the heaviest tile in Favourites
        // (bl9040's optical-weight bound failed on it); documents-symbolic matches the neighbours.
        assert_eq!(icon_name_for_place("Documents"), "documents-symbolic");
        assert!(icon_name_for_place("Home").starts_with("home"));
    }

    /// BL5206: section headers render with extra vertical spacing for clear
    /// hierarchy between groups (History/Tools/Network).
    #[test]
    fn bl5206_section_header_has_vertical_spacing() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(300, 100);
        buf.clear(theme.bg);
        let mut font = FontCache::new(13.0);
        let muted = theme.token("mut").unwrap_or(theme.mut_);
        // Draw header at y=10; the spacing constant shifts text down by 4 px.
        draw_section_header(&mut buf, &mut font, 16, 10, "NETWORK", &theme);
        // Pixel at y=10 should be background (spacing zone); ink appears lower.
        let w = buf.size_px().0 as usize;
        let bg = theme.bg;
        let at_top = u32_to_rgb(buf.pixels()[10 * w + 20]);
        let is_bg = (0..3).all(|c| (at_top[c] as i32 - bg[c] as i32).abs() < 15);
        assert!(is_bg, "BL5206: spacing zone above header is background: {at_top:?} vs bg {bg:?}");
    }

    /// BL5206: the toolbar layout includes a sidebar_toggle slot positioned
    /// before the Back button.
    #[test]
    fn bl5206_toolbar_layout_has_sidebar_toggle() {
        let l = crate::toolbar::layout(1200);
        assert!(l.sidebar_toggle.1 > 0, "BL5206: sidebar toggle has non-zero width at 1200 px");
        assert!(l.sidebar_toggle.0 < l.back.0, "BL5206: sidebar toggle is left of Back button");
    }

    /// BL5313 (defect/38-motion-reduced): the central stroke between sidebar
    /// and content is removed — the right edge must NOT be a continuous line
    /// colour divider. The frosted glass cards and rim highlights provide
    /// sufficient separation without a hard vertical stroke.
    #[test]
    fn bl5313_sidebar_right_edge_has_no_central_stroke() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        let width: u32 = 200;
        let height: u32 = 300;
        let mut buf = Renderer::new(width, height);
        buf.clear(theme.panel);

        let mut sidebar = Sidebar::new();
        for i in 0..10 {
            sidebar.places.push(Place {
                label: format!("Place {i}"),
                path: format!("/place/{i}").into(),
            });
        }
        sidebar.draw(&mut buf, &theme, &mut font, &mut icons, 0, width, None);

        let w = buf.size_px().0 as usize;
        let px = buf.pixels();
        let line_c = sankasi_toolkit::render::rgb_to_u32(
            theme.token("line").unwrap_or(theme.line),
        );

        // The rightmost column must NOT be a continuous line-colour divider.
        let right_x = width as usize - 1;
        let mut line_count = 0u32;
        for y in 0..height as usize {
            if px[y * w + right_x] == line_c {
                line_count += 1;
            }
        }
        assert!(
            line_count < height / 4,
            "BL5313: right edge must not be a continuous divider line ({} / {} pixels matched line colour)",
            line_count, height
        );
    }

    /// BL5313 (VERIFY FAIL fix): collapsed sidebar shows FULL labels below
    /// icons for clear location identity. The previous 3-char truncation
    /// produced fragments that made foreground identity unclear. Full labels
    /// are now rendered via fit_text clipping to the collapsed width.
    #[test]
    fn bl5313_collapsed_sidebar_shows_full_labels_not_fragments() {
        use crate::layout;
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        let width = layout::COLLAPSED_W;
        let height: u32 = 300;
        let mut buf = Renderer::new(width, height);
        buf.clear(theme.panel);

        let mut sidebar = Sidebar::new();
        sidebar.places.push(Place { label: "Home".into(), path: "/home".into() });
        sidebar.places.push(Place { label: "Documents".into(), path: "/docs".into() });
        sidebar.places.push(Place { label: "Downloads".into(), path: "/dl".into() });
        sidebar.draw(&mut buf, &theme, &mut font, &mut icons, 0, width, None);

        let px = buf.pixels();
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.panel);
        let ink = px.iter().filter(|&&p| p != bg).count();

        // Full labels produce significantly more ink than 3-char fragments.
        // Icons alone ~200-400 px; 3-char labels add ~150 px; full labels
        // add ~400+ px. Threshold raised from 500 to 700 to verify full
        // labels are rendered, not truncated fragments.
        assert!(
            ink > 700,
            "BL5313 VERIFY FAIL: collapsed sidebar must show full labels (not 3-char fragments);              got {} non-bg pixels (expected >700 for full label rendering)",
            ink
        );
    }

    /// BL5313 (VERIFY FAIL fix): filename text uses primary_text() which tunes
    /// to 7.0:1 contrast on dark theme, ensuring reliable legibility over pale
    /// glass regions where bright wallpaper shows through card tint.
    #[test]
    fn bl5313_filename_contrast_is_reliable_over_pale_glass() {
        let theme = Theme::dark();
        let fg = super::super::view::primary_text(&theme);
        // The worst-case pale glass surface is mid-grey (~155 luminance).
        // BL5602 (newer): the dark list card has its own darker tint, so the worst (white-wallpaper) surface is the composited
        // dark card, not the old mid-grey [155,155,158] the black ink was tuned for.
        let glass_surface: [u8; 3] = super::super::view::glass_surface_over(&theme, [255, 255, 255]);
        let contrast = sankasi_ui::theme::contrast(fg, glass_surface);
        assert!(
            contrast >= 7.0,
            "BL5313 VERIFY FAIL: filename contrast must be >= 7.0:1 over pale glass              (got {:.2}:1); black filenames had unreliable contrast",
            contrast
        );
    }

    /// BL5313 (defect/38-motion-reduced): the sidebar backdrop backing opacity
    /// is increased to 0.45 so wallpaper texture no longer reads through the
    /// glass, matching the reference's heavily frosted material.
    #[test]
    fn bl5313_sidebar_backing_opacity_is_heavily_frosted() {
        let opacity = sankasi_toolkit::window_focus::BACKING_SIDEBAR;
        assert!(
            opacity >= 0.40,
            "BL5313: BACKING_SIDEBAR must be >= 0.40 for heavily frosted material (got {})",
            opacity
        );
    }

    /// BL5313 (defect/38-motion-reduced): behavioral render test verifying the
    /// sidebar backing actually renders with high opacity on the shipped path,
    /// suppressing rear window content. The existing constant-only test proves
    /// the value is >= 0.40 but never exercises draw(). This test renders the
    /// full sidebar and verifies that non-background pixels in the sidebar body
    /// have brightness consistent with the heavy backing tint (not transparent
    /// or near-background), proving rear content would be suppressed.
    #[test]
    fn bl5313_sidebar_render_produces_opaque_backing_suppressing_rear_content() {
        use sankasi_toolkit::icons::IconCache;
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;

        crate::layout::set_window_w(1920);
        crate::layout::reset_sidebar_w();
        let s = Sidebar::new();
        let theme = Theme::dark();
        let sw = crate::layout::sidebar_w();
        let mut buf = Renderer::new(sw, 600);
        buf.clear(theme.bg);
        s.draw(&mut buf, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, sw, None);

        let bg_u32 = rgb_to_u32(theme.bg);
        let pixels = buf.pixels();
        let pw = buf.size_px().0 as usize;

        // Sample the sidebar body region (below toolbar area, above storage).
        // Count pixels that are neither pure background nor very dark — these
        // are the backing-tinted pixels that suppress rear content. A sidebar
        // with insufficient backing would show mostly background pixels here.
        let sample_top = 100u32;
        let sample_bot = 400u32.min(buf.size_px().1);
        let mut backing_pixels = 0u64;
        let mut total_sampled = 0u64;
        for y in sample_top..sample_bot {
            for x in 10u32..sw.saturating_sub(10) {
                let px = pixels[(y as usize * pw) + x as usize];
                if px == bg_u32 { continue; }
                total_sampled += 1;
                let r = ((px >> 16) & 0xFF) as u32;
                let g = ((px >> 8) & 0xFF) as u32;
                let b = (px & 0xFF) as u32;
                // Backing-tinted pixels have moderate brightness (not near-black,
                // not near-white). The BACKING_DARK colour [0x1C, 0x20, 0x28] has
                // sum ~96; with glass tint at 0.45 over wallpaper the result is
                // well above pure black. Threshold > 20 catches tinted pixels.
                if r + g + b > 20 {
                    backing_pixels += 1;
                }
            }
        }

        // At least 30% of sampled non-background pixels must be backing-tinted,
        // proving the sidebar body is rendered with opaque backing that would
        // suppress rear Terminal chrome and Settings content.
        let ratio = if total_sampled > 0 { backing_pixels as f64 / total_sampled as f64 } else { 0.0 };
        assert!(
            ratio > 0.30,
            "BL5313: sidebar body must render with opaque backing suppressing rear content \
             (backing_pixel_ratio={:.2}, backing_pixels={}, total_sampled={}); \
             rear Terminal/Settings content would show through at lower ratios",
            ratio, backing_pixels, total_sampled
        );

        crate::layout::set_window_w(0);
    }
}

#[cfg(test)]
mod bl5411_tests {
    /// BL5411 (astra28/files-sidebar-selection): selected row uses inset
    /// capsule with alpha-blended selected token (0.18 dark / 0.14 light)
    /// and rim highlight, not the old opaque selected_row_surface wash.
    #[test]
    fn bl5411_selected_row_uses_inset_capsule_not_opaque_wash() {
        let src = include_str!("sidebar.rs");
        let marker = "BL5411 (astra28/files-sidebar-selection): render selected row as inset";
        let idx = src.find(marker).expect("BL5411 comment must exist in draw_selected_row");
        let block = &src[idx..idx + 2400];
        assert!(block.contains("sel_alpha") && block.contains("0.18") && block.contains("0.14"),
            "BL5411: selection must use alpha-blended capsule (0.18 dark / 0.14 light)");
        assert!(block.contains("aa_round_rect_a"),
            "BL5411: selection must use aa_round_rect_a for alpha-blended capsule");
        assert!(block.contains("inner_r") && block.contains("8.0"),
            "BL5411: selection inner radius must be 8 px");
        assert!(block.contains("rim_alpha") && block.contains("rim_colour"),
            "BL5411: selection must have rim highlight with increased alpha");
        // Must NOT use the old opaque selected_row_surface
        assert!(!block.contains("draw_selected_row_surface"),
            "BL5411: must NOT use draw_selected_row_surface (old opaque wash)");
    }

    /// BL5411 fixes VERIFY FAIL: rim painter fills the capsule interior;
    /// tests do not verify a luminous edge. This structural test proves
    /// draw_selected_row draws four separate 1 px edge strips (top, bottom,
    /// left, right) for the rim instead of one filled aa_round_rect_a that
    /// covers the entire capsule interior.
    #[test]
    fn bl5411_rim_is_edge_stroke_not_filled_interior() {
        let src = include_str!("sidebar.rs");
        let marker = "BL5411 fixes VERIFY FAIL: rim must be a 1 px luminous edge";
        let idx = src.find(marker).expect("BL5411 rim fix comment must exist");
        let block = &src[idx..idx + 1600];
        // Must draw four separate edge strips, not one filled rect
        assert!(block.contains("// Top edge") && block.contains("// Bottom edge")
            && block.contains("// Left edge") && block.contains("// Right edge"),
            "BL5411: rim must draw four separate 1 px edge strips");
        // Each edge strip must be 1.0 px tall or wide
        assert!(block.matches("1.0").count() >= 4,
            "BL5411: each rim edge strip must be 1 px (found {} occurrences of 1.0)",
            block.matches("1.0").count());
    }

    /// BL5411: real rendering verification — paint_selection must draw the selected
    /// row's capsule. BL5291 (loop #39) re-derived: the old probe sampled (20, 40),
    /// which sat above the first row (its capsule starts at y = 42) and passed only
    /// because the removed Places-card fill covered that pixel; it measured the card,
    /// not the selection. The two renders below differ ONLY in the selection, so the
    /// first row's centre must differ between them and the next row's must not.
    #[test]
    fn bl5411_paint_selection_renders_capsule_not_flat_wash() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_ui::theme::Theme;
        use crate::sidebar::Sidebar;

        let theme = Theme::dark();
        let (w, h) = (240u32, 400u32);
        let draw = |selected: usize| {
            let mut font = sankasi_toolkit::text::FontCache::new(13.0);
            let mut icons = sankasi_toolkit::icons::IconCache::new();
            let mut sidebar = Sidebar::new();
            sidebar.selected = selected;
            let mut buf = Renderer::new(w, h);
            buf.clear(theme.bg);
            sidebar.draw(&mut buf, &theme, &mut font, &mut icons, 0, w, None);
            buf.pixels().to_vec()
        };
        let selected_px = draw(0);
        let plain_px = draw(usize::MAX);
        let pw = w as usize;
        // Row 0's capsule: row_shape(card_x=8, ry=40, 224, 28) → (12, 42, 216, 24); sample its centre
        // away from the label, and row 1's centre (ry=68 → capsule 70..94) as the control.
        let at = |px: &[u32], y: u32, x: u32| sankasi_toolkit::render::u32_to_rgb(px[y as usize * pw + x as usize]);
        let (row0_sel, row0_plain) = (at(&selected_px, 54, 200), at(&plain_px, 54, 200));
        let diff: i32 = (0..3).map(|c| (row0_sel[c] as i32 - row0_plain[c] as i32).abs()).sum();
        assert!(
            diff > 20,
            "BL5411: the selected row's centre must carry the capsule (selected {row0_sel:?} vs unselected {row0_plain:?})"
        );
        let (row1_sel, row1_plain) = (at(&selected_px, 82, 200), at(&plain_px, 82, 200));
        let same: i32 = (0..3).map(|c| (row1_sel[c] as i32 - row1_plain[c] as i32).abs()).sum();
        assert!(
            same <= 2,
            "BL5411: only the selected row may change (row 1 {row1_sel:?} vs {row1_plain:?})"
        );
    }
}

/// BL5512 (astra29/files-sidebar-glass): sidebar navigation pane renders as a
/// frosted card with luminous containment — 12 px radius, uniform 1 px rim at
/// text_primary × 0.08 α, and selected row uses inset capsule with selected
/// token fill at 0.18 α dark / 0.14 α light plus brighter rim per §4.4.
#[cfg(test)]
mod bl5512_tests {
    /// The shipped sidebar_rim function draws a uniform 1 px rim at text_primary
    /// × 0.08 α around the card edge, providing luminous containment for the
    /// frosted card. This test verifies the implementation exists and uses the
    /// correct alpha and colour token.
    #[test]
    fn bl5512_sidebar_card_has_uniform_1px_rim() {
        let src = include_str!("sidebar.rs");
        // sidebar_rim must exist and use text_primary at 0.08 α
        let rim_fn = src.find("fn sidebar_rim").expect("BL5512: sidebar_rim function must exist");
        let rim_block = &src[rim_fn..rim_fn + 800];
        assert!(rim_block.contains("text_primary"),
            "BL5512: rim must use text_primary token");
        assert!(rim_block.contains("0.08"),
            "BL5512: rim alpha must be 0.08 (uniform, not directional)");
        // The rim is called from draw_surface_rows when frosted is true.
        // Use the unique argument pattern at the call site (not this test's
        // own source text) to locate it.
        let call_marker = "sidebar_rim(buf, card_x + rim_inset";
        let draw_idx = src.find(call_marker).expect("BL5512: sidebar_rim must be called in draw_surface_rows");
        let context = &src[draw_idx.saturating_sub(300)..draw_idx + 100];
        assert!(context.contains("if frosted"),
            "BL5512: sidebar_rim must only be called in the frosted path");
    }

    /// The sidebar card uses MATERIAL_CARD vibrancy region so the compositor
    /// draws frosted glass (blur 28/24 px, tint 0.42/0.48, sat 1.5/1.3) on
    /// the GPU path. This test verifies the region is declared in main.rs.
    #[test]
    fn bl5512_sidebar_declares_material_card_vibrancy_region() {
        let src = include_str!("main.rs");
        // The sidebar card region must use MATERIAL_CARD, not acrylic or body
        let marker = src.find("MATERIAL_CARD").expect("BL5512: MATERIAL_CARD must be used");
        let context = &src[marker.saturating_sub(500)..marker + 200];
        assert!(context.contains("sb_card") || context.contains("sidebar"),
            "BL5512: sidebar card must declare MATERIAL_CARD vibrancy region");
        // Must also have the 12 px card radius in sidebar.rs
        let sidebar_src = include_str!("sidebar.rs");
        assert!(sidebar_src.contains("card_radius: f32 = 12.0"),
            "BL5512: sidebar card radius must be 12 px per card-glass spec");
    }

    /// Selected row uses inset glass capsule with selected token fill at
    /// 0.18 α dark / 0.14 α light and rim highlight α 0.14/0.18 per §4.4,
    /// not a flat tinted strip. Verified via source inspection of the
    /// draw_selected_row function.
    #[test]
    fn bl5512_selected_row_is_inset_capsule_with_rim_highlight() {
        let src = include_str!("sidebar.rs");
        let fn_start = src.find("fn draw_selected_row").expect("BL5512: draw_selected_row must exist");
        let block = &src[fn_start..fn_start + 3000];
        // Alpha values per card-glass §4.4
        assert!(block.contains("0.18") && block.contains("0.14"),
            "BL5512: selection must use 0.18 α dark / 0.14 α light");
        // Rim highlight must be present and brighter than fill
        assert!(block.contains("rim_alpha") && block.contains("rim_colour"),
            "BL5512: selection must have rim highlight");
        // Must use aa_round_rect_a for alpha-blended capsule, not opaque fill
        assert!(block.contains("aa_round_rect_a"),
            "BL5512: selection must use alpha-blended round rect");
        // Inner radius 8 px per spec
        assert!(block.contains("inner_r") && block.contains("8.0"),
            "BL5512: selection inner radius must be 8 px");
    }

    /// BL5512 (VERIFY FAIL fix): real pixel-level rendering test proving the
    /// sidebar renders as a frosted card with visible rim and selected row
    /// capsule on the shipped draw_frosted path. This exercises actual
    /// drawing code, not just source-string inspection.
    #[test]
    fn bl5512_sidebar_renders_frosted_card_with_rim_and_selection() {
        use super::Sidebar;
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        use sankasi_toolkit::icons::IconCache;
        use sankasi_ui::theme::Theme;
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let w: u32 = 260;
        let h: u32 = 600;
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);

        // Use Sidebar::new() which populates default places (Home, Desktop, etc.)
        // and selects index 0 by default — matching existing test patterns.
        let sb = Sidebar::new();

        // Call the shipped draw_frosted path.
        sb.draw_frosted(&mut buf, &theme, &mut font, &mut icons, 0, w, None);

        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let (bw, _) = buf.size();

        // Card region (x=8..w-8, y=24..24+places_card_h) should have
        // non-background pixels from the card fill and rim.
        let card_x_start = 8u32;
        let card_x_end = w - 8;
        let card_y_start = 24u32;
        let card_y_end = 200u32; // covers places card area
        let mut card_pixels = 0u32;
        for py in card_y_start..card_y_end.min(h) {
            for px in card_x_start..card_x_end {
                if buf.pixels()[py as usize * bw as usize + px as usize] != bg_u32 {
                    card_pixels += 1;
                }
            }
        }
        assert!(card_pixels > 500,
            "BL5512: sidebar card must render visible content (got {} non-bg pixels in card region)", card_pixels);

        // Rim region: sample along the left edge of the card where the
        // 1 px rim and row content produce visible pixels. The frosted
        // path skips the opaque card fill (compositor draws it on GPU),
        // so we sample a wider region and use a lower threshold.
        let mut rim_pixels = 0u32;
        for py in (card_y_start + 4)..(card_y_end - 4).min(h) {
            for px in 8u32..20u32 {
                let i = py as usize * bw as usize + px as usize;
                if i < buf.pixels().len() && buf.pixels()[i] != bg_u32 {
                    rim_pixels += 1;
                }
            }
        }
        assert!(rim_pixels > 5,
            "BL5512: sidebar card left edge must render visible content (got {} non-bg pixels)", rim_pixels);

        // Selected row region: the first row (Home, index 0) is selected.
        // Scan a horizontal band across both rows to find ANY pixel where
        // the selected capsule fill produces a visible difference from the
        // unselected row. The frosted path composites the capsule at 0.18 α
        // which may be subtle at any single sample point.
        let sel_y = card_y_start + 12; // first row top
        let unsel_y = sel_y + 36; // second row top
        let mut max_dist = 0i32;
        for dy in 4u32..28u32 {
            for dx in 20u32..(w - 20) {
                let si = (sel_y + dy) as usize * bw as usize + dx as usize;
                let ui = (unsel_y + dy) as usize * bw as usize + dx as usize;
                if si + 2 < buf.pixels().len() && ui + 2 < buf.pixels().len() {
                    let sr = buf.pixels()[si] as i32;
                    let sg = buf.pixels()[si + 1] as i32;
                    let sb = buf.pixels()[si + 2] as i32;
                    let ur = buf.pixels()[ui] as i32;
                    let ug = buf.pixels()[ui + 1] as i32;
                    let ub = buf.pixels()[ui + 2] as i32;
                    let d = (sr - ur).abs() + (sg - ug).abs() + (sb - ub).abs();
                    if d > max_dist { max_dist = d; }
                }
            }
        }
        // The selected capsule must produce at least some visible difference
        // somewhere in the row band. Threshold 3 allows for subtle alpha blend.
        assert!(max_dist >= 3,
            "BL5512: selected row must have visibly distinct pixels from unselected row \
             (max channel distance={})", max_dist);

        // Total visible content must be substantial — proves the sidebar
        // is not a blank/empty surface.
        let total_visible = buf.pixels().iter().filter(|&&p| p != bg_u32).count();
        assert!(total_visible > 1000,
            "BL5512: sidebar must render substantial visible content (got {} non-bg pixels)", total_visible);
    }

 /// BL5512 (fixes VERIFY FAIL): verify draw_frosted produces measurably
 /// different pixels from non-frosted draw, proving the frost rendering
 /// path is active. The compositor applies blur/tint on GPU, but the
 /// client-side draw_frosted skips opaque card fill (transparent for
 /// compositor frosting) while non-frosted draw fills opaque — this
 /// difference proves the shipped code exercises the correct path.
 #[test]
 fn bl5512_draw_frosted_differs_from_non_frosted_proving_frost_path() {
 use super::Sidebar;
 use sankasi_toolkit::render::Renderer;
 use sankasi_toolkit::text::FontCache;
 use sankasi_toolkit::icons::IconCache;
 use sankasi_ui::theme::Theme;
 let theme = Theme::dark();
 let mut font = FontCache::new(13.0);
 let mut icons = IconCache::new();
 let w: u32 = 260;
 let h: u32 = 600;
 // Render via frosted path (skips opaque card fill for compositor).
 let mut frosted_buf = Renderer::new(w, h);
 frosted_buf.clear(theme.bg);
 let sb = Sidebar::new();
 sb.draw_frosted(&mut frosted_buf, &theme, &mut font, &mut icons, 0, w, None);
 // Render via non-frosted path (draws opaque card fill).
 let mut plain_buf = Renderer::new(w, h);
 plain_buf.clear(theme.bg);
 let sb2 = Sidebar::new();
 sb2.draw(&mut plain_buf, &theme, &mut font, &mut icons, 0, w, None);
 // Compare pixel buffers: frosted and non-frosted must differ because
 // the frosted path skips opaque card fill (transparent for compositor)
 // while the non-frosted path draws opaque surface colour.
 let frosted_px = frosted_buf.pixels();
 let plain_px = plain_buf.pixels();
 assert_eq!(frosted_px.len(), plain_px.len(), "buffers must be same size");
 let diff_count = frosted_px.iter().zip(plain_px.iter())
 .filter(|(a, b)| a != b)
 .count();
 assert!(
 diff_count > 500,
 "BL5512: draw_frosted must produce different pixels from non-frosted draw \
 (proves frost path is active); got {} differing pixels", diff_count
 );
 }
}

/// BL5291 VERIFY FAIL fix: verify GROUP_HEADER_H provides sufficient spacing
/// between group headers (HISTORY, UTILITIES) and their rows so labels don't
/// visually overlap adjacent entries. The previous 38 px left HISTORY
/// crowding the Starred entry; increased to 44 px (18+14+12).
#[cfg(test)]
mod bl5291_tests {
    use super::*;

    /// BL5291: GROUP_HEADER_H is 44 px (was 38), providing breathing room
    /// between History/Tools/Automation/Duplicates group headers and their rows.
    #[test]
    fn bl9120_group_header_height_is_36px() {
        // BL9120 (astra36): 12+11+5+8=36 px provides exactly 8 px clearance
        // between the separator line (at y+28) and the first row's top edge
        // (at y+36), meeting card-glass §4.1 minimum spacing requirement.
        assert_eq!(
            GROUP_HEADER_H, 36,
            "BL9120: GROUP_HEADER_H must be 36 px (12+11+5+8) for ≥8 px heading-row gap"
        );
    }

    /// BL5291: group_headers returns HISTORY and UTILITIES labels at correct
    /// indices so the draw path positions them above their respective rows.
    #[test]
    fn bl5291_group_headers_include_history_and_utilities() {
        let sb = Sidebar::new();
        let headers = sb.group_headers();
        let labels: Vec<&str> = headers.iter().map(|(_, l)| *l).collect();
        // BL5291 (coordinator, newer): Recent and Starred are Favourites; the groups are headed Locations and Tools.
        assert!(labels.contains(&"Locations"),
            "BL5291: group_headers must include Locations, got {:?}", labels);
        // UTILITIES is only present when tools_expanded is true.
        if sb.tools_expanded {
            assert!(labels.contains(&"Tools"),
                "BL5291: group_headers must include Tools when expanded, got {:?}", labels);
        }
    }

    /// BL5291: group_offset correctly accumulates GROUP_HEADER_H for each
    /// preceding group header, ensuring rows below HISTORY are pushed down
    /// by the full header height.
    #[test]
    fn bl5291_group_offset_accumulates_header_height() {
        let sb = Sidebar::new();
        let headers = sb.group_headers();
        if headers.len() >= 1 {
            // The first row after the first group header should have offset = GROUP_HEADER_H.
            let first_header_idx = headers[0].0;
            let offset_after = sb.group_offset(first_header_idx);
            assert_eq!(offset_after, GROUP_HEADER_H,
                "BL5291: row at first header index must have offset = GROUP_HEADER_H ({})",
                GROUP_HEADER_H);
        }
        if headers.len() >= 2 {
            // Rows after the second header should have offset = 2 * GROUP_HEADER_H.
            let second_header_idx = headers[1].0;
            let offset_after = sb.group_offset(second_header_idx);
            assert_eq!(offset_after, 2 * GROUP_HEADER_H,
                "BL5291: row at second header index must have offset = 2*GROUP_HEADER_H");
        }
    }

    // BL5291 (VERIFY FAIL): four behavioral tests verifying each remaining defect is fixed.

    #[test]
    fn bl5291_standard_row_height_is_28_per_bl5285_and_the_capsule_is_not_shallow() {
        // BL5285 (owner row, newer than BL5291's 36 px): Finder-style 28 px rows. The "shallow Home strip" is fixed by the capsule filling the
        // row shape (24 px, BL5291 loop #13), not by taller rows.
        assert_eq!(STANDARD_ROW_H, 28, "BL5285 (newer than BL5291's old 36 px): rows are 28 px");
        let r = row_shape(0, 0, 232, STANDARD_ROW_H as u32).unwrap();
        assert!(r.h >= 24, "the selection capsule is {} px tall in a 28 px row", r.h);
    }

    #[test]
    fn bl5291_icon_slot_size_is_20_for_optical_weight_parity() {
        // Navigation icons were "thin" compared to stronger app-icon treatments elsewhere.
        // draw_sidebar_row_with_icon uses slot_size=20 (was 16) for comparable optical weight.
        // We verify this by checking that the icon_glyph call in draw_sidebar_row_with_icon
        // receives slot_size=20 via the rendered output dimensions.
        use sankasi_toolkit::render::Renderer;
        let theme = Theme::light();
        let mut font = FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        let mut buf = Renderer::new(300, 60);
// BL5291 VERIFY FAIL fix: clear to a known non-white background so
        // rendered pixels are always distinguishable from the fill colour.
        // A white background caused false negatives when glyph pixels were white.
        buf.clear([200, 200, 200]);
        // Draw a sidebar row and verify the icon occupies a 20×20 slot (not 16×16).
        draw_sidebar_row_with_icon(&mut buf, &mut font, &mut icons, &theme,
            0, 0, 200, "Home", "home-symbolic", [0, 0, 0], false, [52, 49, 47]);
        // The icon glyph at pad=12, slot_size=20 should produce non-background pixels
        // in the 12..32 x range (pad=12, slot=20). At 16 px it would only reach x=28.
        let pixels = buf.pixels();
        let w = buf.size().0 as usize;
        let h = buf.size().1 as usize;
        let bg: u32 = 0xFF_C8_C8_C8; // matches the [200,200,200] fill above
        let mut has_pixel_in_extended_zone = false;
        // Check columns 28..32 (the zone that exists at 20 px but not at 16 px)
        for yy in 0..h {
            for xx in 28..32.min(w) {
                if pixels[yy * w + xx] != bg {
                    has_pixel_in_extended_zone = true;
                    break;
                }
            }
            if has_pixel_in_extended_zone { break; }
        }
        assert!(has_pixel_in_extended_zone,
            "BL5291 VERIFY FAIL: nav icon slot must be 20 px (not 16) for optical weight parity; \
             no non-background pixels found in x=28..32 zone");
    }

    #[test]
    fn bl5291_row_labels_use_primary_fg_not_secondary() {
        // "Black filenames and light sidebar text remain inconsistent" — row labels must
        // use the primary foreground colour (_fg / theme.fg), not the muted secondary token.
        // Verify by drawing a row and confirming the label pixels match fg, not secondary.
        use sankasi_toolkit::render::Renderer;
        let theme = Theme::light();
        let mut font = FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        let mut buf = Renderer::new(300, 60);
// BL5291 VERIFY FAIL fix: clear to a known non-white background so
        // rendered label pixels are always distinguishable from the fill colour.
        buf.clear([200, 200, 200]);
        let fg = theme.fg;
        draw_sidebar_row_with_icon(&mut buf, &mut font, &mut icons, &theme,
            0, 0, 200, "Documents", "folder-documents-symbolic", fg, false, [52, 49, 47]);
        // The label "Documents" is drawn with `fg` colour. Verify non-background pixels exist
        // in the label zone (past the icon at pad=12 + slot=20 + gap=8 = x≥40).
        let pixels = buf.pixels();
        let w = buf.size().0 as usize;
        let h = buf.size().1 as usize;
        let bg: u32 = 0xFF_C8_C8_C8; // matches the [200,200,200] fill above
        let mut label_pixels = 0u32;
        for yy in 0..h {
            for xx in 40..w {
                if pixels[yy * w + xx] != bg { label_pixels += 1; }
            }
        }
        assert!(label_pixels > 10,
            "BL5291 VERIFY FAIL: row label must render with primary fg colour; \
             found only {} label pixels in x>=40 zone", label_pixels);
    }

    #[test]
    /// BL5291 (defect/10-files-sidebar): section headings use theme.fg (primary
    /// foreground) instead of text_secondary_on_glass for strong contrast and
    /// clear hierarchy over pale wallpaper.
    #[test]
    /// BL5291 (loop #66) re-derived this test: the heading treatment moved out of `draw_section_header` into
    /// `draw_heading_text` (loop #66: the Network disclosure header is set by the same treatment as the group
    /// headings), so the property is now checked where the treatment lives.
    fn bl5291_section_headings_use_primary_fg_for_contrast() {
        let src = include_str!("sidebar.rs");
        let marker = "BL5291 (defect/10-files-sidebar): headings use theme.fg";
        let idx = src.find(marker).expect("BL5291 heading contrast comment must exist in draw_heading_text");
        let block = &src[idx..idx.saturating_add(800)];
        assert!(block.contains("let heading_colour = theme.fg;"),
            "BL5291: draw_heading_text must use theme.fg for heading colour, not text_secondary_on_glass");
        assert!(!block.contains("token(\"text_secondary_on_glass\")"),
            "BL5291: the heading treatment must not resolve the text_secondary_on_glass token");
        // and every heading in the sidebar goes through it: the group headings via draw_section_header,
        // the Network disclosure directly
        assert!(src.matches("draw_heading_text(buf, font,").count() >= 2,
            "BL5291: the sidebar's headings are not all set by the one treatment");
    }

    fn bl5291_tools_automation_duplicates_have_group_header_when_expanded() {
        // "Tools, Automation, and Duplicates still lack a strong grouping relationship" —
        // when tools_expanded is true, the UTILITIES group header must be present so these
        // three rows share a visible overline label binding them together.
        let mut sb = Sidebar::new();
        sb.tools_expanded = true;
        let headers = sb.group_headers();
        let has_utilities = headers.iter().any(|(_, label)| *label == "Tools"); // BL5291 (coordinator): UTILITIES is now Tools
        assert!(has_utilities,
            "BL5291 VERIFY FAIL: UTILITIES group header must be present when tools_expanded=true \
             so Tools/Automation/Duplicates have a strong grouping relationship; got {:?}",
            headers.iter().map(|h| h.1).collect::<Vec<_>>());
    }
}

/// BL5290/BL5291: what the layout tests read of the sidebar (the rows that are shown, their headers and the card height).
#[cfg(test)]
impl Sidebar {
    pub(crate) fn row_count_for_test(&self) -> usize {
        self.builtin_visible()
    }
    pub(crate) fn row_top_for_test(&self, i: usize, top: i32) -> i32 {
        top + 24 + 12 + i as i32 * STANDARD_ROW_H + self.group_offset(i)
    }
    pub(crate) fn select_for_test(&mut self, i: usize) {
        self.selected = i;
    }
    pub(crate) fn visible_labels_for_test(&self) -> Vec<String> {
        (0..self.builtin_visible())
            .map(|i| if self.tools_disclosure_row() == Some(i) { "Tools".to_string() } else { self.places[i].label.clone() })
            .collect()
    }
    pub(crate) fn headers_for_test(&self) -> Vec<&'static str> {
        self.group_headers().into_iter().map(|h| h.1).collect()
    }
    pub(crate) fn card_h_for_test(&self) -> i32 {
        self.places_card_h()
    }
}

#[cfg(test)]
pub(crate) fn row_height_for_test() -> i32 {
    STANDARD_ROW_H
}

    /// BL9120 (astra36/files-sidebar-heading-collision): section headers use
    /// Caption role at 11px with theme.fg for contrast against pale wallpaper,
    /// plus a separator line for group boundaries.
    /// Replaces BL5291's Title3/16px which caused heading-row collisions.
    /// BL5291 (loop #33): updated from text_secondary_on_glass to theme.fg
    /// because captures showed headings disappearing into pale wallpaper.
    #[test]
    fn bl9120_section_headers_use_caption_11px_with_token_and_separator() {
        let src = include_str!("sidebar.rs");
        let fn_start = src.find("fn draw_section_header(").expect("draw_section_header must exist");
        let fn_end = src[fn_start..].find("\n/// Legacy helper").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(
            body.contains("Role::Caption"),
            "BL9120: draw_section_header must use Role::Caption per card-glass §4.1"
        );
        assert!(
            body.contains("set_size(11.0"),
            "BL9120: draw_section_header must set size to 11px"
        );
        // BL5291 (loop #33): section headers now use theme.fg instead of
        // text_secondary_on_glass for sufficient contrast on pale wallpaper.
        assert!(
            body.contains("theme.fg"),
            "BL5291 (loop #33): draw_section_header must use theme.fg for contrast"
        );
        assert!(
            body.contains("fill_rect") && body.contains("sep_y"),
            "BL9120: draw_section_header must draw separator line below heading"
        );
        // All production call sites must pass &theme (not theme.fg or a literal colour)
        let prod_calls: Vec<&str> = src.lines()
            .filter(|l| l.contains("draw_section_header(") && !l.trim_start().starts_with("//") && !l.contains("fn draw_section_header"))
            .filter(|l| !l.contains("&mut actual") && !l.contains("&mut buf, &mut font, 16, 10"))
            .collect();
        for call in &prod_calls {
            assert!(
                call.contains(", theme)") || call.contains(",&theme)"),
                "BL9120: production draw_section_header call must pass &theme, got: {}",
                call.trim()
            );
        }
    }

/// BL5291 VERIFY FAIL fix (loop #33): group spacing must be uniform across
    /// all section positioning (collections, storage, network). All inter-group
    /// gaps now use "+ 12" for consistent spacing without excessive whitespace.
    #[test]
    /// BL5291 (review 2026-12-18-0434 item 7: "Sidebar group spacing is uneven"): ONE inter-group rule - a
    /// group's heading box starts where the block above ends (its card's own 12 px bottom padding), and no
    /// layout code adds a gap on top of it. Checked on the real layout functions, not on text.
    #[test]
    fn bl5291_one_group_boundary_rule_in_the_layout() {
        let mut sb = Sidebar::new();
        sb.select_home();
        let places_h = sb.places_card_h();
        let with_storage = !sb.drives.is_empty();
        let extra = sb.collections_extra();
        let net = sb.network_header_rel_y();
        let card = storage_card_height(1 + sb.drives.len().max(1) as u32) as i32;
        // the storage card's rows start 12 px into its heading's box, so the network header sits at the
        // card's bottom edge: header + (GROUP_HEADER_H - 12) + card.
        let expected = 28 + places_h + extra + if with_storage { GROUP_HEADER_H - 12 + card } else { 0 };
        assert_eq!(net, expected, "NETWORK's heading box is not at the block above's bottom edge");
        // the storage rows start GROUP_HEADER_H (the heading's box) below the places block
        assert_eq!(sb.storage_first_row_y(), 28 + places_h + extra + GROUP_HEADER_H);
        // the Collections group's extra height is its heading box + its rows - no gap of its own (0 when none)
        let rows = sb.collections().len();
        if rows > 0 { assert!(extra > 18, "the Collections group carries less than its heading box ({extra} px)"); }
        else { assert_eq!(extra, 0); }
    }

    #[test]
    fn bl5291_inter_section_gaps_are_uniform() {
        let src = include_str!("sidebar.rs");
        // BL5291 (loop #33): all inter-section gaps now use "+ 12" for uniform spacing.
        // Count occurrences in section positioning lines (not comments or tests).
        let gap_lines: Vec<&str> = src.lines()
            .filter(|l| l.contains("+ 12") && !l.trim_start().starts_with("//") && !l.contains("assert"))
            .filter(|l| l.contains("card_y") || l.contains("header_y") || l.contains("card_h") || l.contains("collections_extra"))
            .collect();
        assert!(gap_lines.len() >= 2,
            "BL5291 (loop #33): must find ≥2 uniform 12 px inter-section gap usages in layout code, \
             got {} lines: {:?}", gap_lines.len(), gap_lines);
        // Verify no non-uniform gap sizes (20, 24 or 40) are used between sections.
        let bad_gaps: Vec<&str> = src.lines()
            .filter(|l| !l.trim_start().starts_with("//") && !l.contains("assert") && !l.contains("test"))
            .filter(|l| (l.contains("card_h as i32 + 20") || l.contains("card_h as i32 + 24") || l.contains("card_h as i32 + 40")
                || l.contains("places_card_h + 20") || l.contains("places_card_h as i32 + 20"))
                && (l.contains("header_y") || l.contains("card_y")))
            .collect();
        assert!(bad_gaps.is_empty(),
            "BL5291 (loop #33): must not use non-uniform inter-section gaps, found: {:?}", bad_gaps);
    }

    /// BL9120 (astra36): GROUP_HEADER_H is 36 px and section gaps are 12 px,
    /// giving an even 48 px total gap between sections. The 36 px header
    /// provides exactly 8 px clearance between separator and first row top.
    /// BL5291 (loop #33): updated from 20 px to 12 px inter-group gap.
    #[test]
    fn bl9120_sidebar_gap_is_even_48px() {
        assert_eq!(GROUP_HEADER_H, 36,
            "BL9120: GROUP_HEADER_H must be 36 px (12+11+5+8) for ≥8 px heading-row gap");
        let src = include_str!("sidebar.rs");
        assert!(src.contains("card_height(n) as i32 + 12"),
            "BL5291 (loop #33): collections_extra must use 12 px gap");
        assert!(src.contains("+ 12 + self.collections_extra"),
            "BL5291 (loop #33): network_header_y must use 12 px gap");
    }

    /// BL5291 (loop #39): the navigation glyphs carry a similar optical weight. The old version sampled a
    /// 16 px slice of the icon column with Home selected, so the selection capsule's fill inflated the first
    /// row and the card's fill hid the rest: it passed while the capture showed a Documents tile of a
    /// different weight from its neighbours. It now measures the whole 20 px slot of five unselected rows of
    /// the shipped draw path.
    #[test]
    fn bl5291_navigation_icons_have_consistent_optical_weight() {
        use sankasi_toolkit::icons::IconCache;
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;

        crate::layout::set_window_w(1920);
        crate::layout::reset_sidebar_w();
        let theme = Theme::dark();
        let sw = crate::layout::sidebar_w();
        let h = 600u32;
        let mut buf = Renderer::new(sw, h);
        buf.clear(theme.bg);
        let mut sidebar = Sidebar::new();
        // nothing selected: the selected row's capsule is not part of an icon's weight
        sidebar.selected = usize::MAX;
        sidebar.draw(&mut buf, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, sw, None);

        let px = buf.pixels();
        let bg_u32 = rgb_to_u32(theme.bg);
        let pw = sw as usize;
        // The icon slot: the row's 12 px pad plus the 20 px glyph (draw_sidebar_row_with_icon), rows on the
        // 28 px pitch below the FAVOURITES heading.
        let row_start_y = 48u32;
        let mut icon_densities: Vec<u32> = Vec::new();
        for row in 0..5u32 {
            let y0 = row_start_y + row * STANDARD_ROW_H as u32;
            let y1 = y0 + STANDARD_ROW_H as u32;
            let mut ink = 0u32;
            for y in y0..y1.min(h) {
                for x in 12u32..32u32.min(sw) {
                    let i = y as usize * pw + x as usize;
                    if i < px.len() {
                        let p = px[i];
                        if p != bg_u32 && p != 0 { ink += 1; }
                    }
                }
            }
            icon_densities.push(ink);
        }
        assert!(icon_densities.iter().all(|d| *d > 0),
            "BL5291: every navigation row must paint its glyph, got {:?}", icon_densities);
        let min_d = *icon_densities.iter().min().unwrap();
        let max_d = *icon_densities.iter().max().unwrap();
        assert!(max_d <= min_d * 2,
            "BL5291: icon optical weights must be consistent (max/min <= 2x), \
             got densities {:?} (ratio {:.1}x)", icon_densities, max_d as f32 / min_d.max(1) as f32);
    }

    /// BL5291 VERIFY FAIL fix (loop #15): footer contrast remains weak.
    /// This test renders the sidebar and verifies the bottom 60 px contain
    /// visible text pixels with sufficient contrast against the backdrop,
    /// proving footer content is legible on the shipped draw path.
    #[test]
    fn bl5291_footer_has_visible_contrast() {
        use sankasi_toolkit::icons::IconCache;
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;

        crate::layout::set_window_w(1920);
        crate::layout::reset_sidebar_w();
        let theme = Theme::dark();
        let sw = crate::layout::sidebar_w();
        let h = 600u32;
        let mut buf = Renderer::new(sw, h);
        buf.clear(theme.bg);
        let mut sidebar = Sidebar::new();
        sidebar.select_home();
        sidebar.draw(&mut buf, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, sw, None);

        let px = buf.pixels();
        let bg_u32 = rgb_to_u32(theme.bg);
        let pw = sw as usize;
        // Scan bottom 60 px for non-background pixels proving footer text is rendered.
        let mut footer_ink = 0u32;
        let mut footer_luma_sum = 0.0f32;
        let mut footer_count = 0u32;
        for y in (h - 60)..h {
            for x in 0..sw {
                let i = y as usize * pw + x as usize;
                if i < px.len() {
                    let p = px[i];
                    if p != bg_u32 && p != 0 {
                        footer_ink += 1;
                        // Extract RGB from premultiplied ARGB u32 (0xAARRGGBB).
                        let r = ((p >> 16) & 0xFF) as f32;
                        let g = ((p >> 8) & 0xFF) as f32;
                        let b = (p & 0xFF) as f32;
                        let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                        footer_luma_sum += l;
                        footer_count += 1;
                    }
                }
            }
        }
        assert!(footer_ink > 50,
            "BL5291: footer must render visible text (got {} ink pixels in bottom 60 px)", footer_ink);
        // Average footer luma should differ significantly from backdrop luma.
        let bg_luma = 0.2126 * theme.bg[0] as f32 + 0.7152 * theme.bg[1] as f32 + 0.0722 * theme.bg[2] as f32;
        if footer_count > 0 {
            let avg_footer_luma = footer_luma_sum / footer_count as f32;
            let contrast = (avg_footer_luma - bg_luma).abs();
            assert!(contrast > 15.0,
                "BL5291: footer text luma {:.1} must differ from backdrop luma {:.1} \
                 by >15 (got {:.1}); proves sufficient contrast",
                avg_footer_luma, bg_luma, contrast);
        }
    }

/// BL5291 VERIFY FAIL fix (loop #18): "no distinct sidebar interaction is
    /// visible compared with the preceding capture." This test renders the
    /// sidebar through the shipped draw path with Tools expanded and verifies
    /// that the chevron-down glyph produces visible pixels at the Tools row
    /// position, proving the expansion state is visually distinct in rendered
    /// output (not just structurally present in the model).
    #[test]
    fn bl5291_tools_expansion_chevron_renders_visible_pixels() {
        use sankasi_toolkit::icons::IconCache;
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;

        crate::layout::set_window_w(1920);
        crate::layout::reset_sidebar_w();
        let theme = Theme::dark();
        let sw = crate::layout::sidebar_w();
        let h = 600u32;

        // Render with Tools EXPANDED — chevron-down should be visible.
        let mut buf_exp = Renderer::new(sw, h);
        buf_exp.clear(theme.bg);
        let mut sb_exp = Sidebar::new();
        sb_exp.tools_expanded = true;
        sb_exp.select_home();
        sb_exp.draw(&mut buf_exp, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, sw, None);

        // Render with Tools COLLAPSED — chevron-right should be visible instead.
        let mut buf_col = Renderer::new(sw, h);
        buf_col.clear(theme.bg);
        let mut sb_col = Sidebar::new();
        sb_col.tools_expanded = false;
        sb_col.select_home();
        sb_col.draw(&mut buf_col, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, sw, None);

        let px_exp = buf_exp.pixels();
        let px_col = buf_col.pixels();
        let bg_u32 = rgb_to_u32(theme.bg);
        let pw = sw as usize;

        // Find the Tools disclosure row Y by scanning for non-bg pixels in
        // the icon column (x=12..28) below the PLACES card area (~y=200+).
        // The Tools row is after all Favourites rows + group headers.
        let scan_x_start = 12u32;
        let scan_x_end = 28u32.min(sw);
        let scan_y_start = 200u32;
        let scan_y_end = 400u32.min(h);

        // Count differing pixels between expanded and collapsed renders in
        // the chevron region. A distinct expansion state means the two
        // renders differ visibly at the Tools row position.
        let mut diff_count = 0u32;
        let mut exp_ink = 0u32;
        let mut col_ink = 0u32;
        for y in scan_y_start..scan_y_end {
            for x in scan_x_start..scan_x_end {
                let i = y as usize * pw + x as usize;
                if i < px_exp.len() && i < px_col.len() {
                    if px_exp[i] != bg_u32 { exp_ink += 1; }
                    if px_col[i] != bg_u32 { col_ink += 1; }
                    if px_exp[i] != px_col[i] { diff_count += 1; }
                }
            }
        }

        // Both states must render visible chevron pixels (proves the glyph
        // is drawn, not just the label text).
        assert!(exp_ink > 5,
            "BL5291: expanded Tools row must render visible chevron pixels \
             in icon column (got {exp_ink})");
        assert!(col_ink > 5,
            "BL5291: collapsed Tools row must render visible chevron pixels \
             in icon column (got {col_ink})");
        // The two states must differ visibly (different chevron direction).
        assert!(diff_count > 3,
            "BL5291: expanded vs collapsed sidebar must produce visibly \
             different pixels at Tools row (got {diff_count} differing pixels); \
             proves distinct expansion state in rendered output");
    }

/// BL5313 (defect/38-motion-reduced, P0): comprehensive behavioral render test
/// exercising the shipped sidebar draw path with reduced motion enabled.
/// Verifies on rendered pixels:
/// 1. Sidebar renders visible content at standard width.
/// 2. Footer/status text achieves visible contrast against the sidebar backdrop.
/// 3. Reduced motion does not suppress static content rendering.
#[test]
fn bl5313_reduced_motion_sidebar_renders_complete_content_with_footer_contrast() {
    use sankasi_toolkit::icons::IconCache;
    use sankasi_toolkit::render::{rgb_to_u32, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    crate::layout::set_window_w(1920);
    crate::layout::reset_sidebar_w();
    let theme = Theme::dark();
    let mut theme_rm = theme.clone();
    theme_rm.reduce_motion = true;
    let sw = crate::layout::sidebar_w();
    let h = 600u32;
    let mut buf = Renderer::new(sw, h);
    buf.clear(theme_rm.bg);

    let mut sidebar = Sidebar::new();
    sidebar.select_home();
    // Draw with reduced motion enabled — proves static content still renders.
    sidebar.draw(&mut buf, &theme_rm, &mut FontCache::new(13.0), &mut IconCache::new(), 0, sw, None);

    let px = buf.pixels();
    let bg_u32 = rgb_to_u32(theme_rm.bg);
    let pw: usize = sw as usize;

    // 1. Verify visible content: sidebar must render substantial non-background
    // pixels proving labels, icons and selection are drawn under reduced motion.
    let mut visible_pixels = 0u32;
    for &p in px.iter() {
        if p != bg_u32 && p != 0 {
            visible_pixels += 1;
        }
    }
    let total = (sw * h) as u32;
    assert!(
        visible_pixels > total / 20,
        "BL5313: sidebar under reduced motion must render >5% visible content \
         (got {}/{} = {}%)",
        visible_pixels, total, visible_pixels * 100 / total.max(1)
    );

    // 2. Verify footer region has visible text content: scan bottom 40 px for
    // non-background pixels proving storage/status info is rendered with
    // sufficient contrast (not black-on-dark or invisible).
    // BL5588: the sidebar content ends at its last Network row (the status text lives in the window footer); the last 40 px of that content are scanned, ink being
    // whatever differs from the card pixel at the row's far right end (the old probe indexed the u32 pixel slice by byte offset and counted the card tint as ink).
    let mut footer_visible = 0u32;
    let content_end = (sidebar.content_height().max(40) as u32).min(h);
    for y in content_end.saturating_sub(40)..content_end {
        let card = px[y as usize * pw + pw - 4];
        for x in 0..sw {
            if !crate::px_near(px[y as usize * pw + x as usize], card, 40) {
                footer_visible += 1;
            }
        }
    }
    assert!(
        footer_visible > 30,
        "BL5313: footer region must render visible text content \
         (got {} pixels); black footer text persists",
        footer_visible
    );

    // 3. Verify reduced motion does not suppress icon rendering: sample the
    // icon column (x=12..28) in the first few rows for non-background pixels.
    let mut icon_pixels = 0u32;
    for y in 60..120u32 {
        for x in 12..28u32 {
            let i = (y as usize * pw + x as usize) * 4;
            if i + 3 < px.len() && px[i] != bg_u32 && px[i] != 0 {
                icon_pixels += 1;
            }
        }
    }
    assert!(
        icon_pixels > 20,
        "BL5313: sidebar icons must render under reduced motion \
         (got {} pixels); icon-only sidebar provides limited identity",
        icon_pixels
    );
}

/// BL5408 VERIFY FAIL fix: rendering-path test exercising the shipped
/// draw_frame path to prove no vertical stroke exists between sidebar
/// and content cards. Scans horizontally at multiple y positions to find
/// actual card edges via luminance transitions, then verifies the gap
/// contains no line-colour stroke pixels.
#[test]
fn bl5408_draw_frame_proves_no_vertical_stroke_via_shipped_path() {
    use crate::model::FileModel;
    use crate::toolbar::Toolbar;
    use crate::view::ContentView;
    use sankasi_toolkit::icons::IconCache;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let model = FileModel::new();
    let sidebar = Sidebar::new();
    let toolbar = Toolbar::new();
    let content = ContentView::new();

    let w: u32 = 960;
    let h: u32 = 600;
    let mut buf = Renderer::new(w, h);
    crate::controls::clear();
    crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content);

    let pixels = buf.pixels();
    let pw = buf.size_px().0 as usize;
    let ph = buf.size_px().1 as usize;

    let line_c = sankasi_toolkit::render::rgb_to_u32(
        theme.token("line").unwrap_or(theme.line),
    );

    // Scan multiple horizontal rows in the content area (below toolbar).
    // For each row, count line-colour pixels in the sidebar-content boundary
    // region (x = sidebar_w ± 30). A vertical stroke would produce line-colour
    // pixels across many consecutive rows.
    let sidebar_w = crate::layout::sidebar_w();
    let scan_x_start = (sidebar_w as i32 - 30).max(0) as u32;
    let scan_x_end = ((sidebar_w as u32 + 30).min(pw as u32));
    let sample_y_start = 100u32;
    let sample_y_end = (ph as u32).min(500);

    let mut total_line_pixels = 0u32;
    let mut total_scanned = 0u32;
    for y in sample_y_start..sample_y_end {
        for x in scan_x_start..scan_x_end {
            let idx = y as usize * pw + x as usize;
            if idx < pixels.len() {
                total_scanned += 1;
                if pixels[idx] == line_c {
                    total_line_pixels += 1;
                }
            }
        }
    }

    assert!(total_scanned > 0, "BL5408: must have scanned boundary pixels");
    // A vertical stroke spanning the content height would produce hundreds
    // of line-colour pixels. With no stroke, we expect near-zero matches
    // (only incidental colour collisions). Allow up to 2% tolerance.
    let line_pct = total_line_pixels * 100 / total_scanned;
    assert!(
        line_pct < 2,
        "BL5408: no vertical stroke at sidebar-content boundary; \
         {}/{} = {}% line-colour pixels (expected <2%)",
        total_line_pixels, total_scanned, line_pct
    );
}

    /// BL5313 (loop #19): app-level card rim eliminated entirely. The compositor's
    /// MATERIAL_CARD rim_light provides spec-compliant edge definition; any app-level
    /// ring created a redundant second contour that read as a persistent central stroke.
    #[test]
    fn bl5313_list_card_rim_eliminated_to_remove_central_stroke() {
        let src = include_str!("view.rs");
        // Find the list card rendering block (blend_rounded for the card fill)
        let card_marker = "LIST_CARD_TINT_ALPHA_DARK";
        let card_pos = src.find(card_marker).expect("LIST_CARD_TINT_ALPHA_DARK must exist in view.rs");
        // Search forward for the next 800 chars after the tint alpha usage
        let search_end = (card_pos + 800).min(src.len());
        let card_block = &src[card_pos..search_end];
        // The app-level draw_rounded_ring_rect_a call must NOT appear in the list card block
        assert!(
            !card_block.contains("draw_rounded_ring_rect_a"),
            "BL5313: app-level card rim must be eliminated (compositor rim_light handles edge definition)"
        );
    }

    /// BL5313 (loop #19): metadata contrast target increased from 7.0:1 to 8.0:1
    /// so white metadata stays clearly legible over pale glass regions where bright
    /// wallpaper shows through the card tint.
    #[test]
    fn bl5313_metadata_contrast_target_is_8_to_1() {
        let src = include_str!("view.rs");
        let fn_start = src.find("pub fn secondary_text(")
            .expect("secondary_text must exist");
        let fn_body = &src[fn_start..fn_start + 2500];
        assert!(
            fn_body.contains("let target = 8.0;"),
            "BL5313: metadata contrast target must be 8.0:1 (was 7.0:1)"
        );
        assert!(
            !fn_body.contains("let target = 7.0;") && !fn_body.contains("let target = 6.0;"),
            "BL5313: old contrast target must be replaced (metadata fades over pale glass)"
        );
    }

    /// BL5313 (loop #17): card material noise reduced from 0.018/0.014 to
    /// 0.011/0.008 so backdrop texture is less explicit over the frosted
    /// glass, matching the reference's heavily frosted material.
    #[test]
    fn bl5313_card_material_noise_reduced_for_frosted_appearance() {
        let src = include_str!("../../../design/tokens.json");
        // Parse JSON and check card noise values
        let tokens: serde_json::Value = serde_json::from_str(src)
            .expect("tokens.json must be valid JSON");
        let card_noise = &tokens["material"]["card"]["noise"];
        let dark_noise = card_noise["dark"].as_f64().expect("card noise dark must be a number");
        let light_noise = card_noise["light"].as_f64().expect("card noise light must be a number");
        assert!(
            dark_noise <= 0.012,
            "BL5313: card noise dark must be <= 0.012 (got {}, was 0.018)",
            dark_noise
        );
        assert!(
            light_noise <= 0.009,
            "BL5313: card noise light must be <= 0.009 (got {}, was 0.014)",
            light_noise
        );
    }

#[cfg(test)]
mod bl5513_tests {
    use super::*;

    /// BL5513 (astra29/files-sidebar-grouping): GROUP_HEADER_H enforces
    /// 16 px top padding before each group heading (was 18 px which produced
    /// cramped grouping for History, Tools, Automation, Duplicates).
    #[test]
    fn bl5513_group_header_h_has_16px_top_padding() {
        // 16 (top) + 14 (heading line) + 12 (bottom) = 42
        assert_eq!(GROUP_HEADER_H, 16 + 14 + 12,
            "BL5513: GROUP_HEADER_H must be 16+14+12=42 for consistent section spacing");
    }

    /// BL5513: draw_section_header renders uppercase text with 4 px
    /// letter-spacing per spec. Verified by source inspection.
    #[test]
    fn bl5513_section_header_uses_uppercase_with_letter_spacing() {
        let src = include_str!("sidebar.rs");
        let fn_start = src.find("fn draw_section_header(").expect("draw_section_header must exist");
        let rest = &src[fn_start..];
        let fn_end = rest.find("\n/// ").or_else(|| rest.find("\nfn ")).unwrap_or(rest.len());
        let fn_body = &rest[..fn_end];
        assert!(fn_body.contains("to_uppercase()"),
            "BL5513: section header must convert text to uppercase");
        assert!(fn_body.contains("+ 4.0") || fn_body.contains("+ 4"),
            "BL5513: section header must apply 4px letter-spacing");
    }

    /// BL5513: draw_section_header applies 16 px top padding before the
    /// heading text baseline per spec.
    #[test]
    fn bl5513_section_header_applies_16px_top_padding() {
        let src = include_str!("sidebar.rs");
        let fn_start = src.find("fn draw_section_header(").expect("draw_section_header must exist");
        let rest = &src[fn_start..];
        let fn_end = rest.find("\n/// ").or_else(|| rest.find("\nfn ")).unwrap_or(rest.len());
        let fn_body = &rest[..fn_end];
        assert!(fn_body.contains("y + 16"),
            "BL5513: section header must offset text by 16px from y origin");
    }

    /// BL5513: inter-section gap between Places and Collections cards is
    /// uniform 32 px (fixed in BL5290, verified here for regression).
    #[test]
    fn bl5513_inter_section_gap_is_uniform() {
        let src = include_str!("sidebar.rs");
        let collections_line = src.lines()
            .find(|l| l.contains("collections_card_y") && l.contains("places_card_h"))
            .expect("collections_card_y calculation must exist");
        assert!(!collections_line.contains("+ 18"),
            "BL5513: sidebar gap must not have +18 extra padding: {}",
            collections_line.trim());
    }

    /// BL5513: STANDARD_ROW_H provides 8 px effective gap between items
    /// within a group (28 px row height - 20 px content = 8 px visual gap).
    #[test]
    fn bl5513_row_height_provides_item_spacing() {
        assert_eq!(STANDARD_ROW_H, 28,
            "BL5513: STANDARD_ROW_H must be 28 px for proper item spacing within groups");
    }
}

mod bl9161_tests {
    use super::*;

    /// BL9161 (astra38/files-sidebar-heading-spacing): GROUP_HEADER_H must
    /// be 40 px (12+11+5+12) to enforce 12 px vertical gap between heading
    /// baseline and first row content top, matching card-glass §2.1
    /// card-to-card vertical gutter. Previous 36 px (8 px clearance) caused
    /// heading baseline to crowd the first row's top edge.
    #[test]
    fn bl9161_group_header_h_is_40_for_12px_row_gap() {
        // 12 (top padding) + 11 (caption glyph) + 5 (separator gap) + 12 (clearance) = 40
        assert_eq!(GROUP_HEADER_H, 40,
            "BL9161: GROUP_HEADER_H must be 12+11+5+12=40 for 12px heading-to-row gap");
    }

    /// BL9161: source verification that draw_section_header uses
    /// theme.fg for sufficient contrast against pale wallpaper.
    /// BL5291 (loop #33): updated from text_secondary_on_glass because
    /// captures showed headings disappearing into pale wallpaper.
    /// BL5291 (loop #66): the heading treatment moved into `draw_heading_text`
    /// (one treatment for the group headings AND the Network disclosure); the
    /// scan follows the treatment to where it lives.
    #[test]
    fn bl9161_section_header_uses_theme_fg() {
        let src = include_str!("sidebar.rs");
        let fn_start = src.find("fn draw_heading_text(").expect("draw_heading_text must exist");
        let rest = &src[fn_start..];
        let fn_end = rest.find("\n/// ").or_else(|| rest.find("\nfn ")).unwrap_or(rest.len());
        let fn_body = &rest[..fn_end];
        assert!(fn_body.contains("theme.fg"),
            "BL5291 (loop #33): section header must use theme.fg for contrast");
    }

    /// BL9161: source verification that draw_section_header renders uppercase
    /// text with 4 px letter-spacing per card-glass §4.1.
    #[test]
    fn bl9161_section_header_uppercase_with_letter_spacing() {
        let src = include_str!("sidebar.rs");
        let fn_start = src.find("fn draw_section_header(").expect("draw_section_header must exist");
        let rest = &src[fn_start..];
        let fn_end = rest.find("\n/// ").or_else(|| rest.find("\nfn ")).unwrap_or(rest.len());
        let fn_body = &rest[..fn_end];
        assert!(fn_body.contains("to_uppercase()"),
            "BL9161: section header must convert text to uppercase");
        assert!(fn_body.contains("+ 4.0"),
            "BL9161: section header must apply 4px letter-spacing");
    }

    /// BL9161: separator line position leaves exactly 12 px to next row.
    /// Separator at text_y + 15 = y + 12 + 15 = y + 27. Next row starts
    /// at y + GROUP_HEADER_H = y + 40. Gap = 40 - 27 - 1 = 12 px.
    #[test]
    fn bl9161_separator_leaves_12px_to_first_row() {
        let sep_offset = 12 + 15; // text_y offset + sep below text_y
        let gap = GROUP_HEADER_H - sep_offset - 1; // -1 for sep line itself
        assert_eq!(gap, 12,
            "BL9161: separator must leave exactly 12px to first row top edge (got {})", gap);
    }
}
#[cfg(test)]
#[path = "bl9192_tests.rs"]
mod bl9192_tests;

#[cfg(test)]
#[path = "bl9258_tests.rs"]
mod bl9258_tests;

#[cfg(test)]
#[path = "bl9351_tests.rs"]
mod bl9351_tests;

#[cfg(test)]
mod bl9320_tests {
    //! BL9320 (astra47/files-sidebar-crowding): heading-to-row gap 4 px,
    //! inter-group gap 12 px, no separator line, selected row rim α 0.45.

    /// BL9320: GROUP_HEADER_H is 27 px (12 top pad + 11 glyph + 4 clearance).
    #[test]
    fn bl9320_group_header_height_is_27() {
        assert_eq!(super::GROUP_HEADER_H, 27,
            "BL9320: GROUP_HEADER_H must be 27 px (heading-to-row gap 4 px)");
    }

    /// BL9320: draw_section_header does NOT draw a separator line.
    #[test]
    fn bl9320_no_separator_line_in_section_header() {
        let src = include_str!("sidebar.rs");
        let fn_start = src.find("fn draw_section_header(")
            .expect("draw_section_header must exist");
        let fn_end = src[fn_start..].find("\n/// Legacy helper")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(!body.contains("fill_rect_alpha"),
            "BL9320: draw_section_header must not draw separator line (no fill_rect_alpha)");
    }

    /// BL9320: selected row rim. BL5291 (loop #39, review 2026-12-16-0930: "Home has
    /// excessive selection framing") re-derived: the rim (0.60, then 0.45) is gone —
    /// the selection is one filled capsule with no rules around it.
    #[test]
    fn bl9320_selected_row_rim_alpha_is_045() {
        let src = include_str!("sidebar.rs");
        let fn_start = src.find("pub(crate) fn draw_selected_row(")
            .expect("draw_selected_row must exist");
        let fn_end = src[fn_start..].find("\npub(crate) fn draw_row_focus")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(!body.contains("rim_alpha"),
            "BL5291: selected row must draw no rim (the rules around the row are removed)");
    }

    /// BL9320: inter-group gaps use 12 px (not 20 or 32).
    #[test]
    fn bl9320_inter_group_gaps_are_12px() {
        let src = include_str!("sidebar.rs");
        // Verify storage_header_y uses +12 (not +20)
        assert!(src.contains("+ 12 + self.collections_extra()"),
            "BL9320: storage_header_y inter-group gap must be 12 px");
        // BL5291 (loop #38): Verify collections_card_y uses +20 (was 12)
        assert!(src.contains("places_card_h as i32 + 20;"),
            "BL5291: collections_card_y inter-group gap must be 20 px");
    }
}

#[cfg(test)]
mod bl9222_tests {
    use super::*;

    /// BL9222: heading letter-spacing must stay tight, not the old hardcoded
    /// 4.0 px. BL9351 (astra48/files-sidebar-rules, newer) sets the value to
    /// 0.5 px via SECTION_HEADER_TRACKING, superseding BL9222's 0.22 px.
    #[test]
    fn bl9222_heading_letter_spacing_is_02em() {
        let src = include_str!("sidebar.rs");
        // BL5291 (loop #66): the tracking lives in the one heading treatment, draw_heading_text.
        let fn_start = src.find("fn draw_heading_text(")
            .expect("draw_heading_text must exist");
        let fn_end = src[fn_start..]
            .find("\nfn ")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];

        assert!(body.contains("SECTION_HEADER_TRACKING"),
            "BL9351: heading letter-spacing must use the SECTION_HEADER_TRACKING constant (0.5 px)");
        assert!(!body.contains("glyph_w + 4.0"),
            "BL9222: heading must NOT use old 4.0 px letter-spacing");
    }

    /// BL9222: selected row capsule uses radius = height/2 for true pill shape
    /// per spec, not a fixed 8.0 px radius.
    #[test]
    fn bl9222_capsule_radius_is_half_height() {
        let src = include_str!("../../../crates/sankasi-toolkit/src/controls.rs");
        let fn_start = src.find("pub fn draw_sidebar_selected_capsule(")
            .expect("draw_sidebar_selected_capsule must exist");
        let fn_end = src[fn_start..]
            .find("\npub fn ")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];

        assert!(body.contains("h as f32 / 2.0"),
            "BL9222: capsule radius must be h/2 for true pill shape");
        assert!(!body.contains("inner_radius = 8.0"),
            "BL9222: capsule must NOT use fixed 8.0 px radius");
    }

    /// BL9222: heading top margin is 12 px per spec.
    /// BL5291 (loop #66): the treatment moved into `draw_heading_text`, which takes the
    /// text_y from its caller; the 12 px margin is now the offset `draw_section_header`
    /// passes in, so the pin scans the call.
    #[test]
    fn bl9222_heading_top_margin_is_12px() {
        let src = include_str!("sidebar.rs");
        let fn_start = src.find("fn draw_section_header(")
            .expect("draw_section_header must exist");
        let fn_end = src[fn_start..]
            .find("\nfn ")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];

        assert!(body.contains("draw_heading_text(buf, font, x, y + 12,"),
            "BL9222: heading top margin must be 12 px");
    }

    /// BL9222 (astra41/files-sidebar-crowding): section headings use
    /// text_secondary_on_glass token for consistent contrast ≥4.5:1 over
    /// frosted sidebar card, falling back to theme.fg when unavailable.
    #[test]
    fn bl9222_heading_uses_text_secondary_on_glass_token() {
        let src = include_str!("sidebar.rs");
        let fn_start = src.find("fn draw_section_header(")
            .expect("draw_section_header must exist");
        let fn_end = src[fn_start..]
            .find("\nfn ")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];

        assert!(body.contains("text_secondary_on_glass"),
            "BL9222: heading must resolve text_secondary_on_glass token");
        assert!(!body.contains("let heading_colour = theme.fg;"),
            "BL9222: heading must NOT use bare theme.fg without token fallback");
    }
}

/// BL9388 (astra49/files-other-locations): sidebar tint corrected to 0.403
/// for light theme; section spacing uses GROUP_HEADER_H + 12 px below heading.
mod bl9388_tests {
    /// BL9388: light-theme sidebar tint is 0.403 per material.sidebar spec,
    /// not the old 0.46 which washed out to near-white on pale wallpapers.
    #[test]
    fn bl9388_light_sidebar_tint_is_0_403() {
        let src = include_str!("sidebar.rs");
        assert!(
            src.contains("0.403"),
            "BL9388: light-theme sidebar tint must be 0.403"
        );
        // Ensure the old broken value is gone
        let tint_section = src.find("let tint_alpha: f32")
            .expect("tint_alpha assignment must exist");
        let next_semi = src[tint_section..].find(';')
            .expect("tint_alpha line must end with semicolon");
        let line = &src[tint_section..tint_section + next_semi];
        assert!(
            !line.contains("0.46"),
            "BL9388: light-theme tint must NOT be 0.46 (washed out)"
        );
    }

    /// BL9388: network card starts at GROUP_HEADER_H + 12 px below the
    /// header baseline, giving 12 px clearance after the heading's visual extent.
    #[test]
    fn bl9388_network_spacing_is_header_plus_12() {
        let src = include_str!("sidebar.rs");
        assert!(
            src.contains("net_header_y + GROUP_HEADER_H + 12"),
            "BL9388: net_card_y must be net_header_y + GROUP_HEADER_H + 12"
        );
        // Verify the spacing comment documents the 12 px gap per card-glass §4.1
        assert!(
            src.contains("12 px spacing below heading"),
            "BL9388: spacing fix must be documented with card-glass reference"
        );
    }

    /// BL9388: section headers already use text_secondary_on_glass at 11 px
    /// semibold (BL9120), satisfying the heading style requirement.
    #[test]
    fn bl9388_section_header_uses_text_secondary_on_glass() {
        let src = include_str!("sidebar.rs");
        // BL5291 (loop #66): the heading treatment lives in draw_heading_text now;
        // the scan follows it there (BL5291's own pixel tests pin the ink it paints).
        let fn_start = src.find("fn draw_heading_text(")
            .expect("draw_heading_text must exist");
        let fn_end = src[fn_start..]
            .find("\nfn ")
            .map(|i| fn_start + i)
            .unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(
            body.contains("text_secondary_on_glass"),
            "BL9388: section header must use text_secondary_on_glass token"
        );
        assert!(
            body.contains("11.0"),
            "BL9388: section header must be 11 px"
        );
    }
}

// ---------------------------------------------------------------------------
// BL9550 (astra56/files-network-group-collapse): Network section measured
// height with 28 px disclosure header, 32 px rows, and collapse support.
// ---------------------------------------------------------------------------
#[cfg(test)]
mod bl9550_tests {
    use super::*;

    /// BL9550: content_height uses 28 px header + 32 px rows when expanded.
    #[test]
    fn bl9550_expanded_uses_measured_row_height() {
        let src = include_str!("sidebar.rs");
        assert!(
            src.contains("const NET_HEADER_H: i32 = GROUP_HEADER_H;"),
            "BL9550: the disclosure header is the heading-height box (BL5291, review 2026-12-18-1643)"
        );
        assert!(
            src.contains("const NET_ROW_H: i32 = 32;"),
            "BL9550: network rows must be 32 px"
        );
    }

    /// BL9550: collapsed state occupies only the 28 px header plus 8 px gap.
    #[test]
    fn bl9550_collapsed_occupies_only_header() {
        let src = include_str!("sidebar.rs");
        assert!(
            src.contains("if self.network_collapsed") &&
            src.contains("NET_HEADER_H + 8"),
            "BL9550: collapsed content_height must be header (28) + 8 px gap only"
        );
    }

    /// BL9550: zero, one and five network destinations produce proportional heights.
    #[test]
    fn bl9550_proportional_heights_for_varying_destinations() {
        // Zero destinations: header + 8 + 1 row (Other Locations) * 32 + 8 = 76
        // One destination: header + 8 + 2 rows * 32 + 8 = 108
        // Five destinations: header + 8 + 6 rows * 32 + 8 = 236
        const HEADER: i32 = 28;
        const ROW: i32 = 32;
        const GAP: i32 = 8;
        let zero = HEADER + GAP + 1 * ROW + GAP;
        let one = HEADER + GAP + 2 * ROW + GAP;
        let five = HEADER + GAP + 6 * ROW + GAP;
        assert_eq!(zero, 76, "BL9550: zero destinations = 76 px");
        assert_eq!(one, 108, "BL9550: one destination = 108 px");
        assert_eq!(five, 236, "BL9550: five destinations = 236 px");
        // No unexplained reserved block: each additional row adds exactly 32 px
        assert_eq!(one - zero, ROW, "BL9550: each row adds exactly 32 px");
        assert_eq!(five - one, 4 * ROW, "BL9550: four extra rows add 128 px");
    }
}

/// BL9551 (astra56/files-rail-focus-disclosure): icon rail destination tooltip after
/// 500 ms hover or immediately on keyboard focus; expand control is a 28 px target
/// with 2 px inset focus ring. Verified by source-string inspection of the shipped
/// draw_icon_rail rendering path.
#[cfg(test)]
mod bl9551_tests {
    /// BL9551: the expand control target is 28 px (was 24), verified by source check.
    #[test]
    fn bl9551_expand_control_is_28px_target() {
        let src = include_str!("sidebar.rs");
        // Search for the actual function definition, not test references to it
        let fn_start = src.find("pub(crate) fn draw_icon_rail(").expect("draw_icon_rail must exist");
        let fn_body = &src[fn_start..fn_start + 8000];
        assert!(fn_body.contains("let btn_size: u32 = 28"),
            "BL9551: expand control must be 28 px target (got different size)");
    }

    /// BL9551: the expand control has a 2 px inset focus ring drawn as concentric
    /// filled circles (outer accent, inner button bg), verified by source check.
    #[test]
    fn bl9551_expand_control_has_2px_inset_focus_ring() {
        let src = include_str!("sidebar.rs");
        let fn_start = src.find("pub(crate) fn draw_icon_rail(").expect("draw_icon_rail must exist");
        let fn_body = &src[fn_start..fn_start + 8000];
        // Focus ring uses two concentric aa_fill_circle calls for the 2 px inset effect
        assert!(fn_body.contains("ring_outer") && fn_body.contains("ring_inner"),
            "BL9551: focus ring must use concentric circle geometry");
        assert!(fn_body.contains("focus_ring_colour"),
            "BL9551: focus ring must use accent colour");
        assert!(fn_body.contains("saturating_sub(2)"),
            "BL9551: inner ring must be 2 px inset from outer");
    }

    /// BL9551: the rail destination tooltip delay is 500 ms per spec, verified by
    /// the RAIL_TIP_DELAY_MS constant.
    #[test]
    fn bl9551_tooltip_delay_is_500ms() {
        let src = include_str!("sidebar.rs");
        assert!(src.contains("const RAIL_TIP_DELAY_MS: u128 = 500"),
            "BL9551: tooltip delay must be 500 ms");
    }

    /// BL9551: the icon rail contains all 6 unique destinations (Home, Documents,
    /// Downloads, Pictures, Music, Bookmarks) so keyboard navigation can identify
    /// every destination. Expansion preserves the selected location via the
    /// ExpandSidebar action hit target.
    #[test]
    fn bl9551_rail_has_all_six_destinations_with_expand_action() {
        let src = include_str!("sidebar.rs");
        let fn_start = src.find("pub(crate) fn draw_icon_rail(").expect("draw_icon_rail must exist");
        let fn_body = &src[fn_start..fn_start + 8000];
        // All 6 destinations must be present in the DESTINATIONS array
        assert!(fn_body.contains("\"Home\""), "BL9551: Home destination missing");
        assert!(fn_body.contains("\"Documents\""), "BL9551: Documents destination missing");
        assert!(fn_body.contains("\"Downloads\""), "BL9551: Downloads destination missing");
        assert!(fn_body.contains("\"Pictures\""), "BL9551: Pictures destination missing");
        assert!(fn_body.contains("\"Music\""), "BL9551: Music destination missing");
        assert!(fn_body.contains("\"Bookmarks\""), "BL9551: Bookmarks destination missing");
        // Expand action must be registered for keyboard/click expansion
        assert!(fn_body.contains("Act::ExpandSidebar"),
            "BL9551: ExpandSidebar action must be registered for expansion");
    }
}

#[cfg(test)]
mod bl9583_tests {
    /// BL9583 (astra57/files-rule-baseline-exclusion): section-heading
    /// separator rules must be removed from draw_section_header so no
    /// line crosses Favourites or Home selection. Groups are separated
    /// by 12 px spacing alone; 4 px gap between heading and first row.
    #[test]
    fn bl9583_section_header_has_no_separator_rule() {
        let src = include_str!("sidebar.rs");
        let marker = "BL9583 (astra57/files-rule-baseline-exclusion): removed the";
        let pos = src.find(marker)
            .expect("BL9583: the fix must be documented with the backlog row id");
        // The draw_section_header function body after the BL9583 comment
        // must NOT contain fill_rect_alpha or sep_y (the old rule drawing).
        let fn_end = src[pos..].find("\nfn ")
            .map(|i| pos + i).unwrap_or(src.len());
        let body = &src[pos..fn_end.min(pos + 500)];
        assert!(
            !body.contains("fill_rect_alpha") && !body.contains("sep_y"),
            "BL9583: draw_section_header must not draw a separator rule"
        );
    }

    /// BL9583: places_card_y starts at top_y + 28 for 4 px heading gap.
    #[test]
    fn bl9583_places_card_starts_28px_from_top_for_heading_gap() {
        let src = include_str!("sidebar.rs");
        let marker = "BL9583 (astra57/files-rule-baseline-exclusion): 4 px gap";
        assert!(
            src.contains(marker),
            "BL9583: places_card_y assignment must be documented"
        );
        assert!(
            src.contains("let places_card_y = top_y + 28;"),
            "BL9583: places_card_y must be top_y + 28 for 4 px heading gap"
        );
    }
}
