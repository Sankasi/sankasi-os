//! BL10045: every page draws in both themes at the sizes of real screens; one accent button each; the card's geometry.
use super::render_all::{file_name, parse, render, render_state, run, sample, Options};
use super::*;

const SIZES: [((u32, u32), f32); 4] = [((1920, 1080), 1.0), ((1280, 800), 1.0), ((2560, 1600), 1.0), ((2560, 1600), 2.0)];

fn opts(dark: bool, size: (u32, u32), scale: f32) -> Options {
    Options { dir: "unused".into(), dark, size, scale }
}

fn args(s: &str) -> Vec<String> {
    s.split_whitespace().map(String::from).collect()
}

#[test]
fn the_command_line_is_read() {
    assert_eq!(parse(&args("sankasi-installer --dry-run")), None);
    let o = parse(&args("sankasi-installer --render-all out --theme light --size 1280x800")).unwrap().unwrap();
    assert_eq!(o, Options { dir: "out".into(), dark: false, size: (1280, 800), scale: 1.0 });
    assert_eq!(parse(&args("x --render-all out --size 2560x1600@2")).unwrap().unwrap().scale, 2.0);
    for bad in ["x --render-all", "x --render-all --theme dark", "x --render-all out --theme blue", "x --render-all out --size big", "x --render-all out --size 10x10"] {
        assert!(parse(&args(bad)).unwrap().is_err(), "{bad}");
    }
}

