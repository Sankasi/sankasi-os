//! BL9853 (pc5audit/about-graphics-identity): Settings > About shows one graphics device's one canonical model name —
//! never a list of the same silicon's aliases — and genuinely separate devices on their own labelled rows.
//! The PC5 fixture is the Strix Halo APU whose `pci.ids` name is
//! `Strix Halo [Radeon Graphics / Radeon 8050S Graphics / Radeon 8060S Graphics]`, which the old code printed whole.
use crate::panels::{draw_about_at, hits, AboutItem, ABOUT_LOG};
use crate::system_info as si;
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

/// PC5's graphics hardware as `lspci -nn` prints it.
const PC5_LSPCI: &str = "00:00.0 Host bridge [0600]: Advanced Micro Devices, Inc. [AMD] Starship/Matisse Root Complex [1022:1480]\n\
04:00.0 VGA compatible controller [0300]: Advanced Micro Devices, Inc. [AMD/ATI] Strix Halo [Radeon Graphics / Radeon 8050S Graphics / Radeon 8060S Graphics] [1002:1900] (rev c1)\n\
00:04.0 Audio device [0403]: Advanced Micro Devices, Inc. [AMD/ATI] Navi 31 HDMI/DP Audio [1002:ab40]\n";

/// A host with a genuinely separate second device.
const DUAL_LSPCI: &str = "00:02.0 VGA compatible controller [0300]: Intel Corporation Meteor Lake-P [Intel Arc Graphics] [8086:7d67] (rev 08)\n\
01:00.0 3D controller [0302]: NVIDIA Corporation AD107 [GeForce RTX 4060 Laptop GPU] [10de:28e0] (rev a1)\n";

fn count(haystack: &str, needle: &str) -> usize {
    haystack.matches(needle).count()
}

fn graphics_cells(lspci: &str) -> Vec<(String, String)> {
    si::set_fake_lspci_for_tests(Some(lspci));
    si::hardware_cells()
        .into_iter()
        .filter(|(cap, _)| cap.starts_with("Graphics"))
        .map(|(cap, val)| (cap.to_string(), val))
        .collect()
}

/// PC5 shows its Radeon 8060S once: one Graphics row, one name, no sibling alias beside it.
#[test]
fn bl9853_pc5_shows_radeon_8060s_once() {
    let rows = graphics_cells(PC5_LSPCI);
    assert_eq!(rows.len(), 1, "PC5 has one graphics device, so one row: {rows:?}");
    let (cap, value) = &rows[0];
    assert_eq!(cap, "Graphics");
    assert_eq!(value, "AMD Radeon 8060S Graphics");
    assert_eq!(count(value, "8060S"), 1, "the model appears once: {value}");
    assert_eq!(count(value, "8050S"), 0, "no sibling alias beside it: {value}");
    assert!(!value.contains("Radeon Graphics /"), "the alias list is gone: {value}");
    assert!(!value.contains("Strix Halo"), "the codename is not the model: {value}");
    // the graphics row of the whole pane carries the one name, and no other row carries a sibling alias
    si::set_fake_lspci_for_tests(Some(PC5_LSPCI));
    let cells = si::hardware_cells();
    let joined = cells.iter().filter(|(c, _)| c.starts_with("Graphics")).map(|(_, v)| v.clone()).collect::<Vec<_>>().join("\n");
    assert_eq!(count(&joined, "Radeon 8060S"), 1);
    assert!(!joined.contains(" / "), "no device name joins aliases with a slash: {joined}");
    si::set_fake_lspci_for_tests(None);
}

/// A dual-GPU host: two distinct devices, each on its own labelled row, neither carrying the other's name.
#[test]
fn bl9853_dual_gpu_lists_two_devices_without_aliases() {
    let rows = graphics_cells(DUAL_LSPCI);
    assert_eq!(rows, vec![("Graphics".to_string(), "Intel Arc Graphics".to_string()), ("Graphics 2".to_string(), "NVIDIA GeForce RTX 4060 Laptop GPU".to_string())], "{rows:?}");
    si::set_fake_lspci_for_tests(None);
}

/// Two devices the host reports twice (a VGA and a 3D function of the same chip) are one row, not two.
#[test]
fn bl9853_same_device_twice_is_one_row() {
    let twice = "01:00.0 VGA compatible controller [0300]: NVIDIA Corporation AD107 [GeForce RTX 4060 Laptop GPU] [10de:28e0] (rev a1)\n\
01:00.1 Audio device [0403]: NVIDIA Corporation AD107 High Definition Audio Controller [10de:22dbe]\n\
01:00.2 3D controller [0302]: NVIDIA Corporation AD107 [GeForce RTX 4060 Laptop GPU] [10de:28e0] (rev a1)\n";
    let devices = si::gpu_devices_from_lspci(twice);
    assert_eq!(devices, vec!["NVIDIA GeForce RTX 4060 Laptop GPU".to_string()]);
    assert_eq!(graphics_cells(twice).len(), 1);
    si::set_fake_lspci_for_tests(None);
}

/// Names with no marketing bracket keep reading as they did.
#[test]
fn bl9853_names_without_a_marketing_bracket_are_unchanged() {
    assert_eq!(si::canonical_gpu_name("ASPEED Technology, Inc. ASPEED Graphics Family [1a03:2000] (rev 41)"), "ASPEED Graphics Family");
    assert_eq!(si::canonical_gpu_name("Advanced Micro Devices, Inc. [AMD/ATI] Navi 23 [Radeon RX 6600/6600 XT/6600M] [1002:73ff] (rev c1)"), "AMD Radeon RX 6600/6600 XT/6600M");
    assert_eq!(si::canonical_gpu_name("Intel Corporation UHD Graphics 630 (Desktop 9 Series) [8086:3e98] (rev 02)"), "Intel UHD Graphics 630");
    assert_eq!(si::canonical_gpu_name(""), "Graphics");
}

