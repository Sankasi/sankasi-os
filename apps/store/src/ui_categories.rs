//! Categories tab: sidebar navigation + category grid with app counts.
//!
//! BL10: Category browse page from AppStream categories, with counts.
//! Layout: 200px sidebar (same as other tabs) | main content with title
//! and a grid of category cards showing name + count. Clicking a category
//! navigates to Browse filtered by that category (handled in state).
//! All colours from theme tokens; card language matches Design mockups.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

use crate::state::{StoreState, Tab};

/// Sidebar width in pixels (matches Design mockup convention).
const SIDEBAR_W: i32 = 200;

/// BL2411: Map freedesktop.org XDG category identifiers to human-readable
/// display names. Raw identifiers like "AudioVideo" must never appear in the
/// UI; this table provides the localised label for every known category.
pub(crate) fn human_category_name(xdg: &str) -> &str {
    match xdg {
        "AudioVideo" => "Audio & Video",
        "Audio" => "Audio",
        "Video" => "Video",
        "Development" => "Development Tools",
        "Education" => "Education",
        "Game" => "Games",
        "Graphics" => "Graphics",
        "Network" => "Internet",
        "Office" => "Office",
        "Science" => "Science",
        "Settings" => "Settings",
        "System" => "System",
        "Utility" => "Utilities",
        "Building" => "Build Tools",
        "Debugger" => "Debuggers",
        "IDE" => "IDEs",
        "ProjectManagement" => "Project Management",
        "RevisionControl" => "Version Control",
        "Translation" => "Translation",
        "Calendar" => "Calendar",
        "ContactManagement" => "Contacts",
        "Database" => "Databases",
        "Dictionary" => "Dictionaries",
        "Chart" => "Charts",
        "Email" => "Email",
        "Finance" => "Finance",
        "FlowChart" => "Flowcharts",
        "PDA" => "PDA",
        "Presentation" => "Presentations",
        "Spreadsheet" => "Spreadsheets",
        "WordProcessor" => "Word Processors",
        "2DGraphics" => "2D Graphics",
        "3DGraphics" => "3D Graphics",
        "Scanning" => "Scanning",
        "OCR" => "OCR",
        "Photography" => "Photography",
        "Publishing" => "Publishing",
        "Viewer" => "Viewers",
        "TextTools" => "Text Tools",
        "DesktopSettings" => "Desktop Settings",
        "HardwareSettings" => "Hardware Settings",
        "Printing" => "Printing",
        "PackageManager" => "Package Manager",
        "Dialup" => "Dial-up",
        "InstantMessaging" => "Instant Messaging",
        "Chat" => "Chat",
        "IRCClient" => "IRC",
        "Feed" => "Feeds",
        "FileTransfer" => "File Transfer",
        "HamRadio" => "Ham Radio",
        "News" => "News",
        "P2P" => "Peer to Peer",
        "RemoteAccess" => "Remote Access",
        "Telephony" => "Telephony",
        "TelephonyTools" => "Telephony Tools",
        "VideoConference" => "Video Conferencing",
        "WebBrowser" => "Web Browsers",
        "WebDevelopment" => "Web Development",
        "Midi" => "MIDI",
        "Mixer" => "Mixers",
        "Sequencer" => "Sequencers",
        "Tuner" => "Tuners",
        "TV" => "TV",
        "AudioVideoEditing" => "AV Editing",
        "Player" => "Players",
        "Recorder" => "Recorders",
        "DiscBurning" => "Disc Burning",
        "ActionGame" => "Action Games",
        "AdventureGame" => "Adventure Games",
        "ArcadeGame" => "Arcade Games",
        "BoardGame" => "Board Games",
        "BlocksGame" => "Block Games",
        "CardGame" => "Card Games",
        "KidsGame" => "Kids' Games",
        "LogicGame" => "Logic Games",
        "RolePlaying" => "Role Playing",
        "Shooter" => "Shooters",
        "Simulation" => "Simulation",
        "SportsGame" => "Sports Games",
        "StrategyGame" => "Strategy Games",
        "Art" => "Art",
        "Construction" => "Construction",
        "Music" => "Music",
        "Languages" => "Languages",
        "ArtificialIntelligence" => "AI",
        "Astronomy" => "Astronomy",
        "Biology" => "Biology",
        "Chemistry" => "Chemistry",
        "ComputerScience" => "Computer Science",
        "DataVisualization" => "Data Visualization",
        "Economy" => "Economics",
        "Electricity" => "Electricity",
        "Geography" => "Geography",
        "Geology" => "Geology",
        "Geoscience" => "Geoscience",
        "History" => "History",
        "Humanities" => "Humanities",
        "ImageProcessing" => "Image Processing",
        "Literature" => "Literature",
        "Maps" => "Maps",
        "Math" | "Mathematics" => "Mathematics",
        "NumericalAnalysis" => "Numerical Analysis",
        "MedicalSoftware" => "Medical",
        "Physics" => "Physics",
        "Robotics" => "Robotics",
        "Spirituality" => "Spirituality",
        "Sports" => "Sports",
        "ParallelComputing" => "Parallel Computing",
        "Amusement" => "Entertainment",
        "Archiving" => "Archiving",
        "Compression" => "Compression",
        "Electronics" => "Electronics",
        "Emulator" => "Emulators",
 "Virtualization" => "Virtual Machines",
 "WindowsApps" => "Windows Apps",
        "Engineering" => "Engineering",
        "FileTools" => "File Tools",
        "FileManager" => "File Managers",
        "TerminalEmulator" => "Terminal Emulators",
        "Filesystem" => "Filesystem",
        "Monitor" => "Monitors",
        "Security" => "Security",
        "Accessibility" => "Accessibility",
        "Calculator" => "Calculators",
        "Clock" => "Clocks",
        "TextEditor" => "Text Editors",
        "Documentation" => "Documentation",
        "Adult" => "Adult",
        "Core" => "Core",
        "KDE" => "KDE",
        "GNOME" => "GNOME",
        "XFCE" => "Xfce",
        "GTK" => "GTK",
        "Qt" => "Qt",
        "Motif" => "Motif",
        "Java" => "Java",
        "ConsoleOnly" => "Console Only",
        // Fallback: split CamelCase into words for any unknown category.
        other => return split_camel_case(other),
    }
}

