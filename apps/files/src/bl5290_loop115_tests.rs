//! BL5290 (loop #115, defect/10-files, P0 — review 2026-12-17-1707, `10-files.png` "Floating Home directory" 3/5
//! and `10-files-sidebar.png` "Expanded Files navigation" 3/5).
//!
//! The review's Files findings on this row, and what this file pins:
//!
//! 1. "Name–Size separation creates a large empty span." — the prioritized list asks for it back as
//!    "P1 — Files/compositor: … rebalance columns". The Name cell was sized by the folder's **longest** names
//!    (the eight longest by character count, wherever they sat in the list), so a Home whose first screen is
//!    all short folder names painted a 290 px Name cell for 120 px names and left ~170 px of dead band between
//!    the last filename and the Size column. The cell now follows the rows the painter is about to show.
//! 2. "The sidebar is strongly blue/purple rather than restrained frost." — the rail is the compositor's
//!    `material.sidebar` (design/tokens.json), a surface owned by the glass rows BL9019/BL9024 (C1: "glass tokens
//!    and shaders stay with C1"). Not this row's to change; recorded here so the next loop does not re-fix it in
//!    the Files crate.
//!
//! These tests drive the shipped frame (`draw_frame`) and read the column rects the painter produced.
//!
//! Loop #118 (review 2026-12-17-1859, `10-files.png` 2/5 and `10-files-sidebar.png` 2/5) adds three more on
//! this row, all pinned below:
//!
//! 3. "Name-to-Size spacing is excessive" - finding 1 again, at the newer score.
//! 4. "Modified disappears while substantial unused space remains on the right. ... Column adaptation loses
//!    useful metadata prematurely." The same over-wide Name cell pushed the metadata block so far right that
//!    the Modified column (144 px) missed admission at a wider sidebar.
//! 5. P0 "Files toolbar: Give List/Grid/Details/Compact distinct bounds": the capture's build painted four
//!    text labels that overlapped; the shipped control is BL10029/BL10047's icon pill and its text-label
//!    branch is retired (the capture's build commit is not on main).
use super::*;

/// A folder shaped like the capture's Home: a first screen of short names, and the folder's longest names
/// further down the list (the capture's Home held 1015 items; its first screen was all short folder names).
fn mixed_folder(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = (0..60).map(|i| format!("item-{i:03}.pdf")).collect();
    // sorts after every "item-…" name (z > i) and is far longer than any of them
    names.push(format!("zillow-{}", "segment-".repeat(7)));
    for n in &names {
        std::fs::write(dir.join(n), vec![b'x'; 512]).unwrap();
    }
    names
}

/// The rows the list painter shows at `h` px, and the widest name among them in the filename role.
fn shown_rows_and_widest(h: u32, names: &[String]) -> (usize, i32) {
    let mut measure = crate::ux_tokens::LIST_FILENAME.font();
    let row_h = view::list_row_h();
    // the painter's own bounds: below the header band + 8, above the 12 px bottom inset
    let usable = (h as i32).saturating_sub(view::LIST_HEADER_H + 8 + 12);
    let shown = (usable / row_h).max(1) as usize;
    let widest = names
        .iter()
        .take(shown)
        .map(|n| measure.measure(&crate::names::shown(n)).ceil() as i32)
        .max()
        .unwrap_or(0);
    (shown, widest)
}

