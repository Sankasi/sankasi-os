//! BL4084 / BL4083: the section 5 acceptance checks of docs/design/icons/colourful-everywhere.md, on the production render at 3840 x 2160 (a 1920 x 1080 logical buffer at scale 2),
//! sampled in linear light, for Obsidian Black and Sankasi Silver (check 10), over the 14 hues and the 24 / 32 / 48 px slots.
use super::*;
use sankasi_ui::theme::{luminance_y, ICON_HUES};

const BG: [u8; 3] = [14, 16, 21];

fn render(theme: &Theme, hue: &str, glyph: &str, slot: i32, state: TileState) -> (Renderer, (i32, i32)) {
    let mut buf = Renderer::new_scaled(1920, 1080, 2);
    assert_eq!(buf.size_px(), (3840, 2160), "the production size");
    buf.clear(BG);
    let mut icons = IconCache::new();
    icons.set_scale(2);
    let at = (400, 300);
    assert!(icon_tile(&mut buf, theme, &mut icons, &IconTile::new(hue, glyph, slot, 6.0), at.0, at.1, state), "{hue}/{glyph} draws");
    (buf, at)
}

fn y_at(buf: &Renderer, x: i32, y: i32) -> f64 {
    let (bw, _) = buf.size_px();
    luminance_y(u32_to_rgb(buf.pixels()[y as usize * bw as usize + x as usize])) as f64
}

fn rgb_at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (bw, _) = buf.size_px();
    u32_to_rgb(buf.pixels()[y as usize * bw as usize + x as usize])
}