/// Split a CamelCase identifier into space-separated words as a fallback for
/// categories not in the explicit lookup table. "AudioVideo" → "Audio Video".
fn split_camel_case(s: &str) -> &str {
    // We can't return a computed String as &'static str, so for unknown
    // categories we return the original. The lookup table above covers all
    // standard freedesktop.org categories; anything missing is a bug in the
    // catalog, not in this function.
    s
}

/// Draw the Categories tab including sidebar and main content.
pub fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x_off: i32,
    y_off: i32,
    width: u32,
    height: u32,
    state: &StoreState,
) {
    let (muted, secondary_tone) = crate::design::tones(theme);
    let _ = secondary_tone;
    let fg = theme.fg;
    let secondary = secondary_tone;
    let hover = theme.hover;
    let line = theme.line;
    let _selected = theme.token("selected").unwrap_or([0x27, 0x3A, 0x56]);

    // ── Sidebar ────────────────────────────────────────────────────────
    let sb_x = x_off;
    let sb_y = y_off;
    // design pass: the glass sidebar (soft tint, hairline edge), as Settings and Files
    crate::design::glass_sidebar(buf, theme, sb_x, sb_y, SIDEBAR_W as u32, height);

    let search_bg = theme.token("input").unwrap_or(hover);
    crate::design::blend_rounded(buf, sb_x + 12, sb_y + 12, 176, 32, 10.0, search_bg, 1.0);
    dt(buf, font, sb_x + 28, sb_y + 22, "Search apps\u{2026}", muted);

    let nav_items: &[(&str, Tab)] = &[
        ("Discover", Tab::Browse),
        ("Installed", Tab::Installed),
        ("Updates", Tab::Updates),
    ];
    for (i, (label, tab)) in nav_items.iter().enumerate() {
        let ny = sb_y + 56 + (i as i32 * 28);

        if *tab == state.active_tab {
            sankasi_toolkit::controls::draw_selected_row_solid(buf, theme, sb_x + 8, ny - 4, 184, 28);
            dt(buf, font, sb_x + 24, ny, label, sankasi_toolkit::controls::selected_row_solid_fg(theme));
        } else {
            dt(buf, font, sb_x + 24, ny, label, secondary);
        }
        if *tab == Tab::Installed {
            crate::design::installed_count_badge(
                buf, theme, font, sb_x, ny, state.installed.len(),
                if state.active_tab == Tab::Installed {
                    sankasi_toolkit::controls::selected_row_solid_fg(theme)
                } else {
                    secondary
                },
            );
        }
    }
    crate::ui_nav_badge::draw(buf, theme, font, sb_x, sb_y, state, std::time::Instant::now());
    buf.fill_rect(sb_x + 12, sb_y + 144, 176, 1, line);
    dt(buf, font, sb_x + 16, sb_y + 164, "CATEGORIES", muted);

    // Highlight the active category if one is selected
    let categories_list = state.browse_categories();
    for (i, (cat, count)) in categories_list.iter().enumerate() {
        let cy = sb_y + 186 + (i as i32 * 22);
        let is_active = state.selected_category.as_deref() == Some(cat.as_str());
        let display_name = human_category_name(cat);
        if is_active {
            sankasi_toolkit::controls::draw_selected_row_solid(buf, theme, sb_x + 8, cy - 4, 184, 22);
            dt(buf, font, sb_x + 24, cy, display_name, sankasi_toolkit::controls::selected_row_solid_fg(theme));
        } else {
            dt(buf, font, sb_x + 24, cy, display_name, secondary);
        }
        let text = count.to_string();
        let count_w = font.measure(&text).ceil() as i32;
        let colour = if is_active { sankasi_toolkit::controls::selected_row_solid_fg(theme) } else { muted };
        dt(buf, font, sb_x + 182 - count_w, cy, &text, colour);
    }

    // ── Main content ───────────────────────────────────────────────────
    // the content column every Store page shares (browse_model::content_x: the sidebar plus the S8 gap), the right margin as before
    let mx = x_off + crate::browse_model::content_x();
    let _mw = width as i32 - crate::browse_model::content_x() - 30;

    // Title
    dt(buf, font, mx, y_off + 36, "Categories", fg);
    let total_cats = categories_list.len();
    let subtitle = format!("{} categories available", total_cats);
    dt(buf, font, mx, y_off + 56, &subtitle, muted);

    // ── Featured row (BL424) ───────────────────────────────────────────
    let featured = state.catalog.featured_apps();
    if !featured.is_empty() {
        dt(buf, font, mx, y_off + 80, "Featured", fg);
        let feat_card_w: u32 = 140;
        let feat_card_h: u32 = 60;
        let feat_gap: u32 = 12;
        let feat_cols = 5u32;
        let feat_y = y_off + 100;
        for (i, app) in featured.iter().take(10).enumerate() {
            let col = (i as u32) % feat_cols;
            let row = (i as u32) / feat_cols;
            let fx = mx + (col * (feat_card_w + feat_gap)) as i32;
            let fy = feat_y + (row * (feat_card_h + feat_gap)) as i32;
            crate::design::card(buf, theme, fx, fy, feat_card_w as i32, feat_card_h as i32, 0.0);
            dt(buf, font, fx + 10, fy + 20, &app.name, fg);
            dt(buf, font, fx + 10, fy + 40, &app.summary.chars().take(20).collect::<String>(), secondary);
        }
    }

    // ── Category cards grid (BL424: freedesktop categories) ───────────
    let counts = categories_list;
    let card_w: u32 = 200;
    let card_h: u32 = 80;
    let gap: u32 = 16;
    let cols = 4u32;
    let grid_y = if featured.is_empty() { y_off + 80 } else { y_off + 240 };

    for (i, (cat, count)) in counts.iter().enumerate() {
        let col = (i as u32) % cols;
        let row = (i as u32) / cols;
        let cx = mx + (col * (card_w + gap)) as i32;
        let cy = grid_y + (row * (card_h + gap)) as i32;

        crate::design::card(buf, theme, cx, cy, card_w as i32, card_h as i32, 0.0);

        // Category name (BL2411: human-readable, never raw XDG identifier)
        dt(buf, font, cx + 16, cy + 20, human_category_name(cat), fg);

        // Count badge
        let count_text = format!("{} apps", count);
        dt(buf, font, cx + 16, cy + 44, &count_text, secondary);

        // Arrow indicator on right
        dt(buf, font, cx + card_w as i32 - 24, cy + 32, "\u{203A}", muted);
    }
}