#[test]
fn every_page_is_written_as_a_png() {
    let dir = std::env::temp_dir().join(format!("bl10045-{}", std::process::id()));
    let files = run(&Options { dir: dir.clone(), dark: true, size: (1280, 800), scale: 1.0 }).unwrap();
    let names: Vec<String> = files.iter().map(|f| f.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(
        names,
        ["01-welcome.png", "02-keyboard-region.png", "03-wifi.png", "04-where-to-install.png", "04b-manual-partition.png", "04c-partition-edit.png", "05-review.png", "06-create-account.png", "06b-choose-look.png", "06c-avatar-picker.png", "07-installing.png", "08-done.png"]
    );
    for f in &files {
        let (w, h, _) = pages::decode_rgb(&std::fs::read(f).unwrap()).unwrap();
        assert_eq!((w, h), (1280, 800));
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// The pixels of `r` that are exactly `c`.
fn count(buf: &Renderer, r: Rect, c: Rgb) -> usize {
    let w = buf.size_px().0 as i32;
    let want = (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32;
    (r.1..r.1 + r.3).flat_map(|y| (r.0..r.0 + r.2).map(move |x| (y * w + x) as usize)).filter(|i| buf.pixels()[*i] & 0xFF_FFFF == want).count()
}

#[test]
fn the_card_is_solid_white_or_1e1e1e_in_the_middle_of_the_window() {
    for (dark, c) in [(true, [0x1E, 0x1E, 0x1E]), (false, [0xFF, 0xFF, 0xFF])] {
        for p in Page::ALL.into_iter().filter(|p| *p != Page::Network) {
            let buf = render(p, &opts(dark, (1920, 1080), 1.0));
            let g = geometry(1920, 1080);
            assert_eq!(g.card, (550, 250, 820, 580));
            // the left margin, from the header to the bar, is the card and nothing else
            let strip = (g.card.0 + 2, g.card.1 + 20, MARGIN - 8, CARD_H - 40);
            assert_eq!(count(&buf, strip, c), (strip.2 * strip.3) as usize, "{p:?} dark={dark}");
        }
    }
}

#[test]
fn one_accent_button_a_page_and_none_while_installing() {
    for dark in [true, false] {
        for p in Page::ALL {
            let buf = render(p, &opts(dark, (1920, 1080), 1.0));
            let t = card_theme(&if dark { Theme::dark() } else { Theme::light() });
            let g = geometry(1920, 1080);
            let filled = |r: Rect| count(&buf, r, t.accent) > (r.2 * r.3 / 2) as usize;
            // the Wi-Fi picture has its sheet open: the accent button is on the sheet
            assert_eq!(filled(g.primary), p != Page::Installing && p != Page::Network, "{p:?}");
            assert!(!filled(g.back), "{p:?}: Back is quiet");
            let labels = interact::labels();
            assert_eq!(labels.iter().filter(|l| *l == "accent-button").count(), (p != Page::Installing) as usize, "{p:?}");
        }
    }
}

#[test]
fn title_buttons_and_the_step_keep_their_places() {
    for ((w, h), k) in SIZES {
        let (lw, lh) = ((w as f32 / k) as i32, (h as f32 / k) as i32);
        for p in Page::ALL {
            let g = geometry_of(p, lw, lh);
            let (x, y, cw, ch) = g.card;
            assert_eq!((cw, ch), (820, 580));
            assert!((x * 2 + cw - lw).abs() <= 1 && (y * 2 + ch - lh).abs() <= 1, "the card is centred");
            assert_eq!(g.glyph.0 * 2 + g.glyph.2, x * 2 + cw, "the glyph is centred");
            assert!(g.glyph.1 + g.glyph.3 <= g.title.0 && g.title.0 + g.title.1 <= g.subtitle.0 && g.subtitle.0 + g.subtitle.1 < g.body.1);
            assert!(g.body.1 + g.body.3 < g.primary.1, "the task ends above the bar");
            assert_eq!(g.back.0, x + MARGIN);
            assert_eq!(g.primary.0 + g.primary.2, x + cw - MARGIN);
            assert_eq!(g.back.1, g.primary.1);
            assert_eq!(g.step_y, g.back.1 + BUTTON_H / 2);
        }
    }
}

#[test]
fn every_target_is_at_least_32_pt_and_inside_the_window() {
    for ((w, h), k) in SIZES {
        for p in Page::ALL {
            render(p, &opts(true, (w, h), k));
            for ((x, y, tw, th), hit) in interact::all_hits() {
                assert!(tw >= 32 && th >= 32, "{p:?}: {hit:?} is {tw} x {th}");
                assert!(x >= 0 && y >= 0 && x + tw as i32 <= (w as f32 / k) as i32 && y + th as i32 <= (h as f32 / k) as i32, "{p:?}: {hit:?}");
            }
        }
    }
}

#[test]
fn no_device_path_in_a_title_and_no_capitals() {
    for p in Page::ALL {
        render(p, &opts(true, (1920, 1080), 1.0));
        for l in interact::labels() {
            assert!(l.starts_with("UTC") || !(l.len() > 4 && l.chars().any(|c| c.is_alphabetic()) && l == l.to_uppercase()), "{p:?}: {l}");
            assert!(!l.contains("/dev/") || l.starts_with("/dev/"), "{p:?}: a path inside a sentence: {l}");
        }
    }
}

#[test]
fn the_destructive_words_are_red_and_name_what_is_lost() {
    let s = sample(Page::Review);
    let (words, destroys) = pages::consequence(&s);
    assert!(destroys && words.contains("Windows 11") && words.contains("cannot be undone"));
    let (words, destroys) = pages::consequence(&sample(Page::Disk));
    assert!(!destroys && words.contains("your files stay"));
    let buf = render(Page::Review, &opts(false, (1920, 1080), 1.0));
    let g = geometry(1920, 1080);
    assert!(count(&buf, (g.body.0, g.body.1, g.body.2, 76), red(&card_theme(&Theme::light()))) > 20);
}

#[test]
fn the_passphrase_sheet_takes_the_accent_button_and_the_clicks() {
    let mut s = sample(Page::Review);
    s.encrypt = true;
    s.step = Step::LuksPassphrase;
    s.luks_passphrase.clear();
    s.luks_passphrase_confirm.clear();
    let mut buf = Renderer::new(1920, 1080);
    draw(&mut buf, &Theme::dark(), &s);
    assert_eq!(interact::labels().iter().filter(|l| *l == "accent-button").count(), 1);
    let hits = interact::all_hits();
    assert!(!hits.iter().any(|(_, h)| matches!(h, Hit::GoTo(_) | Hit::ToggleEncrypt)), "the page under the sheet does not answer");
    assert!(!hits.iter().any(|(_, h)| *h == Hit::Next), "nothing typed: the button is off");
    s.luks_passphrase = "correct horse".into();
    s.luks_passphrase_confirm = "correct horse".into();
    draw(&mut buf, &Theme::dark(), &s);
    assert!(interact::all_hits().iter().any(|(_, h)| *h == Hit::Next));
}

#[test]
fn sizes_and_times_read_as_people_say_them() {
    assert_eq!(pages::size_words(512_110_190_592), "512 GB");
    assert_eq!(pages::size_words(1_000_204_886_016), "1 TB");
    assert_eq!(pages::size_words(209_715_200), "210 MB");
    assert_eq!(pages::size_words(1_500_000_000_000), "1.5 TB");
    assert_eq!(pages::remaining(Some(372)), "About 6 minutes remaining");
    assert_eq!(pages::remaining(Some(70)), "About a minute remaining");
    assert_eq!(pages::remaining(Some(20)), "Less than a minute remaining");
    assert_eq!(file_name(Page::Done), "08-done.png");
    assert_eq!((pages::feature_at(0), pages::feature_at(pages::FEATURE_MS), pages::feature_at(2 * pages::FEATURE_MS)), (0, 1, 0));
}

#[test]
fn the_steps_are_counted_on_the_way_this_install_takes() {
    let mut s = sample(Page::Disk);
    assert_eq!(step_number(Page::Disk, &s), Some((4, 8)));
    s.wifi_skipped = true;
    assert_eq!((step_number(Page::Disk, &s), step_number(Page::Installing, &s), step_number(Page::Done, &s)), (Some((3, 7)), Some((7, 7)), None));
    render(Page::Review, &opts(true, (1920, 1080), 1.0));
    assert!(interact::labels().iter().any(|l| l == "Step 7 of 8") && interact::labels().iter().any(|l| l == "Install"));
}

#[test]
fn auto_is_light_from_seven_to_seven() {
    assert_eq!((0..24).filter(|h| !Look::Auto.dark(*h)).collect::<Vec<_>>(), (7..19).collect::<Vec<_>>());
    assert!(Look::Dark.dark(12) && !Look::Light.dark(0));
    assert_eq!(sample(Page::Look).look, Look::Auto);
}

#[test]
fn picking_a_look_and_a_monogram() {
    let mut s = sample(Page::Look);
    s.apply_hit(Hit::Look(1));
    assert_eq!(s.look, Look::Dark);
    for (name, want) in [("Ann Lee", "AL"), ("ann", "A"), ("Maria del Mar Ruiz", "MR"), ("Ann (Work)", "AW"), ("  ", "")] {
        assert_eq!(sankasi_toolkit::login_mac::initials(name), want, "{name}");
    }
}

#[test]
fn the_space_next_to_the_other_system_is_what_is_really_free() {
    let mut s = sample(Page::Disk);
    let (least, most, measured) = pages::space_limits(&s).unwrap();
    assert!(measured && least >= 20 << 30);
    assert_eq!(most, (476u64 << 30) - 148_000_000_000 - (1 << 30));
    assert_eq!(pages::disk_error(&s), None);
    s.alongside_resize_bytes = 100 << 30;
    assert!(pages::disk_error(&s).unwrap().starts_with("At most"), "less than its files need");
    s.alongside_resize_bytes = 470 << 30;
    assert!(pages::disk_error(&s).unwrap().starts_with("Sankasi needs"));
}

#[test]
fn the_partition_screens_answer_and_warn() {
    let o = opts(false, (1920, 1080), 1.0);
    let mut s = render_all::sample_extra("04b-manual-partition", Page::Disk);
    render_state(&s, &o);
    let hits = || interact::all_hits().into_iter().map(|h| h.1).collect::<Vec<_>>();
    for h in [Hit::PartAdd, Hit::PartRemove, Hit::PartEdit, Hit::Next, Hit::Back] {
        assert!(hits().contains(&h), "{h:?}");
    }
    // deleting Windows says what is lost, and that it is red
    s.apply_hit(Hit::PartSlot(2));
    s.apply_hit(Hit::PartRemove);
    render_state(&s, &o);
    assert!(interact::labels().iter().any(|l| l.contains("Installing erases Windows 11 (250 GB)")));
    // the sheet takes the clicks, and its menu takes them from the sheet
    s.apply_hit(Hit::PartAdd);
    render_state(&s, &o);
    assert!(hits().contains(&Hit::SheetOk) && !hits().contains(&Hit::Next));
    s.apply_hit(Hit::PartPopup(0));
    render_state(&s, &o);
    assert!(hits().contains(&Hit::PartUse(1)) && !hits().contains(&Hit::SheetOk));
    s.apply_hit(Hit::PartUse(0));
    assert_eq!(s.plan.as_ref().unwrap().sheet.as_ref().unwrap().popup, None);
    s.apply_hit(Hit::SheetCancel);
    assert!(s.plan.as_ref().unwrap().sheet.is_none());
}

#[test]
fn the_bar_shows_every_part_and_fills_its_width() {
    let w = manual::widths(&[209_715_200, 16_777_216, 250_000_000_000, 734_003_200, 261_000_000_000], 756);
    assert_eq!(w.iter().sum::<i32>(), 756);
    assert!(w.iter().all(|x| *x >= 12) && w[4] > w[3]);
}
