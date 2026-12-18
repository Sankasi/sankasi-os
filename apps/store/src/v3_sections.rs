//! BL10056 (owner P0, "why does the App Store not have anything?"): the Discover page under the hero, as the macOS App Store lays it
//! out: titled sections ("Editors' Choice", "Top Free", "Productivity", "Creativity", "Developer Tools", "Games"), each a 22 pt bold
//! header with "See All" and rows of app tiles (a 64 pt real icon, the name in 13 pt semibold, one line of description in 12 pt
//! secondary ink, and a Get/Open capsule). A section with no apps is not drawn at all: there are no empty placeholder blocks.
//!
//! This replaces the editorial story cards (gradient cards with initials for icons), the seven medium-card shelves (one of them
//! always empty, names running into each other, alphabetical "0 A.D." / "010 Editor" picks) and the category tile grid.

use std::cell::RefCell;
use std::rc::Rc;

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

use crate::browse_model as bm;
use crate::state::StoreState;
use crate::store_core::appstream::AppInfo;

/// Header row: the 22 pt title and the See All link.
pub const HEADER_H: i32 = 32;
/// Between the header and the first tile row.
pub const HEADER_GAP: i32 = 8;
/// One app tile (lockup): the 64 pt icon with 10 px above and below.
pub const TILE_H: i32 = 84;
/// The narrowest a tile gets before a column is dropped.
pub const TILE_MIN_W: i32 = 280;
/// Between tile columns.
pub const TILE_GAP_X: i32 = 20;
/// Between tile rows (the hairline sits in it).
pub const ROW_GAP: i32 = 8;
/// Rows of tiles each section shows; See All lists the rest.
pub const ROWS: usize = 2;
/// Below a section, before the next header.
pub const SECTION_GAP: i32 = 28;
/// The icon edge.
pub const ICON: i32 = 64;
/// The Get/Open capsule.
pub const BUTTON_W: i32 = 72;
pub const BUTTON_H: i32 = 28;
/// The most apps a section keeps (See All shows the whole category).
pub const MAX_APPS: usize = 12;

/// One Discover section: its title and its apps (never empty).
#[derive(Clone, Debug)]
pub struct Section {
    pub title: &'static str,
    pub apps: Vec<AppInfo>,
}

struct Def {
    title: &'static str,
    /// Well-known apps first, in this order, when the catalogue has them.
    curated: &'static [&'static str],
    /// Then the rest of these display categories (empty: the catalogue's featured apps, then popular Flathub apps).
    categories: &'static [&'static str],
}

const DEFS: &[Def] = &[
    Def {
        title: "Editors' Choice",
        curated: &[
            "org.mozilla.firefox", "firefox-esr", "org.gimp.GIMP", "gimp", "org.inkscape.Inkscape", "inkscape", "org.blender.Blender", "blender",
            "org.kde.krita", "krita", "org.videolan.VLC", "vlc", "org.libreoffice.LibreOffice", "libreoffice", "com.obsproject.Studio",
            "org.audacityteam.Audacity", "audacity", "org.kde.kdenlive", "kdenlive", "org.darktable.Darktable", "darktable",
            "org.mozilla.Thunderbird", "thunderbird", "md.obsidian.Obsidian",
        ],
        categories: &[],
    },
    Def {
        title: "Top Free",
        curated: &[
            "com.spotify.Client", "com.discordapp.Discord", "org.telegram.desktop", "com.valvesoftware.Steam", "md.obsidian.Obsidian",
            "com.obsproject.Studio", "org.videolan.VLC", "com.visualstudio.code", "org.signal.Signal", "us.zoom.Zoom",
            "com.github.tchx84.Flatseal", "org.mozilla.firefox", "com.brave.Browser", "com.google.Chrome", "org.chromium.Chromium",
            "com.slack.Slack", "org.qbittorrent.qBittorrent", "io.missioncenter.MissionCenter",
        ],
        categories: &["Internet", "Utilities", "Audio & Video"],
    },
    Def {
        title: "Productivity",
        curated: &[
            "org.libreoffice.LibreOffice", "libreoffice", "org.onlyoffice.desktopeditors", "md.obsidian.Obsidian", "net.cozic.joplin_desktop",
            "org.mozilla.Thunderbird", "thunderbird", "org.gnome.Calendar", "org.kde.okular", "okular", "com.github.xournalpp.xournalpp",
            "org.gnucash.GnuCash", "gnucash", "org.gnome.Evince", "evince", "com.logseq.Logseq", "com.notesnook.Notesnook",
        ],
        categories: &["Office"],
    },
    Def {
        title: "Creativity",
        curated: &[
            "org.gimp.GIMP", "gimp", "org.inkscape.Inkscape", "inkscape", "org.blender.Blender", "blender", "org.kde.krita", "krita",
            "org.darktable.Darktable", "darktable", "org.kde.kdenlive", "kdenlive", "org.audacityteam.Audacity", "audacity",
            "org.ardour.Ardour", "net.scribus.Scribus", "scribus", "org.shotcut.Shotcut", "com.obsproject.Studio", "org.synfig.SynfigStudio",
        ],
        categories: &["Graphics", "Audio & Video"],
    },
    Def {
        title: "Developer Tools",
        curated: &[
            "com.visualstudio.code", "com.vscodium.codium", "org.gnome.Builder", "com.jetbrains.IntelliJ-IDEA-Community",
            "com.jetbrains.PyCharm-Community", "io.podman_desktop.PodmanDesktop", "org.kde.kate", "kate", "com.getpostman.Postman",
            "io.github.shiftey.Desktop", "org.gnome.meld", "meld", "cc.arduino.IDE2", "com.github.git_cola.git-cola", "io.dbeaver.DBeaverCommunity",
        ],
        categories: &["Development"],
    },
    Def {
        title: "Games",
        curated: &[
            "com.valvesoftware.Steam", "net.supertuxkart.SuperTuxKart", "supertuxkart", "org.libretro.RetroArch", "net.minetest.Minetest",
            "net.lutris.Lutris", "com.heroicgameslauncher.hgl", "io.openrct2.OpenRCT2", "com.play0ad.zeroad", "0ad", "org.openttd.OpenTTD",
            "net.veloren.airshipper", "io.github.endless_sky.endless_sky", "org.kde.kpat", "org.gnome.Chess", "org.gnome.Mines",
        ],
        categories: &["Games"],
    },
];