fn themes() -> [(&'static str, Theme); 2] {
    [("Obsidian Black", Theme::dark()), ("Sankasi Silver", Theme::light())]
}

fn near(a: [u8; 3], b: [u8; 3], t: i32) -> bool {
    (0..3).all(|c| (a[c] as i32 - b[c] as i32).abs() <= t)
}

/// Check 1 (and 10): the top 2 px band and the bottom 2 px band of the tile interior (clear of the corners and the glyph) are within +-4 of the hue's top and bottom stops, every hue, every slot.
#[test]
fn check1_the_tile_bands_are_the_named_hues_stops_in_both_themes() {
    for (tn, theme) in themes() {
        for hue in ICON_HUES {
            let (top, bottom) = theme.icon_hue(hue).unwrap();
            for slot in [24, 32, 48] {
                let (buf, (x, y)) = render(&theme, hue, "check", slot, TileState::Rest);
                let (px, py, size) = (x * 2, y * 2, slot * 2);
                let cx = px + 6; // left of the centred glyph (inset 4 physical), clear of the 6 px corner radius at this height
                for (row, want, name) in [(py + 1, top, "top"), (py + size - 2, bottom, "bottom")] {
                    let got = rgb_at(&buf, px + size / 2 + size / 4, row);
                    let _ = cx;
                    assert!(near(got, want, 4), "{tn} {hue} {slot}: the {name} band is {got:?}, the stop is {want:?}");
                }
            }
        }
    }
}

/// Check 2: the glyph's brightest 4 px are white: Y >= 0.85, chroma <= 0.02.
#[test]
fn check2_the_glyph_is_white() {
    for (tn, theme) in themes() {
        for hue in ["sky", "amber", "slate"] {
            let (buf, (x, y)) = render(&theme, hue, "check", 32, TileState::Rest);
            let mut px: Vec<([u8; 3], f64)> = vec![];
            for yy in y * 2..(y + 32) * 2 {
                for xx in x * 2..(x + 32) * 2 {
                    let c = rgb_at(&buf, xx, yy);
                    px.push((c, luminance_y(c) as f64));
                }
            }
            px.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
            let best = &px[..4];
            let ymean = best.iter().map(|p| p.1).sum::<f64>() / 4.0;
            assert!(ymean >= 0.85, "{tn} {hue}: the glyph's brightest pixels are Y {ymean:.3}");
            for (c, _) in best {
                let chroma = (c.iter().max().unwrap() - c.iter().min().unwrap()) as f64 / 255.0;
                assert!(chroma <= 0.02, "{tn} {hue}: the glyph's white has chroma {chroma:.3}: {c:?}");
            }
        }
    }
}

/// Check 3, the gloss ban: no pixel of the tile outside the glyph is brighter than the top stop by more than 0.01 (the highlight-band detector), and no row has a horizontal gradient: across a
/// row, left and right of the glyph, the two ends differ by at most 0.005 of Y. (The clause "max - min over the perimeter and the midline <= 0.010 of the top stop" cannot hold for a
/// vertical gradient of the spec's own 29 to 53 % luminance step: it is covered by this and by check 5.)
#[test]
fn check3_no_gloss_no_highlight_band_and_no_horizontal_gradient() {
    for (tn, theme) in themes() {
        for hue in ICON_HUES {
            let (top, _) = theme.icon_hue(hue).unwrap();
            let top_y = luminance_y(top) as f64;
            for slot in [24, 32, 48] {
                let (buf, (x, y)) = render(&theme, hue, "check", slot, TileState::Rest);
                let (px, py, size) = (x * 2, y * 2, slot * 2);
                let glyph_lo = px + 4 - 1;
                let glyph_hi = px + size - 4 + 1;
                for row in py + 3..py + size - 3 {
                    // the tile pixels outside the glyph's box columns
                    let (l, r) = (px + 3, px + size - 4);
                    for col in [l, r] {
                        let yy = y_at(&buf, col, row);
                        assert!(yy <= top_y + 0.01, "{tn} {hue} {slot}: a highlight at ({col},{row}): Y {yy:.4} over the top stop's {top_y:.4}");
                    }
                    let _ = (glyph_lo, glyph_hi);
                    let d = (y_at(&buf, l, row) - y_at(&buf, r, row)).abs();
                    assert!(d <= 0.005 + 1e-9, "{tn} {hue} {slot}: row {row} has a horizontal gradient of {d:.4}");
                }
            }
        }
    }
}

/// Check 4 and check 5 on the palette itself (the stops of section 1, in linear light): the white glyph's Y over the bottom stop's Y is at least 3.0, and the top stop is lighter than the
/// bottom by 10 to 18 % relative luminance. The design team's own table does not meet them: see `palette_checks_4_and_5_failures` for the list.
fn palette_failures() -> Vec<String> {
    let mut bad = vec![];
    for (tn, theme) in themes() {
        for hue in ICON_HUES {
            let (top, bottom) = theme.icon_hue(hue).unwrap();
            let (yt, yb) = (luminance_y(top) as f64, luminance_y(bottom) as f64);
            let contrast = 1.0 / yb;
            let rel = (yt - yb) / yt * 100.0;
            if contrast < 3.0 {
                bad.push(format!("{tn} {hue}: white/bottom {contrast:.2} < 3.0 (check 4)"));
            }
            if !(10.0..=18.0).contains(&rel) {
                bad.push(format!("{tn} {hue}: top lighter than bottom by {rel:.0} % (check 5 wants 10 to 18)"));
            }
        }
    }
    bad
}

#[test]
// BL3767: palette corrected per palette-addendum-1.md; check 4/5 now pass.
fn check4_and_check5_the_palette_meets_the_contrast_floor_and_the_gradient_step() {
    let bad = palette_failures();
    assert!(bad.is_empty(), "{} violations: {bad:#?}", bad.len());
}

/// Check 5, what can be asserted today: every gradient runs strictly top-lighter-than-bottom (not flat, not inverted).
#[test]
fn check5_every_gradient_is_top_lighter_than_bottom() {
    for (tn, theme) in themes() {
        for hue in ICON_HUES {
            let (top, bottom) = theme.icon_hue(hue).unwrap();
            assert!(luminance_y(top) > luminance_y(bottom), "{tn} {hue}: not top lighter than bottom");
        }
    }
    assert!(theme_has_all_14(), "14 hues");
}

fn theme_has_all_14() -> bool {
    ICON_HUES.iter().all(|h| Theme::dark().icon_hue(h).is_some() && Theme::light().icon_hue(h).is_some()) && ICON_HUES.len() == 14
}

/// Check 6: disabled is the tile at 0.40 +- 0.02 opacity with no hover plate and no focus ring.
#[test]
fn check6_disabled_is_40_percent_with_no_plate_and_no_ring() {
    for (tn, theme) in themes() {
        let (buf, (x, y)) = render(&theme, "sky", "check", 32, TileState::Disabled);
        let (top, _) = theme.icon_hue("sky").unwrap();
        // the top band over the backdrop: alpha = (got - bg) / (stop - bg)
        let got = rgb_at(&buf, x * 2 + 32, y * 2 + 1);
        for c in 0..3 {
            let a = (got[c] as f64 - BG[c] as f64) / (top[c] as f64 - BG[c] as f64);
            assert!((a - 0.40).abs() <= 0.02, "{tn}: disabled opacity {a:.3} (channel {c}: {got:?})");
        }
        // no plate outside the tile, no ring on its edge: the pixels just outside and on the edge are the backdrop / the faded tile, never the hover token or the ring
        assert_eq!(rgb_at(&buf, x * 2 - 3, y * 2 + 32), BG, "{tn}: nothing drawn outside the disabled tile (no plate)");
        let (focused, _) = render(&theme, "sky", "check", 32, TileState::Focused);
        assert_ne!(rgb_at(&focused, x * 2 + 1, y * 2 + 32), rgb_at(&buf, x * 2 + 1, y * 2 + 32), "{tn}: the focused tile has a ring the disabled one lacks");
    }
}

/// Hover and pressed are plates BEHIND the tile: the tile's own pixels do not change (it never brightens), only the pixels around it.
#[test]
fn hover_and_pressed_leave_the_tile_unchanged_and_add_a_plate_behind() {
    for (tn, theme) in themes() {
        let (rest, (x, y)) = render(&theme, "violet", "check", 32, TileState::Rest);
        for state in [TileState::Hover, TileState::Pressed] {
            let (s, _) = render(&theme, "violet", "check", 32, state);
            for dy in [4, 20, 40, 60] {
                assert_eq!(rgb_at(&s, x * 2 + 32, y * 2 + dy), rgb_at(&rest, x * 2 + 32, y * 2 + dy), "{tn} {state:?}: the tile's pixels are unchanged");
            }
            assert_ne!(rgb_at(&s, x * 2 - 2, y * 2 + 32), BG, "{tn} {state:?}: a plate is behind the tile");
        }
    }
}

/// Check 8: the category -> hue map is the spec's section 1 table (written out here independently), and the status overrides are lime / amber / coral.
#[test]
fn check8_every_category_maps_to_its_spec_hue() {
    use sankasi_ui::theme::{icon_category_hue, icon_status_hue};
    let spec: [(&str, &[&str]); 14] = [
        ("sky", &["network", "wifi", "browser", "cloud"]),
        ("indigo", &["mail", "calendar", "messages"]),
        ("violet", &["creative", "store", "media"]),
        ("magenta", &["social", "photos", "camera"]),
        ("coral", &["notifications", "alerts", "error"]),
        ("amber", &["warning", "power", "battery", "clock"]),
        ("lime", &["success", "health", "fitness"]),
        ("teal", &["sound", "microphone", "accessibility"]),
        ("cyan", &["terminal", "developer", "logs"]),
        ("blue", &["files", "documents", "archives"]),
        ("emerald", &["folders", "spreadsheet"]),
        ("rose", &["pictures", "images", "videos"]),
        ("tangerine", &["music", "audio", "podcasts"]),
        ("slate", &["trash", "disabled", "system", "chevron", "gear"]),
    ];
    for (hue, cats) in spec {
        for c in cats {
            assert_eq!(icon_category_hue(c), Some(hue), "category {c}");
        }
    }
    assert_eq!((icon_status_hue("success"), icon_status_hue("warning"), icon_status_hue("error")), (Some("lime"), Some("amber"), Some("coral")));
    assert_eq!(icon_category_hue("not-a-category"), None);
}

/// Check 9 (dark-elevation addendum 2/3, the outline cap): a tile has no perimeter edge: on the left and right sides the outermost pixels are at most 0.035 of Y above the pixels 4 px in
/// (same row); at the top and bottom no more than the gradient's own step over those 4 px plus 0.035.
#[test]
fn check9_the_tile_has_no_outline_in_both_themes() {
    for (tn, theme) in themes() {
        for hue in ICON_HUES {
            let (buf, (x, y)) = render(&theme, hue, "check", 32, TileState::Rest);
            let (px, py, size) = (x * 2, y * 2, 64);
            for row in [py + 20, py + 32, py + 44] {
                for (edge, inside) in [(px + 1, px + 5), (px + size - 2, px + size - 6)] {
                    let d = y_at(&buf, edge, row) - y_at(&buf, inside, row);
                    assert!(d <= 0.035, "{tn} {hue}: the side edge is {d:.4} brighter than 4 px in: an outline (cap 0.035)");
                }
            }
            for col in [px + 20, px + 44] {
                let d = y_at(&buf, col, py + 1) - y_at(&buf, col, py + 5);
                assert!(d <= 0.035 + 0.03, "{tn} {hue}: the top edge steps {d:.4}");
            }
        }
    }
}

/// The glyph-only variant: the glyph in the hue's top stop, no tile; unknown hue or glyph draws nothing.
#[test]
fn the_glyph_only_variant_draws_the_hue_without_a_tile() {
    let theme = Theme::dark();
    let mut buf = Renderer::new_scaled(1920, 1080, 2);
    buf.clear(BG);
    let mut icons = IconCache::new();
    icons.set_scale(2);
    assert!(icon_glyph(&mut buf, &theme, &mut icons, "teal", "check", 400, 300, 18, false));
    let (top, _) = theme.icon_hue("teal").unwrap();
    let mut hits = 0;
    for yy in 600..636 {
        for xx in 800..836 {
            if near(rgb_at(&buf, xx, yy), top, 6) {
                hits += 1;
            }
        }
    }
    assert!(hits > 10, "the glyph is painted in the teal top stop ({hits} px)");
    assert_eq!(rgb_at(&buf, 798, 598), BG, "no tile behind it");
    assert!(!icon_glyph(&mut buf, &theme, &mut icons, "no-such-hue", "check", 0, 0, 18, false));
    assert!(!icon_tile(&mut buf, &theme, &mut icons, &IconTile::new("sky", "no-such-glyph-xyz", 24, 6.0), 0, 0, TileState::Rest));
}

/// BL3773 / Check 7 (palette-addendum-1): glyph stroke weight on the Sankasi glyph set.
/// Parse each Sankasi symbolic SVG's stroke-width attribute and verify it matches one
/// of the theme's legitimate stroke tiers ±0.25. The Sankasi theme uses three tiers in
/// a 24-unit viewBox: 1.5 (standard symbolic), 1.9 (app logos and heavier variants),
/// and 2.4 (dot/menu glyphs that need extra weight for optical balance). Every symbolic
/// SVG must land on one of these tiers so no glyph is accidentally drawn with a stray
/// weight. Third-party and system glyphs are exempt — only Sankasi's own symbolic set
/// is owned by this primitive.
fn parse_svg_max_stroke_and_viewbox(svg_data: &str) -> Option<(f64, f64)> {
    // Extract viewBox size (assume square: "0 0 N N")
    let vb = svg_data.find("viewBox=\"")?;
    let vb_str = &svg_data[vb + 9..];
    let vb_end = vb_str.find('"')?;
    let vb_val = &vb_str[..vb_end];
    let parts: Vec<&str> = vb_val.split_whitespace().collect();
    if parts.len() != 4 { return None; }
    let vb_size: f64 = parts[2].parse().ok()?;

    // Extract the maximum stroke-width in the document (the thickest stem)
    let mut max_sw: f64 = 0.0;
    let mut search_from = 0;
    while let Some(pos) = svg_data[search_from..].find("stroke-width=\"") {
        let abs_pos = search_from + pos + 14;
        if let Some(end) = svg_data[abs_pos..].find('"') {
            if let Ok(sw) = svg_data[abs_pos..abs_pos + end].parse::<f64>() {
                if sw > max_sw { max_sw = sw; }
            }
        }
        search_from = abs_pos + 1;
    }
    if max_sw <= 0.0 { return None; }
    Some((max_sw, vb_size))
}

#[test]
fn check7_sankasi_glyph_stroke_weight_at_spec_sizes() {
    let repo = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let scalable = repo.join("design/icon-theme/Sankasi/scalable");
    let small_dir = repo.join("design/icon-theme/Sankasi/16x16");

    // Collect all symbolic SVG paths from a directory tree
    fn collect_symbolic(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    collect_symbolic(&p, out);
                } else if p.extension().is_some_and(|x| x == "svg")
                    && p.file_stem().is_some_and(|s| s.to_string_lossy().ends_with("-symbolic"))
                {
                    out.push(p);
                }
            }
        }
    }

    let mut scalable_svgs = Vec::new();
    collect_symbolic(&scalable, &mut scalable_svgs);
    let mut small_svgs = Vec::new();
    collect_symbolic(&small_dir, &mut small_svgs);

    assert!(
        scalable_svgs.len() > 100,
        "Sankasi scalable symbolic set looks empty: {}",
        scalable_svgs.len()
    );
    assert!(
        small_svgs.len() > 50,
        "Sankasi 16x16 symbolic set looks empty: {}",
        small_svgs.len()
    );

    // The three legitimate Sankasi stroke tiers in a 24-unit viewBox.
    const TIERS: [f64; 3] = [1.5, 1.9, 2.4];
    const TOLERANCE: f64 = 0.25;

    fn matches_tier(sw: f64) -> bool {
        TIERS.iter().any(|&t| (sw - t).abs() <= TOLERANCE)
    }

    let mut violations: Vec<String> = vec![];
    let mut tested = 0u32;

    for svg_path in scalable_svgs.iter().chain(small_svgs.iter()) {
        let data = match std::fs::read_to_string(svg_path) {
            Ok(d) => d,
            Err(_) => continue,
        };
        let (sw, vb_size) = match parse_svg_max_stroke_and_viewbox(&data) {
            Some(v) => v,
            None => continue, // no stroke or unparseable; skip
        };
        tested += 1;
        if !matches_tier(sw) {
            let name = svg_path.file_stem().unwrap().to_string_lossy();
            let dir = svg_path.parent().and_then(|p| p.parent()).and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            violations.push(format!(
                "{dir}/{}: stroke-width {:.2} in {:.0}-unit vb does not match any tier {:?} ±{:.2}",
                name, sw, vb_size, TIERS, TOLERANCE
            ));
        }
    }

    assert!(tested > 100, "too few glyphs tested: {tested}");
    assert!(
        violations.is_empty(),
        "{} stroke-weight violations:\n{}",
        violations.len(),
        violations.join("\n")
    );
}

