//! BL571: the existing background checker's schedule, exposed in Settings.
use super::*;
use sankasi_updates::Schedule;

pub(super) fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    w: u32,
) {
    let selected = crate::update_preferences::load();

    draw_section_header(buf, font, x, y, "Automatic update checks", theme);
    let rows_y = y + section_h();
    // BL3466: every 4, 6 (the default) or 12 hours, daily, or manual
    draw_card(buf, theme, x, rows_y, w, card_height(Schedule::OFFERED.len() as u32));
    for (index, schedule) in Schedule::OFFERED
        .into_iter()
        .enumerate()
    {
        let row_y = rows_y + index as i32 * CONTROL_ROW_HEIGHT as i32;
        draw_card_row(
            buf,
            font,
            x,
            row_y,
            w,
            crate::update_preferences::label(schedule),
            if selected == schedule { "Selected" } else { "" },
            theme,
            index + 1 < Schedule::OFFERED.len(),
        );
        hits::add(
            x,
            row_y,
            w,
            CONTROL_ROW_HEIGHT,
            Act::UpdateSchedule(schedule),
        );
    }
    let status_y = rows_y + card_height(Schedule::OFFERED.len() as u32) as i32 + 24;
    draw_section_header(buf, font, x, status_y, "Update status", theme);
    let checked_y = status_y + section_h();
    draw_card(buf, theme, x, checked_y, w, card_height(1));
    draw_card_row(
        buf,
        font,
        x,
        checked_y,
        w,
        "Last checked",
        &crate::update_preferences::last_checked_label(),
        theme,
        false,
    );
    let button_y = checked_y + card_height(1) as i32 + 16;
    draw_button(buf, font, x, button_y, 180, "Open Store updates", theme);
    hits::add(x, button_y, 180, 36, Act::OpenStoreUpdates);
    let after = draw_software_update(buf, theme, font, x, button_y + 36 + 28, w);
    // BL3340: the channel radio group below the update status, and the Leaving-Stable dialog over the pane
    super::spec3_ui::draw_channel_section(buf, theme, font, x, after + 24, w);
    super::spec3_ui::draw_dialog(buf, theme, font, x, y, w);
}

/// BL1856 / BL1857: Check, Download and Install with progress and cancel, then Restart now or later; the gates' reasons; a failure's text.
/// BL2831: staged-rollout eligibility message below the card.
fn draw_software_update(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32) -> i32 {
    use crate::os_update::{self, Button};
    let (status, progress, buttons, space, failure) = os_update::with(|u| (u.status(), u.progress(), u.buttons(), u.space_warning(), u.failure_text().map(str::to_string)));
    draw_section_header(buf, font, x, y, "Software update", theme);
    let card_y = y + section_h();
    draw_card(buf, theme, x, card_y, w, card_height(1));
    let shown = if failure.is_some() { "Update failed".to_string() } else { status.clone() };
    draw_card_row(buf, font, x, card_y, w, "Status", &shown, theme, false);
    let mut cursor = card_y + card_height(1) as i32 + 12;
    if let Some(p) = progress {
        // the progress bar: a rounded track with the accent fill (the percentage is in the status)
        let (track, fill) = (theme.line, theme.token("accent").unwrap_or([53, 105, 189]));
        buf.fill_rounded_rect(x, cursor, w, 6, 3, track);
        buf.fill_rounded_rect(x, cursor, ((w as u64 * p as u64) / 100).max(6).min(w as u64) as u32, 6, 3, fill);
        cursor += 6 + 12;
    }
    // notes under the card: PackageKit's error text, the low-space warning, the reason Install is disabled
    let mut notes: Vec<String> = vec![];
    if let Some(t) = &failure {
        notes.push(format!("PackageKit: {t}"));
    }
    if let Some(s) = space {
        notes.push(s);
    }
    for (b, enabled, why) in &buttons {
        if !enabled {
            if let Some(why) = why {
                notes.push(format!("{}: {}", b.label(), why));
            }
        }
    }
    for n in notes {
        let fitted = fit_row_text(font, &n, w);
        draw_text(buf, font, x, cursor, &fitted, theme.token("text_secondary").unwrap_or(theme.mut_));
        cursor += 20;
    }
    cursor += 4;
    let mut bx = x;
    for (b, enabled, _why) in buttons {
        let bw: u32 = if b == Button::CopyDetails || b == Button::RestartLater { 140 } else { 160 };
        if enabled {
            draw_button(buf, font, bx, cursor, bw, b.label(), theme);
            hits::add(bx, cursor, bw, 36, Act::OsUpdate(b));
        } else {
            // a disabled button: the card colour with muted text, and no hit target
            draw_card(buf, theme, bx, cursor, bw, 36);
            draw_text(buf, font, bx + 12, cursor + 10, b.label(), theme.token("text_secondary").unwrap_or(theme.mut_));
        }
        bx += bw as i32 + 12;
    }
    let mut bottom = cursor + 36;

    // BL2831: staged-rollout eligibility message below the buttons.
    // Read rollout_percentage from the status file and check against machine-id.
    let status_path = sankasi_updates::status_path();
    if let Ok(json) = std::fs::read_to_string(&status_path) {
        let pct = sankasi_updates::rollout_percentage_in(&json);
        if pct < 100 {
            let eligible = sankasi_updates::rollout::check_eligibility(
                pct,
                std::path::Path::new(sankasi_updates::rollout::MACHINE_ID_PATH),
            )
            .unwrap_or(false);
            let text = sankasi_updates::rollout::rollout_status_text(eligible);
            cursor += 16;
            let fitted = fit_row_text(font, text, w);
            draw_text(buf, font, x, cursor, &fitted, theme.token("text_secondary").unwrap_or(theme.mut_));
            bottom = cursor + 20;
        }
    }
    bottom
}