/// The section titles, in page order.
pub fn titles() -> Vec<&'static str> {
    DEFS.iter().map(|d| d.title).collect()
}

/// The category page See All opens for a section (None: the whole catalogue).
pub fn see_all_category(title: &str) -> Option<&'static str> {
    match title {
        "Productivity" => Some("Productivity"),
        "Creativity" => Some("Creativity"),
        "Developer Tools" => Some("Development"),
        "Games" => Some("Games"),
        _ => None,
    }
}

pub(crate) fn icon_names(app: &AppInfo) -> Vec<String> {
    crate::icon_loader::own_icon_candidates(app.icon.as_ref().map(|i| i.name.as_str()), &app.id, &app.package_name)
}

/// Whether the app's own icon is in the icon caches (a path lookup, cached; no decoding).
fn has_icon(app: &AppInfo) -> bool {
    icon_names(app).iter().any(|n| crate::icon_loader::lookup_icon_cached(n).is_some())
}

fn same_app(app: &AppInfo, key: &str) -> bool {
    let id = app.id.trim_end_matches(".desktop");
    id.eq_ignore_ascii_case(key) || app.package_name.eq_ignore_ascii_case(key)
}

/// Two editions of one app ("Firefox" and "Firefox ESR"): one tile is enough.
fn same_name(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim().to_lowercase(), b.trim().to_lowercase());
    a == b || a.starts_with(&format!("{b} ")) || b.starts_with(&format!("{a} "))
}

/// A name a person would recognise as an app (not a packaging id, not empty, not a leading digit run such as "010 Editor").
fn presentable(app: &AppInfo) -> bool {
    let n = app.name.trim();
    !n.is_empty() && n.chars().next().is_some_and(|c| c.is_alphabetic()) && !n.contains(".desktop")
}

impl StoreState {
    /// BL10056: the Discover sections with apps, in page order (a section with none is left out). Cached per catalogue revision.
    pub fn v3_sections(&self) -> Rc<Vec<Section>> {
        thread_local! {
            static CACHE: RefCell<Option<((usize, usize, usize, bool, usize), Rc<Vec<Section>>)>> = const { RefCell::new(None) };
        }
        let key = (self.catalog.revision(), self.catalog.len(), self.installed.len(), self.show_advanced, self as *const _ as usize);
        if let Some(hit) = CACHE.with(|c| c.borrow().as_ref().filter(|(k, _)| *k == key).map(|(_, v)| v.clone())) {
            return hit;
        }
        let built = Rc::new(self.build_sections());
        CACHE.with(|c| *c.borrow_mut() = Some((key, built.clone())));
        built
    }

