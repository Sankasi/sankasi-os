//! BL9859 (tray-popover/sound, P0): the volume popover after macOS Tahoe's Sound menu: a 300 px glass panel with 12 px padding,
//! a compact "Sound" header, a full-width output slider, an inset separator, an Output section of 26 px device rows (16 px
//! icon, name, a trailing checkmark on the selected device), another separator and a Sound Settings… footer. With no output
//! device the slider is disabled and the section is one compact "No output devices" row whose Retry is a small secondary
//! capsule inside the panel. It replaces the 280 px panel whose empty-state card left a large empty area and clipped its
//! Sound Settings button (04-bar-volume.png).
//!
//! One layout drives the painting, the click targets, the accessibility rows and the surface size.

use crate::popover_data::Row;

pub const W: u32 = 300;
pub const PAD: f32 = crate::wifi_menu::PAD;
pub const HILITE_INSET: f32 = crate::wifi_menu::HILITE_INSET;
pub const TOP: f32 = crate::wifi_menu::TOP;
pub const BOTTOM: f32 = crate::wifi_menu::BOTTOM;
pub const HEADER_H: f32 = crate::wifi_menu::HEADER_H;
/// The slider's row; its track is the shared Control Centre capsule centred in it.
pub const SLIDER_H: f32 = 32.0;
/// BL5609 (loop #115, defect/04-bar-volume "The thick white slider lacks an obvious thumb and resembles a progress bar. This
/// third slider treatment weakens consistency"): the track is the Control Centre's own glass slider — the 22 px trough
/// `draw::draw_cc_glass_slider` paints, with its accent fill and white bead thumb — so the top bar's two volume sliders
/// (Control Centre and this menu) are the SAME treatment, and the menu's has the obvious thumb the knobless white capsule
/// (BL10032's treatment, loop #115's complaint) did not have.
pub const TRACK_H: f32 = 22.0;
/// BL5609: the speaker's own 24 px column at the track's left, as Control Centre's volume row has (its `ICON_COL_W`): the
/// glyph stands beside the capsule in the row's ink instead of inside its round end, where a white glyph on a white fill
/// (BL9917) or a dark one on an empty track had no surface to read against.
pub const ICON_COL: f32 = 24.0;
/// The gap between that column and the capsule.
pub const ICON_GAP: f32 = 8.0;
pub const SECTION_H: f32 = crate::wifi_menu::SECTION_H;
pub const SEP_H: f32 = crate::wifi_menu::SEP_H;
/// A device row (and the no-device row).
pub const ROW_H: f32 = 26.0;
pub const FOOTER_H: f32 = crate::wifi_menu::MENU_ROW_H;
pub const GLYPH: f32 = 16.0;
/// The no-device row's Retry capsule (w, h).
pub const RETRY: (f32, f32) = (56.0, 20.0);
pub const NO_DEVICES: &str = "No output devices";
pub const FOOTER: &str = "Sound Settings\u{2026}";

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub header: Row,
    pub slider: Row,
    pub output_label: f32,
    /// One row per device; with none, the single "No output devices" row.
    pub devices: Vec<Row>,
    pub empty: bool,
    pub seps: Vec<f32>,
    pub footer: Row,
    pub height: u32,
}

/// The layout for `devices` output devices.
pub fn layout(devices: usize) -> Layout {
    let header = Row { top: TOP, h: HEADER_H };
    let slider = Row { top: header.top + header.h, h: SLIDER_H };
    let mut y = slider.top + slider.h;
    let mut seps = vec![y];
    y += SEP_H;
    let output_label = y;
    y += SECTION_H;
    let n = devices.max(1);
    let rows: Vec<Row> = (0..n).map(|i| Row { top: y + i as f32 * ROW_H, h: ROW_H }).collect();
    y += n as f32 * ROW_H;
    seps.push(y);
    y += SEP_H;
    let footer = Row { top: y, h: FOOTER_H };
    y += FOOTER_H + BOTTOM;
    Layout { header, slider, output_label, devices: rows, empty: devices == 0, seps, footer, height: y.ceil() as u32 }
}

/// The content box the header, the slider and the rows share: the panel's padding plus the painter's 2 px inset.
pub fn content_x() -> f32 {
    PAD + 2.0
}