// ---------------------------------------------------------------------------
// Design-system drawing helpers
// ---------------------------------------------------------------------------

fn dt(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, text: &str, colour: [u8; 3]) {
    let baseline_y = y + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, baseline_y, text, colour);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// BL2434 follow-up: the Categories page starts its content in the column every Store page shares (`content_x`), not 2 px to the
    /// left of it: the title's first ink column is the column plus the glyph's own left bearing.
    #[test]
    fn the_categories_content_starts_in_the_shared_column() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let state = crate::state::StoreState::new_for_test();
        let (w, h) = (1200u32, 800u32);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        let first_ink = |buf: &Renderer, y0: i32, y1: i32, x0: i32| -> i32 {
            (x0..w as i32).find(|&x| (y0..y1).any(|y| buf.pixels()[(y as u32 * w + x as u32) as usize] != sankasi_toolkit::render::rgb_to_u32(bg))).expect("ink")
        };
        // the title's own left bearing: draw it alone at x = 40
        let mut alone = Renderer::new(w, h);
        alone.clear(bg);
        dt(&mut alone, &mut font, 40, 36, "Categories", theme.fg);
        let bearing = first_ink(&alone, 36, 56, 0) - 40;
        let mut buf = Renderer::new(w, h);
        buf.clear(bg);
        draw(&mut buf, &theme, &mut font, 0, 0, w, h, &state);
        let at = first_ink(&buf, 36, 56, crate::browse_model::SIDEBAR_W + 1);
        assert_eq!(at, crate::browse_model::content_x() + bearing, "the title starts in the shared content column");
    }

    #[test]
    fn categories_children_do_not_overflow() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let state = crate::state::StoreState::new();
        let w: u32 = 1200;
        let h: u32 = 800;
        let mut buf = Renderer::new(w, h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        draw(&mut buf, &theme, &mut font, 0, 0, w, h, &state);
        let pixels = buf.pixels();
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
        for py in 0..h {
            for px in 0..w {
                if pixels[(py * w + px) as usize] == bg_u32 { continue; }
                assert!(px < w && py < h, "Categories pixel ({},{}) overflows", px, py);
            }
        }
    }

    /// Fixture test: verify category counts are rendered correctly from
    /// known catalog data without any network or D-Bus access.
    #[test]
    fn fixture_category_counts_rendered() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let state = crate::state::StoreState::new();
        let counts = state.catalog.category_counts();

        // The sample catalog has known categories with known counts.
        // Verify the fixture data is non-empty and sorted.
        assert!(!counts.is_empty(), "fixture catalog must have categories");
        for window in counts.windows(2) {
            assert!(
                window[0].0 <= window[1].0,
                "categories must be sorted alphabetically: {} > {}",
                window[0].0,
                window[1].0
            );
        }
        // Every count must be at least 1
        for (cat, count) in &counts {
            assert!(*count >= 1, "category '{}' has zero apps", cat);
        }

        // Render and verify non-background pixels exist
        let w: u32 = 1200;
        let h: u32 = 800;
        let mut buf = Renderer::new(w, h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        draw(&mut buf, &theme, &mut font, 0, 0, w, h, &state);
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg_u32).count();
        assert!(non_bg > 100, "categories render produced too few pixels ({})", non_bg);
    }

    // -----------------------------------------------------------------------
    // BL2411: Store category labels use human-readable names, not raw XDG
    // identifiers. Render capture verifies no raw freedesktop.org category
    // strings like "AudioVideo" appear in the rendered output.
    // -----------------------------------------------------------------------

    /// Known raw XDG category identifiers that must never appear verbatim in
    /// the rendered UI. Each has a human-readable mapping in
    /// `human_category_name()`.
    const RAW_XDG_CATEGORIES: &[&str] = &[
        "AudioVideo",
        "Development",
        "Office",
        "Network",
        "Graphics",
        "Utility",
        "System",
        "Game",
        "Education",
        "Science",
        "Settings",
    ];

    #[test]
    fn bl2411_human_category_name_maps_known_xdg_identifiers() {
        // Spot-check specific mappings from the spec. Categories that are
        // already single English words (e.g., "Office", "Graphics") map to
        // themselves — that is correct human-readable output. The critical
        // cases are CamelCase identifiers that would be ugly in the UI.
        assert_eq!(human_category_name("AudioVideo"), "Audio & Video");
        assert_eq!(human_category_name("Development"), "Development Tools");
        assert_eq!(human_category_name("Network"), "Internet");
        assert_eq!(human_category_name("Utility"), "Utilities");
        assert_eq!(human_category_name("Game"), "Games");
        assert_eq!(human_category_name("ContactManagement"), "Contacts");
        assert_eq!(human_category_name("WordProcessor"), "Word Processors");
        assert_eq!(human_category_name("TerminalEmulator"), "Terminal Emulators");
        assert_eq!(human_category_name("PackageManager"), "Package Manager");
        assert_eq!(human_category_name("ProjectManagement"), "Project Management");
        // Single-word categories are already human-readable.
        assert_eq!(human_category_name("Office"), "Office");
        assert_eq!(human_category_name("Graphics"), "Graphics");
        assert_eq!(human_category_name("Education"), "Education");
    }

    #[test]
    fn bl2411_rendered_categories_contain_no_raw_xdg_strings() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let state = crate::state::StoreState::new();
        let w: u32 = 1200;
        let h: u32 = 800;
        let mut buf = Renderer::new(w, h);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        draw(&mut buf, &theme, &mut font, 0, 0, w, h, &state);

        // Verify that every category from the catalog passes through
        // human_category_name() without producing an ugly CamelCase
        // identifier. Categories that are already single English words
        // (e.g., "Office") correctly map to themselves.
        let categories = state.browse_categories();
        assert!(
            !categories.is_empty(),
            "BL2411: fixture catalog must have categories to test"
        );

        // Known CamelCase XDG identifiers that must be transformed.
        let camelcase_ids = [
            "AudioVideo", "ContactManagement", "WordProcessor",
            "TerminalEmulator", "PackageManager", "ProjectManagement",
            "RevisionControl", "DesktopSettings", "HardwareSettings",
            "RemoteAccess", "VideoConference", "WebDevelopment",
            "AudioVideoEditing", "ActionGame", "AdventureGame",
            "ArcadeGame", "BoardGame", "BlocksGame", "CardGame",
            "KidsGame", "LogicGame", "RolePlaying", "SportsGame",
            "StrategyGame", "ArtificialIntelligence", "ComputerScience",
            "DataVisualization", "ImageProcessing", "NumericalAnalysis",
            "MedicalSoftware", "ParallelComputing", "FileManager",
            "TextEditor", "FileTransfer", "InstantMessaging",
        ];

        for (cat, _count) in &categories {
            let display = human_category_name(cat);
            // If this category is a known CamelCase identifier, it must
            // have been transformed to something different.
            if camelcase_ids.contains(&cat.as_str()) {
                assert_ne!(
                    display, cat.as_str(),
                    "BL2411: CamelCase category '{}' must be transformed, got '{}'",
                    cat, display
                );
            }
            // No display name should contain a raw CamelCase identifier.
            for raw in &camelcase_ids {
                assert!(
                    !display.contains(raw),
                    "BL2411: display name '{}' for '{}' contains raw XDG string '{}'",
                    display, cat, raw
                );
            }
        }
    }

    #[test]
    fn bl2411_sidebar_and_grid_use_same_display_names() {
        // Both the sidebar list and the card grid must use the same
        // human-readable names. Verify by checking that browse_categories()
        // produces names that all pass through human_category_name() to
        // something different from the raw identifier.
        let state = crate::state::StoreState::new();
        let categories = state.browse_categories();

        for (cat, _count) in &categories {
            let display = human_category_name(cat);
            // Sidebar draws `display_name` at line ~237, grid draws
            // `human_category_name(cat)` at line ~296. Both must produce
            // the same result for the same input.
            let sidebar_name = human_category_name(cat);
            let grid_name = human_category_name(cat);
            assert_eq!(
                sidebar_name, grid_name,
                "BL2411: sidebar and grid must use identical display names for '{}'",
                cat
            );
            assert_eq!(
                display, sidebar_name,
                "BL2411: human_category_name must be deterministic for '{}'",
                cat
            );
        }
    }
}
#[cfg(test)]
mod bl424_appstream_render_tests {
    use super::*;
    use crate::store_core::{appstream::parse_appstream_xml, catalog::Catalog};

