//! Measure the real launcher trigger, including its open/hover colours. Coverage
//! area distinguishes a 4 px dot from a 3 px dot even when fractional-scale AA
//! makes both pass a bounding-box check with a one-pixel tolerance.
use super::*;
use sankasi_ui::theme::Theme;
use std::collections::VecDeque;

fn components(coverage: &[f64], width: usize) -> Vec<Vec<usize>> {
    let mut remaining: Vec<bool> = coverage.iter().map(|c| *c > 0.03).collect();
    let mut found = Vec::new();
    for start in 0..remaining.len() {
        if !remaining[start] {
            continue;
        }
        remaining[start] = false;
        let mut queue = VecDeque::from([start]);
        let mut component = Vec::new();
        while let Some(i) = queue.pop_front() {
            component.push(i);
            let (x, y) = (i % width, i / width);
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let (nx, ny) = (x as isize + dx, y as isize + dy);
                if nx < 0 || ny < 0 || nx >= width as isize {
                    continue;
                }
                let j = ny as usize * width + nx as usize;
                if j < remaining.len() && remaining[j] {
                    remaining[j] = false;
                    queue.push_back(j);
                }
            }
        }
        found.push(component);
    }
    found
}

#[test]
fn bl1317_real_launcher_has_4px_dots_2px_gaps_inside_18px_glyph() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 1.5, 2.0, 8.0] {
            for open in [false, true] {
                for hover in [0.0, 0.5, 1.0] {
                    let (width, height) = (
                        (44.0_f32 * scale).round() as u32,
                        (28.0_f32 * scale).round() as u32,
                    );
                    let mut frame = Pixmap::new(width, height).unwrap();
                    let mut background = frame.clone();
                    if let Some(fill) = app_grid_fill(open, theme.token("selected")) {
                        fill_rounded_rect(
                            &mut background,
                            8.0,
                            0.0,
                            28.0,
                            28.0,
                            6.0,
                            fill,
                            1.0,
                            scale,
                        );
                    }
                    draw_launcher_trigger(
                        &mut frame, &theme, 8.0, 0.0, 28.0, 28.0, open, hover, scale,
                    );
                    let fg = mix_rgb(theme.token("mut").unwrap_or(theme.mut_), theme.fg, hover.max(0.8)); // BL5286: the dots rest at 80 % of the primary ink
                    let bg = app_grid_fill(open, theme.token("selected")).unwrap_or([0; 3]);
                    let channel = (0..3).max_by_key(|c| fg[*c].abs_diff(bg[*c])).unwrap();
                    let coverage: Vec<f64> = frame
                        .data()
                        .chunks_exact(4)
                        .zip(background.data().chunks_exact(4))
                        .map(|(p, b)| {
                            if !open {
                                return p[3] as f64 / 255.0;
                            }
                            // Source-over on an opaque button: recover dot coverage from the highest-contrast channel.
                            ((p[channel] as f64 - b[channel] as f64)
                                / (fg[channel] as f64 - bg[channel] as f64))
                                .clamp(0.0, 1.0)
                        })
                        .collect();
                    let dots = components(&coverage, width as usize);
                    assert_eq!(
                        dots.len(),
                        9,
                        "nine separate dots: scale={scale}, open={open}, hover={hover}"
                    );
                    let mut occupied = [[false; 3]; 3];
                    for dot in &dots {
                        let area: f64 = dot.iter().map(|i| coverage[*i]).sum();
                        let cx = dot
                            .iter()
                            .map(|i| ((*i % width as usize) as f64 + 0.5) * coverage[*i])
                            .sum::<f64>()
                            / area;
                        let cy = dot
                            .iter()
                            .map(|i| ((*i / width as usize) as f64 + 0.5) * coverage[*i])
                            .sum::<f64>()
                            / area;
                        let (lx, ly) = (cx / scale as f64, cy / scale as f64);
                        let col = ((lx - 16.0) / 6.0).round() as usize;
                        let row = ((ly - 8.0) / 6.0).round() as usize;
                        assert!(col < 3 && row < 3 && !occupied[row][col]);
                        occupied[row][col] = true;
                        assert!((lx - (16.0 + col as f64 * 6.0)).abs() < 0.15);
                        assert!((ly - (8.0 + row as f64 * 6.0)).abs() < 0.15);
                        // A real 4px circle covers pi*2^2 logical square pixels. Infer diameter from coverage,
                        // avoiding +/-1px bbox tolerances that would incorrectly allow 3px dots at 1x.
                        let diameter =
                            2.0 * (area / (std::f64::consts::PI * (scale as f64).powi(2))).sqrt();
                        assert!((diameter - 4.0).abs() < 0.2, "expected 4px diameter, measured {diameter}: scale={scale} open={open} hover={hover}");
                        let gap = 6.0 - diameter;
                        assert!((gap - 2.0).abs() < 0.2, "expected 2px gap, measured {gap}");
                        if scale == 8.0 {
                            let left = dot.iter().map(|i| *i % width as usize).min().unwrap();
                            let right = dot.iter().map(|i| *i % width as usize).max().unwrap() + 1;
                            assert_eq!(right - left, 32, "exact 4px physical diameter at 8x");
                            assert_eq!(
                                left,
                                (14 + col * 6) * 8,
                                "16px ink span centred inside 18px glyph"
                            );
                        }
                    }
                    assert!(occupied.iter().flatten().all(|v| *v));
                    // The 18x18 glyph is centred at (22,14) in the unchanged 28x28 button.
                    for (i, c) in coverage.iter().enumerate().filter(|(_, c)| **c > 0.03) {
                        let (x, y) = (
                            (i % width as usize) as f64 / scale as f64,
                            (i / width as usize) as f64 / scale as f64,
                        );
                        assert!(
                            (13.0..31.0).contains(&x) && (5.0..23.0).contains(&y),
                            "ink {c} outside glyph at {x},{y}"
                        );
                    }
                }
            }
        }
    }
}
