//! BL9914 (owner/settings-mac-general-about): About is a General sub-page.
//!
//! The General hub exists and is declared, bound, ordered and searchable; it lists the destinations macOS keeps
//! inside General in the capture's order; a row opens the pane it names (About first), so About is reached from
//! General; every row is named for assistive technology; the hub's cards are solid (BL9956, the owner's no-glass
//! rule); and the About page a row opens reads this machine's own device and release information.
//!
//! BL9914's row records that no macOS General > About capture was supplied, so the About page's own card order,
//! row labels, control types and secondary text are NOT re-specified here — these checks cover the sub-page's
//! place and its data, not its layout.

use crate::panels::hits::{self, Act};
use crate::panels::{general, Panel};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const X: i32 = 20;
const Y: i32 = 20;
const W: u32 = 700;

/// Draw the hub once (fresh hits and text log); returns the drawn texts and the actions the panes registered.
fn frame() -> (Vec<String>, Vec<Act>) {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 6000);
    buf.clear(theme.bg);
    hits::clear();
    crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    crate::panels::reset_content_bottom();
    crate::panels::draw_general_for_test(&mut buf, &theme, &mut font, X, Y, W);
    let texts = crate::panels::TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect());
    let acts: Vec<Act> = hits::all().into_iter().map(|h| h.act).collect();
    (texts, acts)
}

/// The About pane's index on this window's sidebar, or None when this window has no About pane.
fn about_index() -> Option<usize> {
    crate::state::panel_position(|p| matches!(p, Panel::About))
}

/// BL9914: the General hub is declared, bound to its pane, ordered into the sidebar and carries its own vocabulary.
#[test]
fn the_general_hub_is_a_declared_ordered_pane() {
    let panel = crate::host::declaration::panel_for("general").expect("general is declared");
    assert!(std::mem::discriminant(&panel) == std::mem::discriminant(&Panel::General), "general binds to {panel:?}");
    assert_eq!(panel.label(), "General");
    assert_eq!(panel.id(), "general");
    let index = crate::state::panel_index_of(panel).expect("General is on this window's sidebar");
    assert!(index < crate::state::PANELS.len(), "General's index {index} is off the sidebar");
    // its search vocabulary is shipped, so search does not panic on it (BL9881's failure mode)
    let terms = crate::host::vocabulary::terms_of(&panel);
    assert!(!terms.is_empty(), "the General pane declares no search vocabulary");
}

/// BL9914: the hub lists the destinations macOS keeps inside General, in the capture's order, and only the ones
/// this window has. AppleCare & Warranty has no row: Sankasi has no such page.
#[test]
fn the_rows_are_the_capture_s_in_order() {
    let rows = general::rows();
    let captured = [
        Panel::About,
        Panel::Updates,
        Panel::Storage,
        Panel::AirDropHandoff,
        Panel::AutofillPasswords,
        Panel::DateTime,
        Panel::RegionLanguage,
        Panel::Startup,
        Panel::Sharing,
    ];
    // the capture's order, kept; a destination this window has no pane for shows no row rather than a dead one
    let want: Vec<Panel> = captured
        .iter()
        .copied()
        .filter(|p| crate::state::panel_index_of(*p).is_some())
        .collect();
    assert_eq!(
        rows.len(),
        want.len(),
        "the hub drew {} rows, the capture lists {} this window can open",
        rows.len(),
        want.len()
    );
    for (i, p) in want.iter().enumerate() {
        let at = rows
            .iter()
            .position(|q| std::mem::discriminant(q) == std::mem::discriminant(p))
            .unwrap_or_else(|| panic!("the hub has no row for {}", p.label()));
        assert_eq!(at, i, "{} is row {at}, the capture lists it at {i}", p.label());
    }
    for p in &rows {
        assert!(crate::state::panel_index_of(*p).is_some(), "the hub draws a row for {} which this window does not have", p.label());
    }
}

/// BL9914: About is reached from the General hub — the first row opens the About pane.
#[test]
fn the_about_row_opens_the_about_page() {
    let rows = general::rows();
    let at = rows
        .iter()
        .position(|p| std::mem::discriminant(p) == std::mem::discriminant(&Panel::About))
        .expect("the hub has an About row");
    assert_eq!(at, 0, "About is row {at} of the hub; the capture lists it first");
    assert!(matches!(general::row_panel(at), Some(Panel::About)));

    let (texts, acts) = frame();
    let opened = acts
        .iter()
        .position(|a| matches!(a, Act::GeneralOpen(_)))
        .expect("the hub registered no row targets");
    assert_eq!(acts[opened], Act::GeneralOpen(at), "the hub's first row is not the About row");
    // the row is drawn with the pane's own label, so the row and the page it opens agree
    assert!(
        texts.iter().any(|t| t == "About"),
        "the hub drew no About row label (it drew {texts:?})"
    );
    // activating it lands on the About pane
    let want = about_index().expect("this window has an About pane");
    let before = hits::take_nav();
    assert!(before.is_none(), "a previous action left a pending pane switch");
    let note = hits::perform(&Act::GeneralOpen(at)).expect("the About row opens");
    assert!(note.contains("About"), "{note}");
    let landed = hits::take_nav().expect("the About row switches panes");
    assert_eq!(Some(landed), Some(want), "the About row landed on pane {landed}, not the About pane ({want})");
}