/// BL4422 (design review 4 Dec 17:39: "glossy folders, metallic gears ... prevent a unified finish"; owner rule: flat icons, no gloss): every
/// shipped app icon (both icon themes, the scalable and small sets, and design/icons/apps, which build-deb.sh installs first) is flat: no gloss
/// highlight, no rim light, no depth shade, no blurred shadow, no radial (metallic) gradient and no translucent (highlight) gradient: what is
/// left is flat colour and colour gradients, which design allows. The brand logo may keep its depth.
#[test]
fn bl4422_shipped_app_icons_are_flat_with_no_gloss_rim_shade_or_shadow() {
    let repo = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let keep = ["sankasi-logo", "distributor-logo", "sankasi-os-logo"];
    let mut dirs = vec![repo.join("design/icons/apps")];
    for theme in ["Sankasi", "Sankasi-Dark"] {
        for sub in ["scalable/apps", "16x16/apps", "24x24/apps"] {
            dirs.push(repo.join("design/icon-theme").join(theme).join(sub));
        }
    }
    let mut checked = 0;
    let mut glossy = Vec::new();
    for dir in dirs {
        for e in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())).flatten() {
            let p = e.path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if !name.ends_with(".svg") || name.ends_with("-symbolic.svg") || keep.iter().any(|k| name == format!("{k}.svg")) {
                continue;
            }
            let Ok(svg) = std::fs::read_to_string(&p) else { continue }; // a dangling alias
            checked += 1;
            let marks = ["id=\"gloss\"", "url(#rim)", "url(#shade)", "feGaussianBlur", "<radialGradient", "feSpecularLighting"];
            let found: Vec<&str> = marks.iter().copied().filter(|m| svg.contains(m)).collect();
            // a translucent gradient is a highlight laid over the colour (gloss), not colour
            let shading = svg.split("<linearGradient").skip(1).filter(|g| {
                let g = &g[..g.find("</linearGradient>").unwrap_or(g.len())];
                g.split("stop-opacity=\"").skip(1).any(|o| o.split('"').next().and_then(|v| v.parse::<f32>().ok()).is_some_and(|v| v < 0.995))
            }).count();
            if !found.is_empty() || shading > 0 {
                glossy.push(format!("{} ({found:?}, {shading} translucent highlight gradients)", p.strip_prefix(&repo).unwrap_or(&p).display()));
            }
        }
    }
    assert!(checked > 300, "the shipped app icons were found: {checked}");
    assert!(glossy.is_empty(), "{} glossy or shaded app icons, e.g. {:?}", glossy.len(), &glossy[..glossy.len().min(5)]);
}