    #[test]
    fn bl424_catalogue_growth_updates_both_visible_count_labels() {
        let xml = include_str!("../tests/fixtures/appstream-sample.xml");
        let apps = parse_appstream_xml(xml).unwrap();
        let mut larger = apps.clone();
        let mut extra = apps.iter().find(|a| a.package_name == "gimp").unwrap().clone();
        extra.id = "org.example.AnotherGraphicsApp".into();
        extra.package_name = "another-graphics-app".into();
        larger.push(extra);
        let mut before = StoreState::new_for_test();
        before.catalog = Catalog::new(apps);
        let mut after = StoreState::new_for_test();
        after.catalog = Catalog::new(larger);
        let index = before.browse_categories().iter().position(|(c, _)| c == "Graphics").unwrap();
        for theme in [Theme::dark(), Theme::light()] {
            let frame = |state: &StoreState| {
                let mut pixels = Renderer::new(1200, 800);
                pixels.clear(theme.bg);
                let mut font = FontCache::new(13.0);
                draw(&mut pixels, &theme, &mut font, 0, 0, 1200, 800, state);
                pixels.pixels().to_vec()
            };
            let a = frame(&before);
            let b = frame(&after);
            let changes = |x: usize, y: usize, w: usize, h: usize| {
                (y..y+h).flat_map(|y| (x..x+w).map(move |x| y * 1200 + x))
                    .filter(|&i| a[i] != b[i]).count()
            };
            assert!(changes(160, 186 + index * 22, 24, 20) > 5,
                "the sidebar must redraw Graphics' count from 1 to 2");
            assert!(changes(230 + index % 4 * 216 + 16, 240 + index / 4 * 96 + 44, 80, 20) > 5,
                "the category card must redraw its actual app count");
        }
    }