/// The speaker column's centre x, on the capsule's centre line.
pub fn icon_cx() -> f32 {
    content_x() + ICON_COL / 2.0
}

/// The slider's track, as the shared volume geometry the click and drag use: from after the speaker column to the content
/// box's right edge (BL5609: the Control Centre row's column + gap + track, so a click maps to the same level the painter
/// shows).
pub fn track(lay: &Layout) -> crate::volume_slider::VolumeTrack {
    let x = content_x() + ICON_COL + ICON_GAP;
    crate::volume_slider::VolumeTrack {
        row_top: lay.slider.top,
        row_h: lay.slider.h,
        x,
        w: W as f32 - content_x() - x,
    }
}

/// The track capsule (x, y, w, h).
pub fn track_rect(lay: &Layout) -> (f32, f32, f32, f32) {
    let t = track(lay);
    (t.x, lay.slider.top + (lay.slider.h - TRACK_H) / 2.0, t.w, TRACK_H)
}

/// The no-device row's Retry capsule (x, y, w, h), inside the panel's right padding.
pub fn retry_rect(lay: &Layout) -> Option<(f32, f32, f32, f32)> {
    let r = lay.empty.then(|| lay.devices[0])?;
    Some((W as f32 - PAD - RETRY.0, r.top + (r.h - RETRY.1) / 2.0, RETRY.0, RETRY.1))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Slider,
    Device(usize),
    Retry,
    Footer,
}

/// What a pointer at popup-local (x, y) is on.
pub fn item_at(lay: &Layout, x: f32, y: f32) -> Option<Item> {
    if x < HILITE_INSET || x >= W as f32 - HILITE_INSET {
        return None;
    }
    if !lay.empty && track(lay).contains(x, y) {
        return Some(Item::Slider);
    }
    if let Some((rx, ry, rw, rh)) = retry_rect(lay) {
        // a few px of slack around the small capsule
        if x >= rx - 4.0 && x < rx + rw + 4.0 && y >= ry - 3.0 && y < ry + rh + 3.0 {
            return Some(Item::Retry);
        }
    }
    if !lay.empty {
        if let Some(i) = lay.devices.iter().position(|r| r.contains(y)) {
            return Some(Item::Device(i));
        }
    }
    lay.footer.contains(y).then_some(Item::Footer)
}

/// The row's name, as Tahoe words it: the built-in analog output is "Speakers" (or "Headphones" when PipeWire says the jack
/// is in use), every other device keeps its own name ("LG HDR 4K", a USB headset). Two analog outputs keep their names.
pub fn device_label(sink: &crate::dbus::AudioSink, sinks: &[crate::dbus::AudioSink]) -> String {
    let analog = |s: &crate::dbus::AudioSink| s.name.contains("Analog") && !s.usb;
    if analog(sink) && sinks.iter().filter(|s| analog(s)).count() == 1 {
        return match sink.kind {
            crate::audio_devices::Kind::Headphone => "Headphones".into(),
            _ => "Speakers".into(),
        };
    }
    plain_name(&sink.name)
}

/// BL5609 (loop #115, defect/04-bar-volume "Device labels truncate identifying information"): the controller boilerplate a
/// sink's ALSA/PipeWire name carries — "High Definition Audio Controller", "Audio Controller", the "Digital Stereo" /
/// "Analog Stereo" channel descriptor — is noise to a person; the identifying parts are the device itself ("Built-in
/// Audio", "TU106") and the profile in brackets ("(HDMI)", "(IEC958)"). Strip the boilerplate so the name fits the row
/// whole instead of being elided: "TU106 High Definition Audio Controller Digital Stereo (HDMI)" reads "TU106 (HDMI)".
/// A name the strip would empty is left as it is.
fn plain_name(name: &str) -> String {
    const BOILERPLATE: [&str; 5] = [
        "High Definition Audio Controller",
        "HD Audio Controller",
        "Audio Controller",
        "Digital Stereo",
        "Analog Stereo",
    ];
    let mut s = name.to_string();
    for b in BOILERPLATE {
        // only strip when something identifying stands on its own afterwards
        let stripped = s.replace(b, " ");
        if stripped.split_whitespace().count() > 0 && stripped != name && !stripped.trim().is_empty() {
            s = stripped;
        }
    }
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() { name.to_string() } else { s }
}