/// A host with no graphics device still says so once.
#[test]
fn bl9853_no_device_is_unknown_gpu_once() {
    let cells = graphics_cells("00:00.0 Host bridge [0600]: Intel Corporation 440FX [8086:1237]\n");
    si::set_fake_lspci_for_tests(None);
    assert_eq!(cells, vec![("Graphics".to_string(), "Unknown GPU".to_string())]);
}

fn render(width: u32) -> Vec<AboutItem> {
    ABOUT_LOG.with(|l| l.borrow_mut().clear());
    hits::clear();
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(width + 304, 1400);
    buf.clear(theme.bg);
    draw_about_at(&mut buf, &theme, &mut font, 272, 40, width, &crate::about_updates::UpdateFlow::new(), std::time::Instant::now());
    ABOUT_LOG.with(|l| l.borrow().clone())
}

/// The row height of the grid's rows (the card rects give it: the gap between consecutive row tops).
fn row_h(drawn: &[(String, (i32, i32, i32, i32))]) -> i32 {
    let tops: Vec<i32> = drawn.iter().map(|(_, r)| r.1).collect();
    let mut gaps: Vec<i32> = Vec::new();
    for w in tops.windows(2) {
        if w[0] != w[1] { gaps.push(w[1] - w[0]); }
    }
    *gaps.first().expect("a row change") - 8
}

fn cards(items: &[AboutItem]) -> Vec<(String, (i32, i32, i32, i32))> {
    items.iter().filter_map(|i| match i {
        AboutItem::Card(cap, r, _) => Some((cap.clone(), *r)),
        _ => None,
    }).collect()
}

/// The shipped About pane draws one card per graphics device, the second labelled, and their values inside the cards.
#[test]
fn bl9853_about_pane_draws_one_card_per_device() {
    si::set_fake_lspci_for_tests(Some(DUAL_LSPCI));
    let items = render(900);
    let drawn = cards(&items);
    let graphics: Vec<_> = drawn.iter().filter(|(cap, _)| cap.starts_with("Graphics")).collect();
    assert_eq!(graphics.len(), 2, "both devices get a card: {drawn:?}");
    assert_eq!(graphics[0].0, "Graphics");
    assert_eq!(graphics[1].0, "Graphics 2");
    let (a, b) = (&graphics[0].1, &graphics[1].1);
    // one row, 8 px card-to-card gutter (card-glass.md §2.1), the second to the right of the first and the pair as
    // wide as the grid (the pane's own 12 px side edges are the caller's x/w, untouched here)
    assert_eq!(a.1, b.1, "both devices on one row");
    assert_eq!(b.0 - (a.0 + a.2), 8, "8 px between the two device cards");
    assert_eq!(a.2 + 8 + b.2, 2 * ((900 - 8) / 2) + 8, "the pair spans the two-column grid");
    let processor = drawn.iter().find(|(c, _)| c == "Processor").expect("the Processor card");
    assert_eq!(processor.1 .1, a.1 - (row_h(&drawn) + 8), "Processor sits on the row above, full width");
    assert_eq!(processor.1 .2, a.2 + b.2 + 8, "Processor spans the grid");
    // the value text of each card stays inside its own card
    for (cap, value) in [("Graphics", "Intel Arc Graphics"), ("Graphics 2", "NVIDIA GeForce RTX 4060 Laptop GPU")] {
        let (_, card) = drawn.iter().find(|(c, _)| c == cap).expect("the card");
        let text = items.iter().find_map(|i| match i {
            AboutItem::Card(c, _, t) if c == cap => Some(*t),
            _ => None,
        }).expect("the value text rect");
        assert!(text.1 >= card.1, "{cap}: value below the caption");
        assert!(text.0 >= card.0 && text.0 + text.2 <= card.0 + card.2, "{cap}: value {text:?} inside card {card:?}, holding {value}");
    }
    si::set_fake_lspci_for_tests(None);
}

/// The single-GPU pane is unchanged by the second row: six cards, one Graphics.
#[test]
fn bl9853_single_gpu_pane_is_unchanged() {
    si::set_fake_lspci_for_tests(Some(PC5_LSPCI));
    let items = render(900);
    let drawn = cards(&items);
    let caps: Vec<&str> = drawn.iter().map(|(c, _)| c.as_str()).collect();
    assert_eq!(caps, ["Processor", "Graphics", "Memory", "Storage", "Kernel", "Uptime"], "{caps:?}");
    assert_eq!(count(&items.iter().filter_map(|i| match i { AboutItem::Card(c, _, _) => Some(c.clone()), _ => None }).collect::<Vec<_>>().join("\n"), "8050S"), 0);
    si::set_fake_lspci_for_tests(None);
}

/// The shipped pane runs the resolver: the hardware grid is built from `hardware_cells()`, not from one joined GPU string.
#[test]
fn bl9853_shipped_pane_uses_the_device_list() {
    let src = include_str!("panels/mod.rs");
    let start = src.find("pub(crate) fn draw_about_at").expect("draw_about_at exists");
    let end = src[start..].find("HARDWARE SUMMARY").map(|i| start + i).expect("hardware summary block");
    let block = &src[start..end + 3000];
    assert!(block.contains("crate::system_info::hardware_cells()"), "the pane must build its rows from hardware_cells()");
    assert!(!block.contains("friendly_gpu(&crate::system_info::gpu_name())"), "one device's aliases must not be joined into one value");
    assert!(block.contains("hardware_row_groups(cells.len(), gpu_count)"), "the grid's rows follow the device list");
}