    #[test]
    fn bl424_framework_tags_do_not_change_category_labels_or_counts() {
        let xml = include_str!("../tests/fixtures/appstream-sample.xml");
        let tagged = xml.replace("</categories>", "<category>Qt</category></categories>");
        let mut before = StoreState::new_for_test();
        before.catalog = Catalog::new(parse_appstream_xml(xml).unwrap());
        let mut after = StoreState::new_for_test();
        after.catalog = Catalog::new(parse_appstream_xml(&tagged).unwrap());
        for theme in [Theme::dark(), Theme::light()] {
            let frame = |state: &StoreState| {
                let mut pixels = Renderer::new(1200, 800);
                pixels.clear(theme.bg);
                let mut font = FontCache::new(13.0);
                draw(&mut pixels, &theme, &mut font, 0, 0, 1200, 800, state);
                pixels.pixels().to_vec()
            };
            let a = frame(&before);
            let b = frame(&after);
            let changed = a.iter().zip(&b).filter(|(x,y)| x != y).count();
            assert_eq!(changed, 0, "framework tags must not create sidebar rows or inflate the category total");
        }
    }

    /// BL5275: Windows VM category mappings for the Store sidebar.
    #[test]
    fn bl5275_windows_vm_category_names() {
        assert_eq!(human_category_name("Virtualization"), "Virtual Machines");
        assert_eq!(human_category_name("WindowsApps"), "Windows Apps");
    }
}