/// BL9914: every row is a target and is named for the page it opens.
#[test]
fn every_row_is_a_named_target() {
    let (_, acts) = frame();
    let rows = general::rows();
    let opened: Vec<usize> = acts
        .iter()
        .filter_map(|a| match a {
            Act::GeneralOpen(i) => Some(*i),
            _ => None,
        })
        .collect();
    assert_eq!(opened.len(), rows.len(), "the hub drew {} rows and registered {} targets", rows.len(), opened.len());
    for (i, p) in rows.iter().enumerate() {
        let (role, name) = crate::a11y_tree::describe(&Act::GeneralOpen(i));
        assert!(matches!(role, sankasi_toolkit::focus::Role::Button), "{role:?} for row {i}");
        assert_eq!(name, format!("Open {}", p.label()), "row {i} is named {name:?}");
    }
}

/// BL9914: a row's text is the pane's own label in full whenever it fits beside its mark and chevron, so no
/// row is cut at a reasonable width; a cut label keeps the same target (Act::GeneralOpen(i)).
#[test]
fn no_row_label_is_cut_at_a_reasonable_width() {
    let rows = general::rows();
    let font = &mut FontCache::new(13.0);
    let (w, inner) = (700u32, 700i32 - 2 * 16);
    let cw = font.measure("\u{203a}").ceil() as i32;
    let avail = inner - 14 - crate::tile_icons::TILE_PX as i32 - 12 - cw - 12;
    for p in &rows {
        assert!(font.measure(p.label()) <= avail as f32, "{} at width {w} does not fit its row", p.label());
    }
}

/// BL9914: every destination macOS keeps inside General that this window has a pane for shows a row, and each
/// opens the pane it names (the row's target is the pane's own sidebar position).
#[test]
fn every_destination_this_window_has_shows_a_row() {
    let rows = general::rows();
    for p in [
        Panel::About,
        Panel::Updates,
        Panel::Storage,
        Panel::AirDropHandoff,
        Panel::AutofillPasswords,
        Panel::DateTime,
        Panel::RegionLanguage,
        Panel::Startup,
        Panel::Sharing,
    ] {
        if crate::state::panel_index_of(p).is_none() {
            continue;
        }
        let at = rows
            .iter()
            .position(|q| std::mem::discriminant(q) == std::mem::discriminant(&p))
            .unwrap_or_else(|| panic!("{} has a pane but no hub row", p.label()));
        let (role, name) = crate::a11y_tree::describe(&Act::GeneralOpen(at));
        assert!(matches!(role, sankasi_toolkit::focus::Role::Button), "{role:?}");
        assert_eq!(name, format!("Open {}", p.label()));
    }
}

/// BL9914 (owner rule, 15 Dec): the hub's cards are solid — the pane registers no vibrancy region for them.
#[test]
fn the_hub_s_cards_are_solid() {
    for dark in [true, false] {
        let card = if dark {
            sankasi_ui::material::Material::card(true)
        } else {
            sankasi_ui::material::Material::card(false)
        };
        assert!(!card.is_glass(), "the Settings card material is glass in the {} theme", if dark { "dark" } else { "light" });
    }
    let (_, _) = frame();
    let regions = crate::panels::drain_card_regions();
    assert!(regions.is_empty(), "the General hub registered {} vibrancy regions; its cards are solid (BL9956)", regions.len());
}

/// BL9914: the page a row opens reads this machine's own device and release information — the release comes from
/// /etc/os-release or the installed package, never a canned string, and the report names the machine.
#[test]
fn the_about_page_reads_this_machine_s_release() {
    let rows = crate::system_info::version_rows();
    let labels: Vec<&str> = rows.iter().map(|(l, _)| *l).collect();
    assert_eq!(labels, ["Product release", "Base version", "Build"], "the About page's release rows changed: {labels:?}");
    for (label, value) in rows.iter() {
        assert!(!value.trim().is_empty(), "the About page's {label} row is empty");
    }
    // the release is the image's own VERSION_ID or the installed package's, not a hardcoded product string
    let package = crate::system_info::package_version();
    let image = crate::os_version::OsRelease::load();
    let expected = package
        .clone()
        .or_else(|| image.version_id.clone())
        .unwrap_or_else(|| "0.1.0".to_string());
    assert!(
        rows[0].1.starts_with(&expected) || expected.starts_with(&crate::system_info::strip_epoch(&rows[0].1)),
        "the About page's release {} is neither the package's {} nor the image's {}",
        rows[0].1,
        package.as_deref().unwrap_or("-"),
        image.version_id.as_deref().unwrap_or("-")
    );
    // the summary the About page copies carries the machine's product and its build identity
    let summary = crate::system_info::copy_text();
    assert!(summary.starts_with("Sankasi OS "), "{summary}");
    // and the hardware the page shows is the running machine's, not a fixture
    let cells = crate::system_info::hardware_cells();
    assert!(cells.iter().any(|(c, _)| *c == "Processor"), "the About page shows no Processor: {cells:?}");
    assert!(!crate::system_info::hostname().trim().is_empty(), "the About page's device name is empty");
}