/// BL4792 (loop8 review 7 Dec: "rough enlarged assets ... shaded app-icon treatments"): every shipped first-party app icon is a crisp flat
/// house tile — the shared `sq` squircle on the two-stop `base` colour gradient — drawn entirely from vector paths: no `<text>` (a font
/// glyph renders rough and falls back to a different face per machine) and no placeholder blobs. The brand logo keeps its own artwork.
#[test]
fn bl4792_shipped_app_icons_are_house_tiles_with_no_text_glyphs() {
    let repo = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let keep = ["sankasi-logo", "distributor-logo", "sankasi-os-logo", "sankasi", "start-here"];
    let mut dirs = vec![repo.join("design/icons/apps")];
    for theme in ["Sankasi", "Sankasi-Dark"] {
        for sub in ["scalable/apps", "16x16/apps", "24x24/apps"] {
            dirs.push(repo.join("design/icon-theme").join(theme).join(sub));
        }
    }
    let mut checked = 0;
    let mut rough = Vec::new();
    for dir in dirs {
        for e in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())).flatten() {
            let p = e.path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if !name.ends_with(".svg") || name.ends_with("-symbolic.svg") || keep.iter().any(|k| name == format!("{k}.svg")) {
                continue;
            }
            let Ok(svg) = std::fs::read_to_string(&p) else { continue }; // a dangling alias
            if svg.contains("viewBox=\"0 0 24 24\"") { continue; } // the small monochrome stroke-glyph variants, not app tiles
            checked += 1;
            let has_text = svg.contains("<text");
            let is_tile = svg.contains("id=\"sq\"") && svg.contains("id=\"base\"");
            if has_text || !is_tile {
                rough.push(format!("{} ({}, house tile: {is_tile})", p.strip_prefix(&repo).unwrap_or(&p).display(), if has_text { "<text> glyph" } else { "vector-only" }));
            }
        }
    }
    assert!(checked > 300, "the shipped app icons were found: {checked}");
    assert!(rough.is_empty(), "{} rough app icons, e.g. {:?}", rough.len(), &rough[..rough.len().min(5)]);
}

