//! Measure actual committed menu buffers, including the edges of real toggles.
use super::*;
fn pixel(p: &ClientBufferPixels, x: usize, y: usize) -> [u8; 4] {
    p.pixels[(y * p.width as usize + x) * 4..(y * p.width as usize + x) * 4 + 4]
        .try_into()
        .unwrap()
}
fn body(p: &ClientBufferPixels) -> [u8; 4] {
    let mut counts = HashMap::<[u8; 4], usize>::new();
    for px in p.pixels.chunks_exact(4) {
        *counts.entry(px.try_into().unwrap()).or_default() += 1;
    }
    counts.into_iter().max_by_key(|(_, n)| *n).unwrap().0
}
#[derive(Debug)]
struct Line {
    top: usize,
    end: usize,
    left: usize,
    right: usize,
}
fn lines(p: &ClientBufferPixels, scale: f64) -> Vec<Line> {
    let (w, h) = (p.width as usize, p.height as usize);
    let bg = body(p);
    let mut spans: Vec<Line> = Vec::new();
    for y in (16. * scale) as usize..h - (16. * scale) as usize {
        let color = pixel(p, w / 2, y);
        if color == bg {
            continue;
        }
        let (mut left, mut right) = (w / 2, w / 2 + 1);
        while left > 0 && pixel(p, left - 1, y) == color {
            left -= 1;
        }
        while right < w && pixel(p, right, y) == color {
            right += 1;
        }
        if right - left < w - (40. * scale) as usize || left <= (2. * scale) as usize {
            continue;
        }
        if let Some(last) = spans.last_mut().filter(|s| s.end == y) {
            last.end = y + 1;
        } else {
            spans.push(Line {
                top: y,
                end: y + 1,
                left,
                right,
            });
        }
    }
    // Reject painted list backplates, while retaining one-pixel separators at
    // integer and fractional raster scales (up to two partially covered rows).
    spans
        .into_iter()
        .filter(|s| {
            let guard = (2.0 * scale).ceil() as usize;
            s.end - s.top <= scale.ceil() as usize + 1
                && s.top >= guard
                && s.end + guard < h
                && pixel(p, w / 2, s.top - guard) == bg
                && pixel(p, w / 2, s.end + guard) == bg
        })
        .collect()
}
fn long_runs(p: &ClientBufferPixels, x: usize, from: usize) -> Vec<(usize, usize)> {
    let bg = body(p);
    let mut runs = Vec::new();
    let mut start = None;
    for y in from..p.height as usize {
        if pixel(p, x, y) != bg {
            start.get_or_insert(y);
        } else if let Some(top) = start.take() {
            runs.push((top, y));
        }
    }
    runs
}
#[test]
fn bl1361_fractional_live_menus_keep_space4_and_full_12px_toggle_section_bands() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    for dark in [true, false] {
        for scale in [1., 1.25, 2.] {
            let mut live = Live::scaled(dark, scale, true);
            live.wait(|l| {
                l.surface("sankasi-top-bar").is_some()
                    || l.state
                        .shell_surfaces
                        .values()
                        .any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
            });
            let bar = live
                .state
                .shell_surfaces
                .values()
                .find(|s| s.kind == ShellKind::TopBar)
                .unwrap()
                .id;
            // Let the normal host-info worker consume the NM fixture before
            // opening a populated list; opening itself reads the real nmcli path.
            let until = Instant::now() + Duration::from_millis(1200);
            while Instant::now() < until {
                live.pump();
                std::thread::sleep(Duration::from_millis(5));
            }
            for (trigger, name) in [
                ("network", "sankasi-wifi-menu"),
                ("Volume", "sankasi-volume-menu"),
                ("Power", "sankasi-battery-menu"),
                ("User", "sankasi-user-menu"),
                ("Notifications", "sankasi-notifications"),
                ("Clock ", "sankasi-calendar"),
            ] {
                live.click(bar, trigger);
                live.wait(|l| l.surface(name).is_some());
                let until = Instant::now() + Duration::from_millis(180);
                while Instant::now() < until {
                    live.pump();
                    std::thread::sleep(Duration::from_millis(5));
                }
                let id = live.surface(name).unwrap();
                if trigger == "network" {
                    live.wait(|l| {
                        let Some(p) = l.state.shell_surfaces[&id].client_pixels.as_ref() else {
                            return false;
                        };
                        long_runs(p, p.width as usize / 2, (48. * scale) as usize)
                            .iter()
                            .any(|(a, b)| b - a >= (28. * scale) as usize)
                    });
                }
                let p = live.state.shell_surfaces[&id]
                    .client_pixels
                    .as_ref()
                    .unwrap();
                // BL1243: the volume popover is the compact 200 px container; the others share 320 px
                let want_w: u32 = if name.contains("volume") { 232 } else { 320 }; // BL1709: 232 px popover
                assert_eq!(
                    live.state.shell_surfaces[&id].geometry.width, want_w,
                    "{name}: actual logical container width"
                );
                assert_eq!(
                    p.width,
                    (f64::from(want_w) * f64::from(scale)).round() as u32,
                    "{name}: actual raster width at {scale}x"
                );
                let dividers = lines(p, scale);
                // BL1243: the compact volume popover is a single section and paints no divider
                assert!(
                    !dividers.is_empty() || trigger == "Volume",
                    "{name}: actual section dividers must render at {scale}x"
                );
                if trigger == "network" {
                    assert_eq!(
                        dividers.len(),
                        2,
                        "Wi-Fi needs separate painted header/list and list/settings bands"
                    );
                }
                for line in &dividers {
                    assert_eq!(
                        (line.left, p.width as usize - line.right),
                        ((16. * scale) as usize, (16. * scale) as usize),
                        "{name}: painted space.4 insets at {scale}x: {line:?}"
                    );
                }
                if trigger == "Volume" {
                    let hit = sankasi_top_bar_native::volume_slider::volume_track(232.0);
                    // the 16 px pill track (BL1284) in the 200 px container, found down the middle column
                    let runs = long_runs(p, p.width as usize / 2, 0);
                    let painted = runs
                        .iter()
                        .find(|(a, b)| b - a >= (14.0 * scale) as usize)
                        .unwrap();
                    let centre = (painted.0 + painted.1) as f64 / (2.0 * scale);
                    assert!((centre - (hit.row_top + hit.row_h/2.0) as f64).abs() <= 2.0,
                        "volume pointer row must align with the actual painted track/thumb: centre={centre}, hit={hit:?}");
                }
                if trigger == "network" || trigger == "Notifications" {
                    // The track is 20px high, centred in a 36px row: its bottom
                    // plus the measured 8px lower gutter defines the row edge.
                    // The separator must be centred six px into the NEXT band.
                    let x = ((320. - 16. - 18.) * scale) as usize;
                    let runs = long_runs(p, x, (16. * scale) as usize);
                    let track = runs
                        .iter()
                        .find(|(a, b)| (((b - a) as f64 / scale) - 20.0).abs() <= 1.0 / scale);
                    let (top, end) = *track.unwrap_or_else(|| {
                        panic!("{name}: visible switch track must be measurable: {runs:?}")
                    });
                    assert!(((end - top) as f64 / scale - 20.).abs() <= 1. / scale);
                    let row_bottom = end as f64 / scale + 8.;
                    let divider = dividers
                        .iter()
                        .find(|d| d.top as f64 / scale > row_bottom)
                        .unwrap();
                    assert!((divider.top as f64/scale-row_bottom-6.).abs()<=1./scale,
                        "{name}: divider must be centred in a full 12px band after the REAL toggle row: track={top}..{end}, row_bottom={row_bottom}, line={divider:?}, scale={scale}");
                    if trigger == "network" {
                        let first = long_runs(p, p.width as usize / 2, divider.end)
                            .into_iter()
                            .find(|(a, b)| b - a >= (28. * scale) as usize)
                            .unwrap();
                        assert!(
                            ((first.1 - first.0) as f64 / scale - 32.).abs() <= 1. / scale,
                            "actual network backplate must be a 32px list row"
                        );
                        let footer = dividers.last().unwrap();
                        // BL2562 put the Airplane Mode row (12 px under the list, 36 px high) between the list and Network settings
                        assert!((footer.top as f64/scale-first.1 as f64/scale-(12.+36.+6.)).abs()<=1./scale,
                            "list/settings divider must follow the actual backplate, the 12 px and the 36 px Airplane Mode row, with its own section band");
                        // BL1434 put an 18 px section caption (Connected / Available) between the toggle row's 12 px band and the list
                        assert!((first.0 as f64/scale-row_bottom-12.-18.).abs()<=1./scale,
                            "actual network backplate must begin 12px band + 18px caption after actual toggle row: {first:?}, edge={row_bottom}");
                    }
                }
                println!("BL1361_PIXELS,{name},dark={dark},scale={scale},width={},separators={dividers:?}",p.width);
            }
        }
    }
}