    fn build_sections(&self) -> Vec<Section> {
        let all: Vec<&AppInfo> = self
            .catalog
            .all_by_name()
            .into_iter()
            .filter(|a| !a.package_name.is_empty() && self.app_visible(a) && presentable(a))
            .filter(|a| self.show_advanced || !crate::store_core::catalog::is_system_component(a))
            .collect();
        let mut out = Vec::new();
        for def in DEFS {
            let mut apps: Vec<AppInfo> = Vec::new();
            let mut push = |a: &AppInfo, apps: &mut Vec<AppInfo>| {
                if apps.len() < MAX_APPS && !apps.iter().any(|x| x.package_name == a.package_name || same_name(&x.name, &a.name)) {
                    apps.push(a.clone());
                }
            };
            for key in def.curated {
                if let Some(a) = all.iter().find(|a| same_app(a, key)) {
                    push(a, &mut apps);
                }
            }
            if def.categories.is_empty() {
                for a in self.catalog.featured_apps() {
                    if all.iter().any(|x| std::ptr::eq(*x, a)) {
                        push(a, &mut apps);
                    }
                }
            }
            // then the rest of the categories: apps with their own icon and a description first, the others after
            let in_cats = |a: &&&AppInfo| {
                def.categories.is_empty()
                    || def.categories.iter().any(|c| {
                        a.categories.iter().any(|raw| crate::store_core::catalog::map_to_freedesktop_category(raw) == Some(*c))
                    })
            };
            if apps.len() < MAX_APPS {
                for a in all.iter().filter(in_cats).filter(|a| !a.summary.trim().is_empty() && !a.screenshots.items.is_empty() && has_icon(a)) {
                    push(a, &mut apps);
                    if apps.len() >= MAX_APPS {
                        break;
                    }
                }
            }
            if apps.len() < MAX_APPS {
                for a in all.iter().filter(in_cats).filter(|a| has_icon(a)) {
                    push(a, &mut apps);
                    if apps.len() >= MAX_APPS {
                        break;
                    }
                }
            }
            // apps whose icon is not cached yet come last (the tile shows a neutral square until the icon arrives), never not at all
            if apps.len() < MAX_APPS {
                for a in all.iter().filter(in_cats) {
                    push(a, &mut apps);
                    if apps.len() >= MAX_APPS {
                        break;
                    }
                }
            }
            if !apps.is_empty() {
                out.push(Section { title: def.title, apps });
            }
        }
        out
    }
}

// ─── Geometry (shared by drawing, clicks and scrolling) ─────────────────────

/// Columns of tiles in a window `window_w` wide.
pub fn cols(window_w: u32) -> usize {
    let cw = bm::v3_content_w(window_w);
    (((cw + TILE_GAP_X) / (TILE_MIN_W + TILE_GAP_X)).max(1)) as usize
}

/// The tiles a section of `n` apps shows.
pub fn shown(n: usize, window_w: u32) -> usize {
    n.min(cols(window_w) * ROWS)
}

pub fn rows_of(n: usize, window_w: u32) -> i32 {
    shown(n, window_w).div_ceil(cols(window_w)) as i32
}

/// The height of a section of `n` apps, its trailing gap included.
pub fn section_h(n: usize, window_w: u32) -> i32 {
    let rows = rows_of(n, window_w);
    HEADER_H + HEADER_GAP + rows * TILE_H + (rows - 1).max(0) * ROW_GAP + SECTION_GAP
}

/// The top of the first section: under the hero, `scroll` already holding the page scroll and any banner shift.
pub fn first_top(scroll: i32) -> i32 {
    bm::v3_content_top() + bm::V3_HERO_H + bm::V3_SECTION_GAP - scroll
}

/// The top of each section of `counts` apps.
pub fn tops(counts: &[usize], window_w: u32, scroll: i32) -> Vec<i32> {
    let mut y = first_top(scroll);
    counts
        .iter()
        .map(|&n| {
            let t = y;
            y += section_h(n, window_w);
            t
        })
        .collect()
}

/// The page bottom (unscrolled) under sections of `counts` apps.
pub fn content_bottom(counts: &[usize], window_w: u32) -> i32 {
    first_top(0) + counts.iter().map(|&n| section_h(n, window_w)).sum::<i32>()
}

/// The See All link of the section at `top`.
pub fn see_all_rect(window_w: u32, top: i32) -> (i32, i32, i32, i32) {
    let w = 64;
    (bm::v3_content_x() + bm::v3_content_w(window_w) - w, top + (HEADER_H - 24) / 2, w, 24)
}

/// Tile `i` of the section at `top`.
pub fn tile_rect(i: usize, window_w: u32, top: i32) -> (i32, i32, i32, i32) {
    let c = cols(window_w);
    let cw = bm::v3_content_w(window_w);
    let tw = (cw - (c as i32 - 1) * TILE_GAP_X) / c as i32;
    let (col, row) = ((i % c) as i32, (i / c) as i32);
    (bm::v3_content_x() + col * (tw + TILE_GAP_X), top + HEADER_H + HEADER_GAP + row * (TILE_H + ROW_GAP), tw, TILE_H)
}

/// The Get/Open capsule of the tile at `t`.
pub fn button_rect(t: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    (t.0 + t.2 - BUTTON_W, t.1 + (t.3 - BUTTON_H) / 2, BUTTON_W, BUTTON_H)
}

/// The icon of the tile at `t`.
pub fn icon_rect(t: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    (t.0, t.1 + (t.3 - ICON) / 2, ICON, ICON)
}