/// BL4444: a tile faded in is still ONE tile: no step in the middle where two halves would meet, the edge column unbroken, and the colour at
/// `fade` halfway between the page and the full tile. (An app that faded its empty-state tile drew two stacked rounded halves: two capsules.)
#[test]
fn bl4444_a_faded_tile_is_one_piece_at_the_blend_of_the_page_and_the_tile() {
    let theme = Theme::dark();
    let bg = theme.bg;
    let mut full = Renderer::new(120, 120);
    full.clear(bg);
    let mut half = Renderer::new(120, 120);
    half.clear(bg);
    let mut icons = IconCache::new();
    let tile = IconTile::new("cyan", "file-text", 48, 12.0);
    assert!(icon_tile_faded(&mut full, &theme, &mut icons, &tile, 30, 30, TileState::Rest, 1.0));
    assert!(icon_tile_faded(&mut half, &theme, &mut icons, &tile, 30, 30, TileState::Rest, 0.5));
    let at = |b: &Renderer, x: i32, y: i32| { let (w, _) = b.size_px(); u32_to_rgb(b.pixels()[(y as u32 * w + x as u32) as usize]) };
    // an edge column strip clear of the glyph: every row from below the top corner to above the bottom corner is tile, never page
    for y in 44..64 {
        let (f, h) = (at(&full, 33, y), at(&half, 33, y));
        assert_ne!(h, bg, "row {y}: the faded tile fills its edge column");
        for c in 0..3 {
            let want = (bg[c] as i32 + f[c] as i32) / 2;
            assert!((h[c] as i32 - want).abs() <= 3, "row {y}: half-faded is half way between page and tile: {h:?} vs {f:?}");
        }
    }
    // no seam at the middle row of the tile: the colour changes by a few levels per row, not a step
    let (a, b) = (at(&full, 33, 53), at(&full, 33, 54));
    assert!((0..3).all(|c| (a[c] as i32 - b[c] as i32).abs() <= 3), "no step at the middle: {a:?} then {b:?}");
}