/// Finding 1: the Name cell hugs the rows on screen. The gap between the widest name the painter showed and the
/// Size column is the Name cell's own gutter (its 24 px slack plus the 8 px name/metadata gap), not a blank band.
#[test]
fn bl5290_loop115_the_name_cell_hugs_the_rows_on_screen() {
    let d = tempfile::tempdir().unwrap();
    let names = mixed_folder(d.path());
    let mut model = FileModel::new();
    model.navigate_to(d.path().to_str().unwrap());

    // the capture's geometry: a floating Files window of ~955 px on a 1920 px workspace
    let (w, h) = (955u32, 800u32);
    for theme in [Theme::dark(), Theme::light()] {
        crate::layout::reset_sidebar_w();
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        crate::draw_frame(
            &mut buf,
            &theme,
            &mut FontCache::new(13.0),
            &mut sankasi_toolkit::icons::IconCache::new(),
            &model,
            &Sidebar::new(),
            &Toolbar::new(),
            &mut ContentView::new(),
        );
        let sb = crate::layout::sidebar_w() as i32;
        let (name_x, size_x, _type_x, _mod_x, end) = view::list_columns(sb, w as i32 - sb);
        let (shown, widest) = shown_rows_and_widest(h, &names);
        let gap = size_x - (name_x + widest);
        eprintln!(
            "BL5290 loop115 dark={}: {shown} rows shown, widest name {widest} px, name_x={name_x} size_x={size_x} end={end}, gap={gap}",
            theme.dark
        );
        // the Name cell keeps its own gutter (the 16 px end inset + the 24 px slack of `name_need` + NAME_META_GAP);
        // anything over that is the blank band this row removes.
        assert!(
            gap <= 56,
            "dark={}: {} px of blank band between the widest name on screen ({widest} px at {name_x}) and the Size column at {size_x}",
            theme.dark, gap
        );
        // and the cell still reserves its floor, so the header and the sort target stay usable
        assert!(size_x - name_x >= view::NAME_META_GAP + 120, "dark={}: the Name cell keeps its 120 px floor", theme.dark);
    }
}

/// Finding 1, the other half: shrinking the Name cell must not leave the metadata block short of the pane. The
/// loop #96 rule (the metadata columns occupy the whole available width) still holds at every pane width.
#[test]
fn bl5290_loop115_the_metadata_block_still_reaches_the_pane_edge() {
    let d = tempfile::tempdir().unwrap();
    let names = mixed_folder(d.path());
    let mut model = FileModel::new();
    model.navigate_to(d.path().to_str().unwrap());
    let _ = &names;
    for theme in [Theme::dark(), Theme::light()] {
        crate::layout::reset_sidebar_w();
        let (w, h) = (1688u32, 900u32);
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        crate::draw_frame(
            &mut buf,
            &theme,
            &mut FontCache::new(13.0),
            &mut sankasi_toolkit::icons::IconCache::new(),
            &model,
            &Sidebar::new(),
            &Toolbar::new(),
            &mut ContentView::new(),
        );
        let sb = crate::layout::sidebar_w() as i32;
        let visible = [true, true, true, true];
        let (name_x, size_x, _type_x, mod_x, end) = view::list_columns_with(sb, w as i32 - sb, &visible, None);
        let available = end - (name_x + view::name_cell_w(w as i32 - sb) + view::NAME_META_GAP);
        let (s, t, m) = view::responsive_metadata_widths(available, &visible, None);
        assert_eq!(mod_x + m, end, "dark={}: the Modified cell ends at the pane's trailing edge", theme.dark);
        assert!(s + t + m >= available - 1, "dark={}: the metadata columns occupy the available width ({}/{available})", theme.dark, s + t + m);
        // the Name cell is no longer the pane's 40 % flex share for a folder of short names
        assert!(
            view::name_cell_w(w as i32 - sb) < (w as i32 - sb) * 4 / 10,
            "dark={}: the Name cell ({}) is under the pane's 40 % share ({})",
            theme.dark,
            view::name_cell_w(w as i32 - sb),
            (w as i32 - sb) * 4 / 10
        );
    }
}

