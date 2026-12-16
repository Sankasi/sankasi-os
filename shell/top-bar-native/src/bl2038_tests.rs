//! BL2038: launch acknowledgement and prompt close. A fake launch service answers (accepts, then refuses); the launcher is painted
//! through the production grid painter.
use super::*;
use crate::launch_flow::{LaunchFlow, Step};
use crate::launcher_grid as lg;
use std::time::Instant;
use tiny_skia::{Color, Pixmap};

const BG: [u8; 3] = [0x22, 0x27, 0x30];

fn apps() -> Vec<sankasi_app_discovery::DiscoveredApp> {
    ["Alpha", "Bravo", "Charlie", "Delta"]
        .iter()
        .enumerate()
        .map(|(i, n)| sankasi_app_discovery::DiscoveredApp { app_id: format!("bl2038-{i}"), name: n.to_string(), generic_name: None, icon: String::new(), exec: "true".into(), actions: vec![], categories: vec![] })
        .collect()
}

/// The launcher as it is painted for `flow` right now (the first frame after the activation: `reduce_motion` off, so a spring that has not
/// moved yet would show nothing).
fn frame(flow: &LaunchFlow, scale: f32) -> Pixmap {
    let (pw, ph) = (584.0_f32, 360.0_f32);
    let mut pm = Pixmap::new((pw * scale) as u32, (ph * scale) as u32).unwrap();
    pm.fill(Color::from_rgba8(BG[0], BG[1], BG[2], 255));
    let list = apps();
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let mut ctx = LauncherCtx {
        text: &mut text, icons: &mut icons, apps: &list, query: "", tab: 0, recents: &[],
        scroll: 0.0, scrolling: false, scroll_to: None, hover: None, press: None, selected_raw: -1,
        running: vec![], reduce_motion: false,
        fg: [0xE8, 0xEA, 0xED], mut_: [0x9A, 0xA0, 0xA8], accent: [0x6E, 0xA8, 0xD7], hover_c: [0x2A, 0x2F, 0x38],
        sel: SelectionSpec::from_theme(&sankasi_ui::theme::Theme::dark()),
        menu_edge_alpha: material_value("popover", "edge_alpha", true, 0.12),
        menu: None, menu_hover: None, menu_pinned: false, info: None,
        panel: BG, line: [0x3A, 0x40, 0x4A], rows: vec![],
        drag: None, combine: None, shelf: None, shelf_hover: None, shelf_press: None, shelf_focus: None,
        launching: flow.tile(), error: flow.error().map(str::to_string), danger: [0xE0, 0x50, 0x50],
        folders: vec![], folder: None, updates_badge: None,
                hover_start: None,
    };
    draw_launcher(&mut ctx, &mut pm, pw, ph, scale);
    pm
}

/// The tile `i`'s rectangle in px (the grid is not scrolled).
fn tile_rect(i: usize, scale: f32) -> (u32, u32, u32, u32) {
    let (ox, tile_w, gap) = lg::columns(584.0);
    let (col, row) = ((i % lg::COLS) as f32, (i / lg::COLS) as f32);
    let x = ox + col * (tile_w + gap);
    let y = lg::GRID_Y + row * (lg::TILE_H + lg::GAP);
    ((x * scale) as u32, (y * scale) as u32, (tile_w * scale) as u32, (lg::TILE_H * scale) as u32)
}

fn differs(a: &Pixmap, b: &Pixmap, r: (u32, u32, u32, u32)) -> usize {
    let mut n = 0;
    for y in r.1..r.1 + r.3 {
        for x in r.0..r.0 + r.2 {
            if a.pixel(x, y) != b.pixel(x, y) {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn bl2038_activating_a_tile_marks_it_in_the_first_frame_closes_on_acceptance_and_a_refusal_reopens_with_the_reason() {
    let now = Instant::now();
    for scale in [1.0_f32, 2.0] {
        let idle = frame(&LaunchFlow::default(), scale);

        // 1. the fake service accepts at once: no window ever appears, and the launcher still closes
        let mut flow = LaunchFlow::default();
        let mut asked = Vec::new();
        let step = flow.request(Some(1), "Bravo", &mut || { asked.push("bravo"); Ok(()) }, now);
        assert_eq!(asked, ["bravo"], "the request reached the service once");
        assert_eq!(step, Step::Close, "accepted: the launcher closes, without waiting for a window");
        // the first frame after the activation: tile 1 is marked (strong fill, no spring to wait for); the others are as at rest
        let first = frame(&flow, scale);
        assert!(differs(&first, &idle, tile_rect(1, scale)) > 200, "the activated tile answers in the first frame at {scale}x");
        for other in [0usize, 2, 3] {
            assert_eq!(differs(&first, &idle, tile_rect(other, scale)), 0, "tile {other} is untouched at {scale}x");
        }
        // and it closes with the popover's exit: the motion registry's popover close is within 80 ms
        assert!(crate::motion::popover_duration_ms(false, false) <= 80.0, "close duration {}", crate::motion::popover_duration_ms(false, false));

        // 2. the fake service refuses: the launcher stays, the mark is gone and the reason is on screen
        let mut flow = LaunchFlow::default();
        let step = flow.request(Some(2), "Charlie", &mut || Err(std::io::Error::new(std::io::ErrorKind::NotFound, "No such file or directory (os error 2)")), now);
        assert_eq!(step, Step::Stay, "refused: the launcher stays up");
        assert_eq!(flow.error(), Some("Couldn't open Charlie: No such file or directory"));
        assert_eq!(flow.tile(), None, "the launching mark is cleared");
        let shown = frame(&flow, scale);
        assert_eq!(differs(&shown, &idle, tile_rect(2, scale)), 0, "no tile is left marked");
        // the reason is painted in the danger ink under the search field
        let band = ((16.0 * scale) as u32, ((16.0 + lg::SEARCH_H + 1.0) * scale) as u32, (528.0 * scale) as u32, (14.0 * scale) as u32);
        assert!(differs(&shown, &idle, band) > 40, "the error line is painted under the search field at {scale}x");
        let danger = [0xE0u8, 0x50, 0x50];
        let ink = (band.1..band.1 + band.3).any(|y| (band.0..band.0 + band.2).any(|x| {
            let p = shown.pixel(x, y).unwrap();
            [p.red(), p.green(), p.blue()].iter().zip(danger).all(|(a, b)| a.abs_diff(b) < 40)
        }));
        assert!(ink, "in the danger colour");

        // 3. picking again clears the error and marks the new tile
        let again = flow.request(Some(0), "Alpha", &mut || Ok(()), now);
        assert_eq!((again, flow.error(), flow.tile()), (Step::Close, None, Some(0)));
    }
}

#[test]
fn bl2038_the_launch_flow_starts_clean_each_time_the_launcher_opens() {
    let mut flow = LaunchFlow::default();
    flow.request(Some(3), "Delta", &mut || Err(std::io::Error::other("boom")), Instant::now());
    assert!(flow.error().is_some());
    flow.reset();
    assert_eq!((flow.error(), flow.tile()), (None, None));
    assert_eq!(crate::launch_flow::short_reason("denied (os error 13)\nmore"), "denied");
    assert_eq!(crate::launch_flow::short_reason(""), "the launch request was refused");
}
