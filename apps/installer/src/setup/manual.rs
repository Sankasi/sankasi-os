//! BL10045: "Advanced partitioning", in the manner of Disk Utility: the disk as a coloured bar, the list of what is on it, add, delete and edit, and a
//! line that says what is still missing or what will be lost.
use super::pages::raised;
use super::*;
use crate::partplan::{format_label, Part, Plan, Slot, Use, EFI_SIZE};
use sankasi_toolkit::controls::aa_round_rect_a;


fn colour(p: &Part) -> Rgb {
    match p.usage {
        Use::Root => [0x2F, 0xA8, 0x6B],
        Use::Efi => [0xE0, 0x8A, 0x2C],
        Use::Home => [0x8A, 0x63, 0xD2],
        Use::Swap => [0xC9, 0x5C, 0x8A],
        Use::None => match p.fs.as_str() {
            "ntfs" => [0x3B, 0x82, 0xD6],
            "vfat" => [0xE0, 0x8A, 0x2C],
            _ => [0x7C, 0x86, 0x96],
        },
    }
}

/// The widths of the parts of the bar: in proportion, but each at least wide enough to see.
pub fn widths(sizes: &[u64], w: i32) -> Vec<i32> {
    let least = 12;
    let total: f64 = sizes.iter().map(|s| *s as f64).sum::<f64>().max(1.0);
    let mut out: Vec<i32> = sizes.iter().map(|s| ((*s as f64 / total * w as f64).round() as i32).max(least)).collect();
    // what the small ones took comes off the widest
    let over = out.iter().sum::<i32>() - w;
    if let Some(m) = (0..out.len()).max_by_key(|i| out[*i]) {
        out[m] -= over;
    }
    out
}

fn bar(buf: &mut Renderer, t: &Theme, r: Rect, plan: &Plan, slots: &[Slot]) {
    let sizes: Vec<u64> = slots.iter().map(|s| match s { Slot::Part(i) => plan.parts[*i].size, Slot::Free { size, .. } => *size }).collect();
    let mut x = r.0;
    for (i, (slot, w)) in slots.iter().zip(widths(&sizes, r.2)).enumerate() {
        let c = match slot {
            Slot::Part(p) => colour(&plan.parts[*p]),
            Slot::Free { .. } => sankasi_toolkit::anim::mix(raised(t), t.fg, 0.10),
        };
        // 2 pt between the parts; the ends are round
        aa_round_rect(buf, x as f32, r.1 as f32, (w - 2) as f32, r.3 as f32, 5.0, c);
        if i == plan.selected {
            sankasi_toolkit::focus::draw_rounded_ring_rect(buf, x as f32 - 2.0, r.1 as f32 - 2.0, w as f32 + 2.0, r.3 as f32 + 4.0, 7.0, 2.0, t.fg);
        }
        let name = match slot { Slot::Part(p) => plan.parts[*p].name.as_str(), Slot::Free { .. } => "Free space" };
        if measure(name, 12.0, 600) + 16 < w {
            let ink = if matches!(slot, Slot::Part(_)) { [255, 255, 255] } else { secondary(t) };
            centred(buf, (x, r.1, w - 2, r.3), name, 12.0, 600, ink);
        }
        interact::add_hit((x, r.1 - 4, w as u32, r.3 as u32 + 8), Hit::PartSlot(i));
        x += w;
    }
}