/// The review's P0 for this row ("P0 — Files toolbar: Give List/Grid/Details/Compact distinct bounds and
/// responsive overflow across floating and tiled widths"; `10-files.png`: "List, Grid, Details and Compact
/// overlap in the toolbar") is answered by the shipped control: BL10029/BL10047's four-segment ICON pill, whose
/// text-label branch is retired. Each segment keeps its own 28 px bound and a clear gutter to its neighbour, at
/// every width where the pill shows.
#[test]
fn bl5290_loop115_the_view_control_keeps_four_distinct_bounds() {
    // the capture's width (a 960 px window) has no room for the pill at all, so the four labels cannot meet there
    crate::layout::set_window_w(960);
    assert_eq!(crate::toolbar::layout((960 - crate::layout::sidebar_w() as u32)).modes.1, 0, "a 960 px window shows no pill");
    for win in [1280u32, 1440, 1688, 1920] {
        crate::layout::set_window_w(win);
        let list_w = (win as i32 - crate::layout::sidebar_w() as i32) as u32;
        let l = crate::toolbar::layout(list_w);
        assert!(l.modes.1 > 0, "the pill shows at a {win} px window");
        // four targets: List, Grid, Details and the Compact toggle, each its own segment
        crate::controls::clear();
        let theme = Theme::dark();
        let mut buf = Renderer::new(win, 64);
        buf.clear(theme.bg);
        let tb = crate::toolbar::Toolbar::new();
        tb.draw(&mut buf, &theme, &mut FontCache::new(13.0), 0, 0, list_w, "/home/user", "");
        let segs: Vec<_> = crate::controls::all()
            .into_iter()
            .filter(|h| matches!(h.act, crate::controls::Act::SetView(_) | crate::controls::Act::ToggleCompact))
            .collect();
        assert_eq!(segs.len(), 4, "the {win} px window paints four view segments, got {}", segs.len());
        let mut prev_end = None;
        for (i, h) in segs.iter().enumerate() {
            assert_eq!(h.w as i32, 28, "segment {i} keeps its 28 px bound at {win}");
            assert!(h.x >= 0 && h.x + h.w as i32 <= list_w as i32, "segment {i} stays inside the toolbar at {win}");
            if let Some(pe) = prev_end {
                assert!(h.x >= pe, "segment {i} starts at {} after the previous segment ends at {pe}: the bounds do not overlap", h.x);
            }
            prev_end = Some(h.x + h.w as i32);
        }
        // and the painted pill keeps a clear gutter between adjacent segments: no glyph of one runs into its
        // neighbour's, which is what the capture's overlapping "List GridDetailsCompact" was.
        let (pw, _) = buf.size_px();
        let surface = theme.token("surface").unwrap_or(theme.bg);
        let pill_x = l.modes.0;
        // the pill's own band: the segment targets start at the pill's y (the row's pad is 0), 22 px tall
        let pill_y = segs[0].y as i32;
        for boundary in 1..4 {
            let bx = pill_x + boundary * 28;
            for x in (bx - 2)..(bx + 2) {
                for y in (pill_y + 2)..(pill_y + 20) {
                    let c = sankasi_toolkit::render::unpack(buf.pixels()[((y as u32) * pw + x as u32) as usize]);
                    let d = c.iter().zip(surface.iter()).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
                    assert!(d <= 16, "the gutter between segments {boundary} and {} is painted over at x={x}, y={y} ({c:?} vs {surface:?})", boundary + 1);
                }
            }
        }
    }
}

/// `10-files-sidebar.png` (2/5): "Modified disappears while substantial unused space remains on the right. …
/// Column adaptation loses useful metadata prematurely." With the Name cell sized by the folder's longest names
/// the metadata block started 290 px in, so at a wider sidebar the Modified column (144 px) missed admission by a
/// pixel and the pane kept a blank band to its right. With the cell hugging the rows on screen the same pane
/// admits all four columns with room to spare.
#[test]
fn bl5290_loop115_the_wider_sidebar_keeps_every_column() {
    let d = tempfile::tempdir().unwrap();
    mixed_folder(d.path());
    let mut model = FileModel::new();
    model.navigate_to(d.path().to_str().unwrap());
    // paint the shipped frame first: the Name cell's need is what the painter measured, and the capture's panes
    // are read with it (a 960 px window's list pane, and the same pane under the 232 px expanded sidebar)
    crate::layout::reset_sidebar_w();
    let mut buf = Renderer::new(960u32, 800u32);
    buf.clear(Theme::dark().bg);
    crate::draw_frame(
        &mut buf,
        &Theme::dark(),
        &mut FontCache::new(13.0),
        &mut sankasi_toolkit::icons::IconCache::new(),
        &model,
        &Sidebar::new(),
        &Toolbar::new(),
        &mut ContentView::new(),
    );
    let visible = [true, true, true, true];
    let fixed = view::metadata_widths_with(10_000, &visible, None);
    for list_w in [960i32 - crate::layout::sidebar_w() as i32, 728] {
        let (name_x, _size_x, _type_x, mod_x, end) = view::list_columns_with(0, list_w, &visible, None);
        let available = end - (name_x + view::name_cell_w(list_w) + view::NAME_META_GAP);
        let (s, t, m) = view::responsive_metadata_widths(available, &visible, None);
        assert!(s > 0 && t > 0 && m > 0, "all four columns are admitted in a {list_w} px pane (Size {s}, Type {t}, Modified {m})");
        assert_eq!(mod_x + m, end, "in a {list_w} px pane the Modified cell ends at the pane's trailing edge: no unused band on the right");
        // the admission is no longer a one-pixel affair: the spare over the fixed widths is substantial
        let spare = available - (fixed.0 + fixed.1 + fixed.2);
        assert!(spare >= 100, "the {list_w} px pane keeps {spare} px of spare over the fixed widths ({})", fixed.0 + fixed.1 + fixed.2);
    }
}