/// BL5609 (loop #90, defect/04-bar-volume "Technical device names truncate before their distinguishing details"): a sink's
/// name fitted to the row's width. The audio stack appends the profile in brackets — "Built-in Audio Digital Stereo
/// (IEC958)", "TU106 High Definition Audio Controller Digital Stereo (HDMI)" — and a tail ellipsis cut exactly there, which
/// is the part that tells two devices apart. So the bracketed detail is kept whole and the head in front of it is elided in
/// its middle; a name with no bracket is elided in the middle the same way.
pub fn fit_name(label: &str, width: f32, measure: &mut dyn FnMut(&str) -> f32) -> String {
    if measure(label) <= width {
        return label.to_string();
    }
    if let Some(i) = label.rfind('(') {
        let head = label[..i].trim_end();
        let tail = label[i..].trim();
        if !head.is_empty() && !tail.is_empty() && measure(tail) <= width {
            let head_w = width - measure(tail) - measure(" ");
            let head = elide_middle(head, head_w.max(0.0), measure);
            return format!("{head} {tail}");
        }
    }
    elide_middle(label, width.max(0.0), measure)
}

/// `s` shortened to `width` by dropping its middle and leaving one ellipsis, on word boundaries: the split nearest the
/// middle whose two halves both fit wins, so a name reads "Radeon High… Digital Stereo", never half a word. With no split
/// that fits, the longest whole-word head that fits stands with the ellipsis.
fn elide_middle(s: &str, width: f32, measure: &mut dyn FnMut(&str) -> f32) -> String {
    let ell = "\u{2026}";
    let (ew, gap) = (measure(ell), measure(" "));
    let words: Vec<&str> = s.split(' ').filter(|w| !w.is_empty()).collect();
    // the most whole words that fit either side of the ellipsis, and of those the most balanced split
    let mut best: Option<(usize, usize, String)> = None;
    for i in 1..words.len() {
        let head = words[..i].join(" ");
        let hw = measure(&head);
        if hw + ew > width {
            break;
        }
        for j in (1..=words.len() - i).rev() {
            let tail = words[words.len() - j..].join(" ");
            let w = hw + ew + gap + measure(&tail);
            if w > width {
                continue;
            }
            let better = match best.as_ref() {
                None => true,
                Some((bk, bj, _)) => (i + j, i.abs_diff(j)) > (*bk + *bj, bk.abs_diff(*bj)),
            };
            if better {
                best = Some((i, j, format!("{head}{ell} {tail}")));
            }
            break;
        }
    }
    if let Some((_, _, c)) = best {
        return c;
    }
    // nothing splits: the longest whole-word head that fits, with the ellipsis after it
    let mut head = String::new();
    for (n, w) in words.iter().enumerate() {
        let cand = if head.is_empty() { (*w).to_string() } else { format!("{head} {w}") };
        if measure(&cand) + ew > width {
            if n == 0 {
                return ell.to_string();
            }
            break;
        }
        head = cand;
    }
    format!("{head}{ell}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Tahoe Sound menu: a 300 px panel, 12 px padding, a compact header, a full-width slider, 26 px device rows, inset
    /// separators and the footer; the height follows the rows.
    #[test]
    fn bl9859_layout_follows_the_tahoe_sound_menu() {
        let lay = layout(3);
        assert_eq!(W, 300);
        assert_eq!(PAD, 12.0);
        assert_eq!(lay.header.h, 28.0);
        // BL5609: the speaker's column, then the gap, then the capsule to the content box's right edge
        let t = track(&lay);
        assert_eq!(t.x, content_x() + ICON_COL + ICON_GAP, "the capsule starts after the speaker column");
        assert_eq!(t.x + t.w, W as f32 - content_x(), "the capsule ends at the content box");
        assert_eq!(TRACK_H, 22.0, "the Control Centre glass slider's own trough height");
        assert_eq!(lay.devices.len(), 3);
        assert!(lay.devices.iter().all(|r| (24.0..=28.0).contains(&r.h)));
        assert_eq!(lay.seps.len(), 2);
        assert_eq!(lay.seps[1] + SEP_H, lay.footer.top, "a separator above Sound Settings…");
        assert_eq!(lay.height as f32, lay.footer.top + lay.footer.h + BOTTOM);
        assert_eq!(layout(4).height - layout(3).height, ROW_H as u32, "one row per device");
        assert_eq!(item_at(&lay, 150.0, lay.devices[1].top + 10.0), Some(Item::Device(1)));
        assert_eq!(item_at(&lay, 150.0, lay.footer.top + 10.0), Some(Item::Footer));
        assert_eq!(item_at(&lay, 150.0, lay.slider.top + 16.0), Some(Item::Slider));
        assert_eq!(item_at(&lay, 2.0, lay.footer.top + 10.0), None, "outside the contained highlight");
        // the footer stays on screen at every supported scale: even six devices fit the smallest work area (600 logical px,
        // a 1280x800 panel at 1.33) with no clamp, so nothing scrolls the footer away
        for out_h in [600.0f32, 800.0, 1080.0] {
            assert!(layout(6).height as f32 <= crate::control_center::max_panel_height(out_h), "{out_h}");
        }
    }

    /// No output device: one compact row (not a card), the slider off, Retry a small capsule wholly inside the panel, and the
    /// footer still there.
    #[test]
    fn bl9859_no_devices_is_one_compact_row_with_retry_inside() {
        let lay = layout(0);
        assert!(lay.empty);
        assert_eq!(lay.devices.len(), 1);
        let (rx, ry, rw, rh) = retry_rect(&lay).unwrap();
        assert!(rx >= PAD && rx + rw <= W as f32 - PAD + 0.01, "Retry inside the padding");
        assert!(ry >= lay.devices[0].top && ry + rh <= lay.devices[0].top + lay.devices[0].h);
        assert_eq!(item_at(&lay, rx + 10.0, ry + 10.0), Some(Item::Retry));
        assert_eq!(item_at(&lay, 150.0, lay.slider.top + 16.0), None, "the slider is disabled");
        assert_eq!(item_at(&lay, 150.0, lay.footer.top + 10.0), Some(Item::Footer));
        assert!(lay.height < 220, "compact: {}", lay.height);
        assert!(retry_rect(&layout(1)).is_none());
    }

    /// Tahoe's device names: the one built-in analog output reads "Speakers" (or "Headphones"); HDMI, USB and Bluetooth
    /// devices keep their own name with the controller boilerplate stripped (BL5609, loop #115).
    #[test]
    fn bl9859_device_rows_use_plain_names() {
        use crate::audio_devices::Kind;
        let sink = |name: &str, kind: Kind, usb: bool| crate::dbus::AudioSink { id: "1".into(), name: name.into(), kind, usb, ..Default::default() };
        let speaker = sink("Ryzen HD Audio Controller Analog Stereo", Kind::Speaker, false);
        let jack = sink("Ryzen HD Audio Controller Analog Stereo", Kind::Headphone, false);
        let hdmi = sink("Radeon High Definition Audio Controller Digital Stereo (HDMI)", Kind::Display, false);
        let usb = sink("USB Audio Analog Stereo", Kind::Headphone, true);
        let all = [speaker.clone(), hdmi.clone(), usb.clone()];
        assert_eq!(device_label(&speaker, &all), "Speakers");
        assert_eq!(device_label(&jack, std::slice::from_ref(&jack)), "Headphones");
        // BL5609: the identifying parts stand — the device and the profile — without the controller boilerplate
        assert_eq!(device_label(&hdmi, &all), "Radeon (HDMI)");
        assert_eq!(device_label(&usb, &all), "USB Audio");
        let two = [speaker.clone(), sink("Other Analog Stereo", Kind::Speaker, false)];
        assert_eq!(device_label(&two[0], &two), plain_name(&speaker.name), "two analog outputs keep their (plain) names");
    }

    /// BL5609 (loop #115): the boilerplate strip keeps every identifying part and never empties a name.
    #[test]
    fn bl5609_loop115_the_name_keeps_what_identifies_it() {
        let sink = |name: &str| crate::dbus::AudioSink { id: "1".into(), name: name.into(), ..Default::default() };
        // the two names the loop #115 capture showed, with their brackets gone from the ellipsis
        assert_eq!(device_label(&sink("Built-in Audio Digital Stereo (IEC958)"), &[sink("x")]), "Built-in Audio (IEC958)");
        assert_eq!(device_label(&sink("TU106 High Definition Audio Controller Digital Stereo (HDMI)"), &[sink("x")]), "TU106 (HDMI)");
        // a name that is nothing but boilerplate is left whole rather than emptied
        assert_eq!(plain_name("Analog Stereo"), "Analog Stereo");
        // and the plain names still read as before
        let lg = sink("LG HDR 4K");
        assert_eq!(device_label(&lg, &[lg.clone()]), "LG HDR 4K");
    }

    /// The shipped painter: the checkmark on the selected device only, a speaker in the slider, a contained hover highlight;
    /// with no device the Retry capsule is painted inside the panel and the footer is still there.
    #[test]
    fn bl9859_the_painter_draws_the_tahoe_sound_menu() {
        use crate::audio_devices::Kind;
        let theme = sankasi_ui::theme::Theme::dark();
        let scale = 2.0f32;
        let bg = [24u8, 26, 34];
        let sinks = vec![
            crate::dbus::AudioSink { id: "1".into(), name: "Ryzen Analog Stereo".into(), is_default: true, ..Default::default() },
            crate::dbus::AudioSink { id: "2".into(), name: "LG HDR 4K".into(), kind: Kind::Display, ..Default::default() },
        ];
        let render = |sinks: &[crate::dbus::AudioSink], pointer: Option<(f32, f32)>| {
            let lay = layout(sinks.len());
            let mut pm = tiny_skia::Pixmap::new((W as f32 * scale) as u32, (lay.height as f32 * scale) as u32).unwrap();
            pm.fill(tiny_skia::Color::from_rgba8(bg[0], bg[1], bg[2], 255));
            let mut text = crate::text::TextRenderer::new(13.0);
            let p = crate::draw::SoundMenuPaint { lay: &lay, sinks, level: 60, muted: false, typed: None, checking: false, pointer };
            crate::draw::paint_sound_menu(&mut pm, &mut text, &theme, &p, scale);
            (pm, lay)
        };
        let px = |pm: &tiny_skia::Pixmap, x: f32, y: f32| { let c = pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap().demultiply(); [c.red(), c.green(), c.blue()] };
        let ink = |pm: &tiny_skia::Pixmap, x0: f32, r: Row| (0..14).flat_map(|dx| (6..20).map(move |dy| (dx, dy)))
            .filter(|(dx, dy)| px(pm, x0 + *dx as f32, r.top + *dy as f32) != bg).count();
        let (pm, lay) = render(&sinks, None);
        let check_x = W as f32 - PAD - 16.0;
        assert!(ink(&pm, check_x, lay.devices[0]) > 8, "the selected device is checked");
        assert_eq!(ink(&pm, check_x, lay.devices[1]), 0, "the other is not");
        assert!(ink(&pm, PAD + 2.0, lay.devices[1]) > 8, "each row has its 16 px icon");
        // BL5609: the speaker stands in its own column left of the capsule, in the row's ink; the capsule is the shared
        // Control Centre one, 28 px tall
        let (tx, ty, _, th) = track_rect(&lay);
        assert_eq!(th, TRACK_H, "the shared Control Centre capsule height");
        let cx = icon_cx();
        let glyph_ink = (0..16).flat_map(|dx| (-8..8).map(move |dy| (dx, dy)))
            .filter(|(dx, dy)| {
                let c = px(&pm, cx - 8.0 + *dx as f32, ty + th / 2.0 + *dy as f32);
                c.iter().all(|v| *v > 120)
            })
            .count();
        assert!(glyph_ink > 6 && cx + 8.0 < tx, "a speaker beside the slider ({glyph_ink})");
        // a contained hover highlight on a device row
        let (hovered, _) = render(&sinks, Some((150.0, lay.devices[1].top + 12.0)));
        assert_ne!(px(&hovered, 200.0, lay.devices[1].top + 3.0), px(&pm, 200.0, lay.devices[1].top + 3.0), "highlighted");
        assert_eq!(px(&hovered, 2.0, lay.devices[1].top + 12.0), bg, "inside the inset only");
        // no device: the Retry capsule is painted, inside the panel
        let (none, lay0) = render(&[], None);
        let (rx, ry, rw, rh) = retry_rect(&lay0).unwrap();
        assert_ne!(px(&none, rx + 3.0, ry + rh / 2.0), bg, "Retry is painted");
        assert!(rx + rw <= W as f32 - PAD);
        assert_eq!(px(&none, W as f32 - 4.0, ry + rh / 2.0), bg, "nothing in the right padding");
    }
}