pub fn draw(buf: &mut Renderer, t: &Theme, r: Rect, s: &InstallerState) {
    let Some(plan) = &s.plan else {
        centred(buf, (r.0, r.1 + 100, r.2, 24), "The partitions of this disk could not be read", 15.0, 600, t.fg);
        return centred(buf, (r.0, r.1 + 128, r.2, 20), "Go back and erase the disk, or choose another one.", 13.0, 400, secondary(t));
    };
    let model = s.selected_disk.and_then(|i| s.disks.get(i)).map(|d| d.model.trim().to_string()).unwrap_or_default();
    left(buf, (r.0, r.1, r.2 / 2, 20), &model, 14.0, 600, t.fg);
    line_in(buf, (r.0 + r.2 / 2, r.1, r.2 / 2, 20), &size_words(plan.disk_size), 13.0, 400, secondary(t), 1);
    let slots = plan.slots();
    bar(buf, t, (r.0, r.1 + 26, r.2, 30), plan, &slots);
    // the list
    let top = r.1 + 68;
    let (c_use, c_fmt, c_size) = (r.0 + 300, r.0 + 520, r.0 + r.2 - 16);
    for (x, w, words, align) in [(r.0 + 40, 200, "Name", -1), (c_use, 200, "Used for", -1), (c_fmt, 100, "Format", -1), (c_size - 120, 120, "Size", 1)] {
        line_in(buf, (x, top, w, 18), words, 12.0, 500, secondary(t), align);
    }
    let foot = 32 + 10;
    // a busy disk gets closer rows before it gets a list that scrolls
    let row_h = if slots.len() > 5 { 32 } else { 38 };
    let fits = ((r.1 + r.3 - foot - 8 - (top + 22) - 2) / row_h).max(1) as usize;
    let list = (r.0, top + 22, r.2, fits as i32 * row_h + 2);
    boxed(buf, list, 10.0, raised(t), (t.line, 1.0));
    let first = (plan.selected + 1).saturating_sub(fits);
    for (i, slot) in slots.iter().enumerate().skip(first).take(fits) {
        let y = list.1 + 1 + (i - first) as i32 * row_h;
        let row = (r.0 + 1, y, r.2 - 2, row_h);
        if i == plan.selected {
            aa_round_rect(buf, (row.0 + 4) as f32, (y + 3) as f32, (row.2 - 8) as f32, (row_h - 6) as f32, 7.0, t.token("selected").unwrap_or(t.hover));
        } else if sankasi_toolkit::hover::level(buf, row, t.reduce_motion) > 0.5 {
            aa_round_rect_a(buf, (row.0 + 4) as f32, (y + 3) as f32, (row.2 - 8) as f32, (row_h - 6) as f32, 7.0, t.fg, 0.05);
        }
        let cy = (y + row_h / 2) as f32;
        let dot = (r.0 + 24) as f32;
        match slot {
            Slot::Part(p) => {
                let p = &plan.parts[*p];
                aa_circle(buf, dot, cy, 6.0, colour(p));
                left(buf, (r.0 + 40, y, 250, row_h), &p.name, 14.0, 500, t.fg);
                let used = if p.usage == Use::None { "\u{2013}" } else { p.usage.label() };
                left(buf, (c_use, y, 210, row_h), used, 14.0, 400, if p.usage == Use::None { secondary(t) } else { t.fg });
                let erased = p.dev.is_some() && p.format;
                left(buf, (c_fmt, y, 130, row_h), &if erased { format!("{}, erased", format_label(&p.fs)) } else { format_label(&p.fs) }, 14.0, 400, if erased { red(t) } else { secondary(t) });
                line_in(buf, (c_size - 100, y, 100, row_h), &size_words(p.size), 14.0, 400, t.fg, 1);
            }
            Slot::Free { size, .. } => {
                sankasi_toolkit::focus::draw_rounded_ring_rect(buf, dot - 6.0, cy - 6.0, 12.0, 12.0, 6.0, 1.5, tertiary(t));
                left(buf, (r.0 + 40, y, 250, row_h), "Free space", 14.0, 400, secondary(t));
                line_in(buf, (c_size - 100, y, 100, row_h), &size_words(*size), 14.0, 400, secondary(t), 1);
            }
        }
        interact::add_hit((row.0, y, row.2 as u32, row_h as u32), Hit::PartSlot(i));
    }
    // add, delete, edit; and what to do next
    let y = r.1 + r.3 - 32;
    let part = matches!(plan.current(), Some(Slot::Part(_)));
    for (i, (svg, on, hit, name)) in [
        (icon_svg!("actions/plus"), plan.free_to_use().is_some(), Hit::PartAdd, "Add a partition"),
        (icon_svg!("actions/minus"), plan.can_remove(), Hit::PartRemove, "Delete the partition"),
    ]
    .into_iter()
    .enumerate()
    {
        let b = (r.0 + i as i32 * 44, y, 40, 32);
        let ink = interaction::draw_button(buf, t, b, ButtonRole::Secondary, interaction::State { disabled: !on, ..Default::default() });
        icon(buf, svg, b.0 + 12, b.1 + 8, 16, ink);
        interact::record_label(name);
        if on {
            interact::add_face((b.0, b.1, b.2 as u32, b.3 as u32), hit.clone());
            interact::add_hit((b.0 - 2, b.1 - 6, 44, 44), hit);
        }
    }
    push(buf, t, (r.0 + 92, y, 84, 32), ButtonRole::Secondary, "Edit\u{2026}", part, false, Hit::PartEdit);
    let words = (r.0 + 196, y - 4, r.2 - 196, 40);
    let lost = plan.losses();
    if !lost.is_empty() {
        icon(buf, icon_svg!("status/warning"), words.0, y + 8, 16, red(t));
        line_in(buf, (words.0 + 24, words.1, words.2 - 24, 20), &format!("Installing erases {}.", lost.join(", ")), 13.0, 500, red(t), -1);
        line_in(buf, (words.0 + 24, words.1 + 20, words.2 - 24, 20), plan.missing().unwrap_or("This cannot be undone."), 13.0, 400, secondary(t), -1);
    } else {
        for (k, (ok, w)) in [(plan.find(Use::Efi).is_some(), if plan.find(Use::Efi).is_some() { "Startup partition (EFI)".to_string() } else { format!("Startup partition (EFI, {} MB)", EFI_SIZE >> 20) }), (plan.find(Use::Root).is_some(), "Partition for the Sankasi system (/)".to_string())].into_iter().enumerate() {
            let ly = words.1 + k as i32 * 20;
            if ok {
                icon(buf, icon_svg!("status/check-circle"), words.0, ly + 2, 16, green(t));
            } else {
                sankasi_toolkit::focus::draw_rounded_ring_rect(buf, words.0 as f32 + 2.0, ly as f32 + 4.0, 12.0, 12.0, 6.0, 1.5, tertiary(t));
            }
            left(buf, (words.0 + 24, ly, words.2 - 24, 20), &w, 13.0, 400, if ok { secondary(t) } else { t.fg });
        }
    }
}