/// The measurement window is quantised to whole screenfuls: scrolling inside one screen never moves the window,
/// so the column widths do not jitter frame by frame while a folder is scrolled (BL1712's concern, kept).
#[test]
fn bl5290_loop115_the_measure_window_is_quantised_to_screenfuls() {
    let (w, h) = (200usize, 800u32);
    let row_h = view::list_row_h();
    let screen = ((h as i32 - view::LIST_HEADER_H - 8 - 12) / row_h) as usize;
    assert!(screen > 0);
    assert_eq!(view::name_measure_window(0, w, h), (0, screen * 2), "the first screen plus one screenful of lookahead");
    for off in 1..screen {
        assert_eq!(view::name_measure_window(off, w, h), (0, screen * 2), "scrolling {off} px inside the first screen does not move the window");
    }
    assert_eq!(view::name_measure_window(screen, w, h), (screen, screen * 3), "one whole screenful down moves it by a screenful");
    let (from, to) = view::name_measure_window(w - 1, w, h);
    assert!(from <= to && to <= w, "the window stays inside the folder ({from}, {to})");
    // a pane too short for one row still asks for at least one row, and never panics
    for hh in [0u32, 10, 40, 52] {
        let (from, to) = view::name_measure_window(0, 5, hh);
        assert!(from <= to && to <= 5, "a {hh} px pane keeps a sane window ({from}, {to})");
    }
}

/// A folder whose names really are wide keeps its room: the cell follows the content up to the cap, so a folder
/// of long names is not squeezed (BL9426's 480 px cap and the ellipsis beyond it are untouched).
#[test]
fn bl5290_loop115_a_folder_of_long_names_keeps_its_room() {
    let d = tempfile::tempdir().unwrap();
    let long = format!("quarterly-report-{}", "appendix-".repeat(5));
    std::fs::write(d.path().join(&long), vec![b'x'; 512]).unwrap();
    for i in 0..40 {
        std::fs::write(d.path().join(format!("note-{i:02}.md")), vec![b'x'; 64]).unwrap();
    }
    let mut model = FileModel::new();
    model.navigate_to(d.path().to_str().unwrap());
    let (w, h) = (1688u32, 900u32);
    crate::layout::reset_sidebar_w();
    let mut buf = Renderer::new(w, h);
    buf.clear(Theme::dark().bg);
    crate::draw_frame(
        &mut buf,
        &Theme::dark(),
        &mut FontCache::new(13.0),
        &mut sankasi_toolkit::icons::IconCache::new(),
        &model,
        &Sidebar::new(),
        &Toolbar::new(),
        &mut ContentView::new(),
    );
    let sb = crate::layout::sidebar_w() as i32;
    let list_w = w as i32 - sb;
    let (name_x, size_x, _, _, _) = view::list_columns(sb, list_w);
    let mut measure = crate::ux_tokens::LIST_FILENAME.font();
    let need = measure.measure(&crate::names::shown(&long)).ceil() as i32;
    eprintln!("BL5290 loop115 long folder: widest {need} px, name cell {} px, size_x-name_x={}", size_x - name_x, size_x - name_x);
    // the long name is on the first screen, so the cell reserves its measure
    assert!(size_x - name_x >= need, "the Name cell ({}) reserves the widest on-screen name ({need})", size_x - name_x);
    assert!(size_x - name_x <= view::NAME_CAP + view::NAME_META_GAP, "and never past the BL9426 cap");
